//! A request to Roundcube's script and its answer, through PHP-FPM.
//!
//! PHP sees the visitor's address, which Roundcube's per-address protections
//! need, and this server's port; the response streams instead of being
//! buffered whole.

use std::io;
use std::sync::LazyLock;
use std::time::Duration;

use axum::body::{Body, BodyDataStream, Bytes, HttpBody};
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ferropost_domain::clock;
use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, SemaphorePermit, mpsc};

use super::sign_in::{LOGIN_HEADER, is_plain_form, login_of, may_sign_in, wrong_password};
use crate::conn::client_key;
use crate::fastcgi::{self, CgiHead, END_REQUEST, STDERR, STDOUT};
use crate::login_guard::{self, Places};
use crate::state::AppState;
use crate::{ClientIp, ConnInfo};

/// Largest request body passed to PHP (attachments).
const MAX_BODY: usize = 64 * 1024 * 1024;
/// Bodies up to this size are read before PHP is contacted, so slow senders
/// do not occupy its workers.
pub(super) const SMALL_BODY: usize = 1024 * 1024;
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
const CONNECT: Duration = Duration::from_secs(5);
const READ: Duration = Duration::from_secs(300);

/// Why a request has no answer from Roundcube.
enum Refusal {
    Status(StatusCode),
    /// Too many wrong passwords from this client.
    Blocked,
    /// PHP-FPM does not answer.
    Unavailable(String),
}

impl Refusal {
    fn unavailable(err: impl std::fmt::Display) -> Self {
        Self::Unavailable(err.to_string())
    }
}

impl From<StatusCode> for Refusal {
    fn from(status: StatusCode) -> Self {
        Self::Status(status)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        match self {
            Self::Status(status) => status.into_response(),
            Self::Blocked => (
                StatusCode::TOO_MANY_REQUESTS,
                "Too many wrong passwords. Try again in an hour.",
            )
                .into_response(),
            Self::Unavailable(error) => {
                tracing::warn!(%error, "webmail (PHP-FPM) unavailable");
                (StatusCode::BAD_GATEWAY, "Webmail is unavailable").into_response()
            }
        }
    }
}

/// Runs `index.php` for a request.
pub(super) async fn run(state: &AppState, req: Request) -> Response {
    answer(state, req)
        .await
        .unwrap_or_else(IntoResponse::into_response)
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
        ("REQUEST_TIME", clock::now().to_string()),
        ("GATEWAY_INTERFACE", "CGI/1.1".to_owned()),
        ("SERVER_SOFTWARE", "ferropost".to_owned()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    add_headers(&mut params, req.headers());
    if !host.is_empty() {
        params.push(("HTTP_HOST".to_owned(), host));
    }
    params
}

/// The request's headers as `HTTP_*`, without those that have a parameter of
/// their own, and without `Proxy` (httpoxy).
fn add_headers(params: &mut Vec<(String, String)>, headers: &HeaderMap) {
    for (name, value) in headers {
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
}

async fn place(places: &Places, client: &str) -> Result<OwnedSemaphorePermit, Refusal> {
    places
        .take(client.to_owned(), PLACE_WAIT)
        .await
        .ok_or(Refusal::Status(StatusCode::TOO_MANY_REQUESTS))
}

/// Reads all of a small body, and of a larger one a little more than
/// [`SMALL_BODY`].
async fn read_start(body: &mut BodyDataStream) -> Result<Vec<u8>, Refusal> {
    let read = async {
        let mut start: Vec<u8> = Vec::new();
        while start.len() <= SMALL_BODY {
            match body.next().await {
                Some(Ok(chunk)) => start.extend_from_slice(&chunk),
                Some(Err(_)) => return Err(StatusCode::BAD_REQUEST.into()),
                None => break,
            }
        }
        Ok(start)
    };
    tokio::time::timeout(BODY_TIME, read)
        .await
        .unwrap_or(Err(StatusCode::REQUEST_TIMEOUT.into()))
}

async fn upload_place() -> Result<SemaphorePermit<'static>, Refusal> {
    match tokio::time::timeout(READ, UPLOADS.acquire()).await {
        Ok(Ok(permit)) => Ok(permit),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE.into()),
    }
}

async fn answer(state: &AppState, req: Request) -> Result<Response, Refusal> {
    let params = parameters(state, &req);
    let ip = req.extensions().get::<ClientIp>().map(|c| c.0);
    let post = req.method() == Method::POST;
    let content_type = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    // An address many people share is not limited.
    let limited = ip
        .filter(|ip| login_guard::is_counted(state, *ip))
        .map(client_key);
    let body_place = match &limited {
        Some(client) if !req.body().is_end_stream() => Some(place(&BODIES, client).await?),
        _ => None,
    };
    let mut body = req.into_body().into_data_stream();
    let start = read_start(&mut body).await?;
    let sign_in = post && may_sign_in(&content_type, &start);
    // Held until a wrong password is counted. Uploads need none: the plugin
    // refuses to sign in with them.
    let _sign_in_place = match &limited {
        Some(client) if sign_in && is_plain_form(&content_type) => {
            Some(place(&SIGN_INS, client).await?)
        }
        _ => None,
    };
    if sign_in
        && let Some(ip) = ip
        && login_guard::blocked(state, ip).await
    {
        return Err(Refusal::Blocked);
    }
    let (login, mut password) = login_of(&start);
    let mut rest = None;
    if start.len() > SMALL_BODY {
        // The password may be in the part not read here: an attempt of its
        // own, not the same as every other that starts like this.
        password = clock::now_micros().to_string();
        rest = Some((body, upload_place().await?));
    }

    let (mut reader, mut writer) = connect(state).await?;
    let mut head = fastcgi::begin_request();
    head.extend(fastcgi::params(&params));
    send(&mut writer, &head).await?;
    let sent = start.len();
    send(&mut writer, &fastcgi::stdin(&start)).await?;
    drop(start);
    drop(body_place);
    if let Some((body, _upload)) = rest {
        send_rest(&mut writer, body, sent).await?;
    }
    send(&mut writer, &fastcgi::record(fastcgi::STDIN, &[])).await?;

    let (head, first) = read_head(&mut reader).await?;
    if post
        && let Some(ip) = ip
        && let Some(password) = wrong_password(&head, password)
    {
        login_guard::failed(state, ip, &login, &password).await;
    }
    Ok(response(head, stream(reader, first)))
}

async fn connect(state: &AppState) -> Result<(OwnedReadHalf, OwnedWriteHalf), Refusal> {
    let socket = UnixStream::connect(&state.config.php_fpm_socket);
    match tokio::time::timeout(CONNECT, socket).await {
        Ok(Ok(stream)) => Ok(stream.into_split()),
        Ok(Err(err)) => Err(Refusal::unavailable(err)),
        Err(_) => Err(Refusal::unavailable("connection timed out")),
    }
}

async fn send(writer: &mut OwnedWriteHalf, bytes: &[u8]) -> Result<(), Refusal> {
    writer.write_all(bytes).await.map_err(Refusal::unavailable)
}

/// Passes on the rest of an upload; `sent` bytes went before.
async fn send_rest(
    writer: &mut OwnedWriteHalf,
    mut body: BodyDataStream,
    mut sent: usize,
) -> Result<(), Refusal> {
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|_| StatusCode::BAD_REQUEST)?;
        sent += chunk.len();
        if sent > MAX_BODY {
            return Err(StatusCode::PAYLOAD_TOO_LARGE.into());
        }
        send(writer, &fastcgi::stdin(&chunk)).await?;
    }
    Ok(())
}

fn log_php_error(message: &[u8]) {
    let message: String = String::from_utf8_lossy(message).chars().take(500).collect();
    tracing::warn!(%message, "webmail PHP error");
}

/// The CGI headers, and the output that came with them.
async fn read_head(reader: &mut OwnedReadHalf) -> Result<(CgiHead, Bytes), Refusal> {
    let mut output = Vec::new();
    loop {
        let record = match tokio::time::timeout(READ, fastcgi::read_record(reader)).await {
            Ok(Ok(Some(record))) => record,
            Ok(Ok(None)) => return Err(Refusal::unavailable("PHP-FPM closed the connection")),
            Ok(Err(err)) => return Err(Refusal::unavailable(err)),
            Err(_) => return Err(Refusal::unavailable("PHP-FPM took too long")),
        };
        match record.kind {
            STDOUT => {
                output.extend_from_slice(&record.content);
                if let Some(head) = fastcgi::split_headers(&output) {
                    let first = Bytes::copy_from_slice(&output[head.body_start..]);
                    return Ok((head, first));
                }
            }
            STDERR => log_php_error(&record.content),
            END_REQUEST => return Err(Refusal::unavailable("PHP-FPM sent no headers")),
            _ => {}
        }
    }
}

/// The body: `first`, then the output as it comes.
fn stream(mut reader: OwnedReadHalf, first: Bytes) -> Body {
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
                    STDERR => log_php_error(&record.content),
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
    Body::from_stream(futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx)))
}

/// Roundcube's answer, without what the plugin says to this server.
fn response(head: CgiHead, body: Body) -> Response {
    let mut response = Response::new(body);
    *response.status_mut() = head.status;
    for (name, value) in head.headers {
        if name != LOGIN_HEADER {
            response.headers_mut().append(name, value);
        }
    }
    response
        .headers_mut()
        .entry(header::CONTENT_TYPE)
        .or_insert(HeaderValue::from_static("text/html; charset=utf-8"));
    response
}
