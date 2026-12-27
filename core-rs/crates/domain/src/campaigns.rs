//! Campaigns: a task sends one template to the recipients chosen from a
//! contact group when it was created.

use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;

/// `email_tasks.task_process`.
pub mod status {
    pub const NOT_STARTED: i32 = 0;
    pub const RUNNING: i32 = 1;
    pub const COMPLETED: i32 = 2;
    pub const PAUSED: i32 = 3;
}

/// `recipient_info.is_sent`.
pub mod recipient {
    /// Waiting; `sent_time` holds the earliest send time when a warmup
    /// limit postponed it.
    pub const PENDING: i32 = 0;
    pub const SENT: i32 = 1;
    /// Claimed by the sender, not yet submitted.
    pub const CLAIMED: i32 = 2;
    pub const FAILED: i32 = 3;
}

/// Highest hourly limit a campaign takes.
pub const MAX_EMAILS_PER_HOUR: i64 = 1_000_000;

/// Most mailboxes that send a campaign in turn with its addresser.
pub const MAX_MORE_SENDERS: usize = 100;

/// Most the files of a campaign may hold together, in bytes: every
/// recipient's mail carries them.
pub const MAX_CAMPAIGN_FILES: usize = 5 << 20;

/// A row of `email_tasks`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Task {
    pub id: i32,
    pub task_name: String,
    pub addresser: String,
    pub subject: String,
    pub full_name: String,
    pub recipient_count: i32,
    pub task_process: i32,
    pub pause: i32,
    pub template_id: i32,
    pub is_record: i32,
    pub unsubscribe: i32,
    pub threads: i32,
    /// Most messages per hour, evenly spread; 0 for no limit.
    pub emails_per_hour: i32,
    pub track_open: i32,
    pub track_click: i32,
    pub start_time: i32,
    pub create_time: i32,
    pub update_time: i32,
    pub remark: String,
    pub active: i32,
    pub add_type: i32,
    #[serde(rename = "sendsCount")]
    pub sends_count: i32,
    #[serde(rename = "deliveredCount")]
    pub delivered_count: i32,
    #[serde(rename = "bouncedCount")]
    pub bounced_count: i32,
    #[serde(rename = "deferredCount")]
    pub deferred_count: i32,
    #[serde(rename = "statsUpdateTime")]
    pub stats_update_time: i32,
    pub group_id: i32,
    /// JSON array (`[1,2]`), or empty.
    #[serde(skip)]
    pub tag_ids: String,
    pub tag_logic: String,
    /// Where replies go; empty: to the sender.
    pub reply_to: String,
    /// Mailboxes that send in turn with `addresser`.
    pub more_senders: Vec<String>,
}

impl Task {
    /// Every mailbox the campaign is sent from.
    pub fn senders(&self) -> Vec<&str> {
        std::iter::once(&self.addresser)
            .chain(&self.more_senders)
            .map(String::as_str)
            .collect()
    }

    /// Which of `count` senders writes to a recipient: always the same one,
    /// also when the mail is tried again.
    pub fn sender_of(recipient_id: i32, count: usize) -> usize {
        recipient_id.unsigned_abs() as usize % count.max(1)
    }

    pub fn tag_ids(&self) -> Vec<i32> {
        parse_tag_ids(&self.tag_ids)
    }

    /// Time from one message to the next: 20 per second per thread, or as the
    /// hourly limit asks.
    pub fn send_interval(&self) -> Duration {
        let fastest = Duration::from_secs(1) / (self.concurrency() as u32 * 20);
        match u32::try_from(self.emails_per_hour) {
            Ok(limit) if limit > 0 => fastest.max(Duration::from_secs(3600) / limit),
            _ => fastest,
        }
    }

    /// Concurrent submissions (6 when unset).
    pub fn concurrency(&self) -> usize {
        if self.threads > 0 {
            self.threads.min(100) as usize
        } else {
            6
        }
    }

    pub fn is_running(&self) -> bool {
        self.task_process == status::RUNNING && self.pause == 0
    }
}

pub fn parse_tag_ids(raw: &str) -> Vec<i32> {
    serde_json::from_str(raw).unwrap_or_default()
}

/// Tag IDs as stored: `[1,2]`, or empty for none.
pub fn format_tag_ids(ids: &[i32]) -> String {
    if ids.is_empty() {
        String::new()
    } else {
        serde_json::to_string(ids).unwrap_or_default()
    }
}

/// Send rate: 20 messages per second per thread.
pub fn emails_per_minute(threads: i32) -> i64 {
    i64::from(threads.max(1)) * 20 * 60
}

/// Progress shown in the task list from the delivery count (98% and up is
/// shown as 100).
pub fn list_progress(sent: i32, recipients: i32) -> i32 {
    if recipients <= 0 {
        return 0;
    }
    let progress = (f64::from(sent) / f64::from(recipients) * 100.0) as i32;
    if progress >= 98 { 100 } else { progress }
}

fn unsubscribe_link(text: &str) -> String {
    format!(
        r#"<div style="padding: 16px 0; text-align: center"><a href="{{{{ UnsubscribeURL . }}}}" style="color: #ccc; font-size: 12px">{text}</a></div>"#
    )
}

/// Adds an unsubscribe link, named `text`, before `</body>` (or `</html>`), or wraps a
/// fragment in a page with one, unless it already has the link.
pub fn add_unsubscribe_button(content: &str, text: &str) -> String {
    if content.contains("{{ UnsubscribeURL . }}") {
        return content.to_owned();
    }
    let link = unsubscribe_link(text);
    for close in ["</body>", "</html>"] {
        if content.contains(close) {
            return content.replacen(close, &format!("{link}{close}"), 1);
        }
    }
    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"></head><body><div style="width: 100%; max-width: 600px; margin: 0 auto;">{content}{link}</div></body></html>"#
    )
}

/// The template as a campaign sends it: with an unsubscribe link when the
/// campaign offers one, named `text`.
pub fn prepare_content(content: &str, unsubscribe: bool, text: &str) -> String {
    if !unsubscribe {
        return content.to_owned();
    }
    let content = if content.contains("__UNSUBSCRIBE_URL__") {
        content.to_owned()
    } else {
        add_unsubscribe_button(content, text)
    };
    content.replace("__UNSUBSCRIBE_URL__", "{{ UnsubscribeURL . }}")
}

/// Puts back tags the renderer could not resolve (`[__x__]` becomes
/// `{{x}}`).
pub fn restore_unknown_tags(content: &str) -> String {
    static TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[__([^_]+)__\]").expect("pattern"));
    TAG.replace_all(content, "{{$1}}").into_owned()
}

/// The unsubscribe page a campaign links to: one-click for the campaign's
/// group, or the page listing the address's groups.
pub fn unsubscribe_page_url(base: &str, jwt: &str, email: &str, group_id: i32) -> String {
    if group_id > 0 {
        format!("{base}/unsubscribe_new.html?jwt={jwt}")
    } else {
        format!(
            "{base}/unsubscribe.html?jwt={jwt}&email={email}&url_type={base}/api/unsubscribe/user_group&url_unsubscribe={base}/api/unsubscribe"
        )
    }
}

/// Target of the `List-Unsubscribe` header (RFC 8058 one-click), which
/// mailbox providers POST to directly.
pub fn one_click_url(base: &str, jwt: &str) -> String {
    format!("{base}/api/unsubscribe/one_click?jwt={jwt}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_intervals() {
        let task = |threads, emails_per_hour| Task {
            threads,
            emails_per_hour,
            ..Task::default()
        };
        assert_eq!(task(5, 0).send_interval(), Duration::from_millis(10));
        assert_eq!(task(5, 6).send_interval(), Duration::from_secs(600));
        assert_eq!(task(5, 7200).send_interval(), Duration::from_millis(500));
        assert_eq!(
            task(1, 1_000_000).send_interval(),
            Duration::from_millis(50),
            "never faster than the threads allow"
        );
    }

    #[test]
    fn tag_ids_round_trip() {
        assert_eq!(parse_tag_ids("[1,2]"), [1, 2]);
        assert_eq!(parse_tag_ids(""), Vec::<i32>::new());
        assert_eq!(parse_tag_ids("garbage"), Vec::<i32>::new());
        assert_eq!(format_tag_ids(&[3, 4]), "[3,4]");
        assert_eq!(format_tag_ids(&[]), "");
    }

    #[test]
    fn adds_unsubscribe_button() {
        let link = unsubscribe_link("Abmelden");
        assert!(link.contains("{{ UnsubscribeURL . }}") && link.contains(">Abmelden</a>"));
        let body = "<html><body><p>Hi</p></body></html>";
        assert_eq!(
            add_unsubscribe_button(body, "Abmelden"),
            format!("<html><body><p>Hi</p>{link}</body></html>")
        );
        assert_eq!(
            add_unsubscribe_button("<html>x</html>", "Abmelden"),
            format!("<html>x{link}</html>")
        );
        let fragment = add_unsubscribe_button("<p>Hi</p>", "Abmelden");
        assert!(fragment.starts_with("<!DOCTYPE html>") && fragment.contains("<p>Hi</p><div"));
        let has = "<a href=\"{{ UnsubscribeURL . }}\">x</a>";
        assert_eq!(add_unsubscribe_button(has, "Abmelden"), has);
    }

    #[test]
    fn content_preparation() {
        assert_eq!(prepare_content("<p>x</p>", false, "x"), "<p>x</p>");
        assert_eq!(
            prepare_content("<a href=\"__UNSUBSCRIBE_URL__\">u</a>", true, "x"),
            "<a href=\"{{ UnsubscribeURL . }}\">u</a>"
        );
        assert!(prepare_content("<body>x</body>", true, "x").contains("{{ UnsubscribeURL . }}"));
        assert_eq!(
            restore_unknown_tags("Hi [__.Foo__] and [__x_y__]"),
            "Hi {{.Foo}} and [__x_y__]"
        );
    }

    #[test]
    fn links() {
        assert_eq!(
            unsubscribe_page_url("https://m.x", "J", "a@x.com", 2),
            "https://m.x/unsubscribe_new.html?jwt=J"
        );
        assert_eq!(
            unsubscribe_page_url("https://m.x", "J", "a@x.com", 0),
            "https://m.x/unsubscribe.html?jwt=J&email=a@x.com&url_type=https://m.x/api/unsubscribe/user_group&url_unsubscribe=https://m.x/api/unsubscribe"
        );
        assert_eq!(
            one_click_url("https://m.x", "J"),
            "https://m.x/api/unsubscribe/one_click?jwt=J"
        );
    }

    #[test]
    fn progress_and_rate() {
        assert_eq!(list_progress(50, 100), 50);
        assert_eq!(list_progress(98, 100), 100);
        assert_eq!(list_progress(150, 100), 100);
        assert_eq!(list_progress(5, 0), 0);
        assert_eq!(emails_per_minute(5), 6000);
        let task = Task {
            threads: 0,
            ..Task::default()
        };
        assert_eq!(task.concurrency(), 6);
        assert_eq!(
            Task {
                threads: 500,
                ..task
            }
            .concurrency(),
            100
        );
    }
}
