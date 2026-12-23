//! What Amazon SES reports about mail it took over: bounces and complaints,
//! sent through an Amazon SNS topic as signed JSON.

use serde::Deserialize;
use serde_json::Value;

use crate::contacts::is_valid_email;

/// A message of an SNS topic, as posted to an HTTPS subscriber.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SnsMessage {
    pub r#type: String,
    pub message_id: String,
    pub topic_arn: String,
    pub message: String,
    pub subject: Option<String>,
    pub timestamp: String,
    pub token: Option<String>,
    #[serde(rename = "SubscribeURL")]
    pub subscribe_url: Option<String>,
    /// `1` is SHA-1, `2` SHA-256.
    pub signature_version: String,
    pub signature: String,
    #[serde(rename = "SigningCertURL")]
    pub signing_cert_url: String,
}

pub const NOTIFICATION: &str = "Notification";
pub const SUBSCRIPTION: &str = "SubscriptionConfirmation";
pub const UNSUBSCRIPTION: &str = "UnsubscribeConfirmation";

impl SnsMessage {
    /// The text Amazon signs; `None` for a message it would not send.
    pub fn signed_text(&self) -> Option<String> {
        let mut parts = vec![
            ("Message", self.message.as_str()),
            ("MessageId", &self.message_id),
        ];
        match self.r#type.as_str() {
            NOTIFICATION => {
                if let Some(subject) = &self.subject {
                    parts.push(("Subject", subject));
                }
                parts.push(("Timestamp", &self.timestamp));
            }
            SUBSCRIPTION | UNSUBSCRIPTION => {
                parts.push(("SubscribeURL", self.subscribe_url.as_deref()?));
                parts.push(("Timestamp", &self.timestamp));
                parts.push(("Token", self.token.as_deref()?));
            }
            _ => return None,
        }
        parts.push(("TopicArn", &self.topic_arn));
        parts.push(("Type", &self.r#type));
        Some(parts.iter().map(|(k, v)| format!("{k}\n{v}\n")).collect())
    }
}

/// Whether `host` is an SNS endpoint of Amazon. Only those are asked for a
/// certificate or told that a subscription is wanted.
pub fn is_sns_host(host: &str) -> bool {
    let region = host.strip_prefix("sns.").and_then(|rest| {
        rest.strip_suffix(".amazonaws.com")
            .or_else(|| rest.strip_suffix(".amazonaws.com.cn"))
    });
    region.is_some_and(|r| {
        !r.is_empty()
            && r.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bounce,
    Complaint,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bounce => "bounce",
            Self::Complaint => "complaint",
        }
    }
}

/// Addresses that must get no more mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub kind: Kind,
    /// SES's id of the mail, which it also gave Postfix when taking it.
    pub ses_id: String,
    /// When SES took the mail, in milliseconds; 0 when it does not say.
    pub sent_millis: i64,
    /// Address (lower case) and reason.
    pub recipients: Vec<(String, String)>,
}

/// The report in an SNS message. `None` for everything that must not block
/// anyone: deliveries, SNS's test message, bounces that may pass (a full
/// mailbox; out-of-office answers count as such too) and mail taken out of
/// the junk folder.
pub fn report(message: &str) -> Option<Report> {
    let value: Value = serde_json::from_str(message).ok()?;
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    // `eventType` when published by a configuration set.
    let kind = ["notificationType", "eventType"]
        .iter()
        .find_map(|key| value[key].as_str())?;
    let (kind, list, reason) = match kind {
        "Bounce" if value["bounce"]["bounceType"] == "Permanent" => (
            Kind::Bounce,
            &value["bounce"]["bouncedRecipients"],
            text(&value["bounce"]["bounceSubType"]),
        ),
        "Complaint" if value["complaint"]["complaintFeedbackType"] != "not-spam" => {
            let feedback = text(&value["complaint"]["complaintFeedbackType"]);
            let reason = if feedback.is_empty() {
                "reported as spam".to_owned()
            } else {
                feedback
            };
            (
                Kind::Complaint,
                &value["complaint"]["complainedRecipients"],
                reason,
            )
        }
        _ => return None,
    };
    let recipients = list
        .as_array()?
        .iter()
        .filter_map(|r| {
            let address = r["emailAddress"].as_str()?;
            // `Name <address>` as in the mail's header.
            let address = match address.rsplit_once('<') {
                Some((_, rest)) => rest.trim_end().trim_end_matches('>'),
                None => address,
            };
            let address = address.trim().to_lowercase();
            let detail = r["diagnosticCode"].as_str().map(str::trim);
            let reason = detail.filter(|d| !d.is_empty()).unwrap_or(&reason);
            is_valid_email(&address).then(|| (address, reason.to_owned()))
        })
        .collect::<Vec<_>>();
    let sent_millis = value["mail"]["timestamp"]
        .as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map_or(0, |t| t.timestamp_millis());
    (!recipients.is_empty()).then(|| Report {
        kind,
        ses_id: text(&value["mail"]["messageId"]),
        sent_millis,
        recipients,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hosts_of_amazon() {
        for host in [
            "sns.us-east-1.amazonaws.com",
            "sns.cn-north-1.amazonaws.com.cn",
        ] {
            assert!(is_sns_host(host), "{host}");
        }
        for host in [
            "sns.amazonaws.com",
            "sns..amazonaws.com",
            "sns.us-east-1.amazonaws.com.evil.test",
            "sns.evil.test/.amazonaws.com",
            "sns.a.b.amazonaws.com",
            "s3.us-east-1.amazonaws.com",
        ] {
            assert!(!is_sns_host(host), "{host}");
        }
    }

    #[test]
    fn what_amazon_signs() {
        let mut m = SnsMessage {
            r#type: NOTIFICATION.to_owned(),
            message_id: "id".to_owned(),
            topic_arn: "arn".to_owned(),
            message: "hi".to_owned(),
            timestamp: "now".to_owned(),
            ..SnsMessage::default()
        };
        assert_eq!(
            m.signed_text().as_deref(),
            Some("Message\nhi\nMessageId\nid\nTimestamp\nnow\nTopicArn\narn\nType\nNotification\n")
        );
        m.subject = Some("s".to_owned());
        assert!(
            m.signed_text()
                .is_some_and(|t| t.contains("MessageId\nid\nSubject\ns\nTimestamp\n"))
        );
        m.r#type = SUBSCRIPTION.to_owned();
        assert_eq!(m.signed_text(), None, "no address to confirm");
        m.subscribe_url = Some("u".to_owned());
        m.token = Some("t".to_owned());
        assert_eq!(
            m.signed_text().as_deref(),
            Some(
                "Message\nhi\nMessageId\nid\nSubscribeURL\nu\nTimestamp\nnow\nToken\nt\nTopicArn\narn\nType\nSubscriptionConfirmation\n"
            )
        );
        m.r#type = "Other".to_owned();
        assert_eq!(m.signed_text(), None);
    }

    fn bounce(kind: &str) -> Value {
        json!({
            "notificationType": "Bounce",
            "bounce": {"bounceType": kind, "bounceSubType": "General", "bouncedRecipients": [
                {"emailAddress": "Jane <Jane@Example.com>", "diagnosticCode": "smtp; 550 no such user"},
                {"emailAddress": "joe@example.com"}, {"emailAddress": "nonsense"}]},
            "mail": {"messageId": "0100-abc", "timestamp": "2026-12-23T10:00:00.000Z"}
        })
    }

    #[test]
    fn who_gets_no_more_mail() {
        let found = report(&bounce("Permanent").to_string()).expect("bounce");
        assert_eq!(
            found,
            Report {
                kind: Kind::Bounce,
                ses_id: "0100-abc".to_owned(),
                sent_millis: 1_798_020_000_000,
                recipients: vec![
                    (
                        "jane@example.com".to_owned(),
                        "smtp; 550 no such user".to_owned()
                    ),
                    ("joe@example.com".to_owned(), "General".to_owned()),
                ],
            }
        );
        for passing in ["Transient", "Undetermined"] {
            assert_eq!(report(&bounce(passing).to_string()), None);
        }
        let complaint = |feedback: Value| {
            report(
                &json!({
                    "eventType": "Complaint",
                    "complaint": {"complaintFeedbackType": feedback,
                                  "complainedRecipients": [{"emailAddress": "a@example.com"}]},
                    "mail": {}
                })
                .to_string(),
            )
        };
        assert_eq!(
            complaint(json!("abuse")).expect("complaint").kind,
            Kind::Complaint
        );
        assert_eq!(
            complaint(Value::Null).expect("complaint").recipients[0].1,
            "reported as spam"
        );
        assert_eq!(complaint(json!("not-spam")), None);
        assert_eq!(report("Successfully validated SNS topic"), None);
        assert_eq!(report(r#"{"notificationType":"Delivery"}"#), None);
    }
}
