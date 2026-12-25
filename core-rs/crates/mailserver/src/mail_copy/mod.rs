//! Copies the mail of a mailbox on another server into one here, over IMAP.
//!
//! The other server is only read. Messages are written as files into the
//! maildir, so nobody gets an automatic reply or a notice for old mail. How
//! far a folder was copied is kept: a second copy adds only what is new, and
//! one that was cut off goes on where it ended.

mod connect;
mod store_mail;

use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use anyhow::Result;
use async_imap::error::Error as ImapError;
use async_imap::types::{Fetch, Flag, NameAttribute};
use ferropost_domain::clock;
use ferropost_domain::mail_copy::{
    Marks, Problem, Purpose, State, file_id, folder_name, target_folder,
};
use ferropost_store::mail_copies as store;
use futures_util::{Stream, StreamExt};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use tokio::task::AbortHandle;

pub use connect::Account;
use connect::{Imap, answer, connect};
use store_mail::Message;

use crate::state::AppState;

/// Copies at the same time; the others wait.
static PLACES: Semaphore = Semaphore::const_new(3);
/// The copies of this process by mailbox.
static COPIES: LazyLock<Mutex<HashMap<String, AbortHandle>>> = LazyLock::new(Mutex::default);

/// What is asked for at once.
const BATCH_BYTES: u64 = 8 * 1024 * 1024;
const BATCH_MESSAGES: usize = 50;
/// Larger messages are left out: each is held in memory.
const MAX_MESSAGE: u64 = 100 * 1024 * 1024;
/// Connections lost in a row without a message copied in between.
const MAX_LOST: u32 = 5;
/// The most of another server's answer that is kept.
const MAX_DETAIL: usize = 300;

/// Why a copy ended early.
#[derive(Debug)]
pub struct Failure {
    problem: Problem,
    detail: String,
}

impl Failure {
    fn new(problem: Problem, detail: impl Display) -> Self {
        Self {
            problem,
            detail: detail.to_string(),
        }
    }

    fn here(err: impl Into<anyhow::Error>) -> Self {
        Self::new(Problem::Other, format!("{:#}", err.into()))
    }
}

/// An error after signing in: a lost connection is worth another try.
enum Trouble {
    Lost(ImapError),
    Failed(Failure),
}

impl From<ImapError> for Trouble {
    fn from(err: ImapError) -> Self {
        match err {
            ImapError::Io(_) | ImapError::ConnectionLost => Self::Lost(err),
            ImapError::No(text) | ImapError::Bad(text) => {
                Self::Failed(Failure::new(Problem::Other, said(&text)))
            }
            err => Self::Failed(Failure::new(Problem::Other, err)),
        }
    }
}

impl From<Failure> for Trouble {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

/// The mailbox the mail goes to.
#[derive(Clone)]
pub struct Target {
    pub mailbox: String,
    pub maildir: PathBuf,
}

fn copies() -> std::sync::MutexGuard<'static, HashMap<String, AbortHandle>> {
    COPIES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> i64 {
    clock::now()
}

/// Starts a copy in the background; `false` when one runs already.
pub async fn start(state: &AppState, target: Target, account: Account) -> Result<bool> {
    let mailbox = target.mailbox.clone();
    let (go, wait) = tokio::sync::oneshot::channel::<()>();
    {
        let mut copies = copies();
        if copies.get(&mailbox).is_some_and(|c| !c.is_finished()) {
            return Ok(false);
        }
        let state = state.clone();
        let account = account.clone();
        let task = tokio::spawn(async move {
            // Nothing to copy when the start could not be noted.
            if wait.await.is_ok() {
                run(&state, &target, &account).await;
            }
        });
        copies.insert(mailbox.clone(), task.abort_handle());
    }
    let from = store::Source {
        host: &account.host,
        port: account.port.into(),
        security: match account.security {
            ferropost_domain::mail_copy::Security::Tls => "tls",
            ferropost_domain::mail_copy::Security::StartTls => "starttls",
        },
        login: &account.login,
    };
    store::start(&state.store.pg, &mailbox, from, now()).await?;
    let _ = go.send(());
    Ok(true)
}

/// Ends the copy into `mailbox`; `false` when none runs.
pub async fn stop(state: &AppState, mailbox: &str) -> Result<bool> {
    let copy = copies().remove(mailbox);
    if let Some(copy) = copy {
        copy.abort();
    }
    let stopped = store::end(&state.store.pg, mailbox, State::Stopped, None, "", now()).await?;
    if stopped {
        crate::maildir::recalc(state, mailbox);
    }
    Ok(stopped)
}

async fn run(state: &AppState, target: &Target, account: &Account) {
    let Ok(_place) = PLACES.acquire().await else {
        return;
    };
    let mailbox = target.mailbox.as_str();
    if let Err(err) = store::set_running(&state.store.pg, mailbox).await {
        tracing::warn!(%mailbox, error = %format!("{err:#}"), "mail copy not marked as running");
    }
    let result = copy(state, target, account).await;
    let (end, problem, detail) = match &result {
        Ok(()) => (State::Done, None, String::new()),
        Err(failure) => (
            State::Failed,
            Some(failure.problem),
            shown(&failure.detail, &account.password),
        ),
    };
    tracing::info!(%mailbox, host = %account.host, state = end.as_str(), %detail, "mail copy ended");
    if let Err(err) = store::end(&state.store.pg, mailbox, end, problem, &detail, now()).await {
        tracing::warn!(%mailbox, error = %format!("{err:#}"), "end of the mail copy not noted");
    }
    crate::maildir::recalc(state, mailbox);
}

/// The words of a server in the library's `code: …, info: Some("…")`.
fn said(text: &str) -> String {
    text.split_once("info: Some(\"")
        .and_then(|(_, info)| info.strip_suffix("\")"))
        .map_or_else(|| text.to_owned(), |info| info.replace("\\\"", "\""))
}

/// An error text fit to keep: one line, not long, never with the password.
fn shown(detail: &str, password: &str) -> String {
    let line: String = detail
        .replace(password, "…")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_DETAIL)
        .collect();
    line.trim().to_owned()
}

async fn copy(state: &AppState, target: &Target, account: &Account) -> Result<(), Failure> {
    let mut lost = 0;
    let mut copied = 0;
    loop {
        let before = copied;
        let trouble = match connect(account).await {
            Ok(mut imap) => {
                match copy_folders(state, target, account, &mut imap, &mut copied).await {
                    Ok(()) => {
                        let _ = answer(imap.logout()).await;
                        return Ok(());
                    }
                    Err(Trouble::Failed(failure)) => return Err(failure),
                    Err(Trouble::Lost(err)) => Failure::new(Problem::Unreachable, err),
                }
            }
            // The first time something is wrong with what was entered.
            Err(failure) if lost == 0 || failure.problem != Problem::Unreachable => {
                return Err(failure);
            }
            Err(failure) => failure,
        };
        lost = if copied > before { 1 } else { lost + 1 };
        if lost > MAX_LOST {
            return Err(trouble);
        }
        tokio::time::sleep(Duration::from_secs(u64::from(lost) * 5)).await;
    }
}

/// A message on the other server.
struct Listed {
    uid: u32,
    size: u64,
    received: i64,
    marks: Marks,
}

/// A folder on the other server with what is left to copy.
struct Folder {
    name: String,
    /// The directory in the maildir.
    dir: String,
    /// Stands for the server, login and folder.
    source: String,
    messages: Vec<Listed>,
}

async fn copy_folders(
    state: &AppState,
    target: &Target,
    account: &Account,
    imap: &mut Imap,
    copied: &mut i64,
) -> Result<(), Trouble> {
    let pg = &state.store.pg;
    let mut folders = Vec::new();
    for (name, dir) in list(imap).await? {
        if let Some(folder) = look_into(state, target, account, imap, name, dir).await? {
            folders.push(folder);
        }
    }
    let left: usize = folders.iter().map(|f| f.messages.len()).sum();
    let bytes: u64 = folders
        .iter()
        .flat_map(|f| &f.messages)
        .map(|m| m.size)
        .sum();
    let total = *copied + i64::try_from(left).unwrap_or(i64::MAX);
    let bytes = i64::try_from(bytes).unwrap_or(i64::MAX);
    store::set_total(pg, &target.mailbox, total, bytes)
        .await
        .map_err(Failure::here)?;
    check_room(state, target, bytes).await?;

    for folder in folders {
        copy_folder(state, target, imap, folder, copied).await?;
    }
    Ok(())
}

/// The folders to copy, each with its directory here.
async fn list(imap: &mut Imap) -> Result<Vec<(String, String)>, Trouble> {
    let mut names = answer(imap.list(Some(""), Some("*"))).await?;
    let mut found = Vec::new();
    while let Some(name) = next(&mut names).await? {
        let attributes = name.attributes();
        if attributes.contains(&NameAttribute::NoSelect) {
            continue;
        }
        let purpose = attributes.iter().find_map(|attribute| match attribute {
            NameAttribute::Sent => Some(Purpose::Sent),
            NameAttribute::Trash => Some(Purpose::Trash),
            NameAttribute::Junk => Some(Purpose::Junk),
            NameAttribute::Drafts => Some(Purpose::Drafts),
            NameAttribute::All | NameAttribute::Flagged => Some(Purpose::View),
            NameAttribute::Extension(e) if e.eq_ignore_ascii_case("\\Important") => {
                Some(Purpose::View)
            }
            _ => None,
        });
        let delimiter = name.delimiter().and_then(|d| d.chars().next());
        if let Some(dir) = target_folder(name.name(), delimiter, purpose) {
            found.push((name.name().to_owned(), dir));
        }
    }
    Ok(found)
}

/// The next of a stream of answers.
async fn next<T>(
    answers: &mut (impl Stream<Item = Result<T, ImapError>> + Unpin),
) -> Result<Option<T>, ImapError> {
    answer(async { answers.next().await.transpose() }).await
}

/// Lists what is new in a folder; `None` when there is nothing.
async fn look_into(
    state: &AppState,
    target: &Target,
    account: &Account,
    imap: &mut Imap,
    name: String,
    dir: String,
) -> Result<Option<Folder>, Trouble> {
    let opened = match answer(imap.examine(&name)).await {
        // Shared folders one may see but not read, for example.
        Err(ImapError::No(said) | ImapError::Bad(said)) => {
            tracing::warn!(mailbox = %target.mailbox, folder = %name, %said, "folder not copied");
            return Ok(None);
        }
        opened => opened?,
    };
    if opened.exists == 0 {
        return Ok(None);
    }
    let source = source(account, &name, opened.uid_validity.unwrap_or(0));
    let last = store::last_uid(&state.store.pg, &target.mailbox, &source)
        .await
        .map_err(Failure::here)?;
    let Some(first) = last.checked_add(1) else {
        return Ok(None);
    };
    let mut messages = Vec::new();
    {
        let what = "(UID RFC822.SIZE INTERNALDATE FLAGS)";
        let mut answers = answer(imap.uid_fetch(format!("{first}:*"), what)).await?;
        while let Some(message) = next(&mut answers).await? {
            // "*" is the last message, also when that one is older.
            if let Some(listed) = listed(&message).filter(|m| m.uid >= first) {
                messages.push(listed);
            }
        }
    }
    messages.sort_unstable_by_key(|m| m.uid);
    messages.dedup_by_key(|m| m.uid);
    Ok((!messages.is_empty()).then_some(Folder {
        name,
        dir,
        source,
        messages,
    }))
}

/// `None` for a message marked as deleted.
fn listed(message: &Fetch) -> Option<Listed> {
    let mut marks = Marks::default();
    for flag in message.flags() {
        match flag {
            Flag::Deleted => return None,
            Flag::Draft => marks.draft = true,
            Flag::Flagged => marks.flagged = true,
            Flag::Answered => marks.answered = true,
            Flag::Seen => marks.seen = true,
            _ => {}
        }
    }
    Some(Listed {
        uid: message.uid?,
        size: message.size.unwrap_or(0).into(),
        received: message.internal_date().map_or(0, |date| date.timestamp()),
        marks,
    })
}

/// A folder's messages keep their UIDs as long as its UIDVALIDITY stays.
fn source(account: &Account, folder: &str, uid_validity: u32) -> String {
    let place = format!(
        "{}\n{}\n{folder}\n{uid_validity}",
        account.host.to_lowercase(),
        account.login.to_lowercase()
    );
    format!("C{}", hex::encode(&Sha256::digest(place.as_bytes())[..8]))
}

/// Refuses mail that does not fit before any of it is copied.
async fn check_room(state: &AppState, target: &Target, bytes: i64) -> Result<(), Failure> {
    let mailbox = ferropost_store::mailboxes::get(&state.store.pg, &target.mailbox)
        .await
        .map_err(Failure::here)?
        .ok_or_else(|| Failure::new(Problem::Other, "the mailbox was deleted"))?;
    let used = crate::maildir::used(&target.maildir).unwrap_or(mailbox.used_quota);
    let limited = mailbox.quota_active == 1 && mailbox.quota > 0;
    if limited && used.saturating_add(bytes) > mailbox.quota {
        return Err(Failure::new(Problem::Full, ""));
    }
    Ok(())
}

/// Work on the disk, away from the other tasks.
async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(Failure::here)?
        .map_err(Failure::here)
}

async fn copy_folder(
    state: &AppState,
    target: &Target,
    imap: &mut Imap,
    folder: Folder,
    copied: &mut i64,
) -> Result<(), Trouble> {
    let (maildir, dir) = (target.maildir.clone(), folder.dir.clone());
    let (path, new, there) = on_disk(move || {
        let (path, new) = store_mail::open_folder(&maildir, &dir)?;
        let there = store_mail::ids(&path)?;
        Ok((path, new, there))
    })
    .await?;
    if new {
        subscribe(state, &target.mailbox, &folder.dir).await;
    }
    // Others may have been opened since the messages were listed.
    answer(imap.examine(&folder.name)).await?;

    let there = Arc::new(there);
    let mut rest = folder.messages.as_slice();
    while !rest.is_empty() {
        let (batch, after) = rest.split_at(batch_len(rest));
        rest = after;
        let Some(last) = batch.last() else { break };
        let (fits, too_large): (Vec<&Listed>, Vec<&Listed>) =
            batch.iter().partition(|m| m.size <= MAX_MESSAGE);
        let messages = fetch(imap, &folder.source, &fits, &there).await?;
        let path = path.clone();
        on_disk(move || {
            messages
                .iter()
                .try_for_each(|m| store_mail::write(&path, m))
        })
        .await?;

        let (done, skipped) = (fits.len() as i64, too_large.len() as i64);
        store::advance(
            &state.store.pg,
            &target.mailbox,
            &folder.source,
            last.uid,
            done,
            skipped,
        )
        .await
        .map_err(Failure::here)?;
        *copied += done;
    }
    Ok(())
}

/// How many messages from the front are asked for at once.
fn batch_len(messages: &[Listed]) -> usize {
    let mut bytes = 0;
    let fit = messages
        .iter()
        .take(BATCH_MESSAGES)
        .take_while(|m| {
            bytes += m.size;
            bytes <= BATCH_BYTES
        })
        .count();
    fit.max(1)
}

/// The messages of a batch, without those a copy that was cut off had
/// written already.
async fn fetch(
    imap: &mut Imap,
    source: &str,
    batch: &[&Listed],
    there: &HashSet<String>,
) -> Result<Vec<Message>, Trouble> {
    let mut wanted: HashMap<u32, (String, &Listed)> = batch
        .iter()
        .map(|m| (m.uid, (file_id(m.received, source, m.uid), *m)))
        .filter(|(_, (id, _))| !there.contains(id))
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut uids: Vec<u32> = wanted.keys().copied().collect();
    uids.sort_unstable();
    let set: Vec<String> = uids.iter().map(u32::to_string).collect();
    let mut messages = Vec::with_capacity(wanted.len());
    // PEEK leaves them unread there.
    let mut answers = answer(imap.uid_fetch(set.join(","), "(UID BODY.PEEK[])")).await?;
    while let Some(message) = next(&mut answers).await? {
        let Some(data) = message.body() else { continue };
        if let Some((id, listed)) = message.uid.and_then(|uid| wanted.remove(&uid)) {
            messages.push(Message {
                id,
                received: listed.received,
                marks: listed.marks,
                data: data.to_vec(),
            });
        }
    }
    Ok(messages)
}

/// Shows a new folder in mail programs, which list what one subscribed to.
async fn subscribe(state: &AppState, mailbox: &str, dir: &str) {
    let folder = folder_name(dir);
    let command = [
        "doveadm",
        "mailbox",
        "subscribe",
        "-u",
        mailbox,
        "--",
        &folder,
    ];
    let done = crate::docker::exec_ok(&state.config.dovecot_container, &command).await;
    if let Err(err) = done {
        tracing::warn!(%mailbox, %folder, error = %format!("{err:#}"), "copied folder not subscribed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(uid: u32, size: u64) -> Listed {
        Listed {
            uid,
            size,
            received: 0,
            marks: Marks::default(),
        }
    }

    #[test]
    fn batches() {
        let small: Vec<Listed> = (1..=60).map(|uid| message(uid, 1000)).collect();
        assert_eq!(batch_len(&small), BATCH_MESSAGES);
        let large = [message(1, BATCH_BYTES), message(2, 1)];
        assert_eq!(batch_len(&large), 1);
        assert_eq!(batch_len(&[message(1, MAX_MESSAGE * 2)]), 1);
    }

    #[test]
    fn details_never_show_the_password() {
        assert_eq!(
            said(r#"code: None, info: Some("No \"ann\"")"#),
            "No \"ann\""
        );
        assert_eq!(said("code: None, info: None"), "code: None, info: None");
        assert_eq!(
            shown("LOGIN ann se\"cret\r\nfailed", "se\"cret"),
            "LOGIN ann …  failed"
        );
        assert_eq!(shown(&"x".repeat(900), "p").len(), MAX_DETAIL);
    }
}
