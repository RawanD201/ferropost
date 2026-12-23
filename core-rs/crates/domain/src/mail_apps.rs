//! How mail apps find a mailbox's servers by themselves: Thunderbird's
//! configuration file, Outlook's Autodiscover and Apple's profiles.
//!
//! The answers hold what anyone may know (server names and ports), never
//! whether a mailbox exists.

use sha2::{Digest, Sha256};

/// Where apps ask, any case. Reached without the safe entrance.
pub const THUNDERBIRD: &str = "/mail/config-v1.1.xml";
pub const THUNDERBIRD_WELL_KNOWN: &str = "/.well-known/autoconfig/mail/config-v1.1.xml";
pub const OUTLOOK: &str = "/autodiscover/autodiscover.xml";
pub const APPLE: &str = "/mail/apple.mobileconfig";

/// The names in a domain's DNS that lead apps here.
pub const THUNDERBIRD_HOST: &str = "autoconfig";
pub const OUTLOOK_SERVICE: &str = "_autodiscover._tcp";

/// Whether `path` is one a mail app asks.
pub fn is_mail_app_path(path: &str) -> bool {
    [THUNDERBIRD, THUNDERBIRD_WELL_KNOWN, OUTLOOK, APPLE]
        .iter()
        .any(|known| path.eq_ignore_ascii_case(known))
}

/// A domain's servers and their ports with TLS from the start (`submission`:
/// STARTTLS).
#[derive(Debug, Clone, Copy)]
pub struct Servers<'a> {
    pub domain: &'a str,
    pub host: &'a str,
    pub imaps: u16,
    pub pop3s: u16,
    pub smtps: u16,
    pub submission: u16,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The value of an SRV record: no other server, this port and host.
pub fn srv_value(port: u16, host: &str) -> String {
    format!("0 1 {port} {host}")
}

/// Thunderbird's configuration file, which other apps read too.
pub fn thunderbird(s: &Servers<'_>) -> String {
    let (domain, host) = (escape(s.domain), escape(s.host));
    let server = |tag: &str, kind: &str, port: u16, socket: &str| {
        format!(
            r#"    <{tag} type="{kind}">
      <hostname>{host}</hostname>
      <port>{port}</port>
      <socketType>{socket}</socketType>
      <authentication>password-cleartext</authentication>
      <username>%EMAILADDRESS%</username>
    </{tag}>
"#
        )
    };
    let servers = [
        server("incomingServer", "imap", s.imaps, "SSL"),
        server("incomingServer", "pop3", s.pop3s, "SSL"),
        server("outgoingServer", "smtp", s.smtps, "SSL"),
        server("outgoingServer", "smtp", s.submission, "STARTTLS"),
    ]
    .concat();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<clientConfig version="1.1">
  <emailProvider id="{domain}">
    <domain>{domain}</domain>
    <displayName>{domain}</displayName>
    <displayShortName>{domain}</displayShortName>
{servers}  </emailProvider>
</clientConfig>
"#
    )
}

const OUTLOOK_REPLY: &str =
    "http://schemas.microsoft.com/exchange/autodiscover/responseschema/2006";
const OUTLOOK_SETTINGS: &str =
    "http://schemas.microsoft.com/exchange/autodiscover/outlook/responseschema/2006a";

/// The address an Autodiscover request asks about.
pub fn outlook_address(request: &str) -> Option<String> {
    // Outlook writes the tag without a prefix.
    let (_, rest) = request.split_once("<EMailAddress>")?;
    let (address, _) = rest.split_once("</EMailAddress>")?;
    let address = address.trim().to_ascii_lowercase();
    crate::contacts::is_valid_email(&address).then_some(address)
}

/// Autodiscover's answer for a mailbox.
pub fn outlook(s: &Servers<'_>, address: &str) -> String {
    let (host, address) = (escape(s.host), escape(address));
    let protocol = |kind: &str, port: u16| {
        format!(
            r#"      <Protocol>
        <Type>{kind}</Type>
        <Server>{host}</Server>
        <Port>{port}</Port>
        <DomainRequired>off</DomainRequired>
        <LoginName>{address}</LoginName>
        <SPA>off</SPA>
        <SSL>on</SSL>
        <Encryption>SSL</Encryption>
        <AuthRequired>on</AuthRequired>
      </Protocol>
"#
        )
    };
    let protocols = [protocol("IMAP", s.imaps), protocol("SMTP", s.smtps)].concat();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Autodiscover xmlns="{OUTLOOK_REPLY}">
  <Response xmlns="{OUTLOOK_SETTINGS}">
    <Account>
      <AccountType>email</AccountType>
      <Action>settings</Action>
{protocols}    </Account>
  </Response>
</Autodiscover>
"#
    )
}

/// Autodiscover's answer when there is nothing to say; `time` is the time
/// of day.
pub fn outlook_refusal(time: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Autodiscover xmlns="{OUTLOOK_REPLY}">
  <Response>
    <Error Time="{time}" Id="1">
      <ErrorCode>500</ErrorCode>
      <Message>The email address can't be found.</Message>
      <DebugData />
    </Error>
  </Response>
</Autodiscover>
"#
    )
}

/// An identifier that stays the same for an address, so that a profile
/// opened twice replaces itself.
fn profile_id(what: &str, address: &str) -> String {
    let hash = hex::encode(Sha256::digest(format!("ferropost:{what}:{address}")));
    format!(
        "{}-{}-5{}-8{}-{}",
        &hash[..8],
        &hash[8..12],
        &hash[13..16],
        &hash[17..20],
        &hash[20..32]
    )
    .to_uppercase()
}

/// A profile that sets up Mail on iPhone, iPad and Mac, which ask for the
/// password themselves.
pub fn apple(s: &Servers<'_>, address: &str) -> String {
    let (account, profile) = (
        profile_id("account", address),
        profile_id("profile", address),
    );
    let (host, domain, address) = (escape(s.host), escape(s.domain), escape(address));
    let (imaps, smtps) = (s.imaps, s.smtps);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>PayloadContent</key>
  <array>
    <dict>
      <key>PayloadType</key><string>com.apple.mail.managed</string>
      <key>PayloadVersion</key><integer>1</integer>
      <key>PayloadIdentifier</key><string>ferropost.mail.{account}</string>
      <key>PayloadUUID</key><string>{account}</string>
      <key>PayloadDisplayName</key><string>{address}</string>
      <key>EmailAccountType</key><string>EmailTypeIMAP</string>
      <key>EmailAccountDescription</key><string>{address}</string>
      <key>EmailAddress</key><string>{address}</string>
      <key>IncomingMailServerAuthentication</key><string>EmailAuthPassword</string>
      <key>IncomingMailServerHostName</key><string>{host}</string>
      <key>IncomingMailServerPortNumber</key><integer>{imaps}</integer>
      <key>IncomingMailServerUseSSL</key><true/>
      <key>IncomingMailServerUsername</key><string>{address}</string>
      <key>OutgoingMailServerAuthentication</key><string>EmailAuthPassword</string>
      <key>OutgoingMailServerHostName</key><string>{host}</string>
      <key>OutgoingMailServerPortNumber</key><integer>{smtps}</integer>
      <key>OutgoingMailServerUseSSL</key><true/>
      <key>OutgoingMailServerUsername</key><string>{address}</string>
      <key>OutgoingPasswordSameAsIncomingPassword</key><true/>
    </dict>
  </array>
  <key>PayloadType</key><string>Configuration</string>
  <key>PayloadVersion</key><integer>1</integer>
  <key>PayloadIdentifier</key><string>ferropost.profile.{profile}</string>
  <key>PayloadUUID</key><string>{profile}</string>
  <key>PayloadDisplayName</key><string>{address}</string>
  <key>PayloadOrganization</key><string>{domain}</string>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVERS: Servers<'static> = Servers {
        domain: "ex.test",
        host: "mail.ex.test",
        imaps: 993,
        pop3s: 995,
        smtps: 465,
        submission: 587,
    };

    #[test]
    fn answers_name_the_servers() {
        let xml = thunderbird(&SERVERS);
        assert!(xml.contains(r#"<emailProvider id="ex.test">"#));
        assert!(xml.contains("<port>993</port>\n      <socketType>SSL</socketType>"));
        assert!(xml.contains("<port>587</port>\n      <socketType>STARTTLS</socketType>"));
        assert_eq!(xml.matches("<hostname>mail.ex.test</hostname>").count(), 4);

        let xml = outlook(&SERVERS, "a&b@ex.test");
        assert_eq!(
            xml.matches("<LoginName>a&amp;b@ex.test</LoginName>")
                .count(),
            2
        );
        assert!(xml.contains("<Port>465</Port>"));

        let plist = apple(&SERVERS, "ann@ex.test");
        assert!(plist.contains("<integer>993</integer>"));
        assert_eq!(plist, apple(&SERVERS, "ann@ex.test"));
        assert_ne!(
            profile_id("account", "ann@ex.test"),
            profile_id("account", "bob@ex.test")
        );
        let id = profile_id("account", "ann@ex.test");
        let parts: Vec<usize> = id.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
    }

    #[test]
    fn outlook_requests() {
        let request = |address: &str| {
            format!(
                "<Autodiscover><Request><EMailAddress>{address}</EMailAddress></Request></Autodiscover>"
            )
        };
        assert_eq!(
            outlook_address(&request(" Ann@Ex.Test ")).as_deref(),
            Some("ann@ex.test")
        );
        assert_eq!(outlook_address(&request("<x>")), None);
        assert_eq!(outlook_address("<EMailAddress>ann@ex.test"), None);
    }

    #[test]
    fn paths_in_any_case() {
        assert!(is_mail_app_path("/Autodiscover/Autodiscover.xml"));
        assert!(is_mail_app_path("/mail/config-v1.1.xml"));
        assert!(!is_mail_app_path("/autodiscover/autodiscover.json"));
        assert!(!is_mail_app_path("/mail/"));
    }
}
