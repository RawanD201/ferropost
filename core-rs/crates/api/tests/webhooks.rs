//! Webhooks: managing them, events from every source, signed delivery in
//! order, and trying again when the other system fails.

mod common;

use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use common::*;
use ferropost_domain::clock;
use ferropost_domain::maillog::{Delivery, Event};
use ferropost_domain::tracking::{API_CAMPAIGN_FLOOR, EventKind, TrackingEvent};
use ferropost_domain::webhooks::{EVENTS, KEEP, signature};
use ferropost_store::maillog::{Cursor, store_batch};
use ferropost_store::webhooks as store;
use serde_json::{Value, json};

/// Another system: keeps what it is sent, and answers as told.
#[derive(Clone)]
struct Receiver {
    requests: Arc<Mutex<Vec<(String, String)>>>,
    status: Arc<AtomicU16>,
}

impl Receiver {
    async fn start() -> (Self, String) {
        let receiver = Self {
            requests: Arc::default(),
            status: Arc::new(AtomicU16::new(200)),
        };
        let app = axum::Router::new()
            .route("/hook", axum::routing::post(take))
            .with_state(receiver.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listen");
        let url = format!("http://{}/hook", listener.local_addr().expect("address"));
        tokio::spawn(async move { axum::serve(listener, app).await });
        (receiver, url)
    }

    fn events(&self) -> Vec<Value> {
        let requests = self.requests.lock().expect("lock");
        requests
            .iter()
            .flat_map(|(_, body)| {
                let body: Value = serde_json::from_str(body).expect("json");
                body["events"].as_array().expect("events").clone()
            })
            .collect()
    }
}

async fn take(State(r): State<Receiver>, headers: HeaderMap, body: String) -> StatusCode {
    let status = StatusCode::from_u16(r.status.load(Ordering::Relaxed)).expect("status");
    if status.is_success() {
        let signature = headers["x-ferropost-signature"].to_str().expect("header");
        let mut requests = r.requests.lock().expect("lock");
        requests.push((signature.to_owned(), body));
    }
    status
}

fn delivery(queue_id: &str, recipient: &str, status: &str, dsn: &str) -> Delivery {
    Delivery {
        queue_id: queue_id.into(),
        recipient: recipient.into(),
        status: status.into(),
        delay: 1.0,
        delays: "0/0/0/1".into(),
        dsn: dsn.into(),
        relay: "mx.x.test".into(),
        description: "said: 550 unknown".into(),
        provider: "other",
    }
}

async fn wait_for(what: &str, mut done: impl AsyncFnMut() -> bool) {
    for _ in 0..120 {
        if done().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}");
}

#[tokio::test]
async fn webhooks() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    let app = h.app(&[]);
    let admin = bearer(&token(1, "access_token", "admin-hooks"));
    let auth = admin.as_str();
    let (receiver, url) = Receiver::start().await;
    let now = clock::now();

    // --- Managing ------------------------------------------------------------
    for (body, msg) in [
        (
            json!({"name": "a", "url": "ftp://x.test", "events": ["mail.opened"]}),
            "The address must start with http:// or https://",
        ),
        (
            json!({"name": "a", "url": url, "events": ["mail.lost"]}),
            "Unknown event: mail.lost",
        ),
        (
            json!({"name": "a", "url": url, "events": []}),
            "Choose at least one event",
        ),
        (
            json!({"url": url, "events": ["mail.opened"]}),
            "The name field is required",
        ),
    ] {
        let r = post(&app, "/api/webhooks/create", auth, body).await;
        assert_eq!(r.body["msg"], msg, "{}", r.body);
    }
    let r = post(
        &app,
        "/api/webhooks/create",
        auth,
        json!({"name": "All", "url": url, "events": EVENTS}),
    )
    .await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    let id = r.body["data"]["id"].as_i64().expect("id");
    let secret = r.body["data"]["secret"]
        .as_str()
        .expect("secret")
        .to_owned();
    for (name, events, active) in [
        ("Clicks", json!(["mail.clicked"]), true),
        ("Off", json!(EVENTS), false),
    ] {
        let r = post(
            &app,
            "/api/webhooks/create",
            auth,
            json!({"name": name, "url": url, "events": events, "active": active}),
        )
        .await;
        assert_eq!(r.body["code"], 0, "{}", r.body);
    }
    let r = post(&app, "/api/webhooks/test", auth, json!({"id": id})).await;
    assert_eq!(r.body["msg"], "The address accepted the test", "{}", r.body);
    assert_eq!(receiver.events()[0]["event"], "test");
    receiver.status.store(302, Ordering::Relaxed);
    let r = post(&app, "/api/webhooks/test", auth, json!({"id": id})).await;
    assert_eq!(
        r.body["msg"], "The address did not accept the test: HTTP 302 Found",
        "a redirect is not followed"
    );
    receiver.requests.lock().expect("lock").clear();

    // --- Events ----------------------------------------------------------------
    for sql in [
        "INSERT INTO email_tasks (id, task_name, addresser, recipient_count, template_id, group_id) VALUES (7, 't', 's@y.test', 1, 1, 1)",
        "INSERT INTO recipient_info (task_id, recipient, is_sent, message_id) VALUES (7, 'a@x.test', 1, 'm1@y.test')",
        "INSERT INTO api_mail_logs (api_id, recipient, message_id, addresser) VALUES (3, 'b@x.test', 'm2@y.test', 's@y.test')",
        "INSERT INTO bm_contacts (email, group_id, active, status) VALUES ('old@x.test', 1, 1, 1)",
    ] {
        sqlx::query(sql).execute(pg).await.expect(sql);
    }
    let at = (now + 1) * 1000;
    let message = |queue_id: &str, message_id: &str| Event::MessageId {
        queue_id: queue_id.into(),
        message_id: message_id.into(),
    };
    let batch = vec![
        (at, message("Q1", "m1@y.test")),
        (at, message("Q2", "m2@y.test")),
        (at, message("Q3", "m3@z.test")),
        (
            at,
            Event::Sender {
                queue_id: "Q3".into(),
                sender: "someone@z.test".into(),
                size: 100,
            },
        ),
        (at, Event::Sent(delivery("Q1", "a@x.test", "sent", "2.0.0"))),
        (
            at,
            Event::Sent(delivery("Q2", "b@x.test", "deferred", "4.0.0")),
        ),
        (
            at,
            Event::Sent(delivery("Q2", "b@x.test", "bounced", "5.1.1")),
        ),
        (
            at,
            Event::Received(delivery("Q3", "me@y.test", "sent", "2.0.0")),
        ),
        // From before the webhook existed.
        (
            (now - 86_400) * 1000,
            Event::Sent(delivery("Q0", "old@x.test", "sent", "2.0.0")),
        ),
    ];
    let cursor = Cursor {
        inode: 1,
        offset: 1,
        skip_until: 0,
    };
    assert!(store_batch(pg, &batch, cursor).await.expect("batch"));
    for (kind, campaign_id, url) in [
        (EventKind::Open, 7, ""),
        (
            EventKind::Click,
            API_CAMPAIGN_FLOOR + 3,
            "https://shop.test/",
        ),
    ] {
        let event = TrackingEvent {
            kind,
            campaign_id,
            recipient: "a@x.test".into(),
            message_id: "<m1@y.test>".into(),
            url: url.into(),
        };
        ferropost_store::tracking::record(pg, &event, true, at)
            .await
            .expect("track");
    }
    use ferropost_store::subscriptions::{confirm, unsubscribe, upsert_subscriber};
    let t = now as i32;
    upsert_subscriber(pg, "new@x.test", 1, &json!({}), 0, t)
        .await
        .expect("signed up");
    confirm(pg, "New@x.test", 1, t).await.expect("confirmed");
    confirm(pg, "new@x.test", 1, t).await.expect("again");
    unsubscribe(pg, "old@x.test", &[1], 0, 0, t)
        .await
        .expect("left");
    unsubscribe(pg, "old@x.test", &[1], 0, 0, t)
        .await
        .expect("again");
    let report = ferropost_domain::ses::Report {
        kind: ferropost_domain::ses::Kind::Complaint,
        ses_id: "s1".into(),
        sent_millis: at,
        recipients: vec![("a@x.test".into(), "abuse".into())],
    };
    for _ in 0..2 {
        ferropost_store::ses::record(pg, "sns-1", &report, now)
            .await
            .expect("complaint");
    }

    // --- The other system is down, then back -----------------------------------
    receiver.status.store(500, Ordering::Relaxed);
    let (stop, stop_rx) = tokio::sync::watch::channel(false);
    let job = tokio::spawn(ferropost_jobs::webhooks::run(pg.clone(), stop_rx));
    let hook = || async {
        store::get(pg, id as i32)
            .await
            .expect("webhook")
            .expect("exists")
    };
    wait_for("failure not noted", async || hook().await.failures == 1).await;
    let failed = hook().await;
    assert_eq!(failed.last_error, "HTTP 500 Internal Server Error");
    assert!(failed.next_try >= now + 29, "waits before the next try");
    let r = call(
        &app,
        "/api/webhooks/list",
        &[("authorization", auth)],
        false,
    )
    .await;
    let rows = r.body["data"]["list"].as_array().expect("list");
    let waiting: Vec<_> = rows.iter().map(|w| w["waiting"].clone()).collect();
    assert_eq!(waiting, [json!(8), json!(1), json!(0)], "{}", r.body);

    receiver.status.store(204, Ordering::Relaxed);
    sqlx::query("UPDATE webhooks SET next_try = 0")
        .execute(pg)
        .await
        .expect("now");
    wait_for("events not delivered", async || {
        receiver.events().len() == 9 && hook().await.last_success > 0
    })
    .await;
    let requests = receiver.requests.lock().expect("lock").clone();
    let all = requests
        .iter()
        .find(|(_, body)| body.contains("mail.received"))
        .expect("the first webhook's request");
    let signed_at: i64 = all.0[2..12].parse().expect("time");
    assert_eq!(all.0, signature(&secret, signed_at, &all.1));
    let body: Value = serde_json::from_str(&all.1).expect("json");
    let got: Vec<(Value, Value)> = body["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|e| (e["event"].clone(), e["data"].clone()))
        .collect();
    let want = [
        (
            "mail.delivered",
            json!({"recipient": "a@x.test", "message_id": "m1@y.test", "campaign_id": 7}),
        ),
        (
            "mail.bounced",
            json!({"recipient": "b@x.test", "message_id": "m2@y.test", "api_id": 3,
                   "code": "5.1.1", "reason": "said: 550 unknown"}),
        ),
        (
            "mail.received",
            json!({"recipient": "me@y.test", "sender": "someone@z.test", "message_id": "m3@z.test"}),
        ),
        (
            "mail.opened",
            json!({"recipient": "a@x.test", "message_id": "m1@y.test", "campaign_id": 7}),
        ),
        (
            "mail.clicked",
            json!({"recipient": "a@x.test", "message_id": "m1@y.test", "api_id": 3,
                   "url": "https://shop.test/"}),
        ),
        (
            "contact.subscribed",
            json!({"email": "New@x.test", "group_id": 1}),
        ),
        (
            "contact.unsubscribed",
            json!({"email": "old@x.test", "group_id": 1}),
        ),
        (
            "mail.complained",
            json!({"recipient": "a@x.test", "reason": "abuse", "source": "amazon_ses"}),
        ),
    ]
    .map(|(event, data)| (json!(event), data));
    assert_eq!(got, want);
    assert_eq!(hook().await.failures, 0);
    let _ = stop.send(true);
    job.await.expect("job");

    // --- Clearing up -------------------------------------------------------------
    let mut conn = pg.acquire().await.expect("connection");
    for age in [KEEP + 10, 0] {
        store::emit(&mut conn, "mail.opened", &json!({}), now - age)
            .await
            .expect("event");
    }
    drop(conn);
    assert_eq!(store::expire(pg, now).await.expect("expire"), 1);
    let r = post(
        &app,
        "/api/webhooks/update",
        auth,
        json!({"id": id, "name": "All", "url": url, "events": ["mail.opened"], "active": false}),
    )
    .await;
    assert_eq!(r.body["msg"], "Webhook saved", "{}", r.body);
    assert!(store::due(pg, now).await.expect("due").is_empty(), "off");
    let r = post(&app, "/api/webhooks/delete", auth, json!({"id": id})).await;
    assert_eq!(r.body["msg"], "Webhook deleted");
    for path in ["delete", "test"] {
        let r = post(
            &app,
            &format!("/api/webhooks/{path}"),
            auth,
            json!({"id": id}),
        )
        .await;
        assert_eq!(r.body["msg"], "The webhook does not exist");
    }
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM webhook_events")
        .fetch_one(pg)
        .await
        .expect("count");
    assert_eq!(left, 0, "events go with their webhook");
}
