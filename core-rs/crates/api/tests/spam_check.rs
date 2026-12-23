//! The spam score of a mail that is not sent: rspamd gets the rendered mail
//! with its password, and the console gets the points that concern the mail.

mod common;

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use common::*;
use serde_json::json;

/// What the stand-in rspamd received.
type Received = Arc<Mutex<Vec<(HeaderMap, String)>>>;

async fn fake_rspamd(received: Received) -> String {
    let check = async move |headers: HeaderMap, body: String| {
        if headers.get("password").is_none_or(|p| p != "ctl-pw") {
            return (StatusCode::FORBIDDEN, axum::Json(json!({"error": "no"})));
        }
        received.lock().expect("lock").push((headers, body));
        let answer = json!({
            "score": 9.5,
            "thresholds": {"reject": 15.0, "add header": 6.0, "greylist": 4.0},
            "symbols": {
                "HFILTER_HOSTNAME_UNKNOWN": {"score": 2.5, "description": "Unknown host"},
                "SUBJ_ALL_CAPS": {"score": 3.0, "description": "Capitals", "options": ["12"]},
                "URL_NO_TLD": {"score": 4.0, "description": "No TLD"},
            },
        });
        (StatusCode::OK, axum::Json(answer))
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let app = Router::new().route("/checkv2", axum::routing::post(check));
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{addr}")
}

#[tokio::test]
async fn spam_check() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let received = Received::default();
    let target = fake_rspamd(received.clone()).await;
    let app = h.app(&[("FERROPOST_RSPAMD_URL", target.as_str())]);
    let admin = bearer(&token(1, "access_token", "admin-spam"));
    sqlx::query(
        "INSERT INTO email_templates (id, temp_name, content)
         VALUES (1, 'News', '<body><p>Hi {{.Subscriber.Email}}</p></body>')",
    )
    .execute(&h.store.pg)
    .await
    .expect("template");
    let check = async |body| {
        post(&app, "/api/batch_mail/task/spam_check", &admin, body)
            .await
            .body
    };
    let mail = json!({"addresser": "news@example.test", "subject": "BIG SALE", "template_id": 1});

    let r = check(mail.clone()).await;
    assert_eq!(r["success"], false, "rspamd refused: {r}");
    assert!(
        r["msg"]
            .as_str()
            .is_some_and(|m| m.starts_with("The spam filter did not answer")),
        "{r}"
    );

    sqlx::query(
        "INSERT INTO bm_options (name, value) VALUES ('rspamd_worker_controller_password', 'ctl-pw')",
    )
    .execute(&h.store.pg)
    .await
    .expect("password");
    let r = check(mail).await;
    assert_eq!(r["data"]["score"], 7.0, "{r}");
    assert_eq!(r["data"]["level"], "spam");
    assert_eq!(r["data"]["findings"][0]["name"], "URL_NO_TLD");
    assert_eq!(r["data"]["findings"][1]["found"], json!(["12"]));
    assert_eq!(r["data"]["findings"].as_array().map(Vec::len), Some(2));
    {
        let received = received.lock().expect("lock");
        let (headers, body) = &received[0];
        assert_eq!(headers["from"], "news@example.test");
        assert_eq!(headers["flags"], "no_log,no_stat");
        assert!(body.contains("Subject: BIG SALE"), "{body}");
        assert!(body.contains("Hi subscriber@example.com"), "{body}");
    }
    assert!(h.smtp.mails().is_empty(), "nothing was sent");

    let r =
        check(json!({"addresser": "news@example.test", "subject": "x", "template_id": 9})).await;
    assert_eq!(r["code"], 404, "{r}");
    let r = check(json!({"addresser": "x\r\nPassword: y", "subject": "x", "template_id": 1})).await;
    assert_eq!(r["success"], false, "{r}");
}
