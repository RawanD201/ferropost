//! What mail apps are told about a mailbox's servers, without a login and
//! through the safe entrance and the IP whitelist.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use tower::ServiceExt;

struct Answer {
    status: StatusCode,
    location: String,
    kind: String,
    body: String,
}

async fn ask(app: &axum::Router, method: &str, host: &str, uri: &str, body: &str) -> Answer {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", host)
        .body(Body::from(body.to_owned()))
        .expect("request");
    request.extensions_mut().insert(ferropost_api::ConnInfo {
        peer: "203.0.113.9:5000".parse().expect("peer"),
        tls: false,
    });
    let reply = app.clone().oneshot(request).await.expect("reply");
    let header = |name: &str| {
        reply
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    let (status, location, kind) = (reply.status(), header("location"), header("content-type"));
    let bytes = reply.into_body().collect().await.expect("body").to_bytes();
    Answer {
        status,
        location,
        kind,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

#[tokio::test]
async fn mail_apps() {
    let Some(h) = Harness::start().await else {
        return;
    };
    for (domain, host, receives) in [
        ("example.test", "mx1.example.test", 1),
        ("sender.test", "mail.sender.test", 0),
    ] {
        sqlx::query(
            "INSERT INTO domain (domain, a_record, create_time, active, receives_mail)
             VALUES ($1, $2, 1, 1, $3)",
        )
        .bind(domain)
        .bind(host)
        .bind(receives)
        .execute(&h.store.pg)
        .await
        .expect("domain");
    }
    let app = h.app(&[
        ("SafePath", "/hidden"),
        ("IP_WHITELIST_ENABLE", "true"),
        ("SMTPS_PORT", "10465"),
    ]);
    let get = async |host: &str, uri: &str| ask(&app, "GET", host, uri, "").await;

    // --- Thunderbird: by address, else by the name it was reached under -----------------
    for (host, uri) in [
        (
            "x.test",
            "/mail/config-v1.1.xml?emailaddress=ann%40Example.test",
        ),
        ("autoconfig.example.test", "/mail/config-v1.1.xml"),
        (
            "example.test:80",
            "/.well-known/autoconfig/mail/config-v1.1.xml",
        ),
    ] {
        let r = get(host, uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}");
        assert_eq!(r.kind, "text/xml; charset=utf-8");
        assert!(r.body.contains("<hostname>mx1.example.test</hostname>"));
        assert!(
            r.body.contains("<port>10465</port>"),
            "the port in use: {}",
            r.body
        );
    }
    for address in ["ann@unknown.test", "ann@sender.test", "nonsense"] {
        let r = get(
            "x.test",
            &format!("/mail/config-v1.1.xml?emailaddress={address}"),
        )
        .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{address}");
    }

    // --- Outlook -----------------------------------------------------------------------
    let question = |address: &str| {
        format!(
            "<Autodiscover><Request><EMailAddress>{address}</EMailAddress></Request></Autodiscover>"
        )
    };
    for path in [
        "/autodiscover/autodiscover.xml",
        "/Autodiscover/Autodiscover.xml",
    ] {
        let r = ask(&app, "POST", "x.test", path, &question("ann@example.test")).await;
        assert_eq!(r.status, StatusCode::OK);
        assert!(
            r.body.contains("<Server>mx1.example.test</Server>"),
            "{}",
            r.body
        );
        assert!(r.body.contains("<LoginName>ann@example.test</LoginName>"));
    }
    let path = "/autodiscover/autodiscover.xml";
    for body in [question("ann@sender.test"), "nonsense".to_owned()] {
        let r = ask(&app, "POST", "x.test", path, &body).await;
        assert!(r.body.contains("<ErrorCode>500</ErrorCode>"), "{}", r.body);
    }
    let r = get("autodiscover.example.test", path).await;
    assert_eq!(
        (r.status, r.location.as_str()),
        (
            StatusCode::FOUND,
            "https://mx1.example.test/autodiscover/autodiscover.xml"
        )
    );
    assert_eq!(
        get("elsewhere.test", path).await.status,
        StatusCode::NOT_FOUND
    );

    // --- Apple -------------------------------------------------------------------------
    let r = get(
        "x.test",
        "/mail/apple.mobileconfig?emailaddress=Ann@example.test",
    )
    .await;
    assert_eq!(r.kind, "application/x-apple-aspen-config");
    assert!(r.body.contains("<string>ann@example.test</string>"));
    let r = get("x.test", "/mail/apple.mobileconfig").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // --- The rest stays hidden ------------------------------------------------------------
    assert_eq!(
        get("x.test", "/mail/other").await.status,
        StatusCode::FORBIDDEN
    );
}
