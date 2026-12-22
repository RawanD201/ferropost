//! Mail host certificates in Postfix's and Dovecot's configuration, and when
//! to renew them.

/// Postfix's SNI table (`conf/vmail_ssl.map`): `<host> <key> <chain>` per
/// mail host. The line for `host` is replaced, others are kept, also those
/// of hosts that merely start with it (`mail.example.com.au` for
/// `mail.example.com`).
pub fn sni_map_put(content: &str, host: &str, key_path: &str, cert_path: &str) -> String {
    let entry = format!("{host} {key_path} {cert_path}");
    let mut found = false;
    let mut lines: Vec<String> = Vec::new();
    for line in content.lines() {
        if line.split_whitespace().next() == Some(host) {
            if !found {
                lines.push(entry.clone());
                found = true;
            }
        } else if !line.trim().is_empty() {
            lines.push(line.to_owned());
        }
    }
    if !found {
        lines.push(entry);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Dovecot's certificates by host name (`conf.d/ferropost/tls-hosts.conf`),
/// made from Postfix's table so that both serve the same ones. A name or
/// path that could end a setting is left out.
pub fn dovecot_hosts(sni_map: &str) -> String {
    let mut out = String::from("# Written by the core from Postfix's vmail_ssl.map\n");
    for line in sni_map.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [host, key, cert] = fields[..] else {
            continue;
        };
        if host.starts_with('#') || line.contains(['{', '}', '"', '\\', '$', '%']) {
            continue;
        }
        out.push_str(&format!(
            "local_name {host} {{\n  ssl_server_cert_file = {cert}\n  ssl_server_key_file = {key}\n}}\n"
        ));
    }
    out
}

/// Whether a certificate is due for renewal. One this server obtained is
/// renewed with a third of its lifetime left (30 days for a 90-day
/// certificate, as Let's Encrypt advises); one uploaded by hand is only
/// replaced in its last week, so a bought certificate is not swapped early.
pub fn needs_renewal(not_before: i64, not_after: i64, issued_here: bool, now: i64) -> bool {
    let remaining = not_after - now;
    if issued_here {
        remaining < (not_after - not_before).max(0) / 3
    } else {
        remaining < 7 * 86_400
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postfix_sni_map() {
        let map = "mail.example.com.au /k1 /c1\nmail.example.com /old /old\n";
        assert_eq!(
            sni_map_put(map, "mail.example.com", "/k2", "/c2"),
            "mail.example.com.au /k1 /c1\nmail.example.com /k2 /c2\n"
        );
        assert_eq!(
            sni_map_put("", "mail.a.test", "/k", "/c"),
            "mail.a.test /k /c\n"
        );
    }

    #[test]
    fn dovecot_certificates() {
        assert_eq!(dovecot_hosts("").lines().count(), 1);
        let hosts =
            dovecot_hosts("mail.a.test /a/key.pem /a/full.pem\n\n# x y z\nbad{ /k /c\nshort /k\n");
        assert_eq!(
            hosts.split_once('\n').map(|(_, rest)| rest),
            Some(
                "local_name mail.a.test {\n  ssl_server_cert_file = /a/full.pem\n  ssl_server_key_file = /a/key.pem\n}\n"
            )
        );
    }

    #[test]
    fn renewal() {
        let day = 86_400;
        let (from, to) = (0, 90 * day);
        assert!(!needs_renewal(from, to, true, 59 * day));
        assert!(needs_renewal(from, to, true, 61 * day), "30 days left");
        let bought = 365 * day;
        assert!(!needs_renewal(0, bought, false, bought - 30 * day));
        assert!(needs_renewal(0, bought, false, bought - 6 * day));
    }
}
