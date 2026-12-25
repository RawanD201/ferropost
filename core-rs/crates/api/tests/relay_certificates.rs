//! A relay gets its password only after it proved its name, unless any
//! certificate was allowed. The relays are servers this test runs.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::{TlsAcceptor, rustls};

/// The commands a server was sent.
type Seen = Arc<Mutex<Vec<String>>>;

/// Answers until the client leaves or asks for encryption.
async fn talk<S>(io: &mut S, seen: &Seen, starttls: bool) -> bool
where
    S: AsyncBufRead + AsyncWrite + Unpin,
{
    let mut line = String::new();
    while io.read_line(&mut line).await.is_ok_and(|n| n > 0) {
        let command = line.trim_end().to_owned();
        line.clear();
        seen.lock().expect("lock").push(command.clone());
        let answer = match command.split(' ').next().unwrap_or_default() {
            "EHLO" if starttls => "250-relay\r\n250-STARTTLS\r\n250 AUTH PLAIN\r\n",
            "EHLO" => "250-relay\r\n250 AUTH PLAIN\r\n",
            "STARTTLS" => "220 go ahead\r\n",
            "AUTH" => "235 welcome\r\n",
            _ => "221 bye\r\n",
        };
        if io.write_all(answer.as_bytes()).await.is_err() || io.flush().await.is_err() {
            return false;
        }
        if command == "STARTTLS" {
            return true;
        }
    }
    false
}

/// A relay with a certificate nobody signed, or without encryption.
async fn serve(encrypted: bool) -> (u16, Seen) {
    let key = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).expect("cert");
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        ferropost_api::certs::crypto_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("versions")
    .with_no_client_auth()
    .with_single_cert(
        vec![key.cert.der().clone()],
        rustls::pki_types::PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
    )
    .expect("config");
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let seen = Seen::default();
    let commands = seen.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, seen) = (acceptor.clone(), commands.clone());
            tokio::spawn(async move {
                let mut plain = BufReader::new(tcp);
                let _ = plain.write_all(b"220 relay ESMTP\r\n").await;
                if talk(&mut plain, &seen, encrypted).await
                    && let Ok(tls) = acceptor.accept(plain.into_inner()).await
                {
                    talk(&mut BufReader::new(tls), &seen, false).await;
                }
            });
        }
    });
    (port, seen)
}

/// Whether the server was given a password; forgets what it was sent.
fn got_password(seen: &Seen) -> bool {
    let commands = std::mem::take(&mut *seen.lock().expect("lock"));
    assert!(!commands.is_empty(), "the server was asked");
    commands.iter().any(|c| c.starts_with("AUTH"))
}

#[tokio::test]
async fn passwords_go_to_a_server_that_proves_its_name() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    let app = ferropost_api::app(h.state(&[]));
    let admin = bearer(&token(1, "access_token", "admin-relay"));
    let test = |host: &str, port: u16, extra: Value| {
        let (app, admin) = (app.clone(), admin.clone());
        let mut body = json!({"relay_host": host, "relay_port": port,
                              "auth_user": "ann", "auth_password": "secret"});
        for (k, v) in extra.as_object().expect("object") {
            body[k] = v.clone();
        }
        async move {
            post(&app, "/api/relay/test_connection", &admin, body)
                .await
                .body
        }
    };
    let (port, seen) = serve(true).await;

    let r = test("localhost", port, json!({})).await;
    assert_eq!(r["msg"], ferropost_sender::smtp::UNVERIFIED, "{r}");
    assert!(!got_password(&seen));

    let r = test("localhost", port, json!({"skip_tls_verify": 1})).await;
    assert_eq!(r["data"]["tls_status"], "STARTTLS", "{r}");
    assert!(got_password(&seen));

    // Without a password a relay is a mail server like any other.
    let r = test(
        "localhost",
        port,
        json!({"auth_user": "", "auth_password": ""}),
    )
    .await;
    assert_eq!(r["code"], 0, "{r}");
    assert!(!got_password(&seen));

    let r = test("127.0.0.1", port, json!({})).await;
    assert_eq!(r["msg"], ferropost_domain::relay::NO_NAME, "{r}");
    assert!(seen.lock().expect("lock").is_empty(), "not even asked");

    let (plain, seen) = serve(false).await;
    let r = test("localhost", plain, json!({})).await;
    assert_eq!(r["msg"], ferropost_sender::smtp::UNENCRYPTED, "{r}");
    assert!(!got_password(&seen));

    // --- Saving --------------------------------------------------------------------
    sqlx::query("INSERT INTO domain (domain, create_time, active) VALUES ('example.test', 1, 1)")
        .execute(pg)
        .await
        .expect("domain");
    let mut relay = json!({
        "rtype": "custom", "smtp_name": "Own", "sender_domains": ["example.test"],
        "relay_host": "192.0.2.1", "relay_port": 587, "auth_user": "ann",
        "auth_password": "secret", "active": 0,
    });
    let r = post(&app, "/api/relay/add", &admin, relay.clone()).await;
    assert_eq!(r.body["msg"], ferropost_domain::relay::NO_NAME);

    // --- Relays from before the check --------------------------------------------------
    for host in [
        "192.0.2.1",
        "2001:db8::1",
        "smtp.example.com",
        "10.example.com",
    ] {
        sqlx::query(
            "INSERT INTO bm_relay_config (relay_host, relay_port, auth_user, auth_password)
             VALUES ($1, '587', 'ann', '')",
        )
        .bind(host)
        .execute(pg)
        .await
        .expect("relay");
    }
    sqlx::raw_sql(include_str!(
        "../../store/migrations/0016_relay_certificates.sql"
    ))
    .execute(pg)
    .await
    .expect("migration");
    let any: Vec<String> = sqlx::query_scalar(
        "SELECT relay_host FROM bm_relay_config WHERE skip_tls_verify = 1 ORDER BY id",
    )
    .fetch_all(pg)
    .await
    .expect("relays");
    assert_eq!(any, ["192.0.2.1", "2001:db8::1"], "as before, only these");
    let id: i64 = sqlx::query_scalar("SELECT min(id) FROM bm_relay_config")
        .fetch_one(pg)
        .await
        .expect("id");
    relay["id"] = json!(id);
    relay["skip_tls_verify"] = json!(0);
    let r = post(&app, "/api/relay/edit", &admin, relay).await;
    assert_eq!(r.body["msg"], ferropost_domain::relay::NO_NAME);
}
