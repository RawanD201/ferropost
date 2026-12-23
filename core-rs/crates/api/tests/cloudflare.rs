//! Cloudflare: connecting an account, setting a domain's records without
//! touching what other services need, and a certificate through the DNS
//! challenge. Cloudflare and the certificate authority are stand-ins.

mod common;

use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post as on_post};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use common::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::{TcpListener, TcpStream};

const TOKEN: &str = "cf-token-0123456789-0123456789-0123456789";

// --- Cloudflare ----------------------------------------------------------------

#[derive(Clone, Default)]
struct Zones {
    records: Arc<Mutex<Vec<Value>>>,
    /// Every record ever added, deleted or not.
    added: Arc<Mutex<Vec<Value>>>,
}

fn result(value: Value) -> Response {
    Json(json!({"success": true, "errors": [], "result": value})).into_response()
}

fn refuse(status: StatusCode, message: &str) -> Response {
    let body =
        json!({"success": false, "errors": [{"code": 1, "message": message}], "result": null});
    (status, Json(body)).into_response()
}

fn allowed(headers: &HeaderMap) -> Result<(), Response> {
    let sent = headers.get("authorization").and_then(|h| h.to_str().ok());
    if sent == Some(&format!("Bearer {TOKEN}")) {
        return Ok(());
    }
    Err(refuse(StatusCode::FORBIDDEN, "Invalid access token"))
}

type Params = Query<std::collections::HashMap<String, String>>;

impl Zones {
    async fn start(&self) -> String {
        let app = axum::Router::new()
            .route("/zones", get(zones))
            .route("/zones/z1/dns_records", get(list).post(add))
            .route(
                "/zones/z1/dns_records/{id}",
                axum::routing::patch(change).delete(remove),
            )
            .with_state(self.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listen");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        tokio::spawn(async move { axum::serve(listener, app).await });
        url
    }

    fn put(&self, record: Value) {
        self.records.lock().expect("lock").push(record);
    }

    fn all(&self) -> Vec<Value> {
        self.records.lock().expect("lock").clone()
    }

    fn at(&self, kind: &str, name: &str) -> Vec<Value> {
        let mut found = self.all();
        found.retain(|r| r["type"] == kind && r["name"] == name);
        found
    }
}

async fn zones(headers: HeaderMap, Query(q): Params) -> Response {
    if let Err(refused) = allowed(&headers) {
        return refused;
    }
    let known = q.get("name").is_none_or(|name| name == "example.test");
    result(if known {
        json!([{"id": "z1", "name": "example.test", "status": "active", "name_servers": []}])
    } else {
        json!([])
    })
}

async fn list(State(z): State<Zones>, headers: HeaderMap, Query(q): Params) -> Response {
    if let Err(refused) = allowed(&headers) {
        return refused;
    }
    let mut found = z.all();
    found.retain(|r| r["name"] == q["name"].as_str());
    result(json!(found))
}

async fn add(
    State(z): State<Zones>,
    headers: HeaderMap,
    Json(mut record): Json<Value>,
) -> Response {
    if let Err(refused) = allowed(&headers) {
        return refused;
    }
    if record["name"] == "_dmarc.example.test" {
        return refuse(StatusCode::BAD_REQUEST, "DNS record is refused");
    }
    let mut added = z.added.lock().expect("lock");
    record["id"] = json!(format!("new-{}", added.len()));
    added.push(record.clone());
    z.put(record.clone());
    result(record)
}

async fn change(
    State(z): State<Zones>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(new): Json<Value>,
) -> Response {
    if let Err(refused) = allowed(&headers) {
        return refused;
    }
    let mut records = z.records.lock().expect("lock");
    let record = records.iter_mut().find(|r| r["id"] == *id).expect("known");
    for (key, value) in new.as_object().expect("object") {
        record[key] = value.clone();
    }
    result(record.clone())
}

async fn remove(State(z): State<Zones>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    if let Err(refused) = allowed(&headers) {
        return refused;
    }
    z.records.lock().expect("lock").retain(|r| r["id"] != *id);
    result(json!({"id": id}))
}

// --- The certificate authority ---------------------------------------------------

#[derive(Clone)]
struct Authority {
    url: String,
    zones: Zones,
    issuer: Arc<rcgen::Issuer<'static, rcgen::KeyPair>>,
    order: Arc<Mutex<Order>>,
}

#[derive(Default)]
struct Order {
    thumbprint: String,
    host: String,
    status: &'static str,
    chain: String,
}

/// TLS connections for `axum::serve`: ACME is only spoken over HTTPS.
struct Tls(TcpListener, tokio_rustls::TlsAcceptor);

impl axum::serve::Listener for Tls {
    type Io = tokio_rustls::server::TlsStream<TcpStream>;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (stream, peer) = self.0.accept().await.expect("accept");
            if let Ok(tls) = self.1.accept(stream).await {
                return (tls, peer);
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.0.local_addr()
    }
}

/// The payload of a signed request, and its header.
fn opened(body: &Value) -> (Value, Value) {
    let part = |name: &str| {
        let raw = BASE64_URL_SAFE_NO_PAD
            .decode(body[name].as_str().expect("part"))
            .expect("base64");
        serde_json::from_slice(&raw).unwrap_or(Value::Null)
    };
    (part("payload"), part("protected"))
}

impl Authority {
    /// Starts it; returns it with the PEM of its TLS certificate.
    async fn start(zones: &Zones) -> (Self, String) {
        use tokio_rustls::rustls;
        let web = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).expect("web");
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(web.signing_key.serialize_der());
        let provider = Arc::new(ferropost_api::certs::crypto_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(vec![web.cert.der().clone()], key.into())
            .expect("TLS");
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listen");
        let port = listener.local_addr().expect("address").port();

        let mut ca = rcgen::CertificateParams::new(Vec::new()).expect("CA");
        ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        let authority = Self {
            url: format!("https://localhost:{port}"),
            zones: zones.clone(),
            issuer: Arc::new(rcgen::Issuer::new(
                ca,
                rcgen::KeyPair::generate().expect("key"),
            )),
            order: Arc::default(),
        };
        let app = axum::Router::new()
            .route("/directory", get(directory))
            .route("/nonce", get(StatusCode::OK))
            .route("/{what}", on_post(acme))
            .layer(axum::middleware::map_response(
                async |mut response: Response| {
                    let nonce = "nonce".parse().expect("header");
                    response.headers_mut().insert("replay-nonce", nonce);
                    response
                },
            ))
            .with_state(authority.clone());
        let tls = Tls(listener, Arc::new(config).into());
        tokio::spawn(async move { axum::serve(tls, app).await });
        (authority, web.cert.pem())
    }

    fn order_body(&self, order: &Order) -> Value {
        let mut body = json!({
            "status": order.status,
            "authorizations": [format!("{}/authz", self.url)],
            "finalize": format!("{}/finalize", self.url),
        });
        if order.status == "valid" {
            body["certificate"] = json!(format!("{}/certificate", self.url));
        }
        body
    }
}

async fn directory(State(a): State<Authority>) -> Json<Value> {
    let url = &a.url;
    Json(json!({
        "newNonce": format!("{url}/nonce"),
        "newAccount": format!("{url}/account"),
        "newOrder": format!("{url}/new-order"),
    }))
}

async fn acme(
    State(a): State<Authority>,
    Path(what): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let (payload, header) = opened(&body);
    let url = &a.url;
    let mut order = a.order.lock().expect("lock");
    let challenge = |status: &str, kind: &str| {
        json!({"type": kind, "status": status, "token": format!("token-{kind}"),
               "url": format!("{url}/challenge-{kind}")})
    };
    match what.as_str() {
        "account" => {
            let jwk = &header["jwk"];
            let canonical = format!(
                r#"{{"crv":{},"kty":{},"x":{},"y":{}}}"#,
                jwk["crv"], jwk["kty"], jwk["x"], jwk["y"]
            );
            order.thumbprint = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(canonical));
            let place = [("location", format!("{url}/account/1"))];
            (StatusCode::CREATED, place, Json(json!({"status": "valid"}))).into_response()
        }
        "new-order" => {
            order.host = payload["identifiers"][0]["value"]
                .as_str()
                .expect("host")
                .to_owned();
            order.status = "pending";
            let place = [("location", format!("{url}/order"))];
            (StatusCode::CREATED, place, Json(a.order_body(&order))).into_response()
        }
        "authz" => Json(json!({
            "identifier": {"type": "dns", "value": order.host},
            "status": "pending",
            "challenges": [challenge("pending", "http-01"), challenge("pending", "dns-01")],
        }))
        .into_response(),
        "challenge-dns-01" => {
            let key = format!("token-dns-01.{}", order.thumbprint);
            let expected = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(key));
            let name = format!("_acme-challenge.{}", order.host);
            let found = a.zones.at("TXT", &name);
            let answered =
                matches!(found.as_slice(), [one] if one["content"] == format!("\"{expected}\""));
            order.status = if answered { "ready" } else { "invalid" };
            Json(challenge("processing", "dns-01")).into_response()
        }
        "order" => Json(a.order_body(&order)).into_response(),
        "finalize" => {
            let csr = BASE64_URL_SAFE_NO_PAD
                .decode(payload["csr"].as_str().expect("csr"))
                .expect("base64");
            let mut request =
                rcgen::CertificateSigningRequestParams::from_der(&csr.into()).expect("CSR");
            request.params.not_before = rcgen::date_time_ymd(2025, 1, 1);
            request.params.not_after = rcgen::date_time_ymd(2040, 1, 1);
            order.chain = request.signed_by(&a.issuer).expect("sign").pem();
            order.status = "valid";
            Json(a.order_body(&order)).into_response()
        }
        "certificate" => order.chain.clone().into_response(),
        other => panic!("unexpected request: {other}"),
    }
}

// --- The test --------------------------------------------------------------------

#[tokio::test]
async fn cloudflare() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let _ = ferropost_api::certs::crypto_provider().install_default();
    let pg = &h.store.pg;
    let zones = Zones::default();
    let (authority, ca) = Authority::start(&zones).await;
    let ca_file = h.root.path().join("acme-ca.pem");
    std::fs::write(&ca_file, ca).expect("CA");
    std::fs::create_dir_all(h.root.path().join("conf/postfix/conf")).expect("postfix");
    let ssl_dir = h.root.path().join("ssl");
    let app = h.app(&[
        ("FERROPOST_SSL_DIR", ssl_dir.to_str().expect("path")),
        ("FERROPOST_CLOUDFLARE_API", &zones.start().await),
        (
            "FERROPOST_ACME_DIRECTORY",
            &format!("{}/directory", authority.url),
        ),
        ("FERROPOST_ACME_CA", ca_file.to_str().expect("path")),
    ]);
    for (domain, host) in [
        ("example.test", "mail.example.test"),
        ("other.test", "mail.other.test"),
    ] {
        sqlx::query(
            "INSERT INTO domain (domain, a_record, create_time, active) VALUES ($1, $2, 1, 1)",
        )
        .bind(domain)
        .bind(host)
        .execute(pg)
        .await
        .expect("domain");
    }
    let auth = &bearer(&token(1, "access_token", "admin-cf"));
    let read = async |uri: &str| {
        call(&app, uri, &[("authorization", auth)], false)
            .await
            .body
    };

    // --- Connecting: the token is checked, and never shown ----------------------------
    let body = read("/api/settings/cloudflare").await;
    assert_eq!(
        body["data"],
        json!({"connected": false, "zones": [], "error": ""})
    );
    let body = read("/api/domains/cloudflare?domain=example.test").await;
    assert_eq!(
        body["data"],
        json!({"connected": false, "zone": null, "steps": []})
    );
    let connect = "/api/settings/cloudflare/connect";
    let r = post(&app, connect, auth, json!({"token": "short"})).await;
    assert_eq!(r.body["msg"], "This is not a Cloudflare API token");
    let wrong = TOKEN.replace("cf-", "xx-");
    let r = post(&app, connect, auth, json!({"token": wrong})).await;
    assert_eq!(r.body["msg"], "Cloudflare: Invalid access token");
    let body = read("/api/settings/cloudflare").await;
    assert_eq!(
        body["data"]["connected"], false,
        "a refused token is not kept"
    );
    let r = post(&app, connect, auth, json!({"token": format!(" {TOKEN} ")})).await;
    assert_eq!(r.body["success"], true, "{}", r.body);
    let body = read("/api/settings/cloudflare").await;
    assert_eq!(
        body["data"],
        json!({"connected": true, "error": "",
               "zones": [{"name": "example.test", "status": "active"}]})
    );

    // --- The plan: other services keep working ----------------------------------------
    zones.put(json!({"id": "a", "type": "A", "name": "mail.example.test",
                     "content": "198.51.100.1", "proxied": true}));
    zones.put(json!({"id": "mx", "type": "MX", "name": "example.test",
                     "content": "mx.elsewhere.test", "priority": 1}));
    zones.put(json!({"id": "spf", "type": "TXT", "name": "example.test",
                     "content": "\"v=spf1 include:_spf.elsewhere.test ~all\""}));
    zones.put(json!({"id": "site", "type": "TXT", "name": "example.test",
                     "content": "\"site-verification=1\""}));
    ferropost_api::dkim::ensure_keys(&h.state(&[]), "example.test")
        .await
        .expect("keys");
    let body = read("/api/domains/cloudflare?domain=example.test").await;
    let steps = body["data"]["steps"].as_array().expect("steps");
    let short: Vec<_> = steps
        .iter()
        .map(|s| {
            (
                s["record"].as_str().expect("record"),
                s["action"].as_str().expect("action"),
            )
        })
        .collect();
    assert_eq!(
        short,
        [
            ("a", "change"),
            ("mx", "manual"),
            ("spf", "change"),
            ("dkim", "add"),
            ("dmarc", "add")
        ]
    );
    assert_eq!(steps[1]["reason"], "other_mail");
    assert_eq!(steps[1]["current"], json!(["mx.elsewhere.test"]));
    assert_eq!(zones.all().len(), 4, "showing the plan changes nothing");

    let body = read("/api/domains/cloudflare?domain=other.test").await;
    assert_eq!(
        body["data"],
        json!({"connected": true, "zone": null, "steps": []})
    );
    let apply = "/api/domains/cloudflare/apply";
    let r = post(&app, apply, auth, json!({"domain": "other.test"})).await;
    assert_eq!(
        r.body["msg"],
        "The connected Cloudflare account does not hold the domain other.test"
    );
    let r = post(&app, apply, auth, json!({"domain": "unknown.test"})).await;
    assert_eq!(r.body["msg"], "domain unknown.test does not exist");

    // --- Carrying it out: one refused record does not stop the others -------------------
    let r = post(&app, apply, auth, json!({"domain": "example.test"})).await;
    assert_eq!(r.body["success"], true, "{}", r.body);
    let outcomes = r.body["data"].as_array().expect("outcomes");
    assert_eq!(outcomes[4]["error"], "Cloudflare: DNS record is refused");
    assert!(outcomes[..4].iter().all(|o| o["error"].is_null()));
    let a = zones.at("A", "mail.example.test");
    assert_eq!((a.len(), &a[0]["proxied"]), (1, &json!(false)));
    let mx = zones.at("MX", "example.test");
    assert_eq!(
        (mx.len(), &mx[0]["content"]),
        (1, &json!("mx.elsewhere.test"))
    );
    let texts: Vec<_> = zones
        .at("TXT", "example.test")
        .iter()
        .map(|r| r["content"].clone())
        .collect();
    assert_eq!(
        texts,
        [
            "\"v=spf1 include:_spf.elsewhere.test +ip4:198.51.100.1 ~all\"",
            "\"site-verification=1\""
        ]
    );
    let dkim = zones.at("TXT", "default._domainkey.example.test");
    let key = dkim[0]["content"].as_str().expect("key");
    assert!(key.starts_with("\"v=DKIM1; k=rsa; p="), "{key}");
    assert!(key.contains("\" \""), "a long key is split: {key}");

    let body = read("/api/domains/cloudflare?domain=example.test").await;
    let left: Vec<_> = body["data"]["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .map(|s| s["record"].clone())
        .collect();
    assert_eq!(left, ["mx", "dmarc"], "what is there is not added twice");

    // --- A certificate without port 80 ---------------------------------------------------
    let r = post(
        &app,
        "/api/ssl/apply_cert",
        auth,
        json!({"domain": "example.test"}),
    )
    .await;
    assert_eq!(r.body["success"], true, "{}", r.body);
    let host_dir = ssl_dir.join("mail.example.test");
    let chain = std::fs::read_to_string(host_dir.join("fullchain.pem")).expect("chain");
    assert_eq!(
        chain.trim(),
        authority.order.lock().expect("lock").chain.trim()
    );
    let challenge = "_acme-challenge.mail.example.test";
    let added = zones.added.lock().expect("lock").clone();
    assert!(added.iter().any(|r| r["name"] == challenge));
    assert!(zones.at("TXT", challenge).is_empty(), "cleaned up");

    // --- Another DNS provider: the address is needed as before ------------------------------
    let r = post(
        &app,
        "/api/ssl/apply_cert",
        auth,
        json!({"domain": "other.test"}),
    )
    .await;
    assert_eq!(
        r.body["msg"],
        "A Record does not exist, please check DNS Settings: mail.other.test"
    );

    // --- Kept to itself ------------------------------------------------------------------
    let logged: String = sqlx::query_scalar(
        "SELECT string_agg(log || ' ' || coalesce(ext_info, ''), ' ') FROM bm_operation_logs",
    )
    .fetch_one(pg)
    .await
    .unwrap_or_default();
    assert!(!logged.contains(TOKEN));
    let r = post(&app, "/api/settings/cloudflare/disconnect", auth, json!({})).await;
    assert_eq!(r.body["success"], true);
    let body = read("/api/settings/cloudflare").await;
    assert_eq!(body["data"]["connected"], false);
}
