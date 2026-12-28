//! Which requests to Roundcube are sign-ins, and which of them failed: its
//! wrong passwords count like those of the mail services.

use axum::http::StatusCode;

use super::php::SMALL_BODY;
use crate::fastcgi::CgiHead;

/// What the `ferropost_login` plugin (`conf/webmail/plugins`) answers a failed
/// sign-in with: `failed <hash of name and password>`, or `unchecked` when
/// the password was not looked at.
pub(super) const LOGIN_HEADER: &str = "x-ferropost-login";

/// The form field a PHP script sees under `name`.
fn php_name(name: &str) -> String {
    name.trim_start_matches(' ').replace([' ', '.', '['], "_")
}

/// The kind of form the login page sends.
pub(super) fn is_plain_form(content_type: &str) -> bool {
    content_type.starts_with("application/x-www-form-urlencoded")
}

/// Whether a form may hold a password to sign in with. An uploaded form is
/// not looked into, nor one with more than the part read here; blocked
/// clients cannot send any.
pub(super) fn may_sign_in(content_type: &str, body: &[u8]) -> bool {
    !is_plain_form(content_type)
        || body.len() > SMALL_BODY
        || url::form_urlencoded::parse(body).any(|(name, _)| php_name(&name).starts_with("_pass"))
}

/// The name and password in a sign-in form.
pub(super) fn login_of(body: &[u8]) -> (String, String) {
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
pub(super) fn wrong_password(head: &CgiHead, sent: String) -> Option<String> {
    match head.headers.iter().find(|(name, _)| name == LOGIN_HEADER) {
        Some((_, report)) => {
            let report = report.to_str().unwrap_or_default();
            report.strip_prefix("failed ").map(str::to_owned)
        }
        None => (head.status == StatusCode::UNAUTHORIZED).then_some(sent),
    }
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
            let head = crate::fastcgi::split_headers(answer.as_bytes()).expect("headers");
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
}
