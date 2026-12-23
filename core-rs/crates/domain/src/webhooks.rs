//! Webhooks: which events other systems can be told about, and how a request
//! to them is signed.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

pub const DELIVERED: &str = "mail.delivered";
pub const BOUNCED: &str = "mail.bounced";
pub const RECEIVED: &str = "mail.received";
pub const OPENED: &str = "mail.opened";
pub const CLICKED: &str = "mail.clicked";
pub const COMPLAINED: &str = "mail.complained";
pub const SUBSCRIBED: &str = "contact.subscribed";
pub const UNSUBSCRIBED: &str = "contact.unsubscribed";
pub const BLOCKLISTED: &str = "server.blocklisted";

/// Every event a webhook can ask for.
pub const EVENTS: &[&str] = &[
    DELIVERED,
    BOUNCED,
    RECEIVED,
    OPENED,
    CLICKED,
    COMPLAINED,
    SUBSCRIBED,
    UNSUBSCRIBED,
    BLOCKLISTED,
];

/// Only sent by the console's test button.
pub const TEST: &str = "test";

/// Events are kept this long for a system that does not answer, in seconds.
pub const KEEP: i64 = 3 * 86_400;

/// The events asked for, without repeats and in the order of [`EVENTS`]; an
/// unknown one is the error.
pub fn clean_events(events: &[String]) -> Result<Vec<String>, String> {
    if let Some(unknown) = events.iter().find(|e| !EVENTS.contains(&e.as_str())) {
        return Err(unknown.clone());
    }
    Ok(EVENTS
        .iter()
        .filter(|known| events.iter().any(|e| e == *known))
        .map(|e| (*e).to_owned())
        .collect())
}

/// Seconds to wait after this many failures in a row: half a minute, doubled
/// each time up to an hour.
pub fn retry_delay(failures: i32) -> i64 {
    let doubled = u32::try_from(failures - 1).unwrap_or(0).min(7);
    (30_i64 << doubled).min(3600)
}

/// The `X-Ferropost-Signature` header: `t=<unix time>,v1=<hex HMAC-SHA256 of
/// "<unix time>.<body>">`. With the time in it, an old request cannot be sent
/// again by someone who saw it.
pub fn signature(secret: &str, now: i64, body: &str) -> String {
    let mut mac = <Hmac<Sha256>>::new_from_slice(secret.as_bytes()).expect("any key length");
    mac.update(format!("{now}.{body}").as_bytes());
    format!("t={now},v1={}", hex::encode(mac.finalize().into_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        let list = |e: &[&str]| -> Vec<String> { e.iter().map(|s| (*s).to_owned()).collect() };
        assert_eq!(
            clean_events(&list(&[CLICKED, BOUNCED, CLICKED])),
            Ok(list(&[BOUNCED, CLICKED]))
        );
        assert_eq!(clean_events(&list(&["mail.lost"])), Err("mail.lost".into()));
        let waits: Vec<i64> = [0, 1, 2, 7, 8, 1000].map(retry_delay).to_vec();
        assert_eq!(waits, [30, 30, 60, 1920, 3600, 3600]);
        // printf '1700000000.{}' | openssl dgst -sha256 -hmac secret
        assert_eq!(
            signature("secret", 1_700_000_000, "{}"),
            "t=1700000000,v1=b8569b78799ff9e3cbff0fc2d63a33a2b57f3282abd07c37ae5e8e7d79a5f163"
        );
    }
}
