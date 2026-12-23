//! Copying the mail of a mailbox on another server into one here: which
//! folder it goes to and the name of a message's file.

use base64::Engine;
use base64::alphabet::Alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde::{Deserialize, Serialize};

/// How the other server's port speaks TLS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    /// From the first byte (993).
    Tls,
    /// After a command (143).
    StartTls,
}

/// Where a copy stands, as stored and shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Others are copied first.
    Waiting,
    Running,
    Done,
    /// Ended by an administrator.
    Stopped,
    /// The core stopped in between.
    Interrupted,
    Failed,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Running => "running",
            Self::Done => "done",
            Self::Stopped => "stopped",
            Self::Interrupted => "interrupted",
            Self::Failed => "failed",
        }
    }
}

/// Why a copy failed; the console has a sentence for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Unreachable,
    Certificate,
    Login,
    /// The mail does not fit into the mailbox here.
    Full,
    Other,
}

impl Problem {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::Certificate => "certificate",
            Self::Login => "login",
            Self::Full => "full",
            Self::Other => "other",
        }
    }
}

/// What a server says a folder is for (RFC 6154).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Sent,
    Trash,
    Junk,
    Drafts,
    /// A view of mail that is in other folders too, as Gmail's "All Mail".
    View,
}

/// The purpose of a folder at the top level a server says nothing about, by
/// the names common programs and providers give it.
fn purpose_by_name(name: &str) -> Option<Purpose> {
    Some(match name.to_ascii_lowercase().as_str() {
        "sent" | "sent items" | "sent messages" | "sent mail" => Purpose::Sent,
        "trash" | "deleted items" | "deleted messages" | "deleted" | "bin" => Purpose::Trash,
        "junk" | "junk e-mail" | "junk email" | "junk mail" | "spam" | "bulk mail" => Purpose::Junk,
        "drafts" | "draft" => Purpose::Drafts,
        _ => return None,
    })
}

/// The longest folder name kept; file systems end at 255 bytes.
const MAX_FOLDER: usize = 200;

/// The folder's directory below the maildir: empty for the inbox, else
/// `.Name` with a dot between the levels, in the encoding of IMAP. `None` for
/// what is not copied.
pub fn target_folder(
    name: &str,
    delimiter: Option<char>,
    purpose: Option<Purpose>,
) -> Option<String> {
    if name.eq_ignore_ascii_case("INBOX") {
        return Some(String::new());
    }
    // Some servers keep every folder below the inbox.
    let name = match delimiter {
        Some(d) => match name.split_once(d) {
            Some((first, rest)) if first.eq_ignore_ascii_case("INBOX") && !rest.is_empty() => rest,
            _ => name,
        },
        None => name,
    };
    match purpose.or_else(|| purpose_by_name(name)) {
        Some(Purpose::Sent) => return Some(".Sent".to_owned()),
        Some(Purpose::Trash) => return Some(".Trash".to_owned()),
        Some(Purpose::Junk) => return Some(".Junk".to_owned()),
        Some(Purpose::Drafts) => return Some(".Drafts".to_owned()),
        Some(Purpose::View) => return None,
        None => {}
    }
    let parts: Vec<&str> = match delimiter {
        Some(d) => name.split(d).filter(|part| !part.is_empty()).collect(),
        None => vec![name],
    };
    let mut dir = String::new();
    for part in parts {
        dir.push('.');
        // A dot would make another level, a slash another directory.
        for c in encode_name(part).chars() {
            dir.push(match c {
                '.' | '/' => '_',
                c if c.is_ascii_control() => '_',
                c => c,
            });
        }
    }
    (dir.len() > 1 && dir.len() <= MAX_FOLDER).then_some(dir)
}

/// The folder as Dovecot's commands name it, from its directory.
pub fn folder_name(dir: &str) -> String {
    decode_name(dir.strip_prefix('.').unwrap_or(dir))
}

/// The base64 of folder names: a comma in place of the slash, no padding.
fn name_base64() -> Option<GeneralPurpose> {
    let alphabet =
        Alphabet::new("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+,").ok()?;
    let config = GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true);
    Some(GeneralPurpose::new(&alphabet, config))
}

/// Encodes what is not ASCII as IMAP does (RFC 3501, 5.1.3). The rest stays:
/// servers send names encoded already, unless they break the rule.
fn encode_name(name: &str) -> String {
    let (mut out, mut run) = (String::new(), Vec::new());
    let flush = |run: &mut Vec<u8>, out: &mut String| {
        if !run.is_empty()
            && let Some(engine) = name_base64()
        {
            out.push('&');
            out.push_str(&engine.encode(&run));
            out.push('-');
            run.clear();
        }
    };
    for c in name.chars() {
        if c.is_ascii() {
            flush(&mut run, &mut out);
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                run.extend(unit.to_be_bytes());
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// The readable form of an encoded folder name; what is not valid stays.
fn decode_name(name: &str) -> String {
    let mut out = String::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let Some((code, next)) = after.split_once('-') else {
            out.push('&');
            out.push_str(after);
            return out;
        };
        if code.is_empty() {
            out.push('&');
        } else {
            let text = name_base64()
                .and_then(|engine| engine.decode(code).ok())
                .filter(|bytes| bytes.len() % 2 == 0)
                .and_then(|bytes| {
                    let units: Vec<u16> = bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| u16::from_be_bytes(*pair))
                        .collect();
                    String::from_utf16(&units).ok()
                });
            match text {
                Some(text) => out.push_str(&text),
                None => {
                    out.push('&');
                    out.push_str(code);
                    out.push('-');
                }
            }
        }
        rest = next;
    }
    out.push_str(rest);
    out
}

/// What a message is marked as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks {
    pub draft: bool,
    pub flagged: bool,
    pub answered: bool,
    pub seen: bool,
}

impl Marks {
    /// The letters at the end of a maildir file name, in their fixed order.
    fn letters(self) -> String {
        [
            (self.draft, 'D'),
            (self.flagged, 'F'),
            (self.answered, 'R'),
            (self.seen, 'S'),
        ]
        .iter()
        .filter_map(|(on, letter)| on.then_some(*letter))
        .collect()
    }
}

/// The part of a message's file name that is the same whenever it is copied
/// from the same place. `source` stands for the server, login and folder.
pub fn file_id(received: i64, source: &str, uid: u32) -> String {
    format!("{}.{source}U{uid}.ferropost", received.max(0))
}

/// The file name in `cur`. Dovecot takes the size from it.
pub fn file_name(id: &str, size: usize, marks: Marks) -> String {
    format!("{id},S={size}:2,{}", marks.letters())
}

/// The [`file_id`] of a file name.
pub fn id_of(file: &str) -> &str {
    file.split([',', ':']).next().unwrap_or(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders() {
        let to = |name, d, p| target_folder(name, d, p);
        let slash = Some('/');
        assert_eq!(to("INBOX", slash, None).as_deref(), Some(""));
        assert_eq!(to("Inbox", None, None).as_deref(), Some(""));
        assert_eq!(to("Work/2024", slash, None).as_deref(), Some(".Work.2024"));
        assert_eq!(
            to("INBOX.Work.2024", Some('.'), None).as_deref(),
            Some(".Work.2024")
        );
        assert_eq!(to("INBOX.Sent", Some('.'), None).as_deref(), Some(".Sent"));
        assert_eq!(to("Sent Items", slash, None).as_deref(), Some(".Sent"));
        assert_eq!(to("Junk E-mail", slash, None).as_deref(), Some(".Junk"));
        assert_eq!(
            to("[Gmail]/Gesendet", slash, Some(Purpose::Sent)).as_deref(),
            Some(".Sent")
        );
        assert_eq!(to("[Gmail]/All Mail", slash, Some(Purpose::View)), None);
        // Only top level names say what a folder is for.
        assert_eq!(to("Work/Sent", slash, None).as_deref(), Some(".Work.Sent"));
    }

    #[test]
    fn folder_names_stay_inside_the_maildir() {
        let to = |name, d| target_folder(name, d, None);
        assert_eq!(to("../../etc", Some('/')).as_deref(), Some(".__.__.etc"));
        assert_eq!(to("../../etc", Some('.')).as_deref(), Some("._._etc"));
        assert_eq!(to("v1.2 a\n", Some('/')).as_deref(), Some(".v1_2 a_"));
        assert_eq!(to("//", Some('/')), None);
        assert_eq!(to("", None), None);
        assert_eq!(to(&"x".repeat(300), None), None);
    }

    #[test]
    fn encoded_names() {
        assert_eq!(encode_name("Projekt Ä"), "Projekt &AMQ-");
        assert_eq!(encode_name("R&-D &AMQ-"), "R&-D &AMQ-");
        assert_eq!(folder_name(".Work.Projekt &AMQ-"), "Work.Projekt Ä");
        assert_eq!(folder_name(".R&-D"), "R&D");
        assert_eq!(folder_name(".&U,BTFw-"), "台北");
        assert_eq!(folder_name(".a&!-b & c"), "a&!-b & c");
        assert_eq!(folder_name(&format!(".{}", encode_name("😀"))), "😀");
    }

    #[test]
    fn file_names() {
        let id = file_id(1_583_143_200, "Cabc", 7);
        let marks = Marks {
            seen: true,
            flagged: true,
            ..Marks::default()
        };
        let name = file_name(&id, 120, marks);
        assert_eq!(name, "1583143200.CabcU7.ferropost,S=120:2,FS");
        assert_eq!(id_of(&name), id);
        assert_eq!(file_id(-5, "C", 1), "0.CU1.ferropost");
        assert_eq!(id_of("1.a:2,"), "1.a");
    }
}
