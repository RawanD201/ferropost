//! Signing in and out: login with its failure lock and captcha, refresh
//! rotation, logout ending the whole session, disabled accounts, aaPanel SSO.

mod common;

use common::*;
use ferropost_domain::clock;
use fred::prelude::KeysInterface;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

const PASSWORD: &str = "Corr3ct-horse";
/// What the login lock keeps in Redis for the test client.
const LOGIN_KEYS: [&str; 2] = [
    "ferropost:login-failures:203.0.113.9",
    "ferropost:login-attempts:203.0.113.9",
];

async fn captcha(app: &axum::Router, h: &Harness) -> (String, String) {
    let r = call(app, "/api/get_validate_code", &[], false).await;
    let id = r.body["data"]["validateCodeId"]
        .as_str()
        .expect("id")
        .to_owned();
    assert!(
        r.body["data"]["validateCodeBase64"]
            .as_str()
            .is_some_and(|i| i.starts_with("data:image/svg+xml;base64,"))
    );
    let answer: Option<String> = h
        .store
        .redis
        .get(format!("ferropost:captcha:{id}"))
        .await
        .expect("redis");
    (id, answer.expect("answer stored"))
}

async fn login(app: &axum::Router, body: Value) -> Reply {
    send(app, "POST", "/api/login", &[], Some(body), false).await
}

fn sso_headers(secret: &str, ts: i64, nonce: &str, user: &str) -> Vec<(String, String)> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("key");
    mac.update(format!("{ts}\n{nonce}\n{user}").as_bytes());
    vec![
        ("x-aapanel-timestamp".into(), ts.to_string()),
        ("x-aapanel-nonce".into(), nonce.into()),
        (
            "x-aapanel-signature".into(),
            format!("sha256={}", hex::encode(mac.finalize().into_bytes())),
        ),
    ]
}

#[tokio::test]
async fn sign_in_flows() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    let hash = pwhash::bcrypt::hash(PASSWORD).expect("bcrypt");
    sqlx::query("UPDATE account SET password = $1")
        .bind(&hash)
        .execute(pg)
        .await
        .expect("passwords");
    sqlx::query("INSERT INTO account (account_id, username, password, email, status) VALUES (4, 'off', $1, 'o@x.test', 0)")
        .bind(&hash)
        .execute(pg)
        .await
        .expect("disabled");
    let app = h.app(&[]);

    // --- Failures, captcha, lock -------------------------------------------------
    let r = login(&app, json!({"username": "admin", "password": "wrong"})).await;
    assert_eq!(r.body["msg"], "Invalid username or password");
    let r = call(&app, "/api/get_validate_code", &[], false).await;
    assert_eq!(
        (
            r.body["data"]["mustValidateCode"].clone(),
            r.body["data"]["loginRetries"].clone()
        ),
        (json!(true), json!(1))
    );
    let r = login(&app, json!({"username": "admin", "password": PASSWORD})).await;
    assert_eq!(r.body["msg"], "Validation code ID and code cannot be empty");
    let (id, _) = captcha(&app, &h).await;
    let r = login(&app, json!({"username": "admin", "password": PASSWORD, "validate_code_id": id, "validate_code": "zzzz"})).await;
    assert_eq!(r.body["msg"], "Invalid validation code");
    let (id, answer) = captcha(&app, &h).await;
    // Unknown users and disabled accounts fail like a wrong password.
    for user in ["nobody-here", "off"] {
        let (id, answer) = captcha(&app, &h).await;
        let r = login(&app, json!({"username": user, "password": PASSWORD, "validate_code_id": id, "validate_code": answer})).await;
        assert_eq!(r.body["msg"], "Invalid username or password", "{user}");
    }
    let r = login(&app, json!({"username": "admin", "password": PASSWORD, "validate_code_id": id, "validate_code": answer.to_uppercase()})).await;
    assert_eq!(r.body["msg"], "Login successful", "{}", r.body);
    assert!(
        r.headers
            .get("set-cookie")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|c| c.starts_with("ferropost_rspamd=") && c.contains("Path=/rspamd")),
        "an admin's login opens the rspamd interface"
    );
    let logged: String = sqlx::query_scalar(
        "SELECT a.username FROM bm_operation_logs l JOIN account a ON a.account_id = l.user_id
          WHERE l.type = 'Login' ORDER BY l.id DESC LIMIT 1",
    )
    .fetch_one(pg)
    .await
    .expect("the log names who signed in");
    assert_eq!(logged, "admin");
    let data = r.body["data"].clone();
    assert_eq!(
        (data["ttl"].clone(), data["accountInfo"]["username"].clone()),
        (json!(86400), json!("admin"))
    );
    let access = bearer(data["token"].as_str().expect("token"));
    let r = call(
        &app,
        "/api/tags/list?page=1&page_size=10",
        &[("authorization", &access)],
        false,
    )
    .await;
    assert_eq!(r.body["code"], 0, "the issued token works: {}", r.body);
    // The captcha was used up, and success cleared the failures.
    let r = call(&app, "/api/get_validate_code", &[], false).await;
    assert_eq!(r.body["data"]["mustValidateCode"], false);

    // Five failures lock the client out.
    for _ in 0..5 {
        let (id, answer) = captcha(&app, &h).await;
        login(&app, json!({"username": "admin", "password": "nope", "validate_code_id": id, "validate_code": answer})).await;
    }
    let r = login(&app, json!({"username": "admin", "password": PASSWORD})).await;
    let msg = r.body["msg"].as_str().unwrap_or_default().to_owned();
    assert!(
        msg.starts_with("Login failed too many times, please try again after "),
        "{msg}"
    );
    let _: i64 = h
        .store
        .redis
        .del(LOGIN_KEYS.to_vec())
        .await
        .expect("unlock");

    // Wrong logins sent at once get no more tries than one by one.
    let mut burst = tokio::task::JoinSet::new();
    for _ in 0..40 {
        let app = app.clone();
        burst.spawn(async move {
            login(&app, json!({"username": "admin", "password": "nope"}))
                .await
                .body
        });
    }
    let mut guesses = 0;
    while let Some(body) = burst.join_next().await {
        if body.expect("login")["msg"] == "Invalid username or password" {
            guesses += 1;
        }
    }
    assert!((1..=5).contains(&guesses), "{guesses} passwords checked");
    let _: i64 = h
        .store
        .redis
        .del(LOGIN_KEYS.to_vec())
        .await
        .expect("unlock");
    // Requests refused before the password check are not attempts.
    for _ in 0..8 {
        let r = login(&app, json!({"username": "admin"})).await;
        assert_eq!(r.body["msg"], "Password cannot be empty");
    }
    // A correct login gives every attempt back.
    for _ in 0..7 {
        let r = login(&app, json!({"username": "admin", "password": PASSWORD})).await;
        assert_eq!(r.body["msg"], "Login successful", "{}", r.body);
    }

    // --- Staying signed in ----------------------------------------------------------------
    let renew = |token: String| {
        let app = app.clone();
        async move {
            let auth = [("authorization", token.as_str())];
            let body = Some(json!({}));
            send(&app, "POST", "/api/session/renew", &auth, body, false).await
        }
    };
    let r = renew(access.clone()).await;
    assert_eq!(r.body["data"]["ttl"], 86400, "{}", r.body);
    let renewed = bearer(r.body["data"]["token"].as_str().expect("token"));
    assert_ne!(renewed, access);
    let r = renew(renewed.clone()).await;
    let again = bearer(r.body["data"]["token"].as_str().expect("token"));
    let api_token = bearer(&token(1, "api_token", "no-session"));
    assert_ne!(
        renew(api_token).await.body["code"],
        0,
        "not for the API token"
    );
    assert_eq!(renew("Bearer nothing".to_owned()).await.body["code"], 401);

    // --- Logout -----------------------------------------------------------------------
    let r = login(&app, json!({"username": "admin", "password": PASSWORD})).await;
    let other = bearer(r.body["data"]["token"].as_str().expect("token"));
    let r = send(
        &app,
        "POST",
        "/api/logout",
        &[("authorization", &access)],
        Some(json!({})),
        false,
    )
    .await;
    assert_eq!(r.body["msg"], "Logout successful");
    for (token, code) in [(&access, 401), (&renewed, 401), (&again, 401), (&other, 0)] {
        let r = call(
            &app,
            "/api/tags/list?page=1&page_size=10",
            &[("authorization", token)],
            false,
        )
        .await;
        assert_eq!(
            r.body["code"], code,
            "logout ends this session only, with all its tokens"
        );
    }

    assert_eq!(renew(again).await.body["code"], 401, "nothing to renew");

    // A disabled account's token stops working at once.
    let viewer = bearer(&token(2, "access_token", "viewer-live"));
    let r = call(
        &app,
        "/api/tags/list?page=1&page_size=10",
        &[("authorization", &viewer)],
        false,
    )
    .await;
    assert_eq!(r.body["code"], 0);
    sqlx::query("UPDATE account SET status = 0 WHERE account_id = 2")
        .execute(pg)
        .await
        .expect("disable");
    let fresh = h.app(&[]);
    let r = call(
        &fresh,
        "/api/tags/list?page=1&page_size=10",
        &[("authorization", &viewer)],
        false,
    )
    .await;
    assert_eq!(r.body["code"], 401);

    // --- aaPanel SSO ---------------------------------------------------------------
    let sso = h.app(&[("AAPANEL_SSO_SECRET", "sso-secret"), ("SafePath", "entry")]);
    let now = clock::now();
    let headers = sso_headers("sso-secret", now, "n-1", "admin");
    let refs: Vec<(&str, &str)> = headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let r = send(
        &sso,
        "POST",
        "/api/aapanel/sso",
        &refs,
        Some(json!({"username": "admin"})),
        false,
    )
    .await;
    assert_eq!(r.body["msg"], "aaPanel SSO successful", "{}", r.body);
    let cookies: Vec<&str> = r
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert!(
        cookies.iter().any(|c| c.starts_with("ferropost_entrance=")),
        "passes the safe entrance: {cookies:?}"
    );
    assert!(
        cookies.iter().any(|c| c.starts_with("ferropost_rspamd=")),
        "and opens the rspamd interface for an admin"
    );
    let r = send(
        &sso,
        "POST",
        "/api/aapanel/sso",
        &refs,
        Some(json!({"username": "admin"})),
        false,
    )
    .await;
    assert_eq!(r.body["msg"], "aaPanel SSO nonce already used");
    let wrong = sso_headers("other", now, "n-2", "admin");
    let refs: Vec<(&str, &str)> = wrong
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let r = send(
        &sso,
        "POST",
        "/api/aapanel/sso",
        &refs,
        Some(json!({"username": "admin"})),
        false,
    )
    .await;
    assert_eq!(r.body["msg"], "invalid aaPanel SSO signature");
    let old = sso_headers("sso-secret", now - 3600, "n-3", "admin");
    let refs: Vec<(&str, &str)> = old.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let r = send(
        &sso,
        "POST",
        "/api/aapanel/sso",
        &refs,
        Some(json!({"username": "admin"})),
        false,
    )
    .await;
    assert_eq!(r.body["msg"], "aaPanel SSO request expired");
    let r = send(
        &app,
        "POST",
        "/api/aapanel/sso",
        &[],
        Some(json!({"username": "admin"})),
        false,
    )
    .await;
    assert_eq!(r.body["msg"], "aaPanel SSO is disabled");

    // The audit log never holds the issued tokens.
    let logs: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(log || info, ' '), '') FROM bm_operation_logs",
    )
    .fetch_one(pg)
    .await
    .expect("logs");
    assert!(logs.contains("The user:admin login was successful"));
    let snapshots = std::fs::read_dir(h.root.path().join("logs/core/operation_log"))
        .map(|days| {
            days.flatten()
                .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
                .map(|f| std::fs::read_to_string(f.path()).unwrap_or_default())
                .collect::<String>()
        })
        .unwrap_or_default();
    let issued = data["token"].as_str().expect("token");
    assert!(
        !logs.contains(issued) && !snapshots.contains(issued),
        "tokens in the audit log"
    );
}
