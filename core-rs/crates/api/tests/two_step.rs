//! Two-step sign-in: setting it up, the second step with a code or a
//! recovery code, its limits, and turning it off.

mod common;

use common::*;
use ferropost_domain::clock;
use ferropost_domain::two_step as rules;
use serde_json::{Value, json};

const PASSWORD: &str = "Corr3ct-horse";

fn code(secret: &str, later: i64) -> String {
    rules::code(secret, clock::now() + later).expect("code")
}

async fn first_step(app: &axum::Router) -> String {
    let body = json!({"username": "admin", "password": PASSWORD});
    let r = send(app, "POST", "/api/login", &[], Some(body), false).await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    assert_eq!(r.body["data"].as_object().map(|o| o.len()), Some(1));
    assert!(r.headers.get("set-cookie").is_none());
    r.body["data"]["two_step"]
        .as_str()
        .expect("ticket")
        .to_owned()
}

async fn second_step(app: &axum::Router, ticket: &str, code: &str) -> Value {
    let body = json!({"ticket": ticket, "code": code});
    send(app, "POST", "/api/login/two_step", &[], Some(body), false)
        .await
        .body
}

#[tokio::test]
async fn two_step_sign_in() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    sqlx::query("UPDATE account SET password = $1")
        .bind(pwhash::bcrypt::hash(PASSWORD).expect("bcrypt"))
        .execute(pg)
        .await
        .expect("passwords");
    let state = h.state(&[("FERROPOST_HOSTNAME", "mail.example.test")]);
    let app = ferropost_api::app(state.clone());
    let body = json!({"username": "admin", "password": PASSWORD});
    let r = send(&app, "POST", "/api/login", &[], Some(body), false).await;
    let session = bearer(r.body["data"]["token"].as_str().expect("signed in"));
    let auth = session.as_str();

    // --- Setting up ---------------------------------------------------------------
    let r = post(&app, "/api/two_step/setup", auth, json!({"password": "no"})).await;
    assert_eq!(r.body["msg"], "The password is wrong");
    let r = post(
        &app,
        "/api/two_step/setup",
        "",
        json!({"password": PASSWORD}),
    )
    .await;
    assert_eq!(r.body["code"], 401, "{}", r.body);
    let r = post(
        &app,
        "/api/two_step/setup",
        auth,
        json!({"password": PASSWORD}),
    )
    .await;
    let secret = r.body["data"]["secret"]
        .as_str()
        .expect("secret")
        .to_owned();
    assert_eq!(secret.len(), 32);
    assert!(
        r.body["data"]["qr"]
            .as_str()
            .is_some_and(|q| q.starts_with("data:image/svg+xml"))
    );
    // Not on yet: closing the dialog must not lock anyone out.
    let body = json!({"username": "admin", "password": PASSWORD});
    let r = send(&app, "POST", "/api/login", &[], Some(body), false).await;
    assert!(r.body["data"]["token"].is_string(), "{}", r.body);

    let r = post(&app, "/api/two_step/enable", auth, json!({"code": "12345"})).await;
    assert_eq!(r.body["success"], false, "{}", r.body);
    let used = code(&secret, 0);
    let r = post(&app, "/api/two_step/enable", auth, json!({"code": used})).await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    let recovery: Vec<String> =
        serde_json::from_value(r.body["data"]["recovery_codes"].clone()).expect("codes");
    assert_eq!(recovery.len(), 10);
    let stored: Vec<String> = sqlx::query_scalar("SELECT unnest(recovery) FROM account_two_step")
        .fetch_all(pg)
        .await
        .expect("hashes");
    assert!(
        !stored.contains(&rules::cleaned(&recovery[0])),
        "only hashes are kept"
    );
    let status = async || {
        let r = call(
            &app,
            "/api/two_step/status",
            &[("authorization", auth)],
            false,
        )
        .await;
        r.body["data"].clone()
    };
    assert_eq!(
        status().await,
        json!({"enabled": true, "recovery_left": 10})
    );
    let r = post(
        &app,
        "/api/two_step/setup",
        auth,
        json!({"password": PASSWORD}),
    )
    .await;
    assert_eq!(r.body["code"], 409, "the secret in use is not replaced");

    // --- Signing in -----------------------------------------------------------------
    let ticket = first_step(&app).await;
    assert_eq!(
        second_step(&app, &ticket, &used).await["msg"],
        "The code is wrong or was used already",
        "each code works once"
    );
    // The next code: the clock of a phone may be a little ahead.
    let next = code(&secret, 30);
    let done = second_step(&app, &ticket, &format!("{} {}", &next[..3], &next[3..])).await;
    assert_eq!(done["code"], 0, "{done}");
    let access = bearer(done["data"]["token"].as_str().expect("token"));
    let r = call(
        &app,
        "/api/tags/list?page=1&page_size=10",
        &[("authorization", &access)],
        false,
    )
    .await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    assert_eq!(
        second_step(&app, &ticket, &recovery[0]).await["code"],
        409,
        "one sign-in per ticket"
    );
    assert_eq!(
        second_step(&app, "nonsense", &recovery[0]).await["code"],
        409
    );

    let ticket = first_step(&app).await;
    let done = second_step(&app, &ticket, &recovery[0].to_lowercase()).await;
    assert_eq!(done["code"], 0, "a recovery code: {done}");
    assert_eq!(status().await["recovery_left"], 9);
    let ticket = first_step(&app).await;
    assert_eq!(
        second_step(&app, &ticket, &recovery[0]).await["success"],
        false,
        "used up"
    );

    // A new password ends sign-ins that wait for their code.
    sqlx::query("UPDATE account SET password = $1 WHERE account_id = 1")
        .bind(pwhash::bcrypt::hash("An0ther-one").expect("bcrypt"))
        .execute(pg)
        .await
        .expect("password");
    assert_eq!(second_step(&app, &ticket, &recovery[1]).await["code"], 409);
    sqlx::query("UPDATE account SET password = $1 WHERE account_id = 1")
        .bind(pwhash::bcrypt::hash(PASSWORD).expect("bcrypt"))
        .execute(pg)
        .await
        .expect("password");

    // --- Guessing -------------------------------------------------------------------
    // From many addresses: the account's own count stops it.
    let redis = &h.store.redis;
    ferropost_store::tokens::clear_login_failures(redis, "203.0.113.9")
        .await
        .expect("redis");
    let ticket = first_step(&app).await;
    let mut wrong = 0;
    for _ in 0..12 {
        ferropost_store::tokens::clear_login_failures(redis, "203.0.113.9")
            .await
            .expect("redis");
        let r = second_step(&app, &ticket, "ABCD-EFGH-IJKL-MNOP").await;
        wrong += i32::from(r["msg"] == "The code is wrong or was used already");
    }
    // One was wrong before, further up.
    assert_eq!(wrong, 9);
    assert_eq!(
        second_step(&app, &ticket, &recovery[1]).await["success"],
        false,
        "locked"
    );
    for name in ["two-step:1", "203.0.113.9"] {
        ferropost_store::tokens::clear_login_failures(redis, name)
            .await
            .expect("redis");
    }

    // --- Turning it off ---------------------------------------------------------------
    let off = async |password: &str, code: &str| {
        let body = json!({"password": password, "code": code});
        post(&app, "/api/two_step/disable", auth, body).await.body
    };
    assert_eq!(
        off("no", &recovery[1]).await["msg"],
        "The password is wrong"
    );
    assert_eq!(off(PASSWORD, "000").await["success"], false);
    assert_eq!(off(PASSWORD, &recovery[1]).await["code"], 0);
    assert_eq!(
        status().await,
        json!({"enabled": false, "recovery_left": 0})
    );
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM bm_operation_logs WHERE log LIKE 'Two-step sign-in turned%'",
    )
    .fetch_one(pg)
    .await
    .expect("logs");
    assert_eq!(logged, 2);
}
