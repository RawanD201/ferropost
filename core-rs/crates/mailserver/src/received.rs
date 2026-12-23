//! Reading the mail that arrived in the mailboxes, straight from Dovecot's
//! maildirs. Nothing is changed: a message shown here stays unread for its
//! owner.
//!
//! File names begin with the time of delivery, so the newest mail of all
//! mailboxes is found without opening a file; only the messages of the page
//! shown are.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use mail_parser::{Message, MessageParser, PartKind};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Folder {
    Inbox,
    Junk,
}

impl Folder {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "inbox" => Some(Self::Inbox),
            "junk" => Some(Self::Junk),
            _ => None,
        }
    }

    fn below(self, maildir: &Path) -> PathBuf {
        match self {
            Self::Inbox => maildir.to_owned(),
            Self::Junk => maildir.join(".Junk"),
        }
    }
}

/// A mailbox's address and maildir.
pub type Place = (String, PathBuf);

/// A message's file. The order is that of the list: by time.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Found {
    /// Unix seconds of the delivery.
    pub time: i64,
    /// The file name without its flags, which change.
    pub id: String,
    /// Index of the mailbox in the places searched.
    pub place: usize,
    pub folder: Folder,
    pub unread: bool,
    path: PathBuf,
}

/// Time, ID and flags of a maildir file name, `<seconds>.<unique>:2,<flags>`.
fn parts(name: &str) -> Option<(i64, &str, &str)> {
    let (id, flags) = name.split_once(":2,").unwrap_or((name, ""));
    let (time, unique) = id.split_once('.')?;
    let time = time.parse().ok().filter(|t| *t >= 0)?;
    (!unique.is_empty()).then_some((time, id, flags))
}

/// Calls `each` with the messages of a folder. Links are passed over: the
/// core may read files Dovecot must not reach.
fn walk(maildir: &Path, folder: Folder, mut each: impl FnMut(&str, bool, &Path)) {
    let base = folder.below(maildir);
    let is_dir = |dir: &Path| std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
    for (dir, new) in [(base.join("new"), true), (base.join("cur"), false)] {
        if !is_dir(&base) || !is_dir(&dir) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file())
                && let Some(name) = entry.file_name().to_str()
            {
                each(name, new, &dir);
            }
        }
    }
}

/// The newest `want` messages, newest first, and how many there are.
pub fn newest(places: &[Place], folders: &[Folder], want: usize) -> (usize, Vec<Found>) {
    let mut total = 0;
    let mut heap: BinaryHeap<Reverse<Found>> = BinaryHeap::new();
    for (place, (_, maildir)) in places.iter().enumerate() {
        for folder in folders {
            walk(maildir, *folder, |name, new, dir| {
                let Some((time, id, flags)) = parts(name) else {
                    return;
                };
                total += 1;
                if heap.len() >= want && heap.peek().is_none_or(|oldest| time < oldest.0.time) {
                    return;
                }
                heap.push(Reverse(Found {
                    time,
                    id: id.to_owned(),
                    place,
                    folder: *folder,
                    unread: new || !flags.contains('S'),
                    path: dir.join(name),
                }));
                if heap.len() > want {
                    heap.pop();
                }
            });
        }
    }
    let found = heap.into_sorted_vec().into_iter().map(|r| r.0).collect();
    (total, found)
}

/// The file of one message.
pub fn find(maildir: &Path, folder: Folder, id: &str) -> Option<(i64, PathBuf)> {
    let mut found = None;
    walk(maildir, folder, |name, _, dir| {
        if let Some((time, this, _)) = parts(name)
            && this == id
        {
            found = Some((time, dir.join(name)));
        }
    });
    found
}

/// What the list shows of a message.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub id: String,
    pub mailbox: String,
    pub folder: Folder,
    pub time: i64,
    pub unread: bool,
    pub size: u64,
    pub from: String,
    pub subject: String,
}

/// Enough for the header of nearly every message.
const HEAD: u64 = 64 * 1024;

fn text(value: Option<&str>) -> String {
    value.unwrap_or_default().trim().to_owned()
}

/// `Name <address>`, or what there is of it.
fn person(name: Option<&str>, address: Option<&str>) -> String {
    match (text(name), text(address)) {
        (name, address) if name.is_empty() || name == address => address,
        (name, address) if address.is_empty() => name,
        (name, address) => format!("{name} <{address}>"),
    }
}

/// The list's line of a message; `None` when it was moved meanwhile.
fn summary(places: &[Place], found: &Found) -> Option<Summary> {
    let file = std::fs::File::open(&found.path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut head = Vec::new();
    file.take(HEAD).read_to_end(&mut head).ok()?;
    let message = MessageParser::new().parse_headers(&head);
    let from = message
        .as_ref()
        .and_then(Message::from)
        .and_then(|list| list.first())
        .map(|a| person(a.name(), a.address()));
    Some(Summary {
        id: found.id.clone(),
        mailbox: places[found.place].0.clone(),
        folder: found.folder,
        time: found.time,
        unread: found.unread,
        size,
        from: from.unwrap_or_default(),
        subject: text(message.as_ref().and_then(Message::subject)),
    })
}

/// A search opens files: so many of the newest at most, and for so long.
pub const SEARCHED: usize = 5000;
const SEARCH_TIME: Duration = Duration::from_secs(10);
/// How deep the list can be paged.
const DEEPEST: usize = 100_000;

#[derive(Debug, Serialize)]
pub struct List {
    pub total: usize,
    pub list: Vec<Summary>,
    /// Messages a search looked at, when there are more.
    pub searched: Option<usize>,
}

/// A page of the newest mail, or of that whose sender or subject has
/// `keyword`.
pub fn list(
    places: &[Place],
    folders: &[Folder],
    keyword: Option<&str>,
    page: usize,
    page_size: usize,
) -> List {
    let skip = page.saturating_sub(1).saturating_mul(page_size);
    let Some(keyword) = keyword.map(str::to_lowercase) else {
        let want = skip.saturating_add(page_size).min(DEEPEST);
        let (total, found) = newest(places, folders, want);
        return List {
            total: total.min(DEEPEST),
            list: found
                .iter()
                .skip(skip)
                .take(page_size)
                .filter_map(|f| summary(places, f))
                .collect(),
            searched: None,
        };
    };
    let (total, found) = newest(places, folders, SEARCHED);
    let started = Instant::now();
    let mut searched = 0;
    let mut matching = Vec::new();
    for f in &found {
        if started.elapsed() > SEARCH_TIME {
            break;
        }
        searched += 1;
        matching.extend(summary(places, f).filter(|s| {
            s.from.to_lowercase().contains(&keyword) || s.subject.to_lowercase().contains(&keyword)
        }));
    }
    List {
        total: matching.len(),
        list: matching.into_iter().skip(skip).take(page_size).collect(),
        searched: (searched < total).then_some(searched),
    }
}

#[derive(Debug, Serialize)]
pub struct File {
    /// Names it in a download.
    pub index: usize,
    pub name: String,
    pub content_type: String,
    pub size: usize,
}

/// A whole message, as the console shows it.
#[derive(Debug, Serialize)]
pub struct Shown {
    pub time: i64,
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub reply_to: Vec<String>,
    pub subject: String,
    /// The HTML as it was sent: only for a frame without scripts and
    /// outside content.
    pub html: String,
    pub text: String,
    /// The header, unread by anyone but experts.
    pub headers: String,
    pub attachments: Vec<File>,
}

/// Larger bodies are cut: the console could not show them.
const MAX_BODY: usize = 2 << 20;
/// Images inside the mail, put into the HTML as far as they fit.
const MAX_INLINE: usize = 8 << 20;

fn cut(mut text: String, max: usize) -> String {
    if text.len() > max {
        text.truncate(text.floor_char_boundary(max));
    }
    text
}

/// Puts the images the mail carries where its HTML names them (`cid:`).
fn with_images(message: &Message, html: String) -> String {
    if !html.contains("cid:") {
        return html;
    }
    let mut html = html;
    let mut left = MAX_INLINE;
    for part in message.parts() {
        let Some(id) = part.content_id().map(|id| id.trim_matches(['<', '>'])) else {
            continue;
        };
        let kind = ["png", "jpeg", "gif", "webp"]
            .into_iter()
            .find(|kind| part.is_content_type("image", kind));
        let (Some(kind), false) = (kind, id.is_empty()) else {
            continue;
        };
        let name = format!("cid:{id}");
        if !html.contains(&name) {
            continue;
        }
        let image = base64::engine::general_purpose::STANDARD.encode(part.decoded());
        let uses = html.matches(&name).count();
        let Some(rest) = left.checked_sub(image.len().saturating_mul(uses)) else {
            continue;
        };
        left = rest;
        html = html.replace(&name, &format!("data:image/{kind};base64,{image}"));
    }
    html
}

fn file_of(part: &mail_parser::MessagePart, index: usize) -> File {
    let content_type = part.content_type().map_or_else(
        || "application/octet-stream".to_owned(),
        |t| format!("{}/{}", t.ctype(), t.subtype().unwrap_or("octet-stream")),
    );
    File {
        index,
        name: part.attachment_name().map_or_else(
            || {
                let extension = match content_type.as_str() {
                    "message/rfc822" => "eml",
                    "image/png" => "png",
                    "image/jpeg" => "jpg",
                    "image/gif" => "gif",
                    "application/pdf" => "pdf",
                    _ => "bin",
                };
                format!("attachment-{}.{extension}", index + 1)
            },
            str::to_owned,
        ),
        content_type,
        size: part.decoded_len(),
    }
}

/// Reads a message; `None` when the file is gone.
pub fn show(maildir: &Path, folder: Folder, id: &str) -> io::Result<Option<Shown>> {
    let Some((time, path)) = find(maildir, folder, id) else {
        return Ok(None);
    };
    let raw = std::fs::read(&path)?;
    let end = raw
        .windows(2)
        .position(|w| w == b"\n\n")
        .into_iter()
        .chain(raw.windows(4).position(|w| w == b"\r\n\r\n"))
        .min()
        .unwrap_or(raw.len());
    let headers = cut(
        String::from_utf8_lossy(&raw[..end]).replace('\r', ""),
        HEAD as usize,
    );
    let Some(message) = MessageParser::new().parse(&raw) else {
        return Ok(Some(Shown {
            time,
            from: String::new(),
            to: Vec::new(),
            cc: Vec::new(),
            reply_to: Vec::new(),
            subject: String::new(),
            html: String::new(),
            text: cut(String::from_utf8_lossy(&raw).into_owned(), MAX_BODY),
            headers,
            attachments: Vec::new(),
        }));
    };
    let people = |list: Option<mail_parser::AddressList>| -> Vec<String> {
        list.iter()
            .flat_map(mail_parser::AddressList::mailboxes)
            .map(|a| person(a.name(), a.address()))
            .filter(|p| !p.is_empty())
            .collect()
    };
    // Without this check a text mail would come back as made-up HTML.
    let has_html = message
        .html_body()
        .next()
        .is_some_and(|p| matches!(p.kind(), PartKind::Html));
    let html = if has_html {
        cut(
            message.body_html(0).unwrap_or_default().into_owned(),
            MAX_BODY,
        )
    } else {
        String::new()
    };
    // Pictures the HTML shows already are no attachments to its reader.
    let shown_inside = |part: &mail_parser::MessagePart| {
        part.content_id().is_some_and(|id| {
            let id = id.trim_matches(['<', '>']);
            !id.is_empty() && html.contains(&format!("cid:{id}"))
        })
    };
    let attachments = message
        .attachments()
        .enumerate()
        .filter(|(_, part)| !shown_inside(part))
        .map(|(index, part)| file_of(&part, index))
        .collect();
    Ok(Some(Shown {
        time,
        from: people(message.from()).join(", "),
        to: people(message.to()),
        cc: people(message.cc()),
        reply_to: people(message.reply_to()),
        subject: text(message.subject()),
        html: with_images(&message, html),
        text: cut(
            message.body_text(0).unwrap_or_default().into_owned(),
            MAX_BODY,
        ),
        headers,
        attachments,
    }))
}

/// One attachment: its name and content.
pub fn attachment(
    maildir: &Path,
    folder: Folder,
    id: &str,
    index: usize,
) -> io::Result<Option<(String, Vec<u8>)>> {
    let Some((_, path)) = find(maildir, folder, id) else {
        return Ok(None);
    };
    let raw = std::fs::read(&path)?;
    let Some(message) = MessageParser::new().parse(&raw) else {
        return Ok(None);
    };
    Ok(message
        .attachments()
        .nth(index)
        .map(|part| (file_of(&part, index).name, part.decoded().into_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deliver(maildir: &Path, dir: &str, name: &str, mail: &str) {
        let dir = maildir.join(dir);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join(name), mail).expect("mail");
    }

    #[test]
    fn file_names() {
        assert_eq!(
            parts("1700000000.M1P2.host,S=5,W=6:2,FS"),
            Some((1_700_000_000, "1700000000.M1P2.host,S=5,W=6", "FS"))
        );
        assert_eq!(parts("17.x"), Some((17, "17.x", "")));
        for bad in ["dovecot-uidlist", "17", "17.", "-5.x", ".x"] {
            assert_eq!(parts(bad), None, "{bad}");
        }
    }

    #[test]
    fn newest_across_mailboxes() {
        let root = tempfile::tempdir().expect("tempdir");
        let places: Vec<Place> = ["ann", "bob", "nobody"]
            .iter()
            .map(|n| (format!("{n}@x.test"), root.path().join(n)))
            .collect();
        let mail =
            |from: &str, subject: &str| format!("From: {from}\r\nSubject: {subject}\r\n\r\nHi");
        let (ann, bob) = (&places[0].1, &places[1].1);
        deliver(ann, "cur", "100.a:2,S", &mail("Zoë <z@y.test>", "Old"));
        deliver(
            ann,
            "new",
            "300.b",
            &mail("b@y.test", "=?utf-8?q?Gr=C3=BC=C3=9Fe?="),
        );
        deliver(bob, "cur", "200.c:2,", &mail("c@y.test", "Middle"));
        deliver(bob, ".Junk/new", "400.d", &mail("d@y.test", "Junk"));
        deliver(bob, ".Sent/cur", "500.e:2,S", &mail("bob@x.test", "Sent"));
        // A link to a file elsewhere is not followed.
        std::fs::write(root.path().join("secret"), "Subject: secret\n\n").expect("secret");
        std::os::unix::fs::symlink(root.path().join("secret"), ann.join("new/900.l"))
            .expect("link");

        let all = [Folder::Inbox, Folder::Junk];
        let subjects =
            |l: &List| -> Vec<String> { l.list.iter().map(|s| s.subject.clone()).collect() };
        let first = list(&places, &all, None, 1, 2);
        assert_eq!(first.total, 4);
        assert_eq!(subjects(&first), ["Junk", "Grüße"]);
        assert_eq!(first.list[1].mailbox, "ann@x.test");
        assert!(first.list[1].unread);
        let second = list(&places, &all, None, 2, 2);
        assert_eq!(subjects(&second), ["Middle", "Old"]);
        assert_eq!(second.list[1].from, "Zoë <z@y.test>");
        assert_eq!(
            (second.list[0].unread, second.list[1].unread),
            (true, false)
        );
        let inbox = list(&places, &[Folder::Inbox], None, 1, 10);
        assert_eq!(subjects(&inbox), ["Grüße", "Middle", "Old"]);
        let search = list(&places, &all, Some("GRÜ"), 1, 10);
        assert_eq!((search.total, search.searched), (1, None));
        assert!(show(ann, Folder::Inbox, "900.l").expect("read").is_none());
    }

    #[test]
    fn a_whole_message() {
        let root = tempfile::tempdir().expect("tempdir");
        let raw = "From: Ann <ann@y.test>\r\nTo: bob@x.test, Cy <cy@x.test>\r\nSubject: Photos\r\n\
            MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=m\r\n\r\n\
            --m\r\nContent-Type: multipart/related; boundary=r\r\n\r\n\
            --r\r\nContent-Type: text/html\r\n\r\n<p>See <img src=\"cid:pic@y\"></p>\r\n\
            --r\r\nContent-Type: image/png\r\nContent-ID: <pic@y>\r\n\
            Content-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--r--\r\n\
            --m\r\nContent-Type: application/pdf\r\n\
            Content-Disposition: attachment; filename=\"bill.pdf\"\r\n\
            Content-Transfer-Encoding: base64\r\n\r\nJVBERg==\r\n--m--\r\n";
        deliver(root.path(), "new", "5.x", raw);
        let shown = show(root.path(), Folder::Inbox, "5.x")
            .expect("read")
            .expect("found");
        assert_eq!(shown.from, "Ann <ann@y.test>");
        assert_eq!(shown.to, ["bob@x.test", "Cy <cy@x.test>"]);
        assert!(
            shown
                .html
                .contains("src=\"data:image/png;base64,aGVsbG8=\""),
            "{}",
            shown.html
        );
        assert!(shown.headers.ends_with("boundary=m"), "{}", shown.headers);
        assert_eq!(shown.attachments.len(), 1, "not the picture shown inside");
        let bill = &shown.attachments[0];
        assert_eq!(bill.name, "bill.pdf");
        assert_eq!(bill.content_type, "application/pdf");
        assert_eq!(bill.size, 4);
        let (name, content) = attachment(root.path(), Folder::Inbox, "5.x", bill.index)
            .expect("read")
            .expect("found");
        assert_eq!(
            (name.as_str(), content.as_slice()),
            ("bill.pdf", b"%PDF".as_slice())
        );
        assert!(
            attachment(root.path(), Folder::Inbox, "5.x", 9)
                .expect("read")
                .is_none()
        );

        deliver(root.path(), "new", "6.x", "Subject: Plain\n\n1 < 2\n");
        let plain = show(root.path(), Folder::Inbox, "6.x")
            .expect("read")
            .expect("found");
        assert_eq!((plain.html.as_str(), plain.text.trim()), ("", "1 < 2"));
        assert!(
            show(root.path(), Folder::Junk, "5.x")
                .expect("read")
                .is_none()
        );
    }
}
