//! The mails of the subscribe and unsubscribe flows in the language of who
//! gets them.

mod common;

use std::path::Path;
use std::time::Duration;

use common::*;
use ferropost_domain::clock;
use ferropost_sender::tokens::{TokenKeys, UnsubscribeClaims, issue_unsubscribe};
use serde_json::json;

const HOST: &str = "https://news.example.test";

fn location(reply: &Reply) -> String {
    assert_eq!(reply.status, 302, "{:?}", reply.body);
    reply
        .headers
        .get("location")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read dir") {
        let entry = entry.expect("entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("copy");
        }
    }
}

/// The HTML of the mail to `to` with `subject`, waiting until there are `count` (mail is
/// sent in the background).
async fn wait_for(h: &Harness, to: &str, subject: &str, count: usize) -> Vec<String> {
    for _ in 0..100 {
        let found: Vec<String> = h
            .smtp
            .mails()
            .iter()
            .filter(|m| m.to.iter().any(|t| t == to))
            .filter_map(|mail| {
                let message = mail_parser::MessageParser::default().parse(&mail.data)?;
                (message.subject() == Some(subject))
                    .then(|| message.body_html(0).unwrap_or_default().into_owned())
            })
            .collect();
        if found.len() >= count {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("fewer than {count} mail(s) {subject:?} to {to} after 10s");
}

/// A link in a mail body starting with `prefix`, up to the closing quote.
fn link(html: &str, prefix: &str) -> String {
    let start = html
        .find(prefix)
        .unwrap_or_else(|| panic!("{prefix} in {html}"));
    let rest = &html[start..];
    rest[..rest.find(['"', '\'', '<', ' ']).unwrap_or(rest.len())].replace("&amp;", "&")
}

/// The built-in mails are in the reader's language; a mail with a text of the
/// group's own is not in two languages.
#[tokio::test]
async fn mails_in_the_readers_language() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    for sql in [
        "UPDATE bm_contact_groups SET token = 'tok-leads', double_optin = 1, send_welcome_email = 1,
            send_unsubscribe_email = 1 WHERE id = 2",
        "INSERT INTO domain (domain, create_time, active) VALUES ('example.test', 100, 1)",
        "INSERT INTO bm_options (name, value) VALUES
            ('reverse_proxy_domain', 'https://news.example.test/'),
            ('ferropost_token_secret', 'test-secret'), ('CurrentLanguage', 'tr')",
    ] {
        sqlx::query(sql).execute(pg).await.expect(sql);
    }
    sync_sequences(&h.store).await;
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../core");
    for dir in ["template", "languages"] {
        copy_dir(&core.join(dir), &h.core_dir().join(dir));
    }
    let app = h.app(&[]);
    let subscribe = async |email: &str, languages: &str| {
        let r = send(
            &app,
            "POST",
            "/api/subscribe/submit?token=tok-leads",
            &[("accept-language", languages)],
            Some(json!({"email": email})),
            false,
        )
        .await;
        assert_eq!(location(&r), format!("{HOST}/subscribe_confirm.html"));
    };

    // The first language of the browser there is a text for.
    subscribe("dora@x.test", "fr-FR,de-DE;q=0.8,en;q=0.5").await;
    let mails = wait_for(&h, "dora@x.test", "Bitte bestätigen Sie Ihre Anmeldung", 1).await;
    let html = &mails[0];
    assert!(
        html.contains("<html lang=\"de\">") && html.contains(">Bestätigen</a>"),
        "{html}"
    );
    assert!(
        !html.contains("onfirm your") && !html.contains("If you did"),
        "{html}"
    );
    let confirm = link(html, &format!("{HOST}/api/subscribe/confirm?token="));
    let r = call(
        &app,
        confirm.strip_prefix(HOST).expect("host"),
        &[("accept-language", "de")],
        false,
    )
    .await;
    assert_eq!(location(&r), format!("{HOST}/subscribe_success.html"));
    wait_for(&h, "dora@x.test", "Herzlich willkommen!", 1).await;
    // The unsubscribe page names its language.
    let dora = issue_unsubscribe(
        &TokenKeys {
            current: "test-secret".to_owned(),
            legacy: Vec::new(),
        },
        UnsubscribeClaims {
            email: "dora@x.test".to_owned(),
            template_id: 0,
            task_id: 0,
            group_id: 2,
        },
        clock::now(),
    );
    post(
        &app,
        "/api/unsubscribe_new?lang=ja",
        "",
        json!({"jwt": dora}),
    )
    .await;
    let mails = wait_for(&h, "dora@x.test", "購読を解除しました", 1).await;
    assert!(mails[0].contains(">もう一度登録する</a>"));

    let r = post(
        &app,
        "/api/unsubscribe_new?lang=de",
        "",
        json!({"jwt": "broken"}),
    )
    .await;
    assert_eq!(
        r.body["msg"],
        "Dieser Link ist ungültig. Bitte benutzen Sie den Link aus der E-Mail."
    );

    // Nothing for the browser's language: English, as on the public pages.
    subscribe("fay@x.test", "fr").await;
    wait_for(&h, "fay@x.test", "Confirm Your Subscription", 1).await;

    // The console shows its own language, and saving that changes nothing.
    let admin = bearer(&token(1, "access_token", "admin-mails"));
    let info = call(
        &app,
        "/api/contact/group/info?group_id=2",
        &[("authorization", &admin)],
        false,
    )
    .await;
    let shown = &info.body["data"];
    assert_eq!(shown["confirm_subject"], "Aboneliğinizi onaylayın");
    let form = shown["subscribe_form"].as_str().unwrap_or_default();
    for text in [
        "E-posta adresi",
        "Ad (isteğe bağlı)",
        "Şirket (isteğe bağlı)",
        "Abone ol",
    ] {
        assert!(form.contains(&format!(">{text}</")), "{text} in {form}");
    }
    assert!(
        form.contains("<!-- Bunun gibi") && form.contains("token=tok-leads"),
        "{form}"
    );
    let r = post(
        &app,
        "/api/contact/group/update",
        &admin,
        json!({"group_id": 2, "confirm_subject": shown["confirm_subject"],
            "confirm_mail_html": shown["confirm_mail_html"]}),
    )
    .await;
    assert_eq!(r.body["success"], true, "{}", r.body);
    subscribe("gil@x.test", "vi").await;
    wait_for(&h, "gil@x.test", "Xác nhận đăng ký của bạn", 1).await;

    // With a subject of the group's own the text is in the console's language.
    sqlx::query("UPDATE bm_contact_groups SET confirm_subject = 'Merhaba' WHERE id = 2")
        .execute(pg)
        .await
        .expect("subject");
    subscribe("hal@x.test", "de").await;
    let mails = wait_for(&h, "hal@x.test", "Merhaba", 1).await;
    assert!(mails[0].contains(">Onayla</a>"), "{}", mails[0]);
}
