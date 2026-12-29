//! The console's files:
//! `public/dist` (the built console), then `public/html` (subscription
//! pages), else the console's `index.html` for its own client-side routes.
//!
//! Built assets under `/static/` (their names carry a content hash) are
//! cached for a year and everything else revalidated with an ETag. The
//! console's build puts a compressed `<file>.br` next to its larger text
//! files, sent to browsers that take it. Only files are ever sent
//! compressed: the length of an answer that holds a secret next to text
//! from outside would tell something about the secret. Unknown `/api/` routes get an envelope, not a bare 404.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ferropost_domain::web;

use crate::envelope::ApiError;
use crate::public_page::public_page;
use crate::state::AppState;

/// The type of a file, by its extension.
pub fn content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// A request path as a file path below a folder: no traversal, no
/// encoded or hidden names, and never an absolute path (`//etc/passwd`),
/// which `Path::join` would take instead of the folder.
pub fn relative(path: &str) -> Option<&str> {
    let rel = path.strip_prefix('/')?;
    let safe = !rel.starts_with('/')
        && !rel.contains(['\\', '%', '\0'])
        && rel
            .split('/')
            .all(|segment| segment != ".." && !(segment.starts_with('.') && segment.len() > 1));
    safe.then_some(rel)
}

/// Whether the browser takes Brotli (`Accept-Encoding: gzip, br;q=0.9`).
fn takes_brotli(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|coding| {
            let mut parts = coding.split(';').map(str::trim);
            let named = parts.next().is_some_and(|n| n.eq_ignore_ascii_case("br"));
            named
                && !parts.any(|p| {
                    p.strip_prefix("q=")
                        .is_some_and(|q| q.parse::<f32>().is_ok_and(|q| q <= 0.0))
                })
        })
}

/// The compressed copy of `path`, if there is one.
async fn compressed(path: &Path) -> Option<PathBuf> {
    let mut name = path.as_os_str().to_owned();
    name.push(".br");
    let copy = PathBuf::from(name);
    tokio::fs::metadata(&copy)
        .await
        .is_ok_and(|m| m.is_file())
        .then_some(copy)
}

/// How long a browser may keep a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caching {
    Revalidate,
    Immutable,
}

/// Serves a file (`None` when it is not one), answering `If-None-Match`;
/// its compressed copy to a browser that takes it.
pub async fn file(
    path: &Path,
    method: &Method,
    headers: &HeaderMap,
    caching: Caching,
) -> Option<Response> {
    let meta = tokio::fs::metadata(path).await.ok()?;
    if !meta.is_file() {
        return None;
    }
    let copy = compressed(path).await;
    let vary = copy.is_some();
    let copy = copy.filter(|_| takes_brotli(headers));
    let sent = copy.as_deref().unwrap_or(path);
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let etag = format!("W/\"{:x}-{modified:x}\"", meta.len());
    let cache = match caching {
        Caching::Revalidate => "no-cache",
        Caching::Immutable => "public, max-age=31536000, immutable",
    };
    let not_modified = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|tag| tag.trim() == etag));
    let mut response = if not_modified {
        StatusCode::NOT_MODIFIED.into_response()
    } else if method == Method::HEAD {
        let len = tokio::fs::metadata(sent).await.ok()?.len();
        ([(header::CONTENT_LENGTH, len)], Body::empty()).into_response()
    } else {
        let (len, body) = crate::fsio::body(sent).await.ok()?;
        ([(header::CONTENT_LENGTH, len)], body).into_response()
    };
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type(path)),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if vary {
        h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    }
    if copy.is_some() && !not_modified {
        h.insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
    }
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(tag) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, tag);
    }
    Some(response)
}

fn folders(state: &AppState) -> [PathBuf; 2] {
    let public = state.config.root.join("public");
    [public.join("dist"), public.join("html")]
}

/// The console's page runs its own scripts only and may be framed by the
/// console's own address only.
fn console_page(mut response: Response) -> Response {
    let h = response.headers_mut();
    h.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(web::CONSOLE_POLICY),
    );
    response
}

/// The router's fallback.
pub async fn fallback(State(state): State<AppState>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    if path.starts_with("/api/") || path == "/api" {
        return ApiError::NotFound("not found".to_owned()).into_response();
    }
    let method = req.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some(response) = crate::docs::serve(&state, &path).await {
        return response;
    }
    let [dist, html] = folders(&state);
    if let Some(rel) = relative(&path).filter(|r| !r.is_empty() && !r.ends_with('/')) {
        let caching = if rel.starts_with("static/") {
            Caching::Immutable
        } else {
            Caching::Revalidate
        };
        for dir in [&dist, &html] {
            if let Some(response) = file(&dir.join(rel), &method, req.headers(), caching).await {
                return match rel {
                    "index.html" => console_page(response),
                    _ if rel.ends_with(".html") => public_page(response),
                    _ => response,
                };
            }
        }
        // A missing asset is missing, not the console's page.
        if rel.starts_with("static/") {
            return StatusCode::NOT_FOUND.into_response();
        }
    }
    // These paths pass the safe entrance or the IP whitelist, which hide
    // the console's page.
    if web::safe_entrance_exempt(&path) || web::whitelist_exempt(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match file(
        &dist.join("index.html"),
        &method,
        req.headers(),
        Caching::Revalidate,
    )
    .await
    {
        Some(response) => console_page(response),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsers_that_take_brotli() {
        let takes = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::ACCEPT_ENCODING, value.parse().expect("header"));
            takes_brotli(&headers)
        };
        for yes in ["br", "gzip, deflate, br, zstd", "gzip;q=1.0, BR;q=0.5"] {
            assert!(takes(yes), "{yes}");
        }
        for no in ["", "gzip, deflate", "br;q=0", "gzip, br; q=0.0", "brotli"] {
            assert!(!takes(no), "{no}");
        }
        assert!(!takes_brotli(&HeaderMap::new()));
    }

    #[test]
    fn paths() {
        assert_eq!(
            relative("/static/js/app.1a2b.js"),
            Some("static/js/app.1a2b.js")
        );
        assert_eq!(relative("/"), Some(""));
        assert_eq!(relative("/../.env"), None);
        assert_eq!(relative("/static/%2e%2e/x"), None);
        assert_eq!(relative("/.env"), None);
        assert_eq!(relative("//etc/passwd"), None, "an absolute path");
        assert_eq!(relative("/a/.git/config"), None);
        assert_eq!(content_type(Path::new("x.WOFF2")), "font/woff2");
        assert_eq!(content_type(Path::new("noext")), "application/octet-stream");
    }
}
