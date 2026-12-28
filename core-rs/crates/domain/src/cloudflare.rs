//! What a domain's zone at Cloudflare needs: which records to add, which to
//! change, and which to leave to a person.
//!
//! Nothing is ever deleted, and a record that keeps another mail service
//! working (its MX, its SPF terms) stays.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::domains::{DnsRecords, dkim_published, dmarc_published, same_host, spf_with_addresses};

/// The priority of the MX record the console asks for.
pub const MX_PRIORITY: u16 = 10;
/// The most bytes one string of a TXT record holds.
const TXT_STRING: usize = 255;

/// A record as Cloudflare lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Existing {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub content: String,
    /// Behind Cloudflare's proxy, which carries no mail.
    #[serde(default)]
    pub proxied: bool,
}

impl Existing {
    fn is(&self, kind: &str, name: &str) -> bool {
        self.kind.eq_ignore_ascii_case(kind) && same_host(&self.name, name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Add,
    Change,
    /// Left alone: see [`Reason`].
    Manual,
}

/// Why a record is left to a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The name belongs to another zone.
    OtherZone,
    /// The name is an alias (CNAME), which allows no other record.
    Alias,
    /// Several records, and no telling which one to change.
    Several,
    /// The domain's mail goes to another service.
    OtherMail,
}

/// One step for a domain's zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// Which of the domain's records: `a`, `mx`, `spf`, `dkim`, `dmarc`,
    /// `autoconfig`, `autodiscover`.
    pub record: &'static str,
    pub action: Action,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub value: String,
    /// What is there now.
    pub current: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    #[serde(skip)]
    pub id: Option<String>,
}

/// A TXT record's content as Cloudflare stores it: quoted strings.
pub fn quote_txt(value: &str) -> String {
    let mut strings = vec![String::new()];
    let mut length = 0;
    for c in value.chars() {
        if length + c.len_utf8() > TXT_STRING {
            strings.push(String::new());
            length = 0;
        }
        length += c.len_utf8();
        if let Some(last) = strings.last_mut() {
            if matches!(c, '"' | '\\') {
                last.push('\\');
            }
            last.push(c);
        }
    }
    strings
        .iter()
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A TXT record's text: its quoted strings joined, or the content as it is
/// when it has none.
pub fn unquote_txt(content: &str) -> String {
    let content = content.trim();
    if !content.starts_with('"') {
        return content.to_owned();
    }
    let mut text = String::new();
    let mut inside = false;
    let mut chars = content.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => inside = !inside,
            '\\' if inside => text.extend(chars.next()),
            c if inside => text.push(c),
            _ => {}
        }
    }
    text
}

/// The zones that may hold `name`, the longest first.
pub fn zone_candidates(name: &str) -> Vec<String> {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = name.split('.').collect();
    (0..labels.len().saturating_sub(1))
        .map(|from| labels[from..].join("."))
        .collect()
}

fn in_zone(name: &str, zone: &str) -> bool {
    zone_candidates(name)
        .iter()
        .any(|candidate| same_host(candidate, zone))
}

/// The names whose records [`plan`] has to see.
pub fn names(domain: &str, records: &DnsRecords) -> Vec<String> {
    let mut names = vec![records.a.host.clone(), domain.to_owned()];
    let own = [&records.dkim, &records.dmarc].into_iter();
    let apps = [&records.autoconfig, &records.autodiscover];
    for record in own.chain(apps.into_iter().flatten()) {
        names.push(format!("{}.{domain}", record.host));
    }
    if records.autodiscover.is_some() {
        names.push(format!("autodiscover.{domain}"));
    }
    names
}

/// A name's records, sorted out.
struct Found<'a> {
    kind: &'a str,
    name: String,
    zone: &'a str,
    existing: &'a [Existing],
}

impl<'a> Found<'a> {
    fn of(&self, kind: &str) -> Vec<&'a Existing> {
        self.existing
            .iter()
            .filter(|r| r.is(kind, &self.name))
            .collect()
    }

    fn step(&self, record: &'static str, value: &str, current: &[&Existing]) -> Step {
        let reason = if !in_zone(&self.name, self.zone) {
            Some(Reason::OtherZone)
        } else if !self.of("CNAME").is_empty() {
            Some(Reason::Alias)
        } else if current.len() > 1 {
            Some(Reason::Several)
        } else {
            None
        };
        let current = match reason {
            Some(Reason::Alias) => self.of("CNAME"),
            _ => current.to_vec(),
        };
        Step {
            record,
            action: match (reason, current.first()) {
                (Some(_), _) => Action::Manual,
                (None, Some(_)) => Action::Change,
                (None, None) => Action::Add,
            },
            kind: self.kind.to_owned(),
            name: self.name.clone(),
            value: value.to_owned(),
            current: current.iter().map(|r| unquote_txt(&r.content)).collect(),
            reason,
            id: match reason {
                None => current.first().map(|r| r.id.clone()),
                Some(_) => None,
            },
        }
    }
}

fn starts_with_tag(record: &Existing, tag: &str) -> bool {
    unquote_txt(&record.content)
        .trim_start()
        .to_ascii_lowercase()
        .starts_with(tag)
}

/// What to do in `zone` so that `domain` has the records it lacks. `ips` are
/// the addresses its mail leaves from. Records that DNS already shows, and
/// ones the zone has but DNS does not show yet, need nothing.
pub fn plan(
    zone: &str,
    domain: &str,
    records: &DnsRecords,
    ips: &[IpAddr],
    existing: &[Existing],
) -> Vec<Step> {
    let zone = Zone {
        name: zone,
        domain,
        existing,
    };
    let mut steps: Vec<Step> = [
        zone.address(records),
        zone.mx(records),
        zone.spf(records, ips),
        zone.dkim(records),
        zone.dmarc(records),
    ]
    .into_iter()
    .flatten()
    .collect();
    // Nice to have: not when the mailboxes are at another service.
    if !steps.iter().any(|s| s.reason == Some(Reason::OtherMail)) {
        steps.extend(zone.mail_apps(records));
    }
    steps
}

/// A zone and the domain in it that needs records.
struct Zone<'a> {
    name: &'a str,
    domain: &'a str,
    existing: &'a [Existing],
}

impl<'a> Zone<'a> {
    fn find<'k>(&self, kind: &'k str, name: String) -> Found<'k>
    where
        'a: 'k,
    {
        Found {
            kind,
            name,
            zone: self.name,
            existing: self.existing,
        }
    }

    /// The TXT records at `at` that start with `tag`.
    fn tagged(at: &Found<'a>, tag: &str) -> Vec<&'a Existing> {
        let mut found = at.of("TXT");
        found.retain(|r| starts_with_tag(r, tag));
        found
    }

    fn address(&self, records: &DnsRecords) -> Option<Step> {
        let a = &records.a;
        if a.valid || a.value.is_empty() {
            return None;
        }
        let at = self.find(&a.kind, a.host.clone());
        let current = at.of(&a.kind);
        let there = current.iter().any(|r| r.content == a.value && !r.proxied);
        (!there).then(|| at.step("a", &a.value, &current))
    }

    fn mx(&self, records: &DnsRecords) -> Option<Step> {
        let mx = records.mx.as_ref().filter(|mx| !mx.valid)?;
        let at = self.find("MX", self.domain.to_owned());
        let current = at.of("MX");
        if current.iter().any(|r| same_host(&r.content, &mx.value)) {
            return None;
        }
        let mut step = at.step("mx", &mx.value, &current);
        // Taking these away would stop the mail service they name, and
        // ours next to them would only get some of the mail.
        if !current.is_empty() && step.reason != Some(Reason::OtherZone) {
            step.action = Action::Manual;
            step.reason = Some(Reason::OtherMail);
            step.id = None;
        }
        Some(step)
    }

    fn spf(&self, records: &DnsRecords, ips: &[IpAddr]) -> Option<Step> {
        if records.spf.valid {
            return None;
        }
        let at = self.find("TXT", self.domain.to_owned());
        let current = Self::tagged(&at, "v=spf1");
        let value = match current.as_slice() {
            [] => records.spf.value.clone(),
            [first, ..] => spf_with_addresses(&unquote_txt(&first.content), ips),
        };
        let there = matches!(current.as_slice(), [one] if unquote_txt(&one.content) == value);
        (!there).then(|| at.step("spf", &value, &current))
    }

    fn dkim(&self, records: &DnsRecords) -> Option<Step> {
        let dkim = &records.dkim;
        if dkim.valid || records.dkim_short.valid || dkim.value.is_empty() {
            return None;
        }
        let at = self.find("TXT", format!("{}.{}", dkim.host, self.domain));
        let current = at.of("TXT");
        (!dkim_published(&texts(&current), &dkim.value))
            .then(|| at.step("dkim", &dkim.value, &current))
    }

    fn dmarc(&self, records: &DnsRecords) -> Option<Step> {
        let dmarc = &records.dmarc;
        if dmarc.valid {
            return None;
        }
        let at = self.find("TXT", format!("{}.{}", dmarc.host, self.domain));
        let current = Self::tagged(&at, "v=dmarc1");
        (!dmarc_published(&texts(&current))).then(|| at.step("dmarc", &dmarc.value, &current))
    }

    /// The records mail apps look for, only where nothing is.
    fn mail_apps(&self, records: &DnsRecords) -> Vec<Step> {
        let taken = |name: &str| self.existing.iter().any(|r| same_host(&r.name, name));
        let mut steps = Vec::new();
        for (key, record) in [
            ("autoconfig", &records.autoconfig),
            ("autodiscover", &records.autodiscover),
        ] {
            let Some(record) = record.as_ref().filter(|r| !r.valid) else {
                continue;
            };
            let name = format!("{}.{}", record.host, self.domain);
            // An `autodiscover` host is another service's way for Outlook.
            let other = key == "autodiscover" && taken(&format!("autodiscover.{}", self.domain));
            if !taken(&name) && !other {
                steps.push(self.find(&record.kind, name).step(key, &record.value, &[]));
            }
        }
        steps
    }
}

fn texts(records: &[&Existing]) -> Vec<String> {
    records.iter().map(|r| unquote_txt(&r.content)).collect()
}

/// Checks an API token before it is sent anywhere.
pub fn token_ok(token: &str) -> bool {
    (20..=200).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::{Setup, expected};

    const IP: &str = "198.51.100.1";

    fn records() -> DnsRecords {
        expected(&Setup {
            domain: "ex.test",
            mail_host: "mail.ex.test",
            server_ip: Some(IP.parse().expect("ip")),
            dedicated_ip: None,
            dkim: Some("v=DKIM1; k=rsa; p=AAAA"),
            dkim_short: None,
            receives_mail: true,
            https_port: 443,
        })
    }

    fn existing(kind: &str, name: &str, content: &str) -> Existing {
        Existing {
            id: format!("id-{kind}-{name}"),
            kind: kind.into(),
            name: name.into(),
            content: content.into(),
            proxied: false,
        }
    }

    fn planned(records: &DnsRecords, there: &[Existing]) -> Vec<Step> {
        plan(
            "ex.test",
            "ex.test",
            records,
            &[IP.parse().expect("ip")],
            there,
        )
    }

    fn step<'a>(steps: &'a [Step], record: &str) -> Option<&'a Step> {
        steps.iter().find(|s| s.record == record)
    }

    #[test]
    fn an_empty_zone_gets_every_record() {
        let steps = planned(&records(), &[]);
        let short: Vec<_> = steps
            .iter()
            .map(|s| (s.record, s.action, s.kind.as_str(), s.name.as_str()))
            .collect();
        assert_eq!(
            short,
            [
                ("a", Action::Add, "A", "mail.ex.test"),
                ("mx", Action::Add, "MX", "ex.test"),
                ("spf", Action::Add, "TXT", "ex.test"),
                ("dkim", Action::Add, "TXT", "default._domainkey.ex.test"),
                ("dmarc", Action::Add, "TXT", "_dmarc.ex.test"),
                ("autoconfig", Action::Add, "CNAME", "autoconfig.ex.test"),
                (
                    "autodiscover",
                    Action::Add,
                    "SRV",
                    "_autodiscover._tcp.ex.test"
                ),
            ]
        );
    }

    #[test]
    fn what_is_there_already_needs_nothing() {
        let r = records();
        let there = [
            existing("A", "mail.ex.test", IP),
            existing("MX", "ex.test", "Mail.Ex.Test"),
            existing("TXT", "ex.test", "\"v=spf1 ip4:198.51.100.1 -all\""),
            existing("TXT", "ex.test", "site-verification=1"),
            existing(
                "TXT",
                "default._domainkey.ex.test",
                "\"v=DKIM1; k=rsa; p=AA\" \"AA\"",
            ),
            existing("TXT", "_dmarc.ex.test", "v=DMARC1; p=none"),
            existing("A", "autoconfig.ex.test", "192.0.2.1"),
            existing("CNAME", "autodiscover.ex.test", "autodiscover.outlook.com"),
        ];
        assert_eq!(planned(&r, &there), []);

        let mut valid = r;
        for record in [
            &mut valid.a,
            &mut valid.spf,
            &mut valid.dkim_short,
            &mut valid.dmarc,
        ] {
            record.valid = true;
        }
        valid.mx = None;
        (valid.autoconfig, valid.autodiscover) = (None, None);
        assert_eq!(planned(&valid, &[]), [], "seen in DNS, with the short key");
    }

    #[test]
    fn other_services_keep_working() {
        let there = [
            existing("MX", "ex.test", "aspmx.l.google.com"),
            existing("TXT", "ex.test", "v=spf1 include:_spf.google.com ~all"),
        ];
        let steps = planned(&records(), &there);
        let mx = step(&steps, "mx").expect("mx");
        assert_eq!(
            (mx.action, mx.reason, &mx.id),
            (Action::Manual, Some(Reason::OtherMail), &None)
        );
        assert_eq!(mx.current, ["aspmx.l.google.com"]);
        assert!(step(&steps, "autoconfig").is_none(), "mailboxes elsewhere");
        let spf = step(&steps, "spf").expect("spf");
        assert_eq!(spf.action, Action::Change);
        assert_eq!(
            spf.value,
            "v=spf1 include:_spf.google.com +ip4:198.51.100.1 ~all"
        );
        assert_eq!(spf.id.as_deref(), Some("id-TXT-ex.test"));
    }

    #[test]
    fn unclear_records_are_left_to_a_person() {
        let reason = |there: &[Existing], record| {
            let steps = planned(&records(), there);
            let step = step(&steps, record).cloned().expect("step");
            assert!(step.reason.is_none() || step.id.is_none());
            (step.action, step.reason)
        };
        assert_eq!(
            reason(&[existing("CNAME", "mail.ex.test", "host.test")], "a"),
            (Action::Manual, Some(Reason::Alias))
        );
        assert_eq!(
            reason(
                &[
                    existing("A", "mail.ex.test", "192.0.2.1"),
                    existing("A", "mail.ex.test", "192.0.2.2")
                ],
                "a"
            ),
            (Action::Manual, Some(Reason::Several))
        );
        assert_eq!(
            reason(
                &[
                    existing("TXT", "ex.test", "v=spf1 ip4:198.51.100.1 -all"),
                    existing("TXT", "ex.test", "v=spf1 -all")
                ],
                "spf"
            ),
            (Action::Manual, Some(Reason::Several)),
            "two SPF records are an error whatever they say"
        );
        assert_eq!(
            reason(&[existing("A", "mail.ex.test", "192.0.2.1")], "a"),
            (Action::Change, None)
        );
        let proxied = Existing {
            proxied: true,
            ..existing("A", "mail.ex.test", IP)
        };
        assert_eq!(reason(&[proxied], "a"), (Action::Change, None));

        let mut shared = records();
        shared.a.host = "mail.other.test".into();
        let steps = planned(&shared, &[]);
        assert_eq!(
            step(&steps, "a").expect("a").reason,
            Some(Reason::OtherZone)
        );
    }

    #[test]
    fn txt_content() {
        let long = format!("v=DKIM1; k=rsa; p={}", "M".repeat(392));
        let quoted = quote_txt(&long);
        assert_eq!(quoted.matches("\" \"").count(), 1);
        assert_eq!(unquote_txt(&quoted), long);
        let odd = r#"a "quoted" \ text"#;
        assert_eq!(unquote_txt(&quote_txt(odd)), odd);
        assert_eq!(unquote_txt("v=spf1 -all"), "v=spf1 -all");
        assert_eq!(quote_txt("x"), "\"x\"");
    }

    #[test]
    fn zones_and_tokens() {
        assert_eq!(
            zone_candidates("mail.News.ex.co.uk."),
            ["mail.news.ex.co.uk", "news.ex.co.uk", "ex.co.uk", "co.uk"]
        );
        assert!(in_zone("mail.ex.test", "ex.test"));
        assert!(!in_zone("mail.vex.test", "ex.test"));
        assert!(token_ok("abcdefghijklmnopqrstuvwxyz_-0123456789AB"));
        assert!(!token_ok("short"));
        assert!(!token_ok("with a space in it, and more text"));
    }
}
