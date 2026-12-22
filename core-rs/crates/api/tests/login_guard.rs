//! Password guessing at the mail services: Dovecot's questions and the
//! webmail's sign-in share one count per client.

mod common;

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use common::*;
use ferropost_api::ConnInfo;
use ferropost_api::fastcgi::{self, END_REQUEST, STDIN, STDOUT};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

/// PHP-FPM with a Roundcube that knows no password.
fn refusing_php_fpm(socket: &std::path::Path) {
    let listener = tokio::net::UnixListener::bind(socket).expect("bind socket");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                use tokio::io::AsyncWriteExt;
                while let Ok(Some(record)) = fastcgi::read_record(&mut stream).await {
                    if record.kind == STDIN && record.content.is_empty() {
                        break;
                    }
                }
                let mut out = fastcgi::record(
                    STDOUT,
                    b"Status: 401 Unauthorized\r\nContent-Type: text/html\r\n\r\nLogin failed.",
                );
                out.extend(fastcgi::record(END_REQUEST, &[0; 8]));
                let _ = stream.write_all(&out).await;
            });
        }
    });
}

async fn request(
    app: &axum::Router,
    peer: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: String,
) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header("host", "core");
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let mut req = builder.body(Body::from(body)).expect("request");
    req.extensions_mut().insert(ConnInfo {
        peer: peer.parse().expect("addr"),
        tls: false,
    });
    let response = app.clone().oneshot(req).await.expect("infallible");
    let status = response.status();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn login_guard() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let socket = h.root.path().join("php.sock");
    refusing_php_fpm(&socket);
    let app = h.app(&[
        ("FERROPOST_PHP_FPM_SOCKET", &socket.display().to_string()),
        ("IP_WHITELIST_ENABLE", "true"),
    ]);
    // Dovecot does not know the console's entrance.
    let hidden = h.app(&[("SafePath", "secret"), ("IP_WHITELIST_ENABLE", "true")]);
    let key = format!("Bearer {}", ferropost_api::login_guard::key(SECRET_REDIS));
    let dovecot = |command: &'static str, attempt: Value| {
        let (app, key) = (hidden.clone(), key.clone());
        async move {
            let (status, body) = request(
                &app,
                "172.66.1.5:40000",
                &format!("/__ferropost/login-policy?command={command}"),
                &[
                    ("authorization", &key),
                    ("content-type", "application/json"),
                ],
                attempt.to_string(),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            serde_json::from_str::<Value>(&body).expect("json")["status"]
                .as_i64()
                .expect("status")
        }
    };
    let ask = |ip: &'static str| dovecot("allow", json!({"login": "ann@x.test", "remote": ip}));
    let wrong = |ip: String, password: String| {
        dovecot(
            "report",
            json!({"login": "ann@x.test", "remote": ip, "pwhash": password, "success": false}),
        )
    };

    // Only Dovecot may ask.
    for header in [vec![], vec![("authorization", "Bearer guess")]] {
        let (status, _) = request(
            &app,
            "203.0.113.9:1",
            "/__ferropost/login-policy?command=allow",
            &header,
            "{}".to_owned(),
        )
        .await;
        assert_ne!(status, StatusCode::OK);
    }

    // One wrong password, however often, blocks nobody.
    for _ in 0..40 {
        wrong("203.0.113.7".into(), "0a1b".into()).await;
    }
    assert_eq!(ask("203.0.113.7").await, 0);
    // Different ones do; right ones and our own refusals do not count.
    for n in 0..18 {
        wrong("203.0.113.7".into(), format!("{n:04x}")).await;
        dovecot(
            "report",
            json!({"login": "a", "remote": "203.0.113.7", "pwhash": format!("s{n}"), "success": true}),
        )
        .await;
        dovecot(
            "report",
            json!({"login": "a", "remote": "203.0.113.7", "pwhash": format!("r{n}"), "success": false, "policy_reject": true}),
        )
        .await;
        // The database was away.
        dovecot(
            "report",
            json!({"login": "a", "remote": "203.0.113.7", "pwhash": format!("i{n}"), "success": false, "fail_type": "internal"}),
        )
        .await;
    }
    assert_eq!(ask("203.0.113.7").await, 0, "19 different ones");
    wrong("203.0.113.7".into(), "ffff".into()).await;
    assert_eq!(ask("203.0.113.7").await, -1);
    assert_eq!(ask("::ffff:203.0.113.7").await, -1);
    assert_eq!(ask("203.0.113.8").await, 0, "others go on");

    // IPv6 clients count by network; shared addresses never.
    for n in 0..25 {
        wrong(format!("2001:db8:1:2::{n:x}"), format!("{n:04x}")).await;
        for shared in ["172.66.1.1", "172.18.0.4", "127.0.0.1", "fd00::1", ""] {
            wrong(shared.into(), format!("{n:04x}")).await;
        }
    }
    assert_eq!(ask("2001:db8:1:2:aaaa::1").await, -1);
    assert_eq!(ask("2001:db8:1:3::1").await, 0);
    for shared in ["172.66.1.1", "172.18.0.4", "127.0.0.1", "fd00::1", ""] {
        assert_eq!(ask(shared).await, 0, "{shared}");
    }

    // The webmail counts the visitor and shares the block.
    let form = [("content-type", "application/x-www-form-urlencoded")];
    let sign_in = |peer: &'static str, password: String| {
        let app = app.clone();
        async move {
            let body = format!("_task=login&_action=login&_user=ann&_pass={password}");
            request(&app, peer, "/roundcube/?_task=login", &form, body)
                .await
                .0
        }
    };
    assert_eq!(
        sign_in("203.0.113.7:1", "x".into()).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    for n in 0..20 {
        assert_eq!(
            sign_in("203.0.113.50:1", format!("pw{n}")).await,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        sign_in("203.0.113.50:1", "right".into()).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(ask("203.0.113.50").await, -1);
    let (status, _) = request(
        &app,
        "203.0.113.50:1",
        "/roundcube/?_task=mail",
        &form,
        "_action=mark&_uid=1".to_owned(),
    )
    .await;
    assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "signed in already");
}
