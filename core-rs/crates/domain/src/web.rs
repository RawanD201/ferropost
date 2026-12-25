//! Rules for the public web surface: base path, safe entrance, public paths.

/// Normalises `WEB_BASE_PATH`/`PUBLIC_PATH`: returns `""` for root or invalid
/// input, otherwise `/segment[/segment...]` without a trailing slash.
pub fn normalize_base_path(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() || path == "/" || path.contains('\\') || path.contains("..") {
        return String::new();
    }
    let normalized = format!("/{}", path.trim_matches('/'));
    if normalized.contains("//") {
        return String::new();
    }
    normalized
}

/// Strips the base path from a request path. Returns `None` when the path is
/// outside the base path (left untouched).
pub fn strip_base_path<'a>(base: &str, path: &'a str) -> Option<&'a str> {
    if base.is_empty() {
        return None;
    }
    if path == base {
        return Some("/");
    }
    path.strip_prefix(base).filter(|rest| rest.starts_with('/'))
}

/// Root URL of the console under the base path (`/` or `/base/`).
pub fn base_root(base: &str) -> String {
    if base.is_empty() {
        "/".to_owned()
    } else {
        format!("{base}/")
    }
}

/// Paths that must stay reachable without the safe entrance or IP whitelist:
/// subscribe/unsubscribe flows, the public send API and their static pages.
pub const PUBLIC_EXACT_PATHS: &[&str] = &[
    "/favicon.ico",
    "/robots.txt",
    "/unsubscribe.html",
    "/unsubscribe_new.html",
    "/api/aapanel/sso",
    "/api/unsubscribe/user_group",
    "/api/unsubscribe",
    // RFC 8058 one-click target of the List-Unsubscribe header (Ferropost).
    "/api/unsubscribe/one_click",
    "/api/unsubscribe_new",
    "/api/batch_mail/api/send",
    "/api/batch_mail/api/batch_send",
    "/api/subscribe/confirm",
    "/api/subscribe/submit",
    "/api/languages/get",
    "/already_subscribed.html",
    "/subscribe_confirm.html",
    "/subscribe_form.html",
    "/subscribe_success.html",
    "/unsubscribe_success.html",
    "/subscribe_form_code.html",
    // The texts and scripts of these pages.
    "/page-texts.js",
    "/subscribe_form.js",
    "/unsubscribe.js",
    "/unsubscribe_new.js",
    // Where a broken or expired confirmation link leads.
    "/invalid.html",
    "/subscription/form",
];

/// What the browser may load and run in the console: only its own scripts.
///
/// Previews of mail take this policy over (`srcdoc`), so pictures, styles and
/// fonts may come from other sites, as mail has them. Styles within the page
/// are how the component library and the editors set theirs.
pub const CONSOLE_POLICY: &str = "default-src 'self'; script-src 'self'; \
    style-src 'self' 'unsafe-inline' https:; font-src 'self' data: https:; \
    img-src * data: blob:; media-src *; object-src 'none'; base-uri 'none'; \
    form-action 'self'; frame-ancestors 'self'";

/// The same for the public subscribe and unsubscribe pages. Other sites may
/// show them in a frame. No `form-action`: Chrome applies it to where an answer
/// leads too, and a group may send its new subscribers to its own site.
pub const PUBLIC_PAGE_POLICY: &str = "default-src 'none'; script-src 'self'; \
    style-src 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; \
    base-uri 'none'";

/// Prefixes that recipients and certificate authorities hit directly.
///
/// They are exempt from both the IP whitelist and the safe entrance:
/// otherwise, with a SafePath configured, open/click tracking (`/pmta/`),
/// ACME HTTP-01 challenges and AskAI's brand images (`/media/`) would answer
/// 404.
pub const PUBLIC_PREFIXES: &[&str] = &[
    "/pmta/",
    "/.well-known/acme-challenge/",
    "/media/",
    SES_EVENTS,
];

/// Where Amazon posts bounces and complaints; a secret follows.
pub const SES_EVENTS: &str = "/api/ses/events/";

/// Paths the IP whitelist never blocks.
pub fn whitelist_exempt(path: &str) -> bool {
    PUBLIC_EXACT_PATHS.contains(&path)
        || path.starts_with("/.well-known/acme-challenge")
        || path.starts_with("/pmta/")
        || path.starts_with("/media/")
        || path.starts_with(SES_EVENTS)
        || is_webmail(path)
        || crate::mail_apps::is_mail_app_path(path)
}

/// Webmail: its users are not the admins who know the safe path. It has its
/// own sign-in, with a limit on wrong passwords.
fn is_webmail(path: &str) -> bool {
    path == "/roundcube" || path.starts_with("/roundcube/")
}

/// Paths the safe entrance never blocks.
pub fn safe_entrance_exempt(path: &str) -> bool {
    PUBLIC_EXACT_PATHS.contains(&path)
        || PUBLIC_PREFIXES.iter().any(|p| path.starts_with(p))
        || is_webmail(path)
        || crate::mail_apps::is_mail_app_path(path)
}

/// Normalises a configured SafePath value: strips one leading `/`.
pub fn normalize_safe_path(value: &str) -> &str {
    let value = value.trim();
    value.strip_prefix('/').unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_base_paths() {
        assert_eq!(normalize_base_path(""), "");
        assert_eq!(normalize_base_path("/"), "");
        assert_eq!(normalize_base_path("ferropost"), "/ferropost");
        assert_eq!(normalize_base_path("/ferropost/"), "/ferropost");
        assert_eq!(normalize_base_path(" /a/b/ "), "/a/b");
        assert_eq!(normalize_base_path("/a/../b"), "");
        assert_eq!(normalize_base_path("/a//b"), "");
        assert_eq!(normalize_base_path("a\\b"), "");
    }

    #[test]
    fn strips_base_path() {
        assert_eq!(strip_base_path("", "/api/x"), None);
        assert_eq!(strip_base_path("/bm", "/bm"), Some("/"));
        assert_eq!(strip_base_path("/bm", "/bm/api/x"), Some("/api/x"));
        assert_eq!(strip_base_path("/bm", "/bmx/api"), None);
        assert_eq!(strip_base_path("/bm", "/other"), None);
    }

    #[test]
    fn public_paths() {
        assert!(safe_entrance_exempt("/pmta/open/abc"));
        assert!(safe_entrance_exempt("/api/unsubscribe"));
        for page in ["/invalid.html", "/subscription/form", "/unsubscribe.js"] {
            assert!(
                safe_entrance_exempt(page) && whitelist_exempt(page),
                "{page}"
            );
        }
        let ses = "/api/ses/events/x";
        assert!(safe_entrance_exempt(ses) && whitelist_exempt(ses));
        let app = "/Autodiscover/Autodiscover.xml";
        assert!(safe_entrance_exempt(app) && whitelist_exempt(app));
        assert!(!safe_entrance_exempt("/subscription/other"));
        assert!(!safe_entrance_exempt("/api/tags/list"));
        assert!(safe_entrance_exempt("/roundcube") && safe_entrance_exempt("/roundcube/"));
        assert!(!safe_entrance_exempt("/roundcubex"));
        assert!(whitelist_exempt("/roundcube") && whitelist_exempt("/roundcube/skins/x.css"));
        assert!(!whitelist_exempt("/roundcubex"));
        assert!(!whitelist_exempt("/api/tags/list"));
    }

    #[test]
    fn safe_path_value() {
        assert_eq!(normalize_safe_path("/abc123"), "abc123");
        assert_eq!(normalize_safe_path("abc123"), "abc123");
        assert_eq!(normalize_safe_path(""), "");
    }
}
