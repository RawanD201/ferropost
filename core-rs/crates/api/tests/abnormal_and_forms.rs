//! Abnormal recipients (routes, group scan, the bounce job), the console
//! language, and the hosted `/subscription/form` page.

mod common;

use std::time::Duration;

use common::*;
use ferropost_domain::clock;
use serde_json::json;

async fn scalar(h: &Harness, sql: &str) -> i64 {
    sqlx::query_scalar(own_sql(sql))
        .fetch_one(&h.store.pg)
        .await
        .expect(sql)
}

#[tokio::test]
async fn abnormal_recipients_languages_and_form() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    let app = h.app(&[]);
    let admin = bearer(&token(1, "access_token", "admin-abnormal"));
    let auth = admin.as_str();
    let now = clock::now();

    // --- Abnormal recipients --------------------------------------------------
    sqlx::query("INSERT INTO abnormal_recipient (recipient, count, description, add_type) VALUES ('seen@x.test', 1, 'once', 2)")
        .execute(pg)
        .await
        .expect("seed");
    let r = post(
        &app,
        "/api/abnormal_recipient/add",
        auth,
        json!({"recipient": "nope"}),
    )
    .await;
    assert_eq!(r.body["code"], 412);
    for address in ["seen@x.test", "new@x.test"] {
        let r = post(
            &app,
            "/api/abnormal_recipient/add",
            auth,
            json!({"recipient": address}),
        )
        .await;
        assert_eq!(
            r.body["msg"],
            "The exception recipient was added successfully"
        );
    }
    // A manual block always reaches the blocking count.
    assert_eq!(
        scalar(
            &h,
            "SELECT count::bigint FROM abnormal_recipient WHERE recipient = 'seen@x.test'"
        )
        .await,
        3
    );
    let r = call(
        &app,
        "/api/abnormal_recipient/list?page=1&page_size=10&add_type=1",
        &[("authorization", auth)],
        false,
    )
    .await;
    assert_eq!(r.body["data"]["total"], 2, "{}", r.body);

    // The bounce job counts each address that bounced since its last pass.
    for (id, recipient, offset) in [
        ("B1", "bounce@x.test", -60),
        ("B2", "bounce@x.test", -30),
        ("B3", "seen@x.test", -10),
        ("B4", "old@x.test", -7200),
    ] {
        sqlx::query("INSERT INTO mailstat_send_mails (postfix_message_id, log_time_millis, status, recipient, description)
                     VALUES ($1, $2, 'bounced', $3, $4)")
            .bind(id)
            .bind((now + offset) * 1000)
            .bind(recipient)
            .bind(format!("550 user unknown {id} {}", "x".repeat(300)))
            .execute(pg)
            .await
            .expect("bounce");
    }
    let counted = ferropost_jobs::abnormal::pass(pg, now).await.expect("pass");
    assert_eq!(
        counted, 2,
        "bounce@ and seen@, not the one from two hours ago"
    );
    let (count, description): (i32, String) = sqlx::query_as(
        "SELECT count, description FROM abnormal_recipient WHERE recipient = 'bounce@x.test'",
    )
    .fetch_one(pg)
    .await
    .expect("bounce row");
    assert_eq!(count, 1);
    assert!(
        description.starts_with("Automatic statistics - 550 user unknown B2"),
        "latest reason: {description}"
    );
    assert_eq!(description.chars().count(), 255, "fits VARCHAR(255)");
    assert_eq!(
        scalar(
            &h,
            "SELECT count::bigint FROM abnormal_recipient WHERE recipient = 'seen@x.test'"
        )
        .await,
        4
    );
    // The next pass starts where this one ended.
    assert_eq!(
        ferropost_jobs::abnormal::pass(pg, now + 1)
            .await
            .expect("again"),
        0
    );
    // While the mail log lags behind, the pass ends where the log does, so
    // bounces stored later are still counted.
    ferropost_store::options::set(
        pg,
        "last_maillog_time_millis",
        &((now - 60) * 1000).to_string(),
    )
    .await
    .expect("log position");
    assert_eq!(
        ferropost_jobs::abnormal::pass(pg, now + 1800)
            .await
            .expect("behind"),
        0
    );
    let ended = ferropost_store::options::get(pg, "abnormal_recipient_last_time")
        .await
        .expect("last run");
    assert_eq!(ended, Some((now + 1).to_string()), "not moved on");
    // Switched off, it does nothing.
    let r = post(
        &app,
        "/api/abnormal_recipient/set_check_switch",
        auth,
        json!({"oper": 0}),
    )
    .await;
    assert_eq!(r.body["code"], 0);
    let r = call(
        &app,
        "/api/abnormal_recipient/check_switch",
        &[("authorization", auth)],
        false,
    )
    .await;
    assert_eq!(r.body["data"], 0);
    assert!(
        !ferropost_store::abnormal::automatic(pg)
            .await
            .expect("switch")
    );

    // Group scan: the reserved `.invalid` domain cannot receive mail; a
    // failed lookup (no resolver) would be left alone rather than acted on.
    sqlx::query("INSERT INTO bm_contacts (email, group_id, active, status) VALUES ('a@nowhere.invalid', 1, 1, 1)")
        .execute(pg)
        .await
        .expect("contact");
    let r = post(
        &app,
        "/api/abnormal_recipient/check_group",
        auth,
        json!({"group_id": 99, "oper": 1}),
    )
    .await;
    assert_eq!(r.body["msg"], "The group does not exist.");
    let r = post(
        &app,
        "/api/abnormal_recipient/check_group",
        auth,
        json!({"group_id": 1, "oper": 2}),
    )
    .await;
    assert_eq!(
        r.body["msg"],
        "The process is currently running in the background. Please check the log."
    );
    let mut log = String::new();
    for _ in 0..100 {
        let r = post(
            &app,
            "/api/abnormal_recipient/get_scan_log",
            auth,
            json!({}),
        )
        .await;
        log = r.body["data"].as_str().unwrap_or_default().to_owned();
        if log.contains("Check finished") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        log.contains("Group[Customers] start checking...") && log.contains("Tested: 1"),
        "{log}"
    );
    let blocked = scalar(
        &h,
        "SELECT COUNT(*) FROM abnormal_recipient WHERE recipient = 'a@nowhere.invalid'",
    )
    .await;
    if log.contains("x  the domain does not exist") {
        assert_eq!(blocked, 1, "blocked after the scan: {log}");
    } else {
        assert!(log.contains("(left as is)"), "{log}");
        assert_eq!(blocked, 0, "a failed lookup is not acted on");
    }

    let r = post(
        &app,
        "/api/abnormal_recipient/delete",
        auth,
        json!({"id": 999}),
    )
    .await;
    assert_eq!(r.body["code"], 404);
    let r = post(
        &app,
        "/api/abnormal_recipient/clear_abnormal",
        auth,
        json!({}),
    )
    .await;
    assert_eq!(r.body["code"], 0);
    assert_eq!(
        scalar(&h, "SELECT COUNT(*) FROM abnormal_recipient").await,
        0
    );

    // --- Language -----------------------------------------------------------------
    std::fs::create_dir_all(h.core_dir().join("languages")).expect("languages");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../core/languages/settings.json"),
        h.core_dir().join("languages/settings.json"),
    )
    .expect("settings");
    let japanese = h.core_dir().join("languages/ja");
    std::fs::create_dir_all(&japanese).expect("ja");
    std::fs::write(japanese.join("server.json"), "{}").expect("pack");
    let r = call(&app, "/api/languages/get", &[], false).await;
    assert_eq!(
        r.body["data"]["available_languages"][0]["name"], "en",
        "public: {}",
        r.body
    );
    // Switching the console language needs a login.
    let r = post(&app, "/api/languages/set", "", json!({"language": "ja"})).await;
    assert_eq!(r.body["code"], 401);
    let viewer = bearer(&token(2, "access_token", "viewer-lang"));
    let r = post(
        &app,
        "/api/languages/set",
        &viewer,
        json!({"language": "xx"}),
    )
    .await;
    assert_eq!(r.body["msg"], "Invalid language code: xx");
    let r = post(
        &app,
        "/api/languages/set",
        &viewer,
        json!({"language": "ja"}),
    )
    .await;
    assert_eq!(r.body["code"], 0, "any role may switch: {}", r.body);
    let r = call(&app, "/api/languages/get", &[], false).await;
    assert_eq!(r.body["data"]["current_language"], "ja");

    // --- The hosted subscription form -------------------------------------------------
    copy_templates(&h);
    sqlx::query("UPDATE bm_contact_groups SET name = '<b>Leads</b>', double_optin = 1, token = 'tok-leads' WHERE id = 2")
        .execute(pg)
        .await
        .expect("group");
    for sql in [
        "INSERT INTO domain (domain, create_time, active) VALUES ('example.test', 100, 1)",
        "INSERT INTO bm_options (name, value) VALUES ('ferropost_token_secret', 'test-secret')",
    ] {
        sqlx::query(sql).execute(pg).await.expect(sql);
    }
    // Groups are private until marked public.
    let r = call(&app, "/subscription/form", &[], false).await;
    assert_eq!(
        r.headers["content-security-policy"],
        ferropost_domain::web::PUBLIC_PAGE_POLICY
    );
    let html = r.body.as_str().expect("html");
    assert!(!html.contains("Leads") && !html.contains("Customers"));
    assert!(html.contains("nothing to subscribe to") && !html.contains("<form"));
    let admin = bearer(&token(1, "access_token", "admin-form"));
    for id in [1, 2] {
        let r = post(
            &app,
            "/api/contact/group/update",
            &admin,
            json!({"group_id": id, "public_form": 1}),
        )
        .await;
        assert_eq!(r.body["code"], 0, "{}", r.body);
    }
    sqlx::query("INSERT INTO bm_contact_groups (id, name) VALUES (33, 'Internal')")
        .execute(pg)
        .await
        .expect("private group");
    let r = call(&app, "/subscription/form", &[], false).await;
    let html = r.body.as_str().expect("html").to_owned();
    assert!(!html.contains("Internal"));
    assert!(
        html.contains("&lt;b&gt;Leads&lt;/b&gt;") && !html.contains("<b>Leads</b>"),
        "group names escaped"
    );
    let token = html
        .split("name=\"token\" value=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("token")
        .to_owned();
    let r = post_form(
        &app,
        "/subscription/form",
        &[
            ("email", "v@x.test"),
            ("group_ids", "1"),
            ("token", "1.bad"),
        ],
    )
    .await;
    assert_eq!(r.status.as_u16(), 400);
    assert!(
        r.body
            .as_str()
            .is_some_and(|page| page.contains("Link not valid"))
    );
    let r = post_form(
        &app,
        "/subscription/form",
        &[
            ("email", "v@x.test"),
            ("name", "<i>Vee</i>"),
            ("group_ids", "1"),
            ("group_ids", "2"),
            ("group_ids", "33"),
            ("token", &token),
        ],
    )
    .await;
    let private: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bm_contacts WHERE group_id = 33")
        .fetch_one(pg)
        .await
        .expect("count");
    assert_eq!(private, 0, "a private group cannot be joined");
    assert!(
        r.body.as_str().expect("success page").contains("v@x.test"),
        "{:?}",
        r.body
    );
    // Group 1 subscribes directly; group 2 is double opt-in: pending, with
    // its confirmation mail.
    let state = |g: i32| {
        let pg = pg.clone();
        async move {
            sqlx::query_as::<_, (i32, i32)>(
                "SELECT active, status FROM bm_contacts WHERE email = 'v@x.test' AND group_id = $1",
            )
            .bind(g)
            .fetch_one(&pg)
            .await
            .expect("membership")
        }
    };
    assert_eq!(state(1).await, (1, 1));
    assert_eq!(state(2).await, (1, 0));
    let mut subjects = Vec::new();
    for _ in 0..50 {
        subjects = h
            .smtp
            .mails()
            .iter()
            .filter_map(|m| {
                mail_parser::MessageParser::default()
                    .parse(&m.data)
                    .and_then(|p| p.subject().map(str::to_owned))
            })
            .collect::<Vec<_>>();
        if !subjects.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(subjects, ["Confirm Your Subscription"]);
}

fn copy_templates(h: &Harness) {
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../core/template");
    let to = h.core_dir().join("template");
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).expect("mkdir");
        for entry in std::fs::read_dir(from).expect("read").flatten() {
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).expect("copy");
            }
        }
    }
    copy(&from, &to);
}
