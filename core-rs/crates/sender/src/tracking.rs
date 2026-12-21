//! Open/click tracking in outgoing HTML (Go: `maillog_stat.MailTracker`),
//! with signed links (`ferropost_domain::tracking::encode_signed`).

use std::sync::LazyLock;

use ferropost_domain::tracking::{EventKind, TrackingEvent, encode_signed};
use regex::Regex;

/// An opening `<a>` or `<area>` tag, `>` inside quotes included. Go matched
/// any `href`, so a web font's `<link>` counted a click on every open.
static LINK_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<a(?:rea)?\s(?:[^>"']|"[^"]*"|'[^']*')*>"#).expect("pattern")
});
static HREF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)([\s"'])href\s*=\s*"([^"]+)""#).expect("pattern"));
static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"&(?:(amp|lt|gt|quot|apos)|#([0-9]{1,7})|#[xX]([0-9a-fA-F]{1,6}));")
        .expect("pattern")
});

/// The URL an `href` value stands for: HTML escapes decoded, line breaks
/// dropped as browsers do, and anything a `Location` header cannot carry
/// percent-encoded. Go kept `&amp;`, which broke every parameter after the
/// first.
fn link_target(href: &str) -> String {
    let decoded = ENTITY.replace_all(href, |caps: &regex::Captures| {
        let code = |i: usize, radix| {
            caps.get(i)
                .and_then(|m| u32::from_str_radix(m.as_str(), radix).ok())
        };
        match caps.get(1).map(|m| m.as_str()) {
            Some("amp") => "&".to_owned(),
            Some("lt") => "<".to_owned(),
            Some("gt") => ">".to_owned(),
            Some("quot") => "\"".to_owned(),
            Some(_) => "'".to_owned(),
            None => code(2, 10)
                .or_else(|| code(3, 16))
                .and_then(char::from_u32)
                .map_or_else(|| caps[0].to_owned(), String::from),
        }
    });
    let mut url = String::with_capacity(decoded.len());
    for c in decoded.trim().chars() {
        match c {
            '\t' | '\r' | '\n' => {}
            '!'..='~' => url.push(c),
            _ => {
                for b in c.encode_utf8(&mut [0; 4]).bytes() {
                    url.push_str(&format!("%{b:02X}"));
                }
            }
        }
    }
    url
}

pub struct Tracker<'a> {
    base: String,
    campaign_id: i64,
    recipient: &'a str,
    message_id: String,
    key: &'a [u8; 32],
}

impl<'a> Tracker<'a> {
    /// `base_url` is the public console URL; links go to `<base>/pmta/...`.
    /// `message_id` may include angle brackets.
    pub fn new(
        base_url: &str,
        campaign_id: i64,
        recipient: &'a str,
        message_id: &str,
        key: &'a [u8; 32],
    ) -> Self {
        Self {
            base: format!("{}/pmta", base_url.trim_end_matches('/')),
            campaign_id,
            recipient,
            message_id: message_id.trim_matches(['<', '>']).to_owned(),
            key,
        }
    }

    fn url(&self, kind: EventKind, url: &str) -> String {
        let event = TrackingEvent {
            kind,
            campaign_id: self.campaign_id,
            recipient: self.recipient.to_owned(),
            message_id: self.message_id.clone(),
            url: url.to_owned(),
        };
        format!("{}/{}", self.base, encode_signed(&event, self.key))
    }

    /// Points every absolute `http(s)` `<a>` link at the click tracker. Relative,
    /// `mailto:` and other links are left as they are (as in Go, which
    /// required a scheme and a host).
    pub fn track_links(&self, html: &str) -> String {
        self.track_links_except(html, &[])
    }

    /// Like [`Tracker::track_links`], leaving links that start with one of
    /// `untracked` as they are.
    pub fn track_links_except(&self, html: &str, untracked: &[&str]) -> String {
        LINK_TAG
            .replace_all(html, |tag: &regex::Captures| {
                HREF.replace(&tag[0], |caps: &regex::Captures| {
                    let target = link_target(&caps[2]);
                    if is_absolute_web_url(&target)
                        && !untracked.iter().any(|p| target.starts_with(p))
                    {
                        let url = self.url(EventKind::Click, &target);
                        format!(r#"{}href="{url}""#, &caps[1])
                    } else {
                        caps[0].to_owned()
                    }
                })
                .into_owned()
            })
            .into_owned()
    }

    /// Adds the open pixel before `</body>`, else before `</html>`, else at
    /// the end.
    pub fn add_pixel(&self, html: &str) -> String {
        let pixel = format!(
            r#"<img src="{}" style="display:none" alt="" />"#,
            self.url(EventKind::Open, "")
        );
        for close in ["</body>", "</html>"] {
            if let Some(pos) = html.find(close) {
                return format!("{}{pixel}{}", &html[..pos], &html[pos..]);
            }
        }
        format!("{html}{pixel}")
    }
}

fn is_absolute_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .is_some_and(|rest| {
            rest.split(['/', '?', '#'])
                .next()
                .is_some_and(|host| !host.is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferropost_domain::tracking::{Origin, decode, tracking_key};

    #[test]
    fn rewrites_links_and_adds_pixel() {
        let key = tracking_key("s");
        let tracker = Tracker::new(
            "https://mail.x.com/",
            12,
            "a@x.com",
            "<m1@mail.x.com>",
            &key,
        );
        let html = r#"<html><body><a href = "https://shop.example/sale?a=1">Sale</a>
                      <a href="mailto:hi@x.com">Mail</a><a href="/relative">R</a></body></html>"#;
        let out = tracker.add_pixel(&tracker.track_links(html));

        assert_eq!(
            out.matches("https://mail.x.com/pmta/v2.").count(),
            2,
            "one click link, one pixel"
        );
        assert!(out.contains(r#"href="mailto:hi@x.com""#) && out.contains(r#"href="/relative""#));
        let kept = tracker.track_links_except(
            r#"<a href="https://m.x/unsubscribe.html?jwt=J">u</a>"#,
            &["https://m.x/unsubscribe"],
        );
        assert_eq!(
            kept,
            r#"<a href="https://m.x/unsubscribe.html?jwt=J">u</a>"#
        );
        assert!(out.contains(r#"style="display:none" alt="" /></body>"#));

        let token = out
            .split("https://mail.x.com/pmta/")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("token");
        let (event, origin) = decode(token, &key).expect("valid");
        assert_eq!(origin, Origin::Signed);
        assert_eq!(
            (
                event.kind,
                event.url.as_str(),
                event.message_id.as_str(),
                event.campaign_id
            ),
            (
                EventKind::Click,
                "https://shop.example/sale?a=1",
                "m1@mail.x.com",
                12
            )
        );
    }

    #[test]
    fn targets_are_decoded_and_only_links_tracked() {
        let key = tracking_key("s");
        let tracker = Tracker::new("https://m", 1, "a@x.com", "m", &key);
        let target = |html: &str| {
            let out = tracker.track_links(html);
            let token = out
                .split("https://m/pmta/")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_else(|| panic!("not tracked: {out}"));
            decode(token, &key).expect("valid").0.url
        };
        assert_eq!(
            target(
                r#"<a title="a > b" href="https://s.example/?a=1&amp;b=2&#38;c=&#x33;&copy=4">x</a>"#
            ),
            "https://s.example/?a=1&b=2&c=3&copy=4"
        );
        assert_eq!(
            target("<AREA HREF=\"https://s.example/caf\u{e9} x\">"),
            "https://s.example/caf%C3%A9%20x"
        );
        for html in [
            r#"<link rel="stylesheet" href="https://fonts.example/css?a=1&amp;b=2">"#,
            r#"<a data-href="https://s.example/">x</a>"#,
            r#"<a href="/relative">x</a>"#,
            r#"<abbr href="https://s.example/">x</abbr>"#,
        ] {
            assert_eq!(tracker.track_links(html), html);
        }
    }

    #[test]
    fn pixel_without_body() {
        let key = tracking_key("s");
        let tracker = Tracker::new("https://m", 1, "a@x.com", "m", &key);
        assert!(
            tracker
                .add_pixel("<p>hi</p>")
                .starts_with("<p>hi</p><img src=\"https://m/pmta/v2.")
        );
        assert!(tracker.add_pixel("<html>x</html>").ends_with("/></html>"));
    }
}
