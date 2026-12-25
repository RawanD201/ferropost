//! Automatic email series: who enters, what they get and when, changing a
//! series people are in, and stopping it.

mod common;

use std::time::Duration;

use axum::Router;
use common::*;
use ferropost_domain::clock;
use ferropost_store::PgPool;
use ferropost_store::automations::advance;
use serde_json::{Value, json};

const FROM: &str = "news@example.test";
const DAY: i64 = 86_400;

struct Series<'a> {
    app: &'a Router,
    auth: &'a str,
    pg: &'a PgPool,
}

impl Series<'_> {
    async fn save(&self, body: Value) -> Value {
        post(self.app, "/api/automation/save", self.auth, body)
            .await
            .body
    }

    async fn find(&self, id: i64) -> Value {
        let path = format!("/api/automation/find?id={id}");
        call(self.app, &path, &[("authorization", self.auth)], false)
            .await
            .body["data"]
            .clone()
    }

    async fn set_active(&self, id: i64, active: bool, existing: bool) -> Value {
        let body = json!({"id": id, "active": active, "existing": existing});
        post(self.app, "/api/automation/set_active", self.auth, body)
            .await
            .body
    }

    async fn sql(&self, sql: &str) {
        sqlx::raw_sql(own_sql(sql))
            .execute(self.pg)
            .await
            .expect(sql);
    }

    /// Lets the series go on as if it were `now`.
    async fn go(&self, now: i64) {
        while advance(self.pg, now).await.expect("advance") > 0 {}
    }

    /// Waits until the sender emptied the queue.
    async fn sent(&self) {
        for _ in 0..300 {
            let open: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM recipient_info WHERE is_sent IN (0, 2)")
                    .fetch_one(self.pg)
                    .await
                    .expect("queue");
            if open == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the queue was not sent");
    }

    async fn state_of(&self, email: &str) -> String {
        sqlx::query_scalar("SELECT state FROM automation_people WHERE email = $1")
            .bind(email)
            .fetch_optional(self.pg)
            .await
            .expect("person")
            .unwrap_or_default()
    }
}

/// Subjects sent to an address, in order.
fn subjects(h: &Harness, email: &str) -> Vec<String> {
    h.smtp
        .mails()
        .iter()
        .filter(|m| m.to.iter().any(|t| t == email))
        .map(|m| {
            String::from_utf8_lossy(&m.data)
                .lines()
                .find_map(|l| l.strip_prefix("Subject: ").map(str::to_owned))
                .unwrap_or_default()
        })
        .collect()
}

#[tokio::test]
async fn automatic_series() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    let state = h.state(&[("FERROPOST_RUST_JOBS", "campaigns")]);
    let app = ferropost_api::app(state.clone());
    let auth = bearer(&token(1, "access_token", "admin-series"));
    let s = Series {
        app: &app,
        auth: &auth,
        pg,
    };
    s.sql(
        "INSERT INTO domain (domain, create_time, active) VALUES ('example.test', 100, 1);
         INSERT INTO bm_options (name, value) VALUES
            ('reverse_proxy_domain', 'https://news.example.test');
         INSERT INTO email_templates (id, temp_name, content) VALUES
            (1, 'Hello', '<html><body><p>Hello</p></body></html>');
         INSERT INTO bm_contact_groups (id, name) VALUES (50, 'Readers'), (51, 'Others');
         INSERT INTO bm_tags (id, group_id, name) VALUES (70, 50, 'buyer'), (71, 51, 'other');
         INSERT INTO bm_contacts (id, email, group_id, active, status) VALUES
            (900, 'early@x.test', 50, 1, 1), (901, 'unsure@x.test', 50, 1, 0);",
    )
    .await;
    let (hash, encoded) = ferropost_sender::smtp::mailbox_credentials("pw").expect("credentials");
    sqlx::query(
        "INSERT INTO mailbox (username, password, password_encode, full_name, maildir, local_part, domain)
         VALUES ($1, $2, $3, 'News', $1 || '/', 'news', 'example.test')",
    )
    .bind(FROM)
    .bind(&hash)
    .bind(&encoded)
    .execute(pg)
    .await
    .expect("mailbox");
    sync_sequences(&h.store).await;
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let jobs = ferropost_api::campaigns::spawn(&state, stopped);

    let mail = |subject: &str, days: i64| json!({"template_id": 1, "subject": subject, "wait_minutes": days * 24 * 60});
    let with = |mut step: Value, only_if: &str, about: i64| {
        step["only_if"] = json!(only_if);
        step["about_step"] = json!(about);
        step["about_tag"] = json!(about);
        step
    };
    let draft = json!({
        "name": "Welcome", "group_id": 50, "addresser": FROM, "full_name": "Acme",
        "steps": [
            mail("Welcome", 0),
            with(mail("More", 3), "opened", 1),
            with(mail("Did you see it?", 0), "not_opened", 1),
            with(mail("Thanks", 1), "tagged", 70),
        ],
    });
    let changed = |patch: Value| {
        let mut body = draft.clone();
        for (k, v) in patch.as_object().expect("object") {
            body[k] = v.clone();
        }
        body
    };

    // --- What is refused -----------------------------------------------------
    for (patch, msg) in [
        (json!({"steps": []}), "A series needs at least one mail"),
        (
            json!({"steps": [with(mail("a", 0), "opened", 1)]}),
            "The about_step value `1` must be an earlier step",
        ),
        (
            json!({"steps": [mail("a", 400)]}),
            "The wait_minutes value `576000` must be between 0 and 527040",
        ),
        (
            json!({"steps": [with(mail("a", 0), "tagged", 71)]}),
            "A tag of the series does not belong to its group",
        ),
        (
            json!({"starts_on": "tagged"}),
            "The tag_id field is required",
        ),
        (
            json!({"addresser": "nobody@example.test"}),
            "nobody@example.test is not a mailbox this server can send from",
        ),
        (json!({"id": 999}), "The series no longer exists"),
    ] {
        assert_eq!(s.save(changed(patch)).await["msg"], msg);
    }

    // --- Who enters ----------------------------------------------------------
    let r = s.save(draft.clone()).await;
    assert_eq!(r["code"], 0, "{r}");
    let id = r["data"]["id"].as_i64().expect("id");
    s.sql("INSERT INTO bm_contacts (email, group_id, active, status) VALUES ('paused@x.test', 50, 1, 1)")
        .await;
    assert_eq!(s.set_active(id, true, false).await["data"]["entered"], 0);
    s.sql(
        "INSERT INTO bm_contacts (email, group_id, active, status) VALUES
            ('opens@x.test', 50, 1, 1), ('ignores@x.test', 50, 1, 1), ('leaves@x.test', 50, 1, 1),
            ('elsewhere@x.test', 51, 1, 1), ('unconfirmed@x.test', 50, 1, 0);
         UPDATE bm_contacts SET last_active_at = 5 WHERE group_id = 50;
         UPDATE bm_contacts SET status = 1 WHERE email = 'unsure@x.test';",
    )
    .await;
    for (email, state) in [
        ("early@x.test", ""),
        ("paused@x.test", ""),
        ("elsewhere@x.test", ""),
        ("unconfirmed@x.test", ""),
        ("opens@x.test", "running"),
        ("unsure@x.test", "running"),
    ] {
        assert_eq!(s.state_of(email).await, state, "{email}");
    }

    // --- The first mail, then branches ---------------------------------------
    let start = clock::now() + 5;
    s.go(start).await;
    s.sent().await;
    assert_eq!(subjects(&h, "opens@x.test"), ["Welcome"]);
    assert!(subjects(&h, "early@x.test").is_empty());
    let t = s.find(id).await;
    assert_eq!(
        (&t["running"], &t["steps"][0]["sent"]),
        (&json!(4), &json!(4))
    );
    assert_eq!(t["steps"][1]["waiting"], 4);
    assert_eq!(t["steps"][3]["about_tag"], 70);
    let first = t["steps"][0]["task_id"].as_i64().expect("task");
    let r = call(
        &app,
        "/api/batch_mail/task/list",
        &[("authorization", &auth)],
        false,
    )
    .await;
    assert_eq!(r.body["data"]["total"], 0, "not among the campaigns");
    for path in ["delete", "pause"] {
        let r = post(
            &app,
            &format!("/api/batch_mail/task/{path}"),
            &auth,
            json!({"id": first, "task_id": first}),
        )
        .await;
        assert_eq!(
            r.body["msg"],
            "This mail belongs to an automatic series. Change it there"
        );
    }

    s.sql(&format!(
        "INSERT INTO mailstat_opened (campaign_id, log_time_millis, recipient)
            VALUES ({first}, 1000, 'opens@x.test');
         UPDATE bm_contacts SET active = 0 WHERE email = 'leaves@x.test';"
    ))
    .await;
    assert_eq!(s.state_of("leaves@x.test").await, "left");
    s.go(start + 2 * DAY).await;
    s.sent().await;
    assert_eq!(subjects(&h, "opens@x.test").len(), 1, "not yet");
    let third = start + 3 * DAY + 10;
    s.go(third).await;
    s.sent().await;
    // Whoever has a mail in the queue is looked at again a minute later.
    s.go(third + 61).await;
    s.sent().await;
    assert_eq!(subjects(&h, "opens@x.test"), ["Welcome", "More"]);
    assert_eq!(
        subjects(&h, "ignores@x.test"),
        ["Welcome", "Did you see it?"]
    );
    assert_eq!(subjects(&h, "leaves@x.test"), ["Welcome"]);

    // --- Changing it with people in it ---------------------------------------
    let t = s.find(id).await;
    let id_of = |at: usize| t["steps"][at]["id"].clone();
    let keep = |at: usize, mut step: Value| {
        step["id"] = id_of(at);
        step
    };
    assert_eq!(
        s.save(changed(
            json!({"id": id, "group_id": 51, "steps": [mail("a", 0)]})
        ))
        .await["msg"],
        "People are in the series, so its group cannot be changed"
    );
    let steps = json!([
        keep(0, mail("Welcome", 0)),
        keep(1, with(mail("More", 3), "opened", 1)),
        keep(3, with(mail("Thanks", 1), "tagged", 70)),
        with(mail("Offer", 1), "not_tagged", 70),
    ]);
    let r = s.save(changed(json!({"id": id, "steps": steps}))).await;
    assert_eq!(r["code"], 0, "{r}");
    let r = s
        .save(changed(json!({"id": id, "steps": [keep(2, mail("a", 0))]})))
        .await;
    assert_eq!(
        r["msg"],
        "Someone else changed the series meanwhile. Open it again"
    );
    assert_eq!(s.find(id).await["steps"][2]["waiting"], 3, "nobody is lost");
    s.sql(
        "INSERT INTO bm_contact_tags (contact_id, tag_id)
         SELECT id, 70 FROM bm_contacts WHERE email = 'opens@x.test'",
    )
    .await;
    for day in 4..=8 {
        s.go(start + day * DAY + 600).await;
        s.sent().await;
    }
    assert_eq!(subjects(&h, "opens@x.test"), ["Welcome", "More", "Thanks"]);
    assert_eq!(
        subjects(&h, "ignores@x.test"),
        ["Welcome", "Did you see it?", "Offer"]
    );
    let t = s.find(id).await;
    assert_eq!(
        (&t["running"], &t["done"], &t["left"]),
        (&json!(0), &json!(3), &json!(1))
    );
    let r = call(
        &app,
        &format!("/api/automation/people?id={id}&state=left"),
        &[("authorization", &auth)],
        false,
    )
    .await;
    assert_eq!(r.body["data"]["list"][0]["email"], "leaves@x.test");

    // --- Started by a tag, for those who have it too ---------------------------
    let tagged = json!({
        "name": "Buyers", "group_id": 50, "starts_on": "tagged", "tag_id": 70, "addresser": FROM,
        "steps": [mail("For buyers", 0)],
    });
    let buyers = s.save(tagged).await["data"]["id"].as_i64().expect("id");
    assert_eq!(s.set_active(buyers, true, true).await["data"]["entered"], 1);
    s.sql(
        "INSERT INTO bm_contact_tags (contact_id, tag_id)
         SELECT id, 70 FROM bm_contacts WHERE email = 'early@x.test'",
    )
    .await;
    s.go(clock::now() + 5).await;
    s.sent().await;
    assert_eq!(subjects(&h, "early@x.test"), ["For buyers"]);
    assert_eq!(subjects(&h, "opens@x.test").len(), 4);

    // --- A mail that cannot be sent pauses the series, with the reason ---------
    s.sql(
        "DELETE FROM mailbox;
         INSERT INTO bm_contacts (email, group_id, active, status) VALUES ('late@x.test', 50, 1, 1);",
    )
    .await;
    s.go(clock::now() + 5).await;
    let mut t = s.find(id).await;
    for _ in 0..150 {
        if t["active"] == false {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        t = s.find(id).await;
    }
    assert_eq!(
        t["problem"],
        "news@example.test has no mailbox, or one imported without a password the server can use"
    );
    assert_eq!(
        s.set_active(id, true, false).await["msg"],
        "news@example.test is not a mailbox this server can send from"
    );

    // --- The list, newest first ----------------------------------------------
    for (query, total, want) in [
        ("", 2, vec!["Buyers", "Welcome"]),
        ("?keyword=buy", 1, vec!["Buyers"]),
        ("?keyword=%25", 0, vec![]),
        ("?page=2&page_size=1", 2, vec!["Welcome"]),
    ] {
        let path = format!("/api/automation/list{query}");
        let r = call(&app, &path, &[("authorization", &auth)], false).await;
        let names: Vec<_> = r.body["data"]["list"]
            .as_array()
            .expect("list")
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert_eq!(names, want, "{query}: {}", r.body);
        assert_eq!(r.body["data"]["total"], total, "{query}");
    }
    let r = call(
        &app,
        "/api/automation/list?keyword=buy",
        &[("authorization", &auth)],
        false,
    )
    .await;
    let t = &r.body["data"]["list"][0];
    assert_eq!(
        (
            &t["starts_on"],
            &t["tag_id"],
            &t["step_count"],
            &t["active"]
        ),
        (&json!("tagged"), &json!(70), &json!(1), &json!(true))
    );

    // --- The end -----------------------------------------------------------
    let r = post(
        &app,
        "/api/contact/group/delete",
        &auth,
        json!({"group_id": 50, "group_ids": [50]}),
    )
    .await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    let t = s.find(buyers).await;
    assert_eq!((&t["active"], &t["group_id"]), (&json!(false), &json!(0)));
    assert_eq!(
        s.set_active(buyers, true, false).await["msg"],
        "The group of the series was deleted"
    );
    for series in [id, buyers] {
        let r = post(&app, "/api/automation/delete", &auth, json!({"id": series})).await;
        assert_eq!(r.body["code"], 0, "{}", r.body);
    }
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM email_tasks) + (SELECT COUNT(*) FROM automation_people)",
    )
    .fetch_one(pg)
    .await
    .expect("left");
    assert_eq!(left, 0);

    let _ = stop.send(true);
    for job in jobs {
        let _ = job.await;
    }
}
