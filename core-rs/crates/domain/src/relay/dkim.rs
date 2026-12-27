//! rspamd's `dkim_signing.conf`.

/// When rspamd signs, as written to `dkim_signing.conf`.
pub const DKIM_RULES: &str =
    "use_esld = false;\nsign_local = false;\nallow_username_mismatch = true;";

/// rspamd's `local.d/dkim_signing.conf` for the domains it signs. Without
/// `use_esld = false` rspamd looks a subdomain's key up under its parent
/// domain, so a hosted subdomain would go unsigned. `sign_local = false`:
/// Docker may show a visitor with a private address, and a forged message
/// must not get our signature; own mail comes from a signed-in user.
/// `allow_username_mismatch`: a login may send for another domain hosted
/// here (an alias), which Postfix and `sender.lua` have checked by then.
pub fn dkim_signing_conf(domains: &[String]) -> String {
    let blocks: String = domains
        .iter()
        .map(|d| {
            format!(
                "
#{d}_DKIM_BEGIN
{d} {{
   selectors [
    {{
      path: \"/var/lib/rspamd/dkim/{d}/default.private\";
      selector: \"default\";
    }},
    {{
      path: \"/var/lib/rspamd/dkim/{d}/short.private\";
      selector: \"short\";
    }}
  ]
}}
#{d}_DKIM_END
"
            )
        })
        .collect();
    format!(
        r#"sign_headers = "from:sender:reply-to:subject:date:message-id:to:cc:mime-version:content-type:content-transfer-encoding:content-language:resent-to:resent-cc:resent-from:resent-sender:resent-message-id:in-reply-to:references:list-id:list-help:list-owner:list-unsubscribe:list-subscribe:list-post:list-unsubscribe-post:disposition-notification-to:disposition-notification-options:original-recipient:openpgp:autocrypt";

{DKIM_RULES}

domain {{
#BT_DOMAIN_DKIM_BEGIN
{blocks}
#BT_DOMAIN_DKIM_END
}}"#
    )
}

/// The domains a `dkim_signing.conf` signs, from its `#<domain>_DKIM_BEGIN`
/// markers.
pub fn dkim_signed_domains(conf: &str) -> Vec<String> {
    let mut domains: Vec<String> = conf
        .lines()
        .filter_map(|l| l.trim().strip_prefix('#')?.strip_suffix("_DKIM_BEGIN"))
        .filter(|d| *d != "BT_DOMAIN")
        .map(str::to_owned)
        .collect();
    domains.sort();
    domains
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dkim_conf() {
        let conf = dkim_signing_conf(&["a.com".to_owned()]);
        assert!(conf.contains("#a.com_DKIM_BEGIN\na.com {"));
        assert!(conf.contains("path: \"/var/lib/rspamd/dkim/a.com/short.private\";"));
        assert!(conf.ends_with("#BT_DOMAIN_DKIM_END\n}"));
        assert!(conf.contains(
            "\";\n\nuse_esld = false;\nsign_local = false;\nallow_username_mismatch = true;\n\ndomain {\n"
        ));
        let both = dkim_signing_conf(&["b.com".to_owned(), "a.com".to_owned()]);
        assert_eq!(dkim_signed_domains(&both), ["a.com", "b.com"]);
    }
}
