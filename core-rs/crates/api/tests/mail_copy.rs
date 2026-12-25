//! Copying a mailbox's mail from another server: folders, marks and dates,
//! what a second run adds, a lost connection, and what goes wrong. The other
//! server is one this test runs.

mod common;

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::{TlsAcceptor, rustls};

#[derive(Clone)]
struct Mail {
    uid: u32,
    flags: &'static str,
    subject: String,
}

struct Folder {
    /// As `LIST` gives it: attributes, then the name.
    attributes: &'static str,
    name: &'static str,
    mails: Vec<Mail>,
}

/// An IMAP server with one user, `old` with the password `pa"ss w%rd`.
#[derive(Default)]
struct Other {
    folders: Vec<Folder>,
    commands: Vec<String>,
    /// Connections cut at a message's text.
    cuts: u32,
    /// Holds messages back.
    hang: bool,
}

type Shared = Arc<Mutex<Other>>;

fn body(mail: &Mail) -> String {
    format!("Subject: {}\r\n\r\nText\r\n", mail.subject)
}

fn answer(other: &Shared, open: &mut usize, line: &str) -> Option<String> {
    let mut other = other.lock().expect("lock");
    let (tag, command) = line.split_once(' ')?;
    other.commands.push(command.to_owned());
    let ok = |text: String| Some(format!("{text}{tag} OK done\r\n"));
    if command.starts_with("LOGIN") {
        return if command == r#"LOGIN "old" "pa\"ss w%rd""# {
            ok(String::new())
        } else {
            Some(format!("{tag} NO wrong name or password\r\n"))
        };
    }
    if command.starts_with("LIST") {
        return ok(other
            .folders
            .iter()
            .map(|f| format!("* LIST ({}) \"/\" \"{}\"\r\n", f.attributes, f.name))
            .collect());
    }
    if let Some(name) = command.strip_prefix("EXAMINE ") {
        *open = other
            .folders
            .iter()
            .position(|f| f.name == name.trim_matches('"'))?;
        let count = other.folders[*open].mails.len();
        return ok(format!("* {count} EXISTS\r\n* OK [UIDVALIDITY 7] ok\r\n"));
    }
    if let Some(rest) = command.strip_prefix("UID FETCH ") {
        let (set, what) = rest.split_once(' ')?;
        let with_text = what.contains("BODY.PEEK[]");
        if with_text && other.cuts > 0 {
            other.cuts -= 1;
            return None;
        }
        let mails = &other.folders[*open].mails;
        let wanted: Vec<u32> = match set.strip_suffix(":*") {
            Some(first) => {
                let first: u32 = first.parse().ok()?;
                let newer = mails.iter().map(|m| m.uid).filter(|uid| *uid >= first);
                // The last message is always in the range.
                let newer: Vec<u32> = newer.collect();
                if newer.is_empty() {
                    mails.last().map(|m| m.uid).into_iter().collect()
                } else {
                    newer
                }
            }
            None => set.split(',').filter_map(|uid| uid.parse().ok()).collect(),
        };
        let mut out = String::new();
        for (n, mail) in mails.iter().enumerate() {
            if !wanted.contains(&mail.uid) {
                continue;
            }
            let (n, uid, text) = (n + 1, mail.uid, body(mail));
            out.push_str(&if with_text {
                format!("* {n} FETCH (UID {uid} BODY[] {{{}}}\r\n{text})\r\n", text.len())
            } else {
                format!(
                    "* {n} FETCH (UID {uid} RFC822.SIZE {} INTERNALDATE \"02-Mar-2020 12:00:00 +0200\" FLAGS ({}))\r\n",
                    text.len(),
                    mail.flags
                )
            });
        }
        return ok(out);
    }
    ok(String::new())
}

/// Starts the server; returns its port.
async fn serve(other: Shared) -> u16 {
    let key = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).expect("cert");
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        ferropost_api::certs::crypto_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("versions")
    .with_no_client_auth()
    .with_single_cert(
        vec![key.cert.der().clone()],
        rustls::pki_types::PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
    )
    .expect("config");
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, other) = (acceptor.clone(), other.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut io = BufReader::new(tls);
                let mut open = 0;
                let _ = io.write_all(b"* OK ready\r\n").await;
                let _ = io.flush().await;
                let mut line = String::new();
                while io.read_line(&mut line).await.is_ok_and(|n| n > 0) {
                    while line.contains("PEEK") && other.lock().expect("lock").hang {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                    let Some(reply) = answer(&other, &mut open, line.trim_end()) else {
                        return;
                    };
                    let _ = io.write_all(reply.as_bytes()).await;
                    let _ = io.flush().await;
                    line.clear();
                }
            });
        }
    });
    port
}

fn mail(uid: u32, flags: &'static str, subject: &str) -> Mail {
    Mail {
        uid,
        flags,
        subject: subject.to_owned(),
    }
}

/// The messages of a folder: flags and subject, sorted.
fn read(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = files(folder)
        .iter()
        .map(|path| {
            let name = path.file_name().expect("name").to_string_lossy();
            let flags = name.split_once(":2,").expect("flags").1.to_owned();
            let text = std::fs::read_to_string(path).expect("mail");
            let subject = text.lines().next().expect("line").replace("Subject: ", "");
            format!("{subject} {flags}").trim().to_owned()
        })
        .collect();
    found.sort();
    found
}

fn files(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder.join("cur"))
        .expect("cur")
        .map(|entry| entry.expect("entry").path())
        .collect()
}

#[tokio::test]
async fn copies_old_mail() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    sqlx::query(
        "INSERT INTO mailbox (username, password, password_encode, full_name, maildir, quota,
             local_part, domain)
         SELECT n || '@example.test', 'x', 'x', '', '', q, n, 'example.test'
           FROM (VALUES ('ann', 0), ('tiny', 40)) AS v(n, q)",
    )
    .execute(pg)
    .await
    .expect("mailboxes");
    let other: Shared = Arc::default();
    let folder = |attributes, name, mails| Folder {
        attributes,
        name,
        mails,
    };
    let many = (1..=120).map(|uid| mail(uid, "\\Seen", &format!("w{uid:03}")));
    other.lock().expect("lock").folders = vec![
        folder(
            "",
            "INBOX",
            vec![
                mail(3, "\\Seen \\Flagged", "one"),
                mail(5, "", "two"),
                mail(6, "\\Deleted", "gone"),
            ],
        ),
        folder(
            "\\Sent",
            "[Gmail]/Gesendet",
            vec![mail(1, "\\Seen", "sent")],
        ),
        folder("\\All", "[Gmail]/Alle", vec![mail(1, "", "one again")]),
        folder("\\Noselect", "[Gmail]", vec![]),
        folder("", "Spam", vec![mail(1, "", "spam")]),
        folder("", "Work/v1.2 &AMQ-", many.collect()),
        folder("", "Empty", vec![]),
    ];
    let port = serve(other.clone()).await;
    let app = h.app(&[]);
    let admin = bearer(&token(1, "access_token", "admin-copy"));
    let status = async |mailbox: &str| {
        let uri = format!("/api/mailbox/copy_mail_status?mailbox={mailbox}");
        let r = call(&app, &uri, &[("authorization", &admin)], false).await;
        r.body["data"].clone()
    };
    let start = async |mailbox: &str, change: Value| {
        let mut body = json!({
            "mailbox": mailbox, "host": "localhost", "port": port, "username": "old",
            "password": "pa\"ss w%rd", "any_certificate": true,
        });
        for (key, value) in change.as_object().expect("object") {
            body[key] = value.clone();
        }
        post(&app, "/api/mailbox/copy_mail", &admin, body).await
    };
    let copy = async |mailbox: &str, change: Value| {
        let r = start(mailbox, change).await;
        assert_eq!(r.body["success"], true, "{}", r.body);
        for _ in 0..600 {
            let now = status(mailbox).await;
            if now["end_time"] != 0 {
                return now;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the copy does not end: {}", status(mailbox).await);
    };

    assert_eq!(status("ann@example.test").await, Value::Null);
    // Mail that is there already stays, and is not mistaken for old mail.
    let ann = h.root.path().join("vmail-data/example.test/ann");
    std::fs::create_dir_all(ann.join("cur")).expect("cur");
    std::fs::write(ann.join("cur/1.new:2,"), "Subject: new here\n\nText\n").expect("mail");

    let done = copy("Ann@example.test", json!({})).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(
        (&done["total"], &done["copied"]),
        (&json!(124), &json!(124))
    );
    assert_eq!(read(&ann), ["new here", "one FS", "two"]);
    assert_eq!(read(&ann.join(".Sent")), ["sent S"]);
    assert_eq!(read(&ann.join(".Junk")), ["spam"]);
    assert_eq!(read(&ann.join(".Work.v1_2 &AMQ-")).len(), 120);
    assert!(ann.join(".Sent/maildirfolder").exists());
    assert!(!ann.join(".Empty").exists());
    let sent = files(&ann.join(".Sent")).remove(0);
    let meta = std::fs::metadata(&sent).expect("meta");
    assert_eq!(meta.mtime(), 1_583_143_200, "the date it had there");
    assert_eq!(meta.mode() & 0o777, 0o600);

    // A second copy adds what is new, and nothing one deleted here.
    std::fs::remove_file(&sent).expect("rm");
    let inbox = mail(9, "\\Answered", "late");
    other.lock().expect("lock").folders[0].mails.push(inbox);
    let done = copy("ann@example.test", json!({})).await;
    assert_eq!((&done["total"], &done["copied"]), (&json!(1), &json!(1)));
    assert_eq!(read(&ann), ["late R", "new here", "one FS", "two"]);
    assert!(read(&ann.join(".Sent")).is_empty());

    // Messages written before the core could note them are not doubled.
    sqlx::query("DELETE FROM mail_copy_folders")
        .execute(pg)
        .await
        .expect("forget");
    // The connection is lost in between.
    other.lock().expect("lock").cuts = 1;
    let done = copy("ann@example.test", json!({})).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(read(&ann).len(), 4);
    assert_eq!(read(&ann.join(".Sent")), ["sent S"]);
    assert_eq!(read(&ann.join(".Work.v1_2 &AMQ-")).len(), 120);

    // Nothing is changed on the other server.
    for command in &other.lock().expect("lock").commands {
        let word = command.split(' ').next().unwrap_or_default();
        assert!(
            ["LOGIN", "LIST", "EXAMINE", "UID", "LOGOUT"].contains(&word),
            "{command}"
        );
    }

    let failed = copy("ann@example.test", json!({"password": "secret-9"})).await;
    assert_eq!(
        (&failed["state"], &failed["problem"]),
        (&json!("failed"), &json!("login"))
    );
    assert_eq!(failed["detail"], "wrong name or password");
    let failed = copy("ann@example.test", json!({"any_certificate": false})).await;
    assert_eq!(failed["problem"], "certificate", "{failed}");
    let failed = copy("ann@example.test", json!({"port": 1})).await;
    assert_eq!(failed["problem"], "unreachable", "{failed}");
    let failed = copy("tiny@example.test", json!({})).await;
    assert_eq!(failed["problem"], "full", "{failed}");
    assert!(failed["bytes"].as_i64().expect("bytes") > 40);
    let tiny = h.root.path().join("vmail-data/example.test/tiny");
    assert!(!tiny.join("cur").exists(), "nothing was copied");

    for (change, code) in [
        (json!({"host": "a b"}), 412),
        (json!({"port": 70000}), 412),
        (json!({"security": "none"}), 412),
        (json!({"password": "a\nb"}), 412),
        (json!({"password": ""}), 412),
        (json!({"mailbox": "nobody@example.test"}), 400),
    ] {
        let r = start("ann@example.test", change.clone()).await;
        assert_eq!(r.body["success"], false, "{change}");
        assert_eq!(r.body["code"], code, "{change}: {}", r.body);
        assert!(!r.body.to_string().contains("pa\\\"ss"), "{}", r.body);
    }

    // One copy at a time into a mailbox; it can be stopped.
    let late = mail(12, "", "later");
    other.lock().expect("lock").folders[0].mails.push(late);
    other.lock().expect("lock").hang = true;
    assert_eq!(
        start("ann@example.test", json!({})).await.body["success"],
        true
    );
    assert_eq!(
        start("ann@example.test", json!({})).await.body["success"],
        false
    );
    let stop = json!({"mailbox": "ann@example.test"});
    let r = post(&app, "/api/mailbox/copy_mail_stop", &admin, stop).await;
    assert_eq!(r.body["success"], true);
    assert_eq!(status("ann@example.test").await["state"], "stopped");
    other.lock().expect("lock").hang = false;
    let done = copy("ann@example.test", json!({})).await;
    assert_eq!(done["copied"], 1);

    // After a restart nobody has the passwords.
    sqlx::query("UPDATE mail_copies SET state = 'running', end_time = 0")
        .execute(pg)
        .await
        .expect("running");
    let marked = ferropost_store::mail_copies::interrupt_all(pg, 5).await;
    assert_eq!(marked.expect("interrupt"), 2);
    assert_eq!(status("ann@example.test").await["state"], "interrupted");

    // The password is nowhere, and a deleted mailbox leaves nothing behind.
    let kept = scalar(
        &h,
        "SELECT COUNT(*) FROM bm_operation_logs WHERE log LIKE '%ss w%' OR log LIKE '%secret-9%'",
    );
    assert_eq!(kept.await, 0);
    let delete = json!({"emails": ["ann@example.test"]});
    let r = post(&app, "/api/mailbox/delete", &admin, delete).await;
    assert_eq!(r.body["success"], true, "{}", r.body);
    assert_eq!(
        scalar(&h, "SELECT COUNT(*) FROM mail_copy_folders").await,
        0
    );
}

async fn scalar(h: &Harness, sql: &str) -> i64 {
    sqlx::query_scalar(own_sql(sql))
        .fetch_one(&h.store.pg)
        .await
        .expect("query")
}
