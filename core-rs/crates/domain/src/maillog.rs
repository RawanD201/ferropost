//! Postfix `mail.log` parsing.
//!
//! The patterns and rules stay as they are, so the `mailstat_*` tables of
//! older installs keep filling the same way. Each line yields at most one
//! [`Event`]; the caller decides which lines to read (it tracks a file
//! position).
//!
//! Much of a line is text a stranger chose: a HELO name, an address, a
//! server's answer. So the program comes from the line's own tag, and every
//! field is matched at the place Postfix writes it, never searched for.

use std::collections::HashSet;
use std::sync::LazyLock;

use chrono::{DateTime, Local, NaiveDate, TimeZone};
use regex::Regex;

/// A delivery attempt (`smtp`, `local`, `virtual`, ... or `lmtp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Delivery {
    pub queue_id: String,
    pub recipient: String,
    pub status: String,
    pub delay: f64,
    pub delays: String,
    pub dsn: String,
    pub relay: String,
    pub description: String,
    /// Provider group of the recipient (outgoing mail only).
    pub provider: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Outgoing delivery result → `mailstat_send_mails` (and
    /// `mailstat_deferred_mails` when deferred).
    Sent(Delivery),
    /// Local delivery to a mailbox over LMTP → `mailstat_receive_mails`.
    Received(Delivery),
    MessageId {
        queue_id: String,
        message_id: String,
    },
    Sender {
        queue_id: String,
        sender: String,
        size: i64,
    },
    Removed {
        queue_id: String,
    },
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("static pattern")
}

/// An address as Postfix logs it: a quoted local part may hold anything, `>`
/// included.
const ADDRESS: &str = r#"(?:"(?:[^"\\]|\\.)*"[^>"]*|[^>"]+)"#;

/// Time and host, then the program (`postfix/smtp[1]:`, or
/// `postfix/relay/smtp[1]:` with a `syslog_name`) and its message.
static LINE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:\S+|[A-Z][a-z]{2} +\d+ +[\d:]+) +\S+ +postfix/(?:[^\s\[\]/]+/)*([a-z]+)\[\d+\]: *(.*)$",
    )
});
/// Queue ID, recipient, relay, the fields up to the status, status and the
/// text after it.
static DELIVERY: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^([^:\s]+): *to=<({ADDRESS})>,(?: orig_to=<{ADDRESS}?>,)?(?: relay=([^,]+),)?((?: [a-z_]+=[^,\s]*,)*) status=(\S+) (.*)$"
    ))
});
static DELAY: LazyLock<Regex> = LazyLock::new(|| re(r" delay=(\d+(?:\.\d+)?),"));
static DELAYS: LazyLock<Regex> =
    LazyLock::new(|| re(r" delays=(\d+(?:\.\d+)?(?:/\d+(?:\.\d+)?){3}),"));
static DSN: LazyLock<Regex> = LazyLock::new(|| re(r" dsn=([^,]+),"));
static REMOVED: LazyLock<Regex> = LazyLock::new(|| re(r"^([^:\s]+): *removed$"));
static SENDER: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"^([^:\s]+): *from=<({ADDRESS})>, +size=(\d+),")));
static MESSAGE_ID: LazyLock<Regex> =
    LazyLock::new(|| re(r"^([^:\s]+): *(?:resent-)?message-id=<([^>]+)>"));
static MYHOSTNAME: LazyLock<Regex> = LazyLock::new(|| re(r"myhostname *= *([^\r\n]+)"));
static VIRTUAL_TRANSPORT: LazyLock<Regex> =
    LazyLock::new(|| re(r"virtual_transport *= *([^\r\n]+)"));

/// Deliveries the statistics leave out: the local LMTP hand-off and mail
/// to root.
#[derive(Debug, Clone, Default)]
pub struct Ignored {
    relays: HashSet<String>,
    recipients: HashSet<String>,
}

impl Ignored {
    /// Built from Postfix's `main.cf`: the relay
    /// `myhostname[<last part of virtual_transport>]` and root's addresses.
    pub fn from_main_cf(main_cf: &str) -> Self {
        let mut hostname = None;
        let mut transport = None;
        for line in main_cf.lines().map(str::trim) {
            if hostname.is_none()
                && let Some(c) = MYHOSTNAME.captures(line)
            {
                hostname = Some(c[1].to_owned());
                continue;
            }
            if transport.is_none()
                && let Some(c) = VIRTUAL_TRANSPORT.captures(line)
            {
                transport = Some(c[1].to_owned());
            }
        }
        let mut ignored = Self::default();
        ignored.recipients.insert("root@localhost".to_owned());
        if let (Some(host), Some(transport)) = (hostname, transport) {
            let last = transport.rsplit(':').next().unwrap_or_default();
            ignored.relays.insert(format!("{host}[{last}]"));
            ignored.recipients.insert(format!("root@{host}"));
        }
        ignored
    }
}

/// Parses one line. Returns its time (Unix milliseconds) and event, or
/// `None` for lines the statistics do not use.
pub fn parse_line(line: &str, ignored: &Ignored, now: i64) -> Option<(i64, Event)> {
    let line = line.trim();
    let time = line_time_millis(line, now)?;
    let tagged = LINE.captures(line)?;
    // The detour of forwarded mail inside Postfix is no delivery.
    if line[..tagged.get(2)?.start()].contains(" postfix/forward/") {
        return None;
    }
    let (program, message) = (tagged.get(1)?.as_str(), tagged.get(2)?.as_str());
    let event = match program {
        "lmtp" => Event::Received(delivery(message, ignored, false)?),
        "smtp" | "local" | "virtual" | "pipe" | "error" | "discard" => {
            Event::Sent(delivery(message, ignored, true)?)
        }
        "qmgr" => {
            if let Some(c) = SENDER.captures(message) {
                Event::Sender {
                    queue_id: c[1].to_owned(),
                    sender: c[2].to_owned(),
                    size: c[3].parse().ok()?,
                }
            } else if let Some(c) = REMOVED.captures(message) {
                Event::Removed {
                    queue_id: c[1].to_owned(),
                }
            } else {
                // The queue manager can defer a recipient itself.
                Event::Sent(delivery(message, ignored, true)?)
            }
        }
        "cleanup" => {
            if let Some(c) = MESSAGE_ID.captures(message) {
                Event::MessageId {
                    queue_id: c[1].to_owned(),
                    message_id: c[2].to_owned(),
                }
            } else {
                // Cleanup can bounce a recipient itself.
                Event::Sent(delivery(message, ignored, true)?)
            }
        }
        _ => return None,
    };
    Some((time, event))
}

fn delivery(message: &str, ignored: &Ignored, outgoing: bool) -> Option<Delivery> {
    let c = DELIVERY.captures(message)?;
    let recipient = c[2].to_owned();
    if ignored.recipients.contains(&recipient) {
        return None;
    }
    let relay = c.get(3).map_or("", |m| m.as_str());
    if outgoing && ignored.relays.contains(relay) {
        return None;
    }
    let fields = &c[4];
    let field = |re: &Regex| {
        re.captures(fields)
            .map(|c| clean(&c[1]))
            .unwrap_or_default()
    };
    Some(Delivery {
        provider: if outgoing {
            delivery_group(&recipient, relay)
        } else {
            ""
        },
        queue_id: c[1].to_owned(),
        recipient,
        status: c[5].to_owned(),
        delay: field(&DELAY).parse().unwrap_or(0.0),
        delays: field(&DELAYS),
        dsn: field(&DSN),
        relay: clean(relay),
        description: c[6]
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'))
            .map(clean)
            .unwrap_or_default(),
    })
}

/// PostgreSQL text cannot hold NUL.
fn clean(s: &str) -> String {
    s.replace('\0', "")
}

/// Line time in Unix milliseconds. RFC 3339 timestamps are used as is.
/// Classic syslog timestamps have no year: the current year is assumed and
/// a date more than a day in the future is moved back a year (the log
/// file's modification year would break across New Year).
pub fn line_time_millis(line: &str, now: i64) -> Option<i64> {
    let first = line.split_whitespace().next()?;
    if first.len() >= 4 && first.as_bytes()[..4].iter().all(u8::is_ascii_digit) {
        return DateTime::parse_from_rfc3339(first)
            .ok()
            .map(|t| t.timestamp_millis());
    }

    let mut parts = line.split_whitespace();
    let month = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let day: u32 = parts.next()?.parse().ok()?;
    let mut hms = parts.next()?.split(':').map(|p| p.parse::<u32>().ok());
    let (h, m, s) = (hms.next()??, hms.next()??, hms.next()??);
    parts.next()?; // host: syslog lines always have one

    let year_of_now = Local
        .timestamp_opt(now, 0)
        .single()?
        .format("%Y")
        .to_string()
        .parse::<i32>()
        .ok()?;
    let at = |year: i32| {
        NaiveDate::from_ymd_opt(year, month, day)?
            .and_hms_opt(h, m, s)
            .and_then(|t| Local.from_local_datetime(&t).earliest())
            .map(|t| t.timestamp_millis())
    };
    let guess = at(year_of_now)?;
    if guess > (now + 86_400) * 1000 {
        at(year_of_now - 1)
    } else {
        Some(guess)
    }
}

/// Provider groups that are only told apart in the statistics; warmup keeps
/// its limits for [`crate::warmup::PROVIDER_GROUPS`] and counts these as
/// `other`.
pub const STATISTICS_GROUPS: [&str; 10] = [
    "google_workspace",
    "microsoft_365",
    "gmx",
    "mail_ru",
    "yandex",
    "qq",
    "netease",
    "naver",
    "orange",
    "t_online",
];

/// Domains of each group; their subdomains belong to it too.
const GROUP_DOMAINS: &[(&str, &[&str])] = &[
    ("google", &["gmail.com", "googlemail.com", "google.com"]),
    (
        "outlook",
        &["outlook.com", "hotmail.com", "live.com", "msn.com"],
    ),
    (
        "yahoo",
        &[
            "yahoo.com",
            "ymail.com",
            "rocketmail.com",
            "aol.com",
            "verizonmedia.com",
        ],
    ),
    ("apple", &["icloud.com", "me.com", "mac.com", "apple.com"]),
    ("proton", &["protonmail.com", "proton.me", "pm.me"]),
    (
        "zoho",
        &["zoho.com", "zohomail.com", "zohocorp.com", "zmail.com"],
    ),
    ("amazon", &["kindle.com", "amazon.com", "awsapps.com"]),
    ("gmx", &["web.de"]),
    (
        "mail_ru",
        &["mail.ru", "inbox.ru", "list.ru", "bk.ru", "internet.ru"],
    ),
    ("yandex", &["ya.ru"]),
    ("qq", &["qq.com", "foxmail.com"]),
    ("netease", &["163.com", "126.com", "yeah.net"]),
    ("naver", &["naver.com"]),
    ("orange", &["orange.fr", "wanadoo.fr"]),
    ("t_online", &["t-online.de", "magenta.de"]),
];

/// Names used under many country endings (`yahoo.co.jp`, `gmx.net`).
const GROUP_BRANDS: &[(&str, &str)] = &[
    ("outlook.", "outlook"),
    ("hotmail.", "outlook"),
    ("live.", "outlook"),
    ("yahoo.", "yahoo"),
    ("zoho.", "zoho"),
    ("gmx.", "gmx"),
    ("yandex.", "yandex"),
];

/// `com`, `de`, `co.uk`, `com.br`: what follows a brand's name.
fn is_ending(text: &str) -> bool {
    let ending = text
        .strip_prefix("co.")
        .or_else(|| text.strip_prefix("com."))
        .unwrap_or(text);
    (2..=3).contains(&ending.len()) && ending.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Whether `host` is `domain` or below it.
fn is_within(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// Provider group of an address or host.
pub fn provider_group(email_or_host: &str) -> &'static str {
    let lower = email_or_host.trim().to_lowercase();
    let host = lower.split_once('@').map_or(lower.as_str(), |(_, h)| h);
    let by_domain = GROUP_DOMAINS
        .iter()
        .find(|(_, domains)| domains.iter().any(|d| is_within(host, d)))
        .map(|(group, _)| *group);
    let by_brand = || {
        GROUP_BRANDS
            .iter()
            .find(|(brand, _)| host.strip_prefix(brand).is_some_and(is_ending))
            .map(|(_, group)| *group)
    };
    by_domain.or_else(by_brand).unwrap_or("other")
}

/// Provider group of a delivery: the recipient's, else that of the service
/// whose server took the mail for a domain of its own.
pub fn delivery_group(recipient: &str, relay: &str) -> &'static str {
    let group = provider_group(recipient);
    if group != "other" {
        return group;
    }
    let host = relay.split(['[', ':']).next().unwrap_or_default();
    let host = host.to_ascii_lowercase();
    let at = |domains: &[&str]| domains.iter().any(|d| is_within(&host, d));
    // Where they receive mail, not where they relay it for their customers.
    if at(&["l.google.com", "googlemail.com", "smtp.google.com"]) {
        "google_workspace"
    } else if at(&["mail.protection.outlook.com", "mx.microsoft"]) {
        "microsoft_365"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_763_200_000; // 2025-11-15

    fn ignored() -> Ignored {
        Ignored::from_main_cf(
            "# comment\nmyhostname = mail.example.com\nvirtual_transport = lmtp:inet:dovecot:24\n",
        )
    }

    fn event(line: &str) -> Option<Event> {
        parse_line(line, &ignored(), NOW).map(|(_, e)| e)
    }

    #[test]
    fn outgoing_delivery() {
        let line = "Nov 15 10:00:02 mail postfix/smtp[789]: 4ABC123: to=<Bob@Gmail.com>, \
                    relay=gmail-smtp-in.l.google.com[142.250.1.1]:25, delay=1.2, \
                    delays=0.1/0/0.5/0.6, dsn=2.0.0, status=sent (250 2.0.0 OK  1700000000 x)";
        let Some(Event::Sent(d)) = event(line) else {
            panic!("expected a delivery");
        };
        assert_eq!(d.queue_id, "4ABC123");
        assert_eq!(d.recipient, "Bob@Gmail.com");
        assert_eq!(d.status, "sent");
        assert_eq!(d.delay, 1.2);
        assert_eq!(d.delays, "0.1/0/0.5/0.6");
        assert_eq!(d.dsn, "2.0.0");
        assert_eq!(d.relay, "gmail-smtp-in.l.google.com[142.250.1.1]:25");
        assert_eq!(d.description, "250 2.0.0 OK  1700000000 x");
        assert_eq!(d.provider, "google");
    }

    #[test]
    fn other_line_kinds() {
        assert_eq!(
            event("Nov 15 10:00:01 mail postfix/cleanup[123]: 4ABC123: message-id=<abc@x.com>"),
            Some(Event::MessageId {
                queue_id: "4ABC123".into(),
                message_id: "abc@x.com".into()
            })
        );
        assert_eq!(
            event(
                "Nov 15 10:00:01 mail postfix/qmgr[456]: 4ABC123: from=<news@ex.com>, size=2048, nrcpt=1 (queue active)"
            ),
            Some(Event::Sender {
                queue_id: "4ABC123".into(),
                sender: "news@ex.com".into(),
                size: 2048
            })
        );
        assert_eq!(
            event("Nov 15 10:00:04 mail postfix/qmgr[456]: 4ABC123: removed"),
            Some(Event::Removed {
                queue_id: "4ABC123".into()
            })
        );
        let lmtp = "Nov 15 10:00:03 mail postfix/lmtp[790]: 5DEF: to=<alice@ex.com>, \
                    relay=mail.example.com[private/dovecot-lmtp], delay=0.1, delays=0/0/0/0.1, \
                    dsn=2.0.0, status=sent (250 2.0.0 <alice@ex.com> OK)";
        assert!(
            matches!(event(lmtp), Some(Event::Received(d)) if d.recipient == "alice@ex.com" && d.provider.is_empty())
        );
        // Bounce notices have an empty sender and are skipped.
        assert_eq!(
            event("Nov 15 10:00:05 mail postfix/qmgr[456]: 9XYZ: from=<>, size=10, nrcpt=1"),
            None
        );
        assert_eq!(
            event("Nov 15 10:00:05 mail postfix/smtpd[1]: connect from unknown[1.2.3.4]"),
            None
        );
        assert_eq!(event("not a log line"), None);
    }

    #[test]
    fn text_of_strangers_makes_no_event() {
        for line in [
            // A HELO name with fields in it, refused by smtpd.
            "Nov 15 10:00:02 mail postfix/smtpd[7]: NOQUEUE: reject: RCPT from unknown[6.6.6.6]: \
             554 5.7.1 <victim@gmail.com>: Relay access denied; from=<a@b.com> \
             to=<victim@gmail.com> proto=SMTP helo=<x status=bounced dsn=5.1.1, y>",
            "Nov 15 10:00:02 mail postfix/submission/smtpd[7]: NOQUEUE: reject: RCPT from \
             unknown[6.6.6.6]: to=<victim@gmail.com> helo=<postfix/smtp[1]: Q1: \
             to=<victim@gmail.com>, relay=x, delay=1, delays=0/0/0/1, dsn=5.1.1, status=bounced (x)>",
            // Another program's tag, or the rest of a delivery, in a header.
            "Nov 15 10:00:02 mail postfix/cleanup[7]: Q1: warning: header Subject: \
             postfix/lmtp[1]: Q2: to=<victim@gmail.com>, relay=x, dsn=5.1.1, status=bounced (x)",
            "Nov 15 10:00:02 mail postfix/cleanup[7]: Q1: warning: header Subject: message-id=<x@y>",
            // A remote server's answer.
            "Nov 15 10:00:02 mail postfix/smtp[7]: Q1: host mx.evil.com[6.6.6.6] said: 450 \
             to=<victim@gmail.com>, dsn=5.1.1, status=bounced (x)",
            "Nov 15 10:00:02 mail dovecot: postfix/qmgr[1]: Q1: removed",
        ] {
            assert_eq!(event(line), None, "{line}");
        }
        // A tag in a Message-ID is only text.
        assert_eq!(
            event("Nov 15 10:00:01 mail postfix/cleanup[1]: Q1: message-id=<postfix/lmtp[1]:@x>"),
            Some(Event::MessageId {
                queue_id: "Q1".into(),
                message_id: "postfix/lmtp[1]:@x".into()
            })
        );
    }

    #[test]
    fn fields_are_read_where_postfix_writes_them() {
        let answer = "Nov 15 10:00:02 mail postfix/smtp[7]: Q1: to=<bob@gmail.com>, \
                      orig_to=<b@ex.com>, relay=mx.evil.com[6.6.6.6]:25, conn_use=2, delay=1.5, \
                      delays=0.1/0/0.5/0.9, dsn=2.0.0, status=sent (250 to=<victim@gmail.com>, \
                      dsn=5.1.1, status=bounced (no))";
        let Some(Event::Sent(d)) = event(answer) else {
            panic!("expected a delivery");
        };
        assert_eq!(
            (d.recipient.as_str(), d.status.as_str(), d.dsn.as_str()),
            ("bob@gmail.com", "sent", "2.0.0")
        );
        assert_eq!((d.delay, d.delays.as_str()), (1.5, "0.1/0/0.5/0.9"));
        assert_eq!(
            d.description,
            "250 to=<victim@gmail.com>, dsn=5.1.1, status=bounced (no)"
        );

        let quoted = r#""a>, relay=x, dsn=5.1.1, status=bounced (\" "@ex.com"#;
        let line = format!(
            "Nov 15 10:00:02 mail postfix/lmtp[7]: Q1: to=<{quoted}>, relay=h[private/x], \
             delay=1, delays=0/0/0/1, dsn=2.0.0, status=sent (ok)"
        );
        let Some(Event::Received(d)) = event(&line) else {
            panic!("expected a delivery");
        };
        assert_eq!((d.recipient.as_str(), d.status.as_str()), (quoted, "sent"));
    }

    #[test]
    fn every_delivery_agent_counts() {
        for tag in [
            "postfix/smtp",
            "postfix/relay/smtp",
            "postfix/smtp_Custom_Gmail/smtp",
            "postfix/error",
            "postfix/local",
            "postfix/qmgr",
            "postfix/cleanup",
        ] {
            for start in [
                "Nov  5 10:00:02 mail",
                "2025-11-05T10:00:02.123456+00:00 mail",
            ] {
                let line = format!(
                    "{start} {tag}[7]: Q1: to=<bob@gmail.com>, relay=none, delay=1, \
                     delays=0/0/0/1, dsn=4.4.1, status=deferred (timed out)"
                );
                assert!(
                    matches!(event(&line), Some(Event::Sent(d)) if d.dsn == "4.4.1"),
                    "{line}"
                );
            }
        }
    }

    #[test]
    fn the_detour_of_forwarded_mail_is_no_delivery() {
        let line = |program: &str, relay: &str| {
            format!(
                "Nov 15 10:00:02 mail postfix/{program}[7]: Q1: to=<out@ex.org>, \
                 orig_to=<fw@ex.com>, relay={relay}, delay=0.1, delays=0/0/0/0.1, dsn=2.0.0, \
                 status=sent (250 2.0.0 Ok: queued as Q2)"
            )
        };
        let now = 1_763_200_000;
        let detour = line("forward/smtp", "127.0.0.1[127.0.0.1]:10025");
        assert_eq!(parse_line(&detour, &Ignored::default(), now), None);
        let out = line("smtp", "mx.ex.org[192.0.2.1]:25");
        assert!(matches!(
            parse_line(&out, &Ignored::default(), now),
            Some((_, Event::Sent(_)))
        ));
    }

    #[test]
    fn ignores_local_handoff_and_root() {
        let to_dovecot = "Nov 15 10:00:02 mail postfix/smtp[1]: Q1: to=<a@ex.com>, relay=mail.example.com[24], \
                          delay=0.1, delays=0/0/0/0.1, dsn=2.0.0, status=sent (ok)";
        assert_eq!(event(to_dovecot), None);
        let to_root = "Nov 15 10:00:02 mail postfix/local[1]: Q2: to=<root@localhost>, relay=local, \
                       delay=0.1, delays=0/0/0/0.1, dsn=2.0.0, status=sent (delivered)";
        assert_eq!(event(to_root), None);
    }

    #[test]
    fn timestamps() {
        let rfc = "2025-11-15T10:00:02.123456+00:00 mail postfix/qmgr[1]: Q: removed";
        assert_eq!(line_time_millis(rfc, NOW), Some(1_763_200_802_123));
        // A December line read in mid-November is from last year.
        let dec = line_time_millis("Dec 31 23:59:59 mail postfix/qmgr[1]: Q: removed", NOW)
            .expect("time");
        assert!(dec < NOW * 1000);
        assert!(line_time_millis("Foo 15 10:00:00 mail x", NOW).is_none());
        assert!(line_time_millis("Nov 15 10:00 mail x", NOW).is_none());
    }

    #[test]
    fn groups_addresses_by_provider() {
        assert_eq!(provider_group("x@googlemail.com"), "google");
        assert_eq!(provider_group("x@outlook.de"), "outlook");
        assert_eq!(provider_group("yahoo.co.jp"), "yahoo");
        assert_eq!(provider_group("x@pm.me"), "proton");
        assert_eq!(provider_group("x@example.org"), "other");
        assert_eq!(provider_group(""), "other");
        for (address, group) in [
            ("x@welcome.com", "other"),
            ("x@acme.com", "other"),
            ("x@notgmail.com", "other"),
            ("x@live.example.com", "other"),
            ("x@mail.icloud.com", "apple"),
            ("x@hotmail.co.uk", "outlook"),
            ("x@gmx.net", "gmx"),
            ("x@web.de", "gmx"),
            ("x@bk.ru", "mail_ru"),
            ("x@yandex.com.tr", "yandex"),
            ("x@163.com", "netease"),
        ] {
            assert_eq!(provider_group(address), group, "{address}");
        }
        for (relay, group) in [
            ("aspmx.l.google.com[142.250.1.1]:25", "google_workspace"),
            (
                "ex-org.mail.protection.outlook.com[52.1.1.1]:25",
                "microsoft_365",
            ),
            ("smtp.gmail.com[142.250.1.1]:587", "other"),
            ("mx.example.org[192.0.2.1]:25", "other"),
        ] {
            assert_eq!(delivery_group("x@example.org", relay), group, "{relay}");
        }
        assert_eq!(
            delivery_group("x@gmx.de", "aspmx.l.google.com[1.1.1.1]:25"),
            "gmx"
        );
    }
}
