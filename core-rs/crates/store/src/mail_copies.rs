//! Copies of old mail from another server (`mail_copies`) and how far each
//! folder there was copied (`mail_copy_folders`).

use anyhow::Result;
use ferropost_domain::mail_copy::{Problem, State};
use serde::Serialize;
use sqlx::PgPool;

/// The last copy into a mailbox, as the console shows it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MailCopy {
    pub mailbox: String,
    pub host: String,
    pub port: i32,
    /// `tls` or `starttls`.
    pub security: String,
    /// The user name on the other server.
    pub login: String,
    /// `waiting`, `running`, `done`, `stopped`, `interrupted` or `failed`.
    pub state: String,
    /// Why it failed: `unreachable`, `certificate`, `login`, `full` or `other`.
    pub problem: String,
    /// What the other server said.
    pub detail: String,
    /// Messages to copy in this run.
    pub total: i64,
    pub copied: i64,
    /// Messages too large to copy.
    pub skipped: i64,
    /// Size of the messages to copy.
    pub bytes: i64,
    pub start_time: i64,
    /// 0 while it runs.
    pub end_time: i64,
}

/// Where the mail comes from.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub host: &'a str,
    pub port: i32,
    pub security: &'a str,
    pub login: &'a str,
}

pub async fn get(pg: &PgPool, mailbox: &str) -> Result<Option<MailCopy>> {
    Ok(
        sqlx::query_as("SELECT * FROM mail_copies WHERE mailbox = $1")
            .bind(mailbox)
            .fetch_optional(pg)
            .await?,
    )
}

/// Notes a new copy, in place of the mailbox's last one.
pub async fn start(pg: &PgPool, mailbox: &str, from: Source<'_>, now: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO mail_copies (mailbox, host, port, security, login, state, start_time)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (mailbox) DO UPDATE SET host = $2, port = $3, security = $4, login = $5,
             state = $6, start_time = $7, end_time = 0, problem = '', detail = '',
             total = 0, copied = 0, skipped = 0, bytes = 0",
    )
    .bind(mailbox)
    .bind(from.host)
    .bind(from.port)
    .bind(from.security)
    .bind(from.login)
    .bind(State::Waiting.as_str())
    .bind(now)
    .execute(pg)
    .await?;
    Ok(())
}

pub async fn set_running(pg: &PgPool, mailbox: &str) -> Result<()> {
    sqlx::query("UPDATE mail_copies SET state = $2 WHERE mailbox = $1 AND state = $3")
        .bind(mailbox)
        .bind(State::Running.as_str())
        .bind(State::Waiting.as_str())
        .execute(pg)
        .await?;
    Ok(())
}

pub async fn set_total(pg: &PgPool, mailbox: &str, total: i64, bytes: i64) -> Result<()> {
    sqlx::query("UPDATE mail_copies SET total = $2, bytes = $3 WHERE mailbox = $1")
        .bind(mailbox)
        .bind(total)
        .bind(bytes)
        .execute(pg)
        .await?;
    Ok(())
}

/// Ends a copy that has not ended yet.
pub async fn end(
    pg: &PgPool,
    mailbox: &str,
    state: State,
    problem: Option<Problem>,
    detail: &str,
    now: i64,
) -> Result<bool> {
    let ended = sqlx::query(
        "UPDATE mail_copies SET state = $2, problem = $3, detail = $4, end_time = $5
          WHERE mailbox = $1 AND state IN ('waiting', 'running')",
    )
    .bind(mailbox)
    .bind(state.as_str())
    .bind(problem.map_or("", Problem::as_str))
    .bind(detail)
    .bind(now)
    .execute(pg)
    .await?;
    Ok(ended.rows_affected() > 0)
}

/// Marks what ran when the core stopped: nobody has the passwords any more.
pub async fn interrupt_all(pg: &PgPool, now: i64) -> Result<u64> {
    Ok(sqlx::query(
        "UPDATE mail_copies SET state = $1, end_time = $2 WHERE state IN ('waiting', 'running')",
    )
    .bind(State::Interrupted.as_str())
    .bind(now)
    .execute(pg)
    .await?
    .rows_affected())
}

/// The last UID copied from a folder; 0 for none.
pub async fn last_uid(pg: &PgPool, mailbox: &str, source: &str) -> Result<u32> {
    let last: Option<i64> = sqlx::query_scalar(
        "SELECT last_uid FROM mail_copy_folders WHERE mailbox = $1 AND source = $2",
    )
    .bind(mailbox)
    .bind(source)
    .fetch_optional(pg)
    .await?;
    Ok(last.and_then(|uid| uid.try_into().ok()).unwrap_or(0))
}

/// Notes the messages of a folder up to `last_uid` as done.
pub async fn advance(
    pg: &PgPool,
    mailbox: &str,
    source: &str,
    last_uid: u32,
    copied: i64,
    skipped: i64,
) -> Result<()> {
    let mut tx = pg.begin().await?;
    sqlx::query(
        "INSERT INTO mail_copy_folders (mailbox, source, last_uid) VALUES ($1, $2, $3)
         ON CONFLICT (mailbox, source) DO UPDATE SET last_uid = $3",
    )
    .bind(mailbox)
    .bind(source)
    .bind(i64::from(last_uid))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE mail_copies SET copied = copied + $2, skipped = skipped + $3 WHERE mailbox = $1",
    )
    .bind(mailbox)
    .bind(copied)
    .bind(skipped)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
