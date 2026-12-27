//! One mail for one recipient, as campaigns and the send API make it.
//!
//! Each mail is rendered once: rendering the personalised result again
//! would execute template syntax inside a subscriber's own attributes
//! (which the public subscribe form accepts). Mails carry
//! `List-Unsubscribe` and `List-Unsubscribe-Post` (RFC 8058 one-click),
//! which Gmail and Yahoo require of bulk senders. Unsubscribe links are not
//! click-tracked: an unsubscribe is not a click, and the link must work
//! without tracking.

use std::collections::BTreeMap;
use std::sync::Arc;

use ferropost_domain::campaigns::{one_click_url, restore_unknown_tags, unsubscribe_page_url};
use ferropost_domain::send_api::Attachment;
use ferropost_sender::smtp::Outgoing;
use ferropost_sender::spintax;
use ferropost_sender::template::{RenderData, Subscriber, TaskInfo, render};
use ferropost_sender::tokens::{TokenKeys, UnsubscribeClaims, issue_unsubscribe};
use ferropost_sender::tracking::Tracker;

/// Contact row used for personalising: attributes, active, status.
pub type ContactData = (serde_json::Value, i32, i32);

/// A mail before it is personalised.
pub struct Mail<'a> {
    pub recipient: &'a str,
    /// `None` for somebody who is no contact.
    pub contact: Option<&'a ContactData>,
    pub sender: &'a str,
    pub sender_name: &'a str,
    pub subject: &'a str,
    /// The template, prepared with `prepare_content`.
    pub content: &'a str,
    /// Empty: replies go to the sender.
    pub reply_to: &'a str,
    pub attachments: &'a Arc<[Attachment]>,
    pub message_id: String,
    pub template_id: i32,
    /// Stands in unsubscribe links: the campaign, or the API.
    pub task_id: i32,
    /// Stands in tracking links.
    pub campaign_id: i64,
    /// The group an unsubscribe is from; 0 for none.
    pub group_id: i32,
    pub unsubscribe: bool,
    pub track_click: bool,
    pub track_open: bool,
    /// For `.Task.*` in the template.
    pub task: Option<TaskInfo>,
    /// For `.API.*` in the template.
    pub api: BTreeMap<String, serde_json::Value>,
}

/// What the links in a mail are made with.
pub struct Links<'a> {
    /// Public URL, from the sender's domain.
    pub base_url: &'a str,
    pub keys: &'a TokenKeys,
    pub tracking_key: &'a [u8; 32],
    pub now: i64,
}

impl Mail<'_> {
    pub fn compose(self, links: &Links<'_>, rng: &mut impl rand::Rng) -> Outgoing {
        let base_url = links.base_url;
        let subscriber = match self.contact {
            Some((attribs, active, status)) => {
                Subscriber::from_contact(self.recipient, attribs, *active, *status)
            }
            None => Subscriber {
                email: self.recipient.to_owned(),
                ..Subscriber::default()
            },
        };
        let jwt = self.unsubscribe.then(|| {
            issue_unsubscribe(
                links.keys,
                UnsubscribeClaims {
                    email: self.recipient.to_owned(),
                    template_id: self.template_id.into(),
                    task_id: self.task_id.into(),
                    group_id: self.group_id.into(),
                },
                links.now,
            )
        });
        let data = RenderData {
            subscriber: Some(subscriber),
            task: self.task,
            unsubscribe_url: jwt
                .as_deref()
                .map(|jwt| unsubscribe_page_url(base_url, jwt, self.recipient, self.group_id))
                .unwrap_or_default(),
            api: self.api,
        };
        let html = personalise(self.content, &data, rng);
        let subject = personalise(self.subject, &data, rng);

        let tracker = Tracker::new(
            base_url,
            self.campaign_id,
            self.recipient,
            &self.message_id,
            links.tracking_key,
        );
        let html = apply_tracking(&tracker, html, base_url, self.track_click, self.track_open);

        let mut headers = match &jwt {
            Some(jwt) if self.group_id > 0 => list_unsubscribe(base_url, jwt),
            _ => Vec::new(),
        };
        headers.extend(reply_header(self.reply_to));
        Outgoing {
            from_email: self.sender.to_owned(),
            from_name: Some(self.sender_name.to_owned()),
            to: vec![self.recipient.to_owned()],
            subject,
            html,
            headers,
            message_id: self.message_id,
            attachments: self.attachments.clone(),
        }
    }
}

/// Renders, applies spintax, then restores unknown tags, for both the body
/// and the subject.
pub fn personalise(content: &str, data: &RenderData, rng: &mut impl rand::Rng) -> String {
    let out = render(content, data);
    let out = if spintax::has_spintax(&out) {
        spintax::spin(&out, rng)
    } else {
        out
    };
    restore_unknown_tags(&out)
}

/// Click tracking (sparing the unsubscribe links) and the open pixel.
fn apply_tracking(
    tracker: &Tracker,
    html: String,
    base_url: &str,
    click: bool,
    open: bool,
) -> String {
    let html = if click {
        let unsubscribe = [
            format!("{base_url}/unsubscribe"),
            format!("{base_url}/api/unsubscribe"),
        ];
        tracker.track_links_except(&html, &[&unsubscribe[0], &unsubscribe[1]])
    } else {
        html
    };
    if open { tracker.add_pixel(&html) } else { html }
}

/// The RFC 8058 headers for mail with an unsubscribe token for a group.
fn list_unsubscribe(base_url: &str, jwt: &str) -> Vec<(String, String)> {
    vec![
        (
            "List-Unsubscribe".to_owned(),
            format!("<{}>", one_click_url(base_url, jwt)),
        ),
        (
            "List-Unsubscribe-Post".to_owned(),
            "List-Unsubscribe=One-Click".to_owned(),
        ),
    ]
}

/// `Reply-To`, unless replies go to the sender.
pub fn reply_header(reply_to: &str) -> Option<(String, String)> {
    (!reply_to.is_empty()).then(|| ("Reply-To".to_owned(), reply_to.to_owned()))
}
