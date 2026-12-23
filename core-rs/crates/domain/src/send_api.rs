//! The send API: API keys tied to a template, and the queue of messages
//! sent through them (`api_mail_logs`).

use crate::contacts::is_valid_email;
use crate::tracking::API_CAMPAIGN_FLOOR;

/// `api_mail_logs.status`.
pub mod status {
    pub const PENDING: i32 = 0;
    /// Claimed by the sender, not yet submitted.
    pub const CLAIMED: i32 = 1;
    pub const SENT: i32 = 2;
    pub const FAILED: i32 = 3;
}

/// Error codes of `/batch_mail/api/send` and `batch_send`. Existing
/// API clients check them.
pub mod code {
    pub const INVALID_KEY: i32 = 1001;
    pub const IP_NOT_ALLOWED: i32 = 1002;
    pub const BAD_RECIPIENT: i32 = 1003;
    pub const NO_TEMPLATE: i32 = 1004;
    pub const NOT_QUEUED: i32 = 1005;
    pub const BAD_CONTENT: i32 = 1006;
}

/// Campaign ID that tracking events of an API's mail carry.
pub fn campaign_id(api_id: i32) -> i64 {
    API_CAMPAIGN_FLOOR + i64::from(api_id)
}

/// What a call sends instead of the API's own subject and template. Empty:
/// the API's own; no reply address: replies go to the sender.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Content {
    pub subject: String,
    pub html: String,
    pub reply_to: String,
}

/// Longest subject of a call, in characters.
const MAX_SUBJECT: usize = 500;
/// Largest `html` of a call, in bytes.
const MAX_HTML: usize = 1 << 20;

impl Content {
    /// Cleans the values of a call; the error says which one is unusable.
    pub fn new(
        subject: Option<&str>,
        html: Option<&str>,
        reply_to: Option<&str>,
    ) -> Result<Self, &'static str> {
        let given = |v: Option<&str>| v.map(str::trim).unwrap_or_default().to_owned();
        let content = Self {
            subject: given(subject),
            html: given(html),
            reply_to: given(reply_to),
        };
        if content.subject.chars().count() > MAX_SUBJECT
            || content.subject.contains(char::is_control)
        {
            return Err("The subject must be one line of at most 500 characters");
        }
        if content.html.len() > MAX_HTML {
            return Err("The html must not be larger than 1 MB");
        }
        if !content.reply_to.is_empty() && !is_valid_email(&content.reply_to) {
            return Err("The reply_to is not an email address");
        }
        Ok(content)
    }

    pub fn is_empty(&self) -> bool {
        self.subject.is_empty() && self.html.is_empty() && self.reply_to.is_empty()
    }
}

/// Contact group collecting the recipients of an API without its own group.
pub fn api_group_name(api_id: i32) -> String {
    format!("api_group_{api_id}")
}

/// Whether a key is still valid: `expire_time` counts seconds from when the
/// key was issued, 0 meaning forever.
pub fn key_valid(expire_time: i64, issued_at: i64, now: i64) -> bool {
    expire_time <= 0 || now < issued_at.saturating_add(expire_time)
}

/// A sender other than the API's own must be on the same domain: an API key
/// is handed to another system, which must not send as any mailbox on the
/// server.
pub fn sender_allowed(api_addresser: &str, requested: &str) -> bool {
    let domain = |a: &str| a.rsplit_once('@').map(|(_, d)| d.to_ascii_lowercase());
    requested.eq_ignore_ascii_case(api_addresser)
        || (domain(requested).is_some() && domain(requested) == domain(api_addresser))
}

/// IP whitelist entries in canonical form, without blanks and duplicates;
/// an entry that is not an IP address is the error. Dropping such entries
/// silently could leave the whitelist empty, which allows everyone.
pub fn clean_whitelist(ips: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for ip in ips.iter().map(|ip| ip.trim()).filter(|ip| !ip.is_empty()) {
        let parsed: std::net::IpAddr = ip.parse().map_err(|_| ip.to_owned())?;
        let ip = parsed.to_canonical().to_string();
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contents() {
        let c = Content::new(Some(" Hi "), None, Some("help@ex.com")).expect("content");
        assert_eq!((c.subject.as_str(), c.html.as_str()), ("Hi", ""));
        assert!(!c.is_empty());
        assert!(
            Content::new(None, Some("  "), None)
                .expect("blank")
                .is_empty()
        );
        assert!(Content::new(Some("a\r\nBcc: x@ex.com"), None, None).is_err());
        assert!(Content::new(Some(&"x".repeat(501)), None, None).is_err());
        assert!(Content::new(None, Some(&"x".repeat(MAX_HTML + 1)), None).is_err());
        assert!(Content::new(None, None, Some("a@ex.com\nBcc: b@ex.com")).is_err());
    }

    #[test]
    fn rules() {
        assert_eq!(campaign_id(7), 1_000_000_007);
        assert_eq!(api_group_name(7), "api_group_7");
        assert!(key_valid(0, 0, 1_800_000_000));
        assert!(key_valid(3600, 1000, 4599));
        assert!(!key_valid(3600, 1000, 4600));
        assert!(sender_allowed("news@ex.com", "news@ex.com"));
        assert!(sender_allowed("news@ex.com", "Sales@EX.com"));
        assert!(!sender_allowed("news@ex.com", "admin@other.com"));
        assert!(!sender_allowed("news@ex.com", "nobody"));
        let list = |ips: &[&str]| -> Vec<String> { ips.iter().map(|s| s.to_string()).collect() };
        assert_eq!(
            clean_whitelist(&list(&[" 1.2.3.4 ", "", "1.2.3.4", "2001:DB8::1"])),
            Ok(list(&["1.2.3.4", "2001:db8::1"]))
        );
        assert_eq!(clean_whitelist(&list(&[""])), Ok(Vec::new()));
        for bad in ["10.0.0.0/24", "office.example", "1.2.3"] {
            assert_eq!(
                clean_whitelist(&list(&["1.2.3.4", bad])),
                Err(bad.to_owned())
            );
        }
    }
}
