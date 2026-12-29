//! The console's files and Roundcube: built assets cached, other files
//! revalidated, client-side routes answered with `index.html`, unknown API
//! routes with an envelope; Roundcube's scripts through a (fake) PHP-FPM
//! socket, its private folders refused.

mod common;

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use common::*;
use ferropost_api::ConnInfo;
use ferropost_api::fastcgi::{self, END_REQUEST, PARAMS, STDIN, STDOUT};
use ferropost_domain::web::{CONSOLE_POLICY, PUBLIC_PAGE_POLICY, whitelist_exempt};
use http_body_util::BodyExt;
use tower::ServiceExt;

/// What the fake PHP-FPM was sent.
#[derive(Default, Clone)]
struct Seen {
    params: Vec<(String, String)>,
    stdin: Vec<u8>,
}

fn decode_params(mut data: &[u8]) -> Vec<(String, String)> {
    let length = |data: &mut &[u8]| -> usize {
        if data[0] & 0x80 == 0 {
            let n = usize::from(data[0]);
            *data = &data[1..];
            n
        } else {
            let n = u32::from_be_bytes([data[0] & 0x7f, data[1], data[2], data[3]]) as usize;
            *data = &data[4..];
            n
        }
    };
    let mut pairs = Vec::new();
    while !data.is_empty() {
        let (n, v) = (length(&mut data), length(&mut data));
        let name = String::from_utf8_lossy(&data[..n]).into_owned();
        let value = String::from_utf8_lossy(&data[n..n + v]).into_owned();
        data = &data[n + v..];
        pairs.push((name, value));
    }
    pairs
}

/// Answers one request with a redirect, two cookies and a body sent in two
/// parts.
async fn fake_php_fpm(socket: std::path::PathBuf, seen: Arc<Mutex<Seen>>) {
    let listener = tokio::net::UnixListener::bind(&socket).expect("bind socket");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move {
                use tokio::io::AsyncWriteExt;
                let mut params = Vec::new();
                loop {
                    let Ok(Some(record)) = fastcgi::read_record(&mut stream).await else {
                        return;
                    };
                    match record.kind {
                        PARAMS => params.extend_from_slice(&record.content),
                        STDIN if record.content.is_empty() => break,
                        STDIN => seen
                            .lock()
                            .expect("lock")
                            .stdin
                            .extend_from_slice(&record.content),
                        _ => {}
                    }
                }
                seen.lock().expect("lock").params = decode_params(&params);
                let mut out = fastcgi::record(
                    STDOUT,
                    b"Status: 302 Found\r\nLocation: /roundcube/?_task=mail\r\nSet-Cookie: roundcube_sessid=abc; path=/\r\nSet-Cookie: a=b\r\nContent-Type: text/html\r\n\r\n<html>",
                );
                out.extend(fastcgi::record(STDOUT, b"hi</html>"));
                out.extend(fastcgi::record(STDOUT, &[]));
                out.extend(fastcgi::record(END_REQUEST, &[0; 8]));
                let _ = stream.write_all(&out).await;
            });
        }
    });
}

async fn raw(
    app: &axum::Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "console.example.com:8443");
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let mut req = builder.body(Body::from(body.to_owned())).expect("request");
    req.extensions_mut().insert(ConnInfo {
        peer: CLIENT.parse().expect("addr"),
        tls: true,
    });
    let response = app.clone().oneshot(req).await.expect("infallible");
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.expect("body").to_bytes();
    (
        parts.status,
        parts.headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

#[tokio::test]
async fn web() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let public = h.core_dir().join("public");
    std::fs::create_dir_all(public.join("dist/static/js")).expect("dist");
    std::fs::create_dir_all(public.join("html")).expect("html");
    std::fs::write(
        public.join("dist/index.html"),
        "<!doctype html><div id=app></div>",
    )
    .expect("index");
    std::fs::write(public.join("dist/static/js/app.1a2b.js"), "console.log(1)").expect("js");
    std::fs::write(public.join("html/unsubscribe.html"), "<p>unsubscribe</p>").expect("html");
    std::fs::write(h.root.path().join(".env"), "SECRET=1").expect("env");
    let app = h.app(&[]);

    // --- Console files --------------------------------------------------------------------------
    let (status, headers, body) = raw(&app, "GET", "/", &[], "").await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::OK, "<!doctype html><div id=app></div>")
    );
    assert_eq!(headers["cache-control"], "no-cache");
    let etag = headers["etag"].to_str().expect("etag").to_owned();
    let (status, _, body) = raw(&app, "GET", "/", &[("if-none-match", &etag)], "").await;
    assert_eq!((status, body.as_str()), (StatusCode::NOT_MODIFIED, ""));
    let (status, headers, body) = raw(&app, "GET", "/static/js/app.1a2b.js", &[], "").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "console.log(1)"));
    assert_eq!(headers["content-type"], "text/javascript; charset=utf-8");
    assert_eq!(
        headers["cache-control"],
        "public, max-age=31536000, immutable"
    );
    // The build's compressed copy goes to browsers that take it only.
    let script = public.join("dist/static/js/app.1a2b.js.br");
    std::fs::write(script, "packed").expect("compressed copy");
    let path = "/static/js/app.1a2b.js";
    let brotli = [("accept-encoding", "gzip, br")];
    let (_, headers, body) = raw(&app, "GET", path, &brotli, "").await;
    assert_eq!(body, "packed");
    assert_eq!(headers["content-encoding"], "br");
    assert_eq!(headers["content-type"], "text/javascript; charset=utf-8");
    assert_eq!(headers["vary"], "Accept-Encoding");
    let (_, headers, _) = raw(&app, "HEAD", path, &brotli, "").await;
    assert_eq!(headers["content-length"], "6");
    let etag = headers["etag"].to_str().expect("etag").to_owned();
    let (_, headers, body) = raw(&app, "GET", path, &[("accept-encoding", "gzip")], "").await;
    assert_eq!(body, "console.log(1)");
    assert_eq!(headers["vary"], "Accept-Encoding");
    assert!(!headers.contains_key("content-encoding"));
    let known = [("accept-encoding", "br"), ("if-none-match", &etag)];
    let (status, headers, _) = raw(&app, "GET", path, &known, "").await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(!headers.contains_key("content-encoding"));

    let (status, _, _) = raw(&app, "GET", "/static/js/gone.js", &[], "").await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a missing asset is not the console page"
    );
    let (_, _, body) = raw(&app, "GET", "/unsubscribe.html", &[], "").await;
    assert_eq!(body, "<p>unsubscribe</p>");
    for route in [
        "/dashboard",
        "/settings/ai-model",
        "/../.env",
        "/%2e%2e/.env",
        "//etc/passwd",
    ] {
        let (status, _, body) = raw(&app, "GET", route, &[], "").await;
        assert_eq!(
            (status, body.as_str()),
            (StatusCode::OK, "<!doctype html><div id=app></div>"),
            "{route}"
        );
    }
    // The page itself stays hidden on paths the safe entrance lets through.
    for path in ["/robots.txt", "/media/a/b", "/pmta/", "/roundcubex"] {
        let hidden = h.app(&[("SafePath", "secret")]);
        let (status, _, _) = raw(&hidden, "GET", path, &[], "").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, headers, body) = raw(&app, "HEAD", "/", &[], "").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, ""));
    assert_eq!(headers["content-length"], "33");
    assert_eq!(headers["x-frame-options"], "SAMEORIGIN");
    // Only its own scripts run in the console, also below its own paths and
    // when the browser still has the page.
    for page in ["/", "/dashboard", "/index.html"] {
        let (_, headers, _) = raw(&app, "GET", page, &[], "").await;
        assert_eq!(headers["content-security-policy"], CONSOLE_POLICY, "{page}");
        let etag = headers["etag"].to_str().expect("etag");
        let (status, headers, _) = raw(&app, "GET", page, &[("if-none-match", etag)], "").await;
        assert_eq!(status, StatusCode::NOT_MODIFIED);
        assert_eq!(headers["content-security-policy"], CONSOLE_POLICY, "{page}");
    }
    assert!(CONSOLE_POLICY.contains("script-src 'self';"));
    let (_, headers, _) = raw(&app, "GET", "/unsubscribe.html", &[], "").await;
    assert_eq!(headers["content-security-policy"], PUBLIC_PAGE_POLICY);
    let (status, _, _) = raw(&app, "POST", "/dashboard", &[], "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let r = call(&app, "/api/no/such/route", &[], false).await;
    assert_eq!(r.body["code"], 404, "{}", r.body);
    let (status, _, body) = raw(&app, "GET", "/swagger", &[], "").await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::OK, "<!doctype html><div id=app></div>"),
        "the console page while the docs are off"
    );
    ferropost_store::options::set_bool(&h.store.pg, "API_DOC_ENABLED", true)
        .await
        .expect("docs on");
    let (status, headers, body) = raw(&app, "GET", "/swagger", &[], "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/html; charset=utf-8");
    let policy = headers["content-security-policy"].to_str().expect("policy");
    assert!(policy.contains("script-src 'sha256-"), "{policy}");
    assert!(body.contains("<title>Ferropost API</title>"));
    let r = call(&app, "/api.json", &[], false).await;
    let paths = r.body["paths"].as_object().expect("paths");
    assert!(paths.contains_key("/api/tags/create"));
    ferropost_store::options::set_bool(&h.store.pg, "API_DOC_ENABLED", false)
        .await
        .expect("docs off");
    let (_, _, body) = raw(&app, "GET", "/api.json", &[], "").await;
    assert_eq!(body, "<!doctype html><div id=app></div>", "off at once");

    // --- Roundcube ---------------------------------------------------------------------------------
    let webmail = h.root.path().join("webmail-data");
    std::fs::create_dir_all(webmail.join("skins")).expect("skins");
    std::fs::create_dir_all(webmail.join("logs")).expect("logs");
    std::fs::write(webmail.join("skins/app.css"), "body{}").expect("css");
    std::fs::write(webmail.join("logs/errors.log"), "secret session").expect("log");
    let socket = h.root.path().join("php.sock");
    let seen = Arc::new(Mutex::new(Seen::default()));
    fake_php_fpm(socket.clone(), seen.clone()).await;
    let socket_path = socket.display().to_string();
    let app = h.app(&[("FERROPOST_PHP_FPM_SOCKET", &socket_path)]);

    let (status, headers, body) = raw(
        &app,
        "POST",
        "/roundcube/?_task=login",
        &[
            ("content-type", "application/x-www-form-urlencoded"),
            ("proxy", "http://attacker.test:3128"),
            ("user-agent", "TestBrowser/1.0"),
        ],
        "_user=alice&_pass=secret",
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(headers["location"], "/roundcube/?_task=mail");
    assert_eq!(
        headers.get_all("set-cookie").iter().count(),
        2,
        "both cookies"
    );
    assert_eq!(body, "<html>hi</html>");
    let php = seen.clone();
    let seen = seen.lock().expect("lock").clone();
    let param = |name: &str| {
        seen.params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(
        param("SCRIPT_FILENAME").as_deref(),
        Some("/var/www/html/public_html/index.php")
    );
    // Roundcube 1.7 builds the addresses of its files from this one.
    assert_eq!(param("PATH_INFO"), None);
    assert_eq!(
        param("REQUEST_URI").as_deref(),
        Some("/roundcube/?_task=login")
    );
    assert_eq!(param("QUERY_STRING").as_deref(), Some("_task=login"));
    assert_eq!(param("REQUEST_METHOD").as_deref(), Some("POST"));
    assert_eq!(
        param("CONTENT_TYPE").as_deref(),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(
        param("REMOTE_ADDR").as_deref(),
        Some("203.0.113.9"),
        "the visitor, not 127.0.0.1"
    );
    assert_eq!(param("SERVER_NAME").as_deref(), Some("console.example.com"));
    assert_eq!(param("HTTPS").as_deref(), Some("on"));
    assert_eq!(param("HTTP_USER_AGENT").as_deref(), Some("TestBrowser/1.0"));
    assert_eq!(param("HTTP_PROXY"), None, "httpoxy");
    assert_eq!(
        param("HTTP_HOST").as_deref(),
        Some("console.example.com:8443")
    );
    assert_eq!(seen.stdin, b"_user=alice&_pass=secret");

    // Over HTTP/2 a browser sends each cookie as a header of its own; PHP
    // needs them all.
    let (status, _, _) = raw(
        &app,
        "GET",
        "/roundcube/?_task=mail",
        &[
            ("cookie", "ferropost_entrance=1.ab"),
            ("cookie", "roundcube_sessid=abc"),
            ("cookie", "roundcube_sessauth=def"),
            ("accept-language", "en"),
            ("accept-language", "de"),
        ],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    let sent = |name: &str| {
        let seen = php.lock().expect("lock");
        let values: Vec<String> = seen
            .params
            .iter()
            .filter(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .collect();
        values
    };
    assert_eq!(
        sent("HTTP_COOKIE"),
        ["ferropost_entrance=1.ab; roundcube_sessid=abc; roundcube_sessauth=def"]
    );
    assert_eq!(sent("HTTP_ACCEPT_LANGUAGE"), ["en, de"]);

    // And names the host in the URI only (`:authority`).
    let mut req = Request::builder()
        .uri("https://webmail.example.com:8443/roundcube/?_task=login")
        .body(Body::empty())
        .expect("request");
    req.extensions_mut().insert(ConnInfo {
        peer: CLIENT.parse().expect("addr"),
        tls: true,
    });
    let response = app.clone().oneshot(req).await.expect("infallible");
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(sent("SERVER_NAME"), ["webmail.example.com"]);
    assert_eq!(sent("HTTP_HOST"), ["webmail.example.com:8443"]);
    assert_eq!(sent("REQUEST_URI"), ["/roundcube/?_task=login"]);

    // A large upload arrives whole and in order.
    php.lock().expect("lock").stdin.clear();
    let chunks: Vec<Vec<u8>> = (0..5u8).map(|i| vec![i; 700_000]).collect();
    let mut upload = Request::builder()
        .method("POST")
        .uri("/roundcube/?_task=mail&_action=upload")
        .header("host", "console.example.com:8443")
        .body(Body::from_stream(futures_util::stream::iter(
            chunks.clone().into_iter().map(Ok::<_, std::io::Error>),
        )))
        .expect("request");
    upload.extensions_mut().insert(ConnInfo {
        peer: CLIENT.parse().expect("addr"),
        tls: true,
    });
    let response = app.clone().oneshot(upload).await.expect("infallible");
    assert_eq!(response.status(), StatusCode::FOUND);
    assert!(php.lock().expect("lock").stdin == chunks.concat());

    let (status, _, body) = raw(&app, "GET", "/roundcube/skins/app.css", &[], "").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "body{}"));
    let css = "/roundcube/static.php/skins/app.css?s=1";
    let (status, _, body) = raw(&app, "GET", css, &[], "").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "body{}"));
    for private in [
        "/roundcube/static.php/logs/errors.log",
        "/roundcube/installer.php",
        "/roundcube/logs/errors.log",
        "/roundcube/config/config.inc.php",
        "/roundcube/.htaccess",
        "/roundcube/../.env",
        "/roundcube/plugins/x.php",
    ] {
        let (status, _, body) = raw(&app, "GET", private, &[], "").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{private}");
        assert!(!body.contains("secret"), "{private}");
    }
    let offline = h.app(&[("FERROPOST_PHP_FPM_SOCKET", "/nonexistent/php.sock")]);
    let (status, _, _) = raw(&offline, "GET", "/roundcube/", &[], "").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    // Public routes take small bodies only.
    let large = format!("{{\"email\": \"{}\"}}", "x".repeat(70_000));
    for path in ["/api/subscribe/submit", "/api/login"] {
        let json = [("content-type", "application/json")];
        let (_, _, body) = raw(&app, "POST", path, &json, &large).await;
        assert!(body.contains("too large"), "{path}: {body}");
    }
}

/// The pages subscribers see may not hold scripts of their own: the browser
/// would refuse them. Those they load must be open to everybody.
#[test]
fn public_pages_load_their_scripts_from_files() {
    let core = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../core");
    let pages = std::fs::read_dir(core.join("public/html"))
        .expect("pages")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "html"))
        .chain(
            ["subscription_form.html", "subscription_success.html"]
                .map(|name| core.join("template").join(name)),
        );
    let mut seen = 0;
    for path in pages {
        let page = std::fs::read_to_string(&path).expect("page");
        let name = path.display();
        assert!(
            !page.contains(" onclick=") && !page.contains(" onload="),
            "{name}"
        );
        for tag in page.split("<script").skip(1) {
            let source = tag
                .strip_prefix(" src=\"")
                .and_then(|rest| rest.split_once("\"></script>"))
                .map(|(source, _)| source)
                .unwrap_or_else(|| panic!("{name}: a script within the page"));
            assert!(whitelist_exempt(source), "{name}: {source}");
            assert!(
                core.join("public/html").join(&source[1..]).is_file(),
                "{name}: {source}"
            );
        }
        seen += 1;
    }
    assert_eq!(seen, 10);
}
