//! A campaign sent from several mailboxes in turn, with a reply address and
//! files; the test mail that shows them.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::*;
use ferropost_domain::clock;
use serde_json::{Value, json};

const FIRST: &str = "one@example.test";
const SECOND: &str = "two@second.test";

/// A header's value, unfolded.
fn header(mail: &SinkMail, name: &str) -> String {
    let text = String::from_utf8_lossy(&mail.data).replace("\r\n ", " ");
    text.lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_default()
}

/// Whether the mail's own unsubscribe link is in the console's language.
fn german_link(mail: &SinkMail) -> bool {
    mail_parser::MessageParser::default()
        .parse(&mail.data)
        .and_then(|m| m.body_html(0).map(|html| html.contains(">Abmelden</a>")))
        .unwrap_or_default()
}

fn files(mail: &SinkMail) -> Vec<(String, usize)> {
    let parsed = mail_parser::MessageParser::default()
        .parse(&mail.data)
        .expect("mime");
    parsed
        .attachments()
        .map(|a| {
            (
                a.attachment_name().unwrap_or_default().to_owned(),
                a.decoded().len(),
            )
        })
        .collect()
}

#[tokio::test]
async fn campaign_senders() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    for sql in [
        "INSERT INTO domain (domain, create_time, active) VALUES
            ('example.test', 100, 1), ('second.test', 100, 1)",
        "INSERT INTO bm_options (name, value) VALUES
            ('reverse_proxy_domain', 'https://news.example.test'), ('CurrentLanguage', 'de')",
        "INSERT INTO email_templates (id, temp_name, content) VALUES
            (1, 'News', '<html><body><p>Hello</p></body></html>')",
        "INSERT INTO bm_contacts (email, group_id, active, status, attribs)
         SELECT 'r' || n || '@x.test', 1, 1, 1, '{}' FROM generate_series(1, 10) n",
    ] {
        sqlx::query(sql).execute(pg).await.expect(sql);
    }
    let (hash, encoded) = ferropost_sender::smtp::mailbox_credentials("pw").expect("credentials");
    for address in [FIRST, SECOND] {
        let (local, domain) = address.split_once('@').expect("address");
        sqlx::query(
            "INSERT INTO mailbox (username, password, password_encode, full_name, maildir, local_part, domain)
             VALUES ($1, $2, $3, 'News', $1 || '/', $4, $5)",
        )
        .bind(address)
        .bind(&hash)
        .bind(&encoded)
        .bind(local)
        .bind(domain)
        .execute(pg)
        .await
        .expect("mailbox");
    }
    sync_sequences(&h.store).await;
    // The console is in German; the pack holds "Unsubscribe" only.
    let pack = h.core_dir().join("languages/de");
    std::fs::create_dir_all(&pack).expect("mkdir");
    std::fs::write(
        pack.join("server.json"),
        r#"{"4182c8f19d40c7ca236a5f4f83faeb6b": "Abmelden"}"#,
    )
    .expect("language pack");
    let state = h.state(&[("FERROPOST_RUST_JOBS", "campaigns")]);
    let app = ferropost_api::app(state.clone());
    let auth = bearer(&token(1, "access_token", "admin-senders"));
    let auth = auth.as_str();

    let now = clock::now();
    let body = |patch: Value| {
        let mut body = json!({
            "addresser": FIRST, "subject": "News", "full_name": "Acme", "template_id": 1,
            "group_id": 1, "start_time": now + 3600, "threads": 2, "unsubscribe": 1, "warmup": 0,
            "more_senders": [SECOND, FIRST, SECOND], "reply_to": "sales@example.test",
            "attachments": [{"filename": "offer.pdf", "content": "UERG"}],
        });
        for (k, v) in patch.as_object().expect("object") {
            body[k] = v.clone();
        }
        body
    };
    let create = "/api/batch_mail/task/create";
    let update = "/api/batch_mail/task/update";
    let big = "QUFB".repeat(6 << 20 >> 2);
    for (patch, msg) in [
        (
            json!({"more_senders": ["nobody@example.test"]}),
            "nobody@example.test is not a mailbox this server can send from",
        ),
        (
            json!({"reply_to": "nonsense"}),
            "The reply_to value `nonsense` is not a valid email address",
        ),
        (
            json!({"attachments": [
                {"filename": "a.bin", "content": big}, {"filename": "b.bin", "content": big}
            ]}),
            "The files of a campaign must not be larger than 5 MB together",
        ),
        (
            json!({"attachments": [{"id": 999}]}),
            "An attached file no longer exists. Attach it again",
        ),
    ] {
        let r = post(&app, create, auth, body(patch)).await;
        assert_eq!(r.body["msg"], msg);
    }

    let r = post(&app, create, auth, body(json!({}))).await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    let id = r.body["data"]["id"].as_i64().expect("id");
    let find = |id: i64| {
        let app = &app;
        async move {
            let path = format!("/api/batch_mail/task/find?id={id}");
            let r = call(app, &path, &[("authorization", auth)], false).await;
            r.body["data"].clone()
        }
    };
    let t = find(id).await;
    assert_eq!(t["more_senders"], json!([SECOND]), "each once");
    assert_eq!(t["reply_to"], "sales@example.test");
    assert_eq!(t["attachments"][0]["filename"], "offer.pdf");
    assert_eq!(t["attachments"][0]["size"], 3);
    let file = t["attachments"][0]["id"].clone();
    let logged: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM bm_operation_logs l WHERE l::text LIKE '%UERG%'")
            .fetch_one(pg)
            .await
            .expect("log");
    assert_eq!(logged, 0, "files do not fill the operation log");

    // A copy takes over the file; without one, a mail has none.
    let copy = post(
        &app,
        create,
        auth,
        body(json!({"attachments": [{"id": file}], "more_senders": [], "reply_to": ""})),
    )
    .await;
    let copy = copy.body["data"]["id"].as_i64().expect("id");
    assert_eq!(find(copy).await["attachments"][0]["size"], 3);
    let r = post(
        &app,
        update,
        auth,
        json!({"task_id": copy, "attachments": []}),
    )
    .await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    assert_eq!(find(copy).await["attachments"], json!([]));

    // Adding a file keeps the first; other fields stay.
    let r = post(
        &app,
        update,
        auth,
        json!({"task_id": id, "attachments": [
            {"id": file}, {"filename": "notes.txt", "content": "SGk="}
        ]}),
    )
    .await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    assert_eq!(find(id).await["reply_to"], "sales@example.test");

    // --- The test mail shows both ------------------------------------------
    let r = post(
        &app,
        "/api/batch_mail/task/send_test",
        auth,
        json!({"addresser": FIRST, "subject": "Try", "recipient": "me@x.test", "template_id": 1,
               "reply_to": "sales@example.test",
               "attachments": [{"filename": "offer.pdf", "content": "UERG"}]}),
    )
    .await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    let mails = h.smtp.mails();
    let test = mails
        .iter()
        .find(|m| m.to.iter().any(|t| t == "me@x.test"))
        .expect("test mail");
    assert_eq!(header(test, "Reply-To"), "sales@example.test");
    assert_eq!(files(test), [("offer.pdf".to_owned(), 3)]);
    assert!(german_link(test));

    // --- Sending -------------------------------------------------------------
    sqlx::query("UPDATE email_tasks SET start_time = $1 WHERE id = $2")
        .bind(now as i32 - 1)
        .bind(id as i32)
        .execute(pg)
        .await
        .expect("start");
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let jobs = ferropost_api::campaigns::spawn(&state, stopped);
    let sent = || {
        h.smtp
            .mails()
            .into_iter()
            .filter(|m| m.to.iter().any(|t| t.starts_with('r')))
            .collect::<Vec<_>>()
    };
    for _ in 0..200 {
        if sent().len() >= 10 && find(id).await["task_process"] == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    stop.send(true).expect("stop");
    for job in jobs {
        job.await.expect("job");
    }
    let sent = sent();
    assert_eq!(sent.len(), 10);
    let mut turns: HashMap<String, usize> = HashMap::new();
    for mail in &sent {
        let from = header(mail, "From");
        assert!(from.contains(&mail.login), "{from} signs in as itself");
        let (_, domain) = mail.login.split_once('@').expect("login");
        assert!(header(mail, "Message-ID").contains(domain));
        assert_eq!(header(mail, "Reply-To"), "sales@example.test");
        assert_eq!(files(mail).len(), 2);
        assert!(german_link(mail));
        *turns.entry(mail.login.clone()).or_default() += 1;
    }
    assert_eq!(
        turns,
        HashMap::from([(FIRST.to_owned(), 5), (SECOND.to_owned(), 5)])
    );
}
