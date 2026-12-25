//! Maildir files the core keeps for Dovecot: the directory and the
//! `maildirsize` file whose first line is the quota.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use ferropost_domain::clock;
use ferropost_domain::mailboxes::{new_maildirsize, used_bytes, with_quota};

use crate::state::AppState;

/// Dovecot's `vmail` user and `mail` group.
const OWNER: (u32, u32) = (150, 8);

/// `<vmail>/<domain>/<local part>`, Dovecot's `/var/vmail/%d/%n`.
pub fn dir(state: &AppState, domain: &str, local_part: &str) -> PathBuf {
    state.config.vmail_dir.join(domain).join(local_part)
}

/// Gives a file to Dovecot.
pub fn chown(path: &Path) {
    // Possible only as root (the container); ignored in development.
    let _ = std::os::unix::fs::chown(path, Some(OWNER.0), Some(OWNER.1));
}

fn write_atomically(path: &Path, content: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    chown(&tmp);
    std::fs::rename(tmp, path)
}

/// Creates the maildir and `maildirsize` with the quota, or updates the
/// quota line of an existing file. Returns whether usage needs counting.
pub fn ensure(dir: &Path, quota: i64, quota_active: bool) -> io::Result<bool> {
    if !dir.is_dir() {
        std::fs::create_dir_all(dir)?;
        // Dovecot gives the mail inside the mode of this directory.
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        // The domain's directory may be new too.
        if let Some(domain) = dir.parent() {
            chown(domain);
        }
    }
    chown(dir);
    let file = dir.join("maildirsize");
    match std::fs::read_to_string(&file) {
        Ok(existing) => {
            let updated = with_quota(&existing, quota, quota_active);
            if updated != existing {
                write_atomically(&file, &updated)?;
            }
            Ok(updated != existing)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            write_atomically(&file, &new_maildirsize(quota, quota_active))?;
            Ok(true)
        }
        Err(err) => Err(err),
    }
}

/// Renames a deleted mailbox's directory to `<name>#deleted-<time>`: a new
/// mailbox with the same address must not open the old mail, and no mailbox
/// name has a `#`. Returns the new path; `None` when there was no directory.
pub fn set_aside(dir: &Path) -> io::Result<Option<PathBuf>> {
    let Some(name) = dir.file_name() else {
        return Ok(None);
    };
    let name = format!(
        "{}#deleted-{}",
        name.to_string_lossy(),
        clock::utc(clock::now(), clock::Form::DIGITS)
    );
    let mut to = dir.with_file_name(&name);
    let mut n = 1;
    while to.exists() {
        n += 1;
        to = dir.with_file_name(format!("{name}-{n}"));
    }
    match std::fs::rename(dir, &to) {
        Ok(()) => Ok(Some(to)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Bytes in use according to `maildirsize`, if readable.
pub fn used(dir: &Path) -> Option<i64> {
    used_bytes(&std::fs::read_to_string(dir.join("maildirsize")).ok()?)
}

/// Has Dovecot recount a mailbox's usage, in the background.
pub fn recalc(state: &AppState, username: &str) {
    let container = state.config.dovecot_container.clone();
    let username = username.to_owned();
    tokio::spawn(async move {
        if let Err(err) = recalc_now(&container, &username).await {
            tracing::debug!(%username, error = %format!("{err:#}"), "doveadm quota recalc failed");
        }
    });
}

pub async fn recalc_now(container: &str, username: &str) -> anyhow::Result<()> {
    crate::docker::exec(container, &["doveadm", "quota", "recalc", "-u", username]).await?;
    Ok(())
}

/// Exit code of `doveadm kick` when none of the users has a session.
const NOBODY_CONNECTED: i64 = 68;

/// Ends the open IMAP and POP3 sessions of `users` (addresses, or `*@domain`)
/// in the background. Dovecot checks a login only when it is made: a session
/// kept open would go on reading mail after the mailbox was switched off or
/// got a new password.
pub fn end_sessions(state: &AppState, users: Vec<String>) {
    let container = state.config.dovecot_container.clone();
    tokio::spawn(async move {
        for user in users {
            match crate::docker::exec_status(&container, &["doveadm", "kick", &user]).await {
                Ok((_, _, Some(0 | NOBODY_CONNECTED))) => {}
                Ok((_, stderr, code)) => {
                    tracing::warn!(%user, ?code, error = stderr.trim(), "mail sessions not ended");
                }
                Err(err) => {
                    tracing::warn!(%user, error = %format!("{err:#}"), "mail sessions not ended");
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_updates_quota_file() {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = root.path().join("x.com").join("a");
        assert!(ensure(&dir, 100, true).expect("create"));
        let mode = std::fs::metadata(&dir).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "mail is private");
        assert_eq!(
            std::fs::read_to_string(dir.join("maildirsize")).expect("read"),
            "100S\n0 0\n"
        );
        std::fs::write(dir.join("maildirsize"), "100S\n2048 3\n").expect("usage");
        assert!(!ensure(&dir, 100, true).expect("unchanged"));
        assert!(ensure(&dir, 900, true).expect("update"));
        assert_eq!(
            std::fs::read_to_string(dir.join("maildirsize")).expect("read"),
            "900S\n2048 3\n"
        );
        assert_eq!(used(&dir), Some(2048));
        assert_eq!(used(&root.path().join("missing")), None);
    }

    #[test]
    fn sets_mail_aside() {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = root.path().join("john.doe");
        assert_eq!(set_aside(&dir).expect("missing"), None);
        let mut kept = Vec::new();
        for mail in ["first", "second"] {
            std::fs::create_dir(&dir).expect("create");
            std::fs::write(dir.join("mail"), mail).expect("write");
            let to = set_aside(&dir).expect("rename").expect("path");
            assert!(!dir.exists());
            let name = to.file_name().and_then(|n| n.to_str()).expect("name");
            assert!(name.starts_with("john.doe#deleted-"), "{name}");
            kept.push(to);
        }
        for (to, mail) in kept.iter().zip(["first", "second"]) {
            assert_eq!(
                std::fs::read_to_string(to.join("mail")).expect("read"),
                mail
            );
        }
    }
}
