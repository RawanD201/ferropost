//! `mailstat_*` tables fed from Postfix's `mail.log`.

use std::collections::HashMap;

use anyhow::Result;
use ferropost_domain::maillog::{Delivery, Event};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use crate::sql::{Sql, sql};

/// Where the next unread line of `mail.log` starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub inode: u64,
    pub offset: u64,
    /// Lines at or before this time (Unix ms) are skipped. Set to
    /// an older install's watermark on the first pass, so history it already
    /// stored is not stored again; reset when the log rotates.
    #[serde(default)]
    pub skip_until: i64,
}

const CURSOR_OPTION: &str = "ferropost_maillog_cursor";
/// The time of the newest line stored, under the name older installs use.
const OLD_WATERMARK: &str = "last_maillog_time_millis";
const AGGREGATE_WATERMARK: &str = "last_maillog_aggregate_time_millis";

pub async fn cursor(pg: &PgPool) -> Result<Option<Cursor>> {
    Ok(crate::options::get(pg, CURSOR_OPTION)
        .await?
        .and_then(|raw| serde_json::from_str(&raw).ok()))
}

/// The time (Unix ms) of the newest log line stored, 0 before the first. An
/// older install's is used once to start where it stopped.
pub async fn newest_stored(pg: &PgPool) -> Result<i64> {
    Ok(crate::options::get(pg, OLD_WATERMARK)
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0))
}

/// Writes one batch of events and the cursor after it atomically, so every
/// line is stored exactly once even if the process stops mid-way.
///
/// Returns `false` without writing when another instance holds the lock.
pub async fn store_batch(pg: &PgPool, events: &[(i64, Event)], cursor: Cursor) -> Result<bool> {
    let mut tx = pg.begin().await?;
    let locked: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtext('ferropost:maillog'))")
            .fetch_one(&mut *tx)
            .await?;
    if !locked {
        return Ok(false);
    }

    let batch = Batch::sort(events);
    upsert_deliveries(&mut tx, "mailstat_send_mails", &batch.sent, true).await?;
    upsert_deliveries(&mut tx, "mailstat_receive_mails", &batch.received, false).await?;
    insert_deferred(&mut tx, &batch.deferred).await?;
    insert_message_ids(&mut tx, &batch.message_ids).await?;
    insert_senders(&mut tx, &batch.senders).await?;
    insert_removed(&mut tx, &batch.removed).await?;
    crate::webhooks::emit_deliveries(&mut tx, events).await?;

    set_option(&mut tx, CURSOR_OPTION, &serde_json::to_string(&cursor)?).await?;
    raise_watermark(&mut tx, batch.newest).await?;
    tx.commit().await?;
    Ok(true)
}

/// The events of a batch by the table they belong in, each with its time.
#[derive(Default)]
struct Batch<'a> {
    sent: HashMap<&'a str, (i64, &'a Delivery)>,
    received: HashMap<&'a str, (i64, &'a Delivery)>,
    deferred: Vec<(i64, &'a Delivery)>,
    /// Queue ID and message ID.
    message_ids: Vec<(i64, &'a str, &'a str)>,
    /// Queue ID, sender and size.
    senders: Vec<(i64, &'a str, &'a str, i64)>,
    /// Queue IDs.
    removed: Vec<(i64, &'a str)>,
    /// The time of the newest line, 0 without any.
    newest: i64,
}

impl<'a> Batch<'a> {
    fn sort(events: &'a [(i64, Event)]) -> Self {
        let mut batch = Self::default();
        for (time, event) in events {
            let time = *time;
            batch.newest = batch.newest.max(time);
            match event {
                Event::Sent(d) => {
                    if d.status == "deferred" {
                        batch.deferred.push((time, d));
                    }
                    keep_newest(&mut batch.sent, time, d);
                }
                Event::Received(d) => keep_newest(&mut batch.received, time, d),
                Event::MessageId {
                    queue_id,
                    message_id,
                } => batch.message_ids.push((time, queue_id, message_id)),
                Event::Sender {
                    queue_id,
                    sender,
                    size,
                } => batch.senders.push((time, queue_id, sender, *size)),
                Event::Removed { queue_id } => batch.removed.push((time, queue_id)),
            }
        }
        batch
    }
}

/// One row per queue ID (the tables are keyed by it): the newest line wins.
fn keep_newest<'a>(map: &mut HashMap<&'a str, (i64, &'a Delivery)>, time: i64, d: &'a Delivery) {
    match map.get(d.queue_id.as_str()) {
        Some((existing, _)) if *existing > time => {}
        _ => {
            map.insert(d.queue_id.as_str(), (time, d));
        }
    }
}

async fn upsert_deliveries(
    conn: &mut PgConnection,
    table: &'static str,
    rows: &HashMap<&str, (i64, &Delivery)>,
    with_provider: bool,
) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let rows: Vec<&(i64, &Delivery)> = rows.values().collect();
    let newer = |column: &'static str| {
        sql!(
            "{column} = CASE WHEN EXCLUDED.log_time_millis > {table}.log_time_millis
                             THEN EXCLUDED.{column} ELSE {table}.{column} END",
            column,
            table
        )
    };
    // A message to several people has one row: its status and the person it
    // is about change together, or a bounce would count against another.
    let mut columns = vec![
        "status",
        "recipient",
        "delay",
        "delays",
        "dsn",
        "relay",
        "description",
        "log_time_millis",
    ];
    if with_provider {
        columns.push("mail_provider");
    }
    let updates = Sql::join(columns.into_iter().map(newer), ", ");
    let (provider_col, provider_val) = if with_provider {
        (", mail_provider", ", unnest($10::text[])")
    } else {
        ("", "")
    };
    let sql = sql!("INSERT INTO {table} (postfix_message_id, log_time_millis, status, recipient, delay, delays, dsn, relay, description{provider_col})
         SELECT unnest($1::text[]), unnest($2::bigint[]), unnest($3::text[]), unnest($4::text[]),
                unnest($5::real[]), unnest($6::text[]), unnest($7::text[]), unnest($8::text[]), unnest($9::text[]){provider_val}
         ON CONFLICT (postfix_message_id) DO UPDATE SET {updates}", table, provider_col, provider_val, updates);
    let mut query = sqlx::query(sql)
        .bind(
            rows.iter()
                .map(|(_, d)| d.queue_id.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(rows.iter().map(|(t, _)| *t).collect::<Vec<_>>())
        .bind(
            rows.iter()
                .map(|(_, d)| d.status.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(
            rows.iter()
                .map(|(_, d)| crate::indexable(&d.recipient))
                .collect::<Vec<_>>(),
        )
        .bind(rows.iter().map(|(_, d)| d.delay as f32).collect::<Vec<_>>())
        .bind(
            rows.iter()
                .map(|(_, d)| d.delays.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(rows.iter().map(|(_, d)| d.dsn.as_str()).collect::<Vec<_>>())
        .bind(
            rows.iter()
                .map(|(_, d)| d.relay.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(
            rows.iter()
                .map(|(_, d)| d.description.as_str())
                .collect::<Vec<_>>(),
        );
    if with_provider {
        query = query.bind(rows.iter().map(|(_, d)| d.provider).collect::<Vec<_>>());
    }
    query.execute(conn).await?;
    Ok(())
}

async fn insert_deferred(conn: &mut PgConnection, rows: &[(i64, &Delivery)]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let texts = |of: fn(&Delivery) -> &str| rows.iter().map(|(_, d)| of(d)).collect::<Vec<_>>();
    sqlx::query(
        "INSERT INTO mailstat_deferred_mails
                (postfix_message_id, log_time_millis, delay, delays, dsn, relay, description)
         SELECT * FROM unnest($1::text[], $2::bigint[], $3::real[], $4::text[], $5::text[], $6::text[], $7::text[])",
    )
    .bind(texts(|d| &d.queue_id))
    .bind(rows.iter().map(|(time, _)| *time).collect::<Vec<_>>())
    .bind(rows.iter().map(|(_, d)| d.delay as f32).collect::<Vec<_>>())
    .bind(texts(|d| &d.delays))
    .bind(texts(|d| &d.dsn))
    .bind(texts(|d| &d.relay))
    .bind(texts(|d| &d.description))
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_message_ids(conn: &mut PgConnection, rows: &[(i64, &str, &str)]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO mailstat_message_ids (postfix_message_id, log_time_millis, message_id)
         SELECT * FROM unnest($1::text[], $2::bigint[], $3::text[])
         ON CONFLICT (postfix_message_id) DO NOTHING",
    )
    .bind(rows.iter().map(|row| row.1).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.0).collect::<Vec<_>>())
    .bind(
        rows.iter()
            .map(|row| crate::indexable(row.2))
            .collect::<Vec<_>>(),
    )
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_senders(conn: &mut PgConnection, rows: &[(i64, &str, &str, i64)]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let size = |size: i64| i32::try_from(size).unwrap_or(i32::MAX);
    sqlx::query(
        "INSERT INTO mailstat_senders (postfix_message_id, log_time_millis, sender, size)
         SELECT * FROM unnest($1::text[], $2::bigint[], $3::text[], $4::int[])
         ON CONFLICT (postfix_message_id) DO NOTHING",
    )
    .bind(rows.iter().map(|row| row.1).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.0).collect::<Vec<_>>())
    .bind(
        rows.iter()
            .map(|row| crate::indexable(row.2))
            .collect::<Vec<_>>(),
    )
    .bind(rows.iter().map(|row| size(row.3)).collect::<Vec<_>>())
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_removed(conn: &mut PgConnection, rows: &[(i64, &str)]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO mailstat_removed (postfix_message_id, log_time_millis)
         SELECT * FROM unnest($1::text[], $2::bigint[])
         ON CONFLICT (postfix_message_id) DO NOTHING",
    )
    .bind(rows.iter().map(|row| row.1).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.0).collect::<Vec<_>>())
    .execute(conn)
    .await?;
    Ok(())
}

/// Moves the time of the newest line stored forward, never back.
async fn raise_watermark(conn: &mut PgConnection, newest: i64) -> Result<()> {
    if newest == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO bm_options (name, value) VALUES ($1, $2)
         ON CONFLICT (name) DO UPDATE SET value = CASE
             WHEN bm_options.value ~ '^[0-9]+$'
             THEN GREATEST(bm_options.value::bigint, EXCLUDED.value::bigint)::text
             ELSE EXCLUDED.value END",
    )
    .bind(OLD_WATERMARK)
    .bind(newest.to_string())
    .execute(conn)
    .await?;
    Ok(())
}

async fn set_option(conn: &mut PgConnection, name: &str, value: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO bm_options (name, value) VALUES ($1, $2)
         ON CONFLICT (name) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(name)
    .bind(value)
    .execute(conn)
    .await?;
    Ok(())
}

/// Copies deliveries between your own domains (sender and recipient both
/// on an active domain) from `mailstat_receive_mails` into
/// `mailstat_send_mails` as provider `local`. Idempotent, and each run
/// re-scans the last hour so senders whose delivery line arrived later are
/// not skipped. Returns rows added.
pub async fn aggregate_local(pg: &PgPool, now_millis: i64) -> Result<u64> {
    const OVERLAP_MILLIS: i64 = 3_600_000;
    const FIRST_RUN_MILLIS: i64 = 90 * 86_400_000;
    let watermark: Option<i64> = crate::options::get(pg, AGGREGATE_WATERMARK)
        .await?
        .and_then(|v| v.parse().ok());
    let start = watermark.map_or(now_millis - FIRST_RUN_MILLIS, |w| w - OVERLAP_MILLIS);

    let mut tx = pg.begin().await?;
    let added = sqlx::query(
        "INSERT INTO mailstat_send_mails
                (postfix_message_id, log_time_millis, status, recipient, mail_provider,
                 delay, delays, dsn, relay, description)
         SELECT rm.postfix_message_id, rm.log_time_millis, rm.status, rm.recipient, 'local',
                rm.delay, rm.delays, rm.dsn, rm.relay, rm.description
           FROM mailstat_senders s
           JOIN mailstat_receive_mails rm ON rm.postfix_message_id = s.postfix_message_id
          WHERE s.log_time_millis > $1 AND s.log_time_millis < $2
            AND lower(split_part(s.sender, '@', 2)) IN (SELECT lower(domain) FROM domain WHERE active = 1)
            AND lower(split_part(rm.recipient, '@', 2)) IN (SELECT lower(domain) FROM domain WHERE active = 1)
         ON CONFLICT (postfix_message_id) DO NOTHING",
    )
    .bind(start)
    .bind(now_millis)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    set_option(&mut tx, AGGREGATE_WATERMARK, &now_millis.to_string()).await?;
    tx.commit().await?;
    Ok(added)
}

/// The tables [`delete_before`] empties, all with a time and an index on it.
pub const STATISTICS: [&str; 9] = [
    "mailstat_send_mails",
    "mailstat_receive_mails",
    "mailstat_deferred_mails",
    "mailstat_message_ids",
    "mailstat_senders",
    "mailstat_removed",
    "mailstat_opened",
    "mailstat_clicked",
    "mailstat_complaints",
];

/// Option holding how many days statistics are kept; 0 is forever.
const RETENTION_OPTION: &str = "statistics_days";
pub const DEFAULT_RETENTION_DAYS: u32 = 730;

pub async fn retention_days(pg: &PgPool) -> Result<u32> {
    Ok(crate::options::get(pg, RETENTION_OPTION)
        .await?
        .and_then(|days| days.trim().parse().ok())
        .unwrap_or(DEFAULT_RETENTION_DAYS))
}

pub async fn set_retention_days(pg: &PgPool, days: u32) -> Result<()> {
    crate::options::set(pg, RETENTION_OPTION, &days.to_string()).await
}

/// Deletes up to `limit` rows of a [`STATISTICS`] table older than
/// `before_millis` and returns how many.
pub async fn delete_before(
    pg: &PgPool,
    table: &'static str,
    before_millis: i64,
    limit: i64,
) -> Result<u64> {
    let done = sqlx::query(sql!(
        "DELETE FROM {table} WHERE ctid = ANY(ARRAY(
            SELECT ctid FROM {table} WHERE log_time_millis < $1 LIMIT $2))",
        table
    ))
    .bind(before_millis)
    .bind(limit)
    .execute(pg)
    .await?;
    Ok(done.rows_affected())
}

/// Deletes return addresses of forwarded mail unused for 30 days.
pub async fn delete_old_forwards(pg: &PgPool) -> Result<u64> {
    Ok(
        sqlx::query("DELETE FROM forwarded_senders WHERE used_at < now() - interval '30 days'")
            .execute(pg)
            .await?
            .rows_affected(),
    )
}
