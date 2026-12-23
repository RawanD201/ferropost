//! Bounces and complaints posted by Amazon SES: who may post, who is
//! blocked, and the statistics.

mod common;

use axum::Router;
use base64::Engine;
use common::*;
use ferropost_domain::ses::SnsMessage;
use ferropost_store::ses as store;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use rsa::pkcs8::EncodePrivateKey;
use serde_json::{Value, json};

const CERT: &str = "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-test.pem";
const TOPIC: &str = "arn:aws:sns:eu-west-1:1:mail";

struct Amazon(RsaKeyPair);

impl Amazon {
    fn new() -> Self {
        let key = rsa::PrivateKey::new(&mut rand::rng(), 2048).expect("key");
        let der = key.to_pkcs8_der().expect("der");
        let pair = RsaKeyPair::from_pkcs8(der.as_bytes()).expect("pair");
        ferropost_mailserver::routes::ses_events::remember_key(
            CERT,
            pair.public().as_ref().to_vec(),
        );
        Self(pair)
    }

    fn signed(&self, mut body: Value) -> Value {
        body["TopicArn"] = json!(TOPIC);
        body["Timestamp"] = json!("2026-12-23T10:00:00.000Z");
        body["SignatureVersion"] = json!("2");
        body["SigningCertURL"] = json!(CERT);
        let message: SnsMessage = serde_json::from_value(body.clone()).expect("message");
        let text = message.signed_text().expect("text");
        let mut signature = vec![0; self.0.public().modulus_len()];
        self.0
            .sign(
                &RSA_PKCS1_SHA256,
                &ring::rand::SystemRandom::new(),
                text.as_bytes(),
                &mut signature,
            )
            .expect("sign");
        body["Signature"] = json!(base64::engine::general_purpose::STANDARD.encode(signature));
        body
    }

    fn notification(&self, id: &str, message: &Value) -> Value {
        self.signed(
            json!({"Type": "Notification", "MessageId": id, "Subject": "Amazon SES",
                           "Message": message.to_string()}),
        )
    }
}

async fn deliver(app: &Router, path: &str, body: Value) -> u16 {
    use tower::ServiceExt;
    let request = axum::http::Request::post(path)
        // As Amazon does.
        .header("content-type", "text/plain; charset=UTF-8")
        .body(axum::body::Body::from(body.to_string()))
        .expect("request");
    let answer = app.clone().oneshot(request).await.expect("answer");
    answer.status().as_u16()
}

#[tokio::test]
async fn reports_of_amazon_ses() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    let app = h.app(&[
        ("FERROPOST_HOSTNAME", "mail.example.test"),
        ("SafePath", "hidden"),
        ("IP_WHITELIST_ENABLE", "true"),
    ]);
    let amazon = Amazon::new();
    let now = chrono::Utc::now();
    let mail = |id: &str| json!({"messageId": id, "timestamp": now.to_rfc3339()});
    let bounce = |id: &str, kind: &str, to: &str| {
        json!({"notificationType": "Bounce", "mail": mail(id), "bounce": {
            "bounceType": kind, "bounceSubType": "General",
            "bouncedRecipients": [{"emailAddress": to, "diagnosticCode": "smtp; 550 unknown"}]}})
    };
    let complaint = |id: &str, to: &str| {
        json!({"notificationType": "Complaint", "mail": mail(id), "complaint": {
            "complaintFeedbackType": "abuse", "complainedRecipients": [{"emailAddress": to}]}})
    };
    let blocked = async |to: &str| {
        sqlx::query_as::<_, (i32, i32, String)>(
            "SELECT count, add_type::int, description FROM abnormal_recipient WHERE recipient = $1",
        )
        .bind(to)
        .fetch_optional(pg)
        .await
        .expect("blocked")
    };

    // --- The address -------------------------------------------------------------
    let hidden = "/api/ses/events/none";
    let gone = amazon.notification("m0", &bounce("s0", "Permanent", "a@x.test"));
    assert_eq!(deliver(&app, hidden, gone.clone()).await, 404);
    let open = h.app(&[("FERROPOST_HOSTNAME", "mail.example.test")]);
    let admin = bearer(&token(1, "access_token", "admin-ses"));
    let status = async || {
        let r = call(
            &open,
            "/api/relay/ses_events",
            &[("authorization", &admin)],
            false,
        )
        .await;
        assert_eq!(r.body["code"], 0, "{}", r.body);
        r.body["data"].clone()
    };
    let first = status().await;
    assert_eq!(first["topic"], "");
    let url = first["url"].as_str().expect("url");
    let path = format!("/api/ses/{}", url.split_once("/api/ses/").expect("path").1);
    assert_eq!(status().await["url"], first["url"], "stays the same");
    let r = call(&open, "/api/relay/ses_events", &[], false).await;
    assert_eq!(r.body["code"], 401);

    // --- Only what Amazon signed -----------------------------------------------------
    assert_eq!(deliver(&app, &path, json!("x")).await, 400);
    let mut forged = gone.clone();
    forged["Message"] = json!(bounce("s0", "Permanent", "b@x.test").to_string());
    assert_eq!(deliver(&app, &path, forged).await, 403);
    let mut elsewhere = gone.clone();
    elsewhere["SigningCertURL"] = json!("https://evil.test/key.pem");
    assert_eq!(deliver(&app, &path, elsewhere).await, 403);
    let confirm = json!({"Type": "SubscriptionConfirmation", "MessageId": "c", "Token": "t",
                         "Message": "", "SubscribeURL": "https://evil.test/"});
    assert_eq!(deliver(&app, &path, amazon.signed(confirm)).await, 503);
    assert_eq!(status().await["topic"], "");
    assert_eq!(blocked("a@x.test").await, None);

    // --- Who is blocked ---------------------------------------------------------------
    // The mail log has the delivery of the first mail only.
    let logged = async |queue: &str, to: &str, ses: &str| {
        sqlx::query(
            "INSERT INTO mailstat_send_mails (postfix_message_id, log_time_millis, status, recipient, description)
             VALUES ($1, $2, 'sent', $3, $4)",
        )
        .bind(queue)
        .bind(now.timestamp_millis())
        .bind(to)
        .bind(format!("250 Ok {ses}"))
        .execute(pg)
        .await
        .expect("delivery");
    };
    let state_of = async |queue: &str| {
        sqlx::query_scalar::<_, String>(
            "SELECT status FROM mailstat_send_mails WHERE postfix_message_id = $1",
        )
        .bind(queue)
        .fetch_one(pg)
        .await
        .expect("status")
    };
    logged("Q0", "A@x.test", "s0").await;
    logged("Q1", "a@x.test", "other").await;
    for _ in 0..2 {
        assert_eq!(deliver(&app, &path, gone.clone()).await, 200);
    }
    let row = Some((3, 4, "Amazon SES bounce - smtp; 550 unknown".to_owned()));
    assert_eq!(blocked("a@x.test").await, row, "counted once");
    assert_eq!(state_of("Q0").await, "bounced");
    assert_eq!(state_of("Q1").await, "sent", "another mail to them");

    let later = amazon.notification("m1", &bounce("s1", "Transient", "full@x.test"));
    assert_eq!(deliver(&app, &path, later).await, 200);
    assert_eq!(blocked("full@x.test").await, None);
    let test = amazon.signed(json!({"Type": "Notification", "MessageId": "m2",
                                    "Message": "Successfully validated SNS topic"}));
    assert_eq!(deliver(&app, &path, test).await, 200);

    // The report comes before the mail log is read.
    let spam = amazon.notification("m3", &complaint("s3", "Angry@x.test"));
    assert_eq!(deliver(&app, &path, spam).await, 200);
    assert_eq!(
        blocked("angry@x.test").await.expect("blocked").2,
        "Amazon SES complaint - abuse"
    );
    logged("Q3", "angry@x.test", "s3").await;
    for found in [1, 0] {
        assert_eq!(
            store::apply(pg, now.timestamp()).await.expect("apply"),
            found
        );
    }
    let complaints: Vec<String> =
        sqlx::query_scalar("SELECT postfix_message_id FROM mailstat_complaints")
            .fetch_all(pg)
            .await
            .expect("complaints");
    assert_eq!(complaints, ["Q3"]);
    assert_eq!(state_of("Q3").await, "sent");

    // Without automatic blocking only complaints block.
    ferropost_store::options::set(pg, ferropost_store::abnormal::SWITCH, "0")
        .await
        .expect("switch");
    let quiet = amazon.notification("m4", &bounce("s4", "Permanent", "c@x.test"));
    assert_eq!(deliver(&app, &path, quiet).await, 200);
    assert_eq!(blocked("c@x.test").await, None);
    let spam = amazon.notification("m5", &complaint("s5", "d@x.test"));
    assert_eq!(deliver(&app, &path, spam).await, 200);
    assert!(blocked("d@x.test").await.is_some());

    let last = status().await;
    assert_eq!(
        (&last["bounces"], &last["complaints"]),
        (&json!(2), &json!(2))
    );
    assert!(last["last_time"].as_i64() >= Some(now.timestamp()));
    let after = now.timestamp() + (store::KEEP_DAYS + 1) * 86400;
    store::apply(pg, after).await.expect("tidy");
    assert_eq!(status().await["bounces"], 0);
}
