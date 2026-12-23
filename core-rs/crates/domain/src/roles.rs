//! The console's roles and what each may do.
//!
//! Anything not named here is for administrators only, so a new API area is
//! closed to everyone else until it is added on purpose.

use crate::rbac::ADMIN_ROLE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Everything.
    Admin,
    /// Campaigns, templates, contacts and the send API.
    Marketing,
    /// Domains, mailboxes, forwarding and relays.
    MailServer,
    /// Sees campaigns, contacts and statistics; changes nothing.
    Viewer,
}

/// What Marketing works with, below `/api/`.
const MARKETING: &[&str] = &[
    "overview",
    "batch_mail/",
    "automation/",
    "contact/",
    "email_template/",
    "tags/",
    "abnormal_recipient/",
    "askai/chat/",
    // Not the providers' settings: those hold keys.
    "askai/supplier/models",
    "askai/supplier/status",
];

const MAIL_SERVER: &[&str] = &[
    "overview",
    "domains/",
    "domain_blocklist/",
    "multi_ip_domain/",
    "mailbox/",
    "mail_bcc/",
    "mail_forward/",
    "relay/",
    "postfix_queue/",
    // Not `ssl/console_apply_cert`.
    "ssl/apply_cert",
    "ssl/get_cert_list",
    // The brand pages of a domain.
    "askai/project/",
    "askai/supplier/status",
];

/// Lists the campaign pages choose a sender from; without passwords.
const SENDERS: &[&str] = &["domains/all", "mailbox/list", "mailbox/all_email"];

const VIEWER: &[&str] = &[
    "overview",
    "domains/all",
    "batch_mail/task/",
    "batch_mail/tracking/",
    "automation/",
    "contact/",
    "email_template/",
    "tags/",
    "abnormal_recipient/",
];

/// Requests that only read, though sent with `POST`.
const VIEWER_POSTS: &[&str] = &[
    "contact/group/contact_count",
    "contact/group/tag_contact_count",
    "abnormal_recipient/get_scan_log",
];

/// Whether `path` is one of `areas`: itself, or below one that ends in `/`.
fn within(areas: &[&str], path: &str) -> bool {
    areas.iter().any(|area| {
        path == *area
            || (area.ends_with('/') && path.starts_with(area))
            || (*area == "overview" && path.starts_with("overview/"))
    })
}

impl Role {
    pub const ALL: [Role; 4] = [Self::Admin, Self::Marketing, Self::MailServer, Self::Viewer];

    /// The name in the `role` table.
    pub fn name(self) -> &'static str {
        match self {
            Self::Admin => ADMIN_ROLE,
            Self::Marketing => "marketing",
            Self::MailServer => "mail_server",
            Self::Viewer => "viewer",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.name() == name)
    }

    /// Whether the role may make this request; `read` for `GET`.
    pub fn allows(self, read: bool, path: &str) -> bool {
        let Some(path) = path.strip_prefix("/api/") else {
            return false;
        };
        // Shown in the sidebar.
        if read && path == "settings/get_version" {
            return true;
        }
        match self {
            Self::Admin => true,
            Self::Marketing => within(MARKETING, path) || (read && within(SENDERS, path)),
            Self::MailServer => within(MAIL_SERVER, path),
            Self::Viewer => {
                if read {
                    within(VIEWER, path)
                } else {
                    VIEWER_POSTS.contains(&path)
                }
            }
        }
    }

    /// The console's pages for this role, the first one to open first. A
    /// page includes those below it.
    pub fn pages(self) -> &'static [&'static str] {
        match self {
            Self::Admin => &["/"],
            Self::Marketing => &[
                "/overview",
                "/market",
                "/series",
                "/template",
                "/contacts",
                "/send",
            ],
            Self::MailServer => &[
                "/overview",
                "/domain",
                "/mailbox",
                "/smtp",
                "/settings/bcc",
                "/settings/forward",
                "/settings/send-queue",
            ],
            Self::Viewer => &["/overview", "/market", "/series", "/template", "/contacts"],
        }
    }
}

/// Checks the password of a new account or a new password of one.
pub fn password_ok(password: &str) -> Result<(), &'static str> {
    // bcrypt reads no more than 72 bytes.
    match password.len() {
        0..8 => Err("The password needs at least 8 characters"),
        73.. => Err("The password is too long"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_may_do_what() {
        use Role::{Admin, MailServer, Marketing, Viewer};
        let cases: &[(bool, &str, &[Role])] = &[
            (
                true,
                "/api/overview",
                &[Admin, Marketing, MailServer, Viewer],
            ),
            (
                true,
                "/api/overview/failed",
                &[Admin, Marketing, MailServer, Viewer],
            ),
            (false, "/api/batch_mail/task/create", &[Admin, Marketing]),
            (
                true,
                "/api/batch_mail/task/list",
                &[Admin, Marketing, Viewer],
            ),
            (
                true,
                "/api/settings/get_version",
                &[Admin, Marketing, MailServer, Viewer],
            ),
            (true, "/api/automation/list", &[Admin, Marketing, Viewer]),
            (false, "/api/automation/save", &[Admin, Marketing]),
            // Holds the keys.
            (true, "/api/batch_mail/api/list", &[Admin, Marketing]),
            (false, "/api/contact/delete_ndp", &[Admin, Marketing]),
            (false, "/api/contact/group/export", &[Admin, Marketing]),
            (
                false,
                "/api/contact/group/tag_contact_count",
                &[Admin, Marketing, Viewer],
            ),
            (
                true,
                "/api/domains/all",
                &[Admin, Marketing, MailServer, Viewer],
            ),
            (true, "/api/domains/get_ssl", &[Admin, MailServer]),
            (true, "/api/mailbox/list", &[Admin, Marketing, MailServer]),
            (false, "/api/mailbox/list", &[Admin, MailServer]),
            (false, "/api/mailbox/update", &[Admin, MailServer]),
            (false, "/api/ssl/apply_cert", &[Admin, MailServer]),
            (false, "/api/ssl/console_apply_cert", &[Admin]),
            (false, "/api/askai/chat/chat", &[Admin, Marketing]),
            (false, "/api/askai/supplier/set_supplier_config", &[Admin]),
            (true, "/api/settings/get_system_config", &[Admin]),
            (false, "/api/services/save_config", &[Admin]),
            (true, "/api/file/read", &[Admin]),
            (false, "/api/docker_api/restart", &[Admin]),
            (false, "/api/webhooks/create", &[Admin]),
            (false, "/api/account/create", &[Admin]),
            // Other people's mail.
            (true, "/api/received_mail/list", &[Admin]),
            (true, "/api/operation_log/list", &[Admin]),
            (true, "/api/something/new", &[Admin]),
            (true, "/api/overviews", &[Admin]),
            (true, "/other", &[]),
        ];
        for (read, path, allowed) in cases {
            for role in Role::ALL {
                assert_eq!(
                    role.allows(*read, path),
                    allowed.contains(&role),
                    "{role:?} {path} read={read}"
                );
            }
        }
        for role in Role::ALL {
            assert_eq!(Role::from_name(role.name()), Some(role));
        }
        assert_eq!(Role::from_name("editor"), None);
    }

    #[test]
    fn passwords() {
        assert!(password_ok("1234567").is_err());
        assert!(password_ok("12345678").is_ok());
        assert!(password_ok(&"x".repeat(73)).is_err());
    }
}
