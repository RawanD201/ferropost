//! Roundcube at `/roundcube/`: its PHP scripts through PHP-FPM's FastCGI
//! socket, its other files from the shared `webmail-data` folder.
//!
//! Only `public_html/index.php` runs, and only `plugins`, `program` and
//! `skins` are served, without scripts, hidden files and README/composer
//! files; PHP sees the visitor's address, which
//! Roundcube's per-address protections need, and this server's port; a
//! `Proxy` request header is dropped (httpoxy); the response streams
//! instead of being buffered whole.

use std::io;
use std::sync::LazyLock;
use std::time::Duration;

use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;
use tokio::sync::{Semaphore, mpsc};

use crate::conn::client_key;
use crate::fastcgi::{self, END_REQUEST, STDERR, STDOUT};
use crate::login_guard::{self, Places};
use crate::state::AppState;
use crate::static_files::{self, Caching};
use crate::{ClientIp, ConnInfo};

/// Largest request body passed to PHP (attachments).
const MAX_BODY: usize = 64 * 1024 * 1024;
/// Bodies up to this size are read before PHP is contacted, so slow senders
/// do not occupy its workers.
const SMALL_BODY: usize = 1024 * 1024;
/// Larger ones stream to PHP, only this many at a time: slow uploads can
/// hold up other uploads, never the rest of the webmail.
static UPLOADS: Semaphore = Semaphore::const_new(10);
/// Requests of one client whose body is being read, and how long the first
/// part (all of a small one) may take: it is held in memory.
static BODIES: LazyLock<Places> = LazyLock::new(|| Places::new(32));
const BODY_TIME: Duration = Duration::from_secs(180);
/// Passwords of one client being checked at once. A wrong one counts only
/// after the check, so many at once would all pass a block still to come.
static SIGN_INS: LazyLock<Places> = LazyLock::new(|| Places::new(5));
/// How long a request waits for its place.
const PLACE_WAIT: Duration = Duration::from_secs(15);
/// What the `ferropost_login` plugin (`conf/webmail/plugins`) answers a failed
/// sign-in with: `failed <hash of name and password>`, or `unchecked` when
/// the password was not looked at.
const LOGIN_HEADER: &str = "x-ferropost-login";
const CONNECT: Duration = Duration::from_secs(5);
const READ: Duration = Duration::from_secs(300);

/// The file below Roundcube's folder that a path without a script names:
/// only from the folders with public files, never a script or a note about
/// the software. Roundcube addresses them as `static.php/<file>`; they are
/// read here instead of through PHP.
fn public_file(rel: &str) -> Option<&str> {
    let rel = rel.strip_prefix("static.php/").unwrap_or(rel);
    let (folder, _) = rel.split_once('/')?;
    let name = rel.rsplit('/').next().unwrap_or_default();
    let public = ["plugins", "program", "skins"].contains(&folder)
        && !rel.split('/').any(|s| s.starts_with('.'))
        && !name.to_ascii_lowercase().ends_with(".php")
        && ![
            "README",
            "INSTALL",
            "LICENSE",
            "CHANGELOG",
            "UPGRADING",
            "SECURITY",
            "composer.",
        ]
        .iter()
        .any(|p| name.starts_with(p));
    public.then_some(rel)
}

/// `/roundcube` and everything below it.
pub async fn handle(State(state): State<AppState>, req: Request) -> Response {
    let path = req.uri().path();
    let rel = path
        .strip_prefix("/roundcube")
        .unwrap_or_default()
        .trim_start_matches('/')
        .to_owned();
    let rel = if rel.is_empty() {
        "index.php".to_owned()
    } else {
        rel
    };
    if static_files::relative(&format!("/{rel}")).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if rel == "index.php" {
        return php(&state, req).await;
    }
    let Some(file) = public_file(&rel) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = state.config.webmail_root.join(file);
    match static_files::file(&file, req.method(), req.headers(), Caching::Revalidate).await {
        Some(response) => response,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn parameters(state: &AppState, req: &Request) -> Vec<(String, String)> {
    let tls = req.extensions().get::<ConnInfo>().is_some_and(|c| c.tls);
    let client = req
        .extensions()
        .get::<ClientIp>()
        .map(|c| c.0.to_string())
        .unwrap_or_default();
    // HTTP/2 names the host in the URI, not in a header.
    let host = crate::edge::request_host(req).unwrap_or_default();
    let server_name = host
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
        .map_or(host.as_str(), |(name, _)| name);
    let script_root = state.config.webmail_script_root.trim_end_matches('/');
    let query = req.uri().query().unwrap_or_default();
    let request_uri = format!(
        "{}{}",
        state.config.web_base_path(),
        req.uri().path_and_query().map_or("/", |p| p.as_str())
    );
    let port = if tls {
        state.config.https_port
    } else {
        state.config.http_port
    };
    let header_value = |name: header::HeaderName| {
        req.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    let mut params: Vec<(String, String)> = [
        (
            "SCRIPT_FILENAME",
            format!("{script_root}/public_html/index.php"),
        ),
        ("SCRIPT_NAME", "/index.php".to_owned()),
        ("DOCUMENT_ROOT", format!("{script_root}/public_html")),
        ("REQUEST_METHOD", req.method().to_string()),
        ("REQUEST_URI", request_uri),
        ("QUERY_STRING", query.to_owned()),
        ("CONTENT_TYPE", header_value(header::CONTENT_TYPE)),
        ("CONTENT_LENGTH", header_value(header::CONTENT_LENGTH)),
        ("REMOTE_ADDR", client),
        ("SERVER_NAME", server_name.to_owned()),
        ("SERVER_PORT", port.to_string()),
        ("SERVER_PROTOCOL", "HTTP/1.1".to_owned()),
        ("HTTPS", if tls { "on" } else { "off" }.to_owned()),
        ("REQUEST_TIME", chrono::Utc::now().timestamp().to_string()),
        ("GATEWAY_INTERFACE", "CGI/1.1".to_owned()),
        ("SERVER_SOFTWARE", "ferropost".to_owned()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    for (name, value) in req.headers() {
        if [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::HOST].contains(name)
            || name.as_str() == "proxy"
        {
            continue;
        }
        let Ok(value) = value.to_str() else {
            continue;
        };
        let key = format!(
            "HTTP_{}",
            name.as_str().to_ascii_uppercase().replace('-', "_")
        );
        // A repeated header becomes one value (RFC 3875). Browsers send each
        // cookie as a header of its own over HTTP/2 (RFC 9113 8.2.3).
        match params.iter_mut().find(|(k, _)| *k == key) {
            Some((_, joined)) => {
                joined.push_str(if *name == header::COOKIE { "; " } else { ", " });
                joined.push_str(value);
            }
            None => params.push((key, value.to_owned())),
        }
    }
    if !host.is_empty() {
        params.push(("HTTP_HOST".to_owned(), host));
    }
    params
}

/// The form field a PHP script sees under `name`.
fn php_name(name: &str) -> String {
    name.trim_start_matches(' ').replace([' ', '.', '['], "_")
}

/// The kind of form the login page sends.
fn is_plain_form(content_type: &str) -> bool {
    content_type.starts_with("application/x-www-form-urlencoded")
}

/// Whether a form may hold a password to sign in with. An uploaded form is
/// not looked into, nor one with more than the part read here; blocked
/// clients cannot send any.
fn may_sign_in(content_type: &str, body: &[u8]) -> bool {
    !is_plain_form(content_type)
        || body.len() > SMALL_BODY
        || url::form_urlencoded::parse(body).any(|(name, _)| php_name(&name).starts_with("_pass"))
}

/// The name and password in a sign-in form.
fn login_of(body: &[u8]) -> (String, String) {
    // Of a repeated field, PHP takes the last one.
    let field = |wanted: &str| {
        url::form_urlencoded::parse(body)
            .filter(|(name, _)| php_name(name) == wanted)
            .last()
            .map(|(_, value)| value.into_owned())
    };
    match (field("_user"), field("_pass")) {
        (Some(user), Some(pass)) => (user, pass),
        // Sent in another form: each body is an attempt of its own.
        _ => (String::new(), String::from_utf8_lossy(body).into_owned()),
    }
}

/// The wrong password in Roundcube's answer, if there is one: what the
/// plugin reports, else `sent` when the login page came back with a 401.
fn wrong_password(head: &fastcgi::CgiHead, sent: String) -> Option<String> {
    match head.headers.iter().find(|(name, _)| name == LOGIN_HEADER) {
        Some((_, report)) => {
            let report = report.to_str().unwrap_or_default();
            report.strip_prefix("failed ").map(str::to_owned)
        }
        None => (head.status == StatusCode::UNAUTHORIZED).then_some(sent),
    }
}

fn bad_gateway(err: &dyn std::fmt::Display) -> Response {
    tracing::warn!(error = %err, "webmail (PHP-FPM) unavailable");
    (StatusCode::BAD_GATEWAY, "Webmail is unavailable").into_response()
}

async fn php(state: &AppState, req: Request) -> Response {
    let params = parameters(state, &req);
    let client = req.extensions().get::<ClientIp>().copied();
    let post = req.method() == Method::POST;
    let content_type = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let ip = client.map(|c| c.0);
    // An address many people share is not limited.
    let limited = ip
        .filter(|ip| login_guard::is_counted(state, *ip))
        .map(client_key);
    let body_place = match &limited {
        Some(client) if !req.body().is_end_stream() => {
            match BODIES.take(client.clone(), PLACE_WAIT).await {
                Some(place) => Some(place),
                None => return StatusCode::TOO_MANY_REQUESTS.into_response(),
            }
        }
        _ => None,
    };
    let mut body = req.into_body().into_data_stream();
    let read = async {
        let mut start: Vec<u8> = Vec::new();
        while start.len() <= SMALL_BODY {
            match body.next().await {
                Some(Ok(chunk)) => start.extend_from_slice(&chunk),
                Some(Err(_)) => return None,
                None => break,
            }
        }
        Some(start)
    };
    let start = match tokio::time::timeout(BODY_TIME, read).await {
        Ok(Some(start)) => start,
        Ok(None) => return StatusCode::BAD_REQUEST.into_response(),
        Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
    };
    let sign_in = post && may_sign_in(&content_type, &start);
    // Held until a wrong password is counted. Uploads need none: the plugin
    // refuses to sign in with them.
    let _sign_in_place = match limited {
        Some(client) if sign_in && is_plain_form(&content_type) => {
            match SIGN_INS.take(client, PLACE_WAIT).await {
                Some(place) => Some(place),
                None => return StatusCode::TOO_MANY_REQUESTS.into_response(),
            }
        }
        _ => None,
    };
    if sign_in
        && let Some(ip) = ip
        && login_guard::blocked(state, ip).await
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many wrong passwords. Try again in an hour.",
        )
            .into_response();
    }
    let (login, mut password) = login_of(&start);
    let upload = if start.len() > SMALL_BODY {
        // The password may be in the part not read here: an attempt of its
        // own, not the same as every other that starts like this.
        password = chrono::Utc::now().timestamp_micros().to_string();
        match tokio::time::timeout(READ, UPLOADS.acquire()).await {
            Ok(Ok(permit)) => Some(permit),
            _ => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    } else {
        None
    };
    let socket = state.config.php_fpm_socket.clone();
    let stream = match tokio::time::timeout(CONNECT, UnixStream::connect(&socket)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(err)) => return bad_gateway(&err),
        Err(_) => return bad_gateway(&"connection timed out"),
    };
    let (mut reader, mut writer) = stream.into_split();
    let mut head = fastcgi::begin_request();
    head.extend(fastcgi::params(&params));
    if let Err(err) = writer.write_all(&head).await {
        return bad_gateway(&err);
    }
    let mut sent = start.len();
    if sent > 0
        && let Err(err) = writer.write_all(&fastcgi::stdin(&start)).await
    {
        return bad_gateway(&err);
    }
    drop(start);
    drop(body_place);
    while let Some(chunk) = if upload.is_some() {
        body.next().await
    } else {
        None
    } {
        let Ok(chunk) = chunk else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        sent += chunk.len();
        if sent > MAX_BODY {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        }
        if let Err(err) = writer.write_all(&fastcgi::stdin(&chunk)).await {
            return bad_gateway(&err);
        }
    }
    if let Err(err) = writer
        .write_all(&fastcgi::record(fastcgi::STDIN, &[]))
        .await
    {
        return bad_gateway(&err);
    }

    drop(upload);

    // The CGI headers first; then the rest of the output streams.
    let mut output = Vec::new();
    let head = loop {
        let record = match tokio::time::timeout(READ, fastcgi::read_record(&mut reader)).await {
            Ok(Ok(Some(record))) => record,
            Ok(Ok(None)) => return bad_gateway(&"PHP-FPM closed the connection"),
            Ok(Err(err)) => return bad_gateway(&err),
            Err(_) => return bad_gateway(&"PHP-FPM took too long"),
        };
        match record.kind {
            STDOUT => {
                output.extend_from_slice(&record.content);
                if let Some(parsed) = fastcgi::split_headers(&output) {
                    break parsed;
                }
            }
            STDERR => tracing::warn!(
                message = %String::from_utf8_lossy(&record.content).chars().take(500).collect::<String>(),
                "webmail PHP error"
            ),
            END_REQUEST => return bad_gateway(&"PHP-FPM sent no headers"),
            _ => {}
        }
    };
    if post
        && let Some(ip) = ip
        && let Some(password) = wrong_password(&head, password)
    {
        login_guard::failed(state, ip, &login, &password).await;
    }
    let first = Bytes::copy_from_slice(&output[head.body_start..]);
    let (tx, mut rx) = mpsc::channel::<io::Result<Bytes>>(32);
    tokio::spawn(async move {
        if !first.is_empty() && tx.send(Ok(first)).await.is_err() {
            return;
        }
        loop {
            match tokio::time::timeout(READ, fastcgi::read_record(&mut reader)).await {
                Ok(Ok(Some(record))) => match record.kind {
                    STDOUT if !record.content.is_empty() => {
                        if tx.send(Ok(Bytes::from(record.content))).await.is_err() {
                            return;
                        }
                    }
                    STDERR => tracing::warn!(
                        message = %String::from_utf8_lossy(&record.content).chars().take(500).collect::<String>(),
                        "webmail PHP error"
                    ),
                    END_REQUEST => return,
                    _ => {}
                },
                // Cut the connection: the visitor must not take this for a
                // complete page or download.
                _ => {
                    let cut = io::Error::from(io::ErrorKind::UnexpectedEof);
                    let _ = tx.send(Err(cut)).await;
                    return;
                }
            }
        }
    });
    let mut response = Response::new(Body::from_stream(futures_util::stream::poll_fn(
        move |cx| rx.poll_recv(cx),
    )));
    *response.status_mut() = head.status;
    for (name, value) in head.headers {
        if name == LOGIN_HEADER {
            continue;
        }
        response.headers_mut().append(name, value);
    }
    if !response.headers().contains_key(header::CONTENT_TYPE) {
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_forms() {
        let form = "application/x-www-form-urlencoded; charset=utf-8";
        for body in [
            "_user=a&_pass=b",
            "%5Fpass=b",
            ".pass=b",
            "+_pass=b",
            "_pass[]=b",
        ] {
            assert!(may_sign_in(form, body.as_bytes()), "{body}");
        }
        assert!(!may_sign_in(form, b"_message=my+_pass=1&_to=x"));
        assert!(may_sign_in("multipart/form-data; boundary=x", b""));
        let padded = format!("_x={}", "a".repeat(SMALL_BODY));
        assert!(may_sign_in(form, padded.as_bytes()), "the rest is unknown");
        assert_eq!(
            login_of(b"_pass=x&_user=a%40b.test&_pass=y"),
            ("a@b.test".to_owned(), "y".to_owned())
        );
        assert_eq!(login_of(b"other").1, "other");
    }

    #[test]
    fn failed_sign_ins() {
        let wrong = |answer: &str| {
            let head = fastcgi::split_headers(answer.as_bytes()).expect("headers");
            wrong_password(&head, "sent".to_owned())
        };
        let reported = "Status: 200 OK\r\nX-Ferropost-Login: failed 0a1b\r\n\r\n";
        assert_eq!(wrong(reported).as_deref(), Some("0a1b"));
        let unchecked = "Status: 401 Unauthorized\r\nX-Ferropost-Login: unchecked\r\n\r\n";
        assert_eq!(wrong(unchecked), None);
        let page = "Status: 401 Unauthorized\r\nA: b\r\n\r\n";
        assert_eq!(wrong(page).as_deref(), Some("sent"), "without the plugin");
        assert_eq!(wrong("Status: 200 OK\r\nA: b\r\n\r\n"), None);
    }

    #[test]
    fn public_files() {
        for path in [
            "config/config.inc.php",
            "logs/errors.log",
            "temp/x",
            "installer/index.php",
            "installer.php",
            "static.php",
            "static.php/config/config.inc.php",
            "static.php/plugins/password/config.inc.php",
            "static.php/static.php/skins/x.css",
            ".htaccess",
            "plugins/x/.git/config",
            "plugins/x/composer.json",
            "plugins/x/x.php",
            "program/include/iniset.php",
            "public_html/index.php",
            "vendor/bin/rst2html5",
            "composer.json",
            "README.md",
            "SECURITY.md",
        ] {
            assert_eq!(public_file(path), None, "{path}");
        }
        for path in [
            "skins/elastic/styles.css",
            "program/js/app.js",
            "plugins/x/x.js",
        ] {
            assert_eq!(public_file(path), Some(path));
            assert_eq!(public_file(&format!("static.php/{path}")), Some(path));
        }
    }
}
