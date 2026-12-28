//! Automatic email series (`automations`), their steps and the people in
//! them.
//!
//! Database triggers (migration 0015) put people in when they join a group or
//! get a tag. [`advance`] takes those whose next step is due further: it puts
//! them into the queue of the step's mail, which the campaign sender works
//! through like any campaign's.

use std::collections::{BTreeMap, HashSet};

use anyhow::Result;
use ferropost_domain::automations::{OnlyIf, SERIES_MAIL, step_before};
use ferropost_domain::campaigns::recipient;
use ferropost_domain::paging::{Page, PageRequest};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};

use crate::like_contains;
use crate::sql::sql;

/// People taken further at once.
const BATCH: i64 = 500;
/// How long someone whose last mail is still in the queue waits before the
/// next step looks again.
const MAIL_QUEUED: i64 = 60;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Automation {
    pub id: i32,
    pub name: String,
    /// 0 once its group was deleted.
    pub group_id: i32,
    pub group_name: String,
    pub starts_on: String,
    /// 0 without a tag.
    pub tag_id: i32,
    pub tag_name: String,
    pub addresser: String,
    pub full_name: String,
    pub reply_to: String,
    pub warmup: bool,
    pub active: bool,
    pub problem: String,
    pub problem_about: String,
    pub create_time: i32,
    pub steps: i64,
    /// People in it now.
    pub running: i64,
    pub done: i64,
    /// Unsubscribed, blocked or removed on the way.
    pub left_early: i64,
}

const COLUMNS: &str = "a.id, a.name, COALESCE(a.group_id, 0) AS group_id,
    COALESCE(g.name, '') AS group_name, a.starts_on, COALESCE(a.tag_id, 0) AS tag_id,
    COALESCE(t.name, '') AS tag_name, a.addresser, a.full_name, a.reply_to, a.warmup, a.active,
    a.problem, a.problem_about, a.create_time,
    (SELECT COUNT(*) FROM automation_steps s WHERE s.automation_id = a.id) AS steps,
    p.running, p.done, p.left_early";

const TABLES: &str = "automations a
    LEFT JOIN bm_contact_groups g ON g.id = a.group_id
    LEFT JOIN bm_tags t ON t.id = a.tag_id
    CROSS JOIN LATERAL (
        SELECT COUNT(*) FILTER (WHERE state = 'running') AS running,
               COUNT(*) FILTER (WHERE state = 'done') AS done,
               COUNT(*) FILTER (WHERE state = 'left') AS left_early
          FROM automation_people WHERE automation_id = a.id) p";

pub async fn list(pg: &PgPool, keyword: &str, page: PageRequest) -> Result<Page<Automation>> {
    let total =
        sqlx::query_scalar("SELECT COUNT(*) FROM automations WHERE $1 = '' OR name ILIKE $2")
            .bind(keyword)
            .bind(like_contains(keyword))
            .fetch_one(pg)
            .await?;
    let list = sqlx::query_as(sql!(
        "SELECT {COLUMNS} FROM {TABLES} WHERE $1 = '' OR a.name ILIKE $2
          ORDER BY a.id DESC LIMIT $3 OFFSET $4",
        COLUMNS,
        TABLES
    ))
    .bind(keyword)
    .bind(like_contains(keyword))
    .bind(page.limit)
    .bind(page.offset)
    .fetch_all(pg)
    .await?;
    Ok(Page { total, list })
}

pub async fn get(pg: &PgPool, id: i32) -> Result<Option<Automation>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {COLUMNS} FROM {TABLES} WHERE a.id = $1",
        COLUMNS,
        TABLES
    ))
    .bind(id)
    .fetch_optional(pg)
    .await?)
}

/// A step with the results of its mail.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Step {
    pub id: i32,
    pub wait_minutes: i32,
    pub only_if: String,
    /// The step whose mail `only_if` is about; 0 for none.
    pub about_step: i32,
    pub about_tag: i32,
    /// Its mail's campaign.
    pub task_id: i32,
    pub template_id: i32,
    pub template_name: String,
    pub subject: String,
    pub sent: i64,
    pub bounced: i32,
    pub opened: i64,
    pub clicked: i64,
    /// People whose next step this is.
    #[sqlx(default)]
    pub waiting: i64,
}

/// The steps in order.
pub async fn steps(pg: &PgPool, id: i32) -> Result<Vec<Step>> {
    // A click proves an open: many mail programs block the open's picture.
    let mut steps: Vec<Step> = sqlx::query_as(
        "SELECT s.id, s.wait_minutes, s.only_if, COALESCE(s.about_step, 0) AS about_step,
                COALESCE(s.about_tag, 0) AS about_tag, s.task_id, t.template_id,
                COALESCE(e.temp_name, '') AS template_name, COALESCE(t.subject, '') AS subject,
                (SELECT COUNT(*) FROM recipient_info WHERE task_id = t.id AND is_sent = $2) AS sent,
                t.bounced_count AS bounced,
                (SELECT COUNT(*) FROM (
                    SELECT recipient FROM mailstat_opened WHERE campaign_id = t.id
                    UNION SELECT recipient FROM mailstat_clicked WHERE campaign_id = t.id) o) AS opened,
                (SELECT COUNT(DISTINCT recipient) FROM mailstat_clicked
                  WHERE campaign_id = t.id) AS clicked
           FROM automation_steps s JOIN email_tasks t ON t.id = s.task_id
           LEFT JOIN email_templates e ON e.id = t.template_id
          WHERE s.automation_id = $1 ORDER BY s.position",
    )
    .bind(id)
    .bind(recipient::SENT as i16)
    .fetch_all(pg)
    .await?;
    let passed: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT COALESCE(after_step, 0), COUNT(*) FROM automation_people
          WHERE automation_id = $1 AND state = 'running' GROUP BY 1",
    )
    .bind(id)
    .fetch_all(pg)
    .await?;
    for (after, count) in passed {
        let next = match steps.iter().position(|s| s.id == after) {
            Some(at) => at + 1,
            None => 0,
        };
        if let Some(step) = steps.get_mut(next) {
            step.waiting += count;
        }
    }
    Ok(steps)
}

/// Someone in a series.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct Person {
    pub email: String,
    /// `running`, `done` or `left` (unsubscribed, blocked or removed).
    pub state: String,
    /// The step they passed last; 0 before the first.
    pub after_step: i32,
    /// Unix seconds when their next step is due.
    pub due_at: i32,
    pub start_time: i32,
    /// 0 while they are in it.
    pub end_time: i32,
}

pub async fn people(
    pg: &PgPool,
    id: i32,
    state: &str,
    keyword: &str,
    page: PageRequest,
) -> Result<Page<Person>> {
    const FILTER: &str =
        "automation_id = $1 AND ($2 = '' OR state = $2) AND ($3 = '' OR email ILIKE $4)";
    let total = sqlx::query_scalar(sql!(
        "SELECT COUNT(*) FROM automation_people WHERE {FILTER}",
        FILTER
    ))
    .bind(id)
    .bind(state)
    .bind(keyword)
    .bind(like_contains(keyword))
    .fetch_one(pg)
    .await?;
    let list = sqlx::query_as(sql!(
        "SELECT email, state, COALESCE(after_step, 0) AS after_step, due_at, start_time, end_time
           FROM automation_people WHERE {FILTER} ORDER BY id DESC LIMIT $5 OFFSET $6",
        FILTER
    ))
    .bind(id)
    .bind(state)
    .bind(keyword)
    .bind(like_contains(keyword))
    .bind(page.limit)
    .bind(page.offset)
    .fetch_all(pg)
    .await?;
    Ok(Page { total, list })
}

/// Whether a campaign is the mail of a series.
pub async fn owns(pg: &PgPool, task_id: i32) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM automation_steps WHERE task_id = $1)")
            .bind(task_id)
            .fetch_one(pg)
            .await?,
    )
}

/// Whether all these tags belong to the group.
pub async fn tags_in_group(pg: &PgPool, group_id: i32, tags: &[i32]) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM unnest($2::int[]) AS t(id)
                             WHERE NOT EXISTS (SELECT 1 FROM bm_tags b
                                                WHERE b.id = t.id AND b.group_id = $1))",
    )
    .bind(group_id)
    .bind(tags)
    .fetch_one(pg)
    .await?)
}

// ---- Changing -------------------------------------------------------------

/// A series as the console saves it.
#[derive(Debug, Clone)]
pub struct Draft<'a> {
    pub name: &'a str,
    pub group_id: i32,
    pub starts_on: &'a str,
    pub tag_id: Option<i32>,
    pub addresser: &'a str,
    pub full_name: &'a str,
    pub reply_to: &'a str,
    /// The IP warmup its mails keep to.
    pub warmup_id: Option<i32>,
    pub steps: Vec<DraftStep<'a>>,
}

#[derive(Debug, Clone)]
pub struct DraftStep<'a> {
    /// `None` for a new one.
    pub id: Option<i32>,
    pub wait_minutes: i32,
    pub only_if: &'a str,
    /// The step the condition is about, by its place in the list; an earlier
    /// one.
    pub about: Option<usize>,
    pub about_tag: Option<i32>,
    pub template_id: i32,
    pub subject: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    NotFound,
    /// A step the draft names is gone: someone else changed the series.
    Changed,
    /// People are in it, so it keeps its group.
    GroupInUse,
}

/// Creates a series (`id` `None`), paused, or changes one. People stay where
/// they are; whose last step was removed goes on after the one before it.
pub async fn save(
    pg: &PgPool,
    id: Option<i32>,
    d: &Draft<'_>,
    now: i32,
) -> Result<Result<i32, Refused>> {
    let mut tx = pg.begin().await?;
    let (id, active) = match id {
        None => (create(&mut tx, d, now).await?, false),
        Some(id) => match change(&mut tx, id, d, now).await? {
            Ok(active) => (id, active),
            Err(why) => return Ok(Err(why)),
        },
    };
    let old: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT id, task_id FROM automation_steps WHERE automation_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let kept: Vec<i32> = d.steps.iter().filter_map(|s| s.id).collect();
    if kept.iter().any(|id| !old.iter().any(|(o, _)| o == id)) {
        return Ok(Err(Refused::Changed));
    }

    let mut ids: Vec<i32> = Vec::new();
    for (position, step) in d.steps.iter().enumerate() {
        let about = step.about.and_then(|at| ids.get(at)).copied();
        let task = step
            .id
            .and_then(|id| old.iter().find(|(o, _)| *o == id))
            .map(|(_, task)| *task);
        let task_id = save_mail(&mut tx, task, d, step, active, now).await?;
        let step_id: i32 =
            match step.id {
                Some(id) => {
                    sqlx::query(
                    "UPDATE automation_steps SET position = $2, wait_minutes = $3, only_if = $4,
                            about_step = $5, about_tag = $6 WHERE id = $1",
                )
                .bind(id)
                .bind(position as i32)
                .bind(step.wait_minutes)
                .bind(step.only_if)
                .bind(about)
                .bind(step.about_tag)
                .execute(&mut *tx)
                .await?;
                    id
                }
                None => sqlx::query_scalar(
                    "INSERT INTO automation_steps (automation_id, position, wait_minutes, only_if,
                                                   about_step, about_tag, task_id)
                     VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
                )
                .bind(id)
                .bind(position as i32)
                .bind(step.wait_minutes)
                .bind(step.only_if)
                .bind(about)
                .bind(step.about_tag)
                .bind(task_id)
                .fetch_one(&mut *tx)
                .await?,
            };
        ids.push(step_id);
    }

    let order: Vec<i32> = old.iter().map(|(id, _)| *id).collect();
    for (removed, task_id) in old.iter().filter(|(id, _)| !kept.contains(id)) {
        sqlx::query("UPDATE automation_people SET after_step = $2 WHERE after_step = $1")
            .bind(removed)
            .bind(step_before(&order, &kept, *removed))
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM automation_steps WHERE id = $1")
            .bind(removed)
            .execute(&mut *tx)
            .await?;
        delete_mails(&mut tx, &[*task_id]).await?;
    }
    tx.commit().await?;
    Ok(Ok(id))
}

async fn create(tx: &mut Transaction<'_, Postgres>, d: &Draft<'_>, now: i32) -> Result<i32> {
    Ok(sqlx::query_scalar(
        "INSERT INTO automations (name, group_id, starts_on, tag_id, addresser, full_name,
                                  reply_to, warmup, create_time, update_time)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9) RETURNING id",
    )
    .bind(d.name)
    .bind(d.group_id)
    .bind(d.starts_on)
    .bind(d.tag_id)
    .bind(d.addresser)
    .bind(d.full_name)
    .bind(d.reply_to)
    .bind(d.warmup_id.is_some())
    .bind(now)
    .fetch_one(&mut **tx)
    .await?)
}

/// Whether the series is active.
async fn change(
    tx: &mut Transaction<'_, Postgres>,
    id: i32,
    d: &Draft<'_>,
    now: i32,
) -> Result<Result<bool, Refused>> {
    // The lock keeps [`advance`] away until the change is complete.
    let current: Option<(Option<i32>, bool, bool)> = sqlx::query_as(
        "SELECT group_id, active,
                EXISTS (SELECT 1 FROM automation_people WHERE automation_id = $1)
           FROM automations WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((group_id, active, used)) = current else {
        return Ok(Err(Refused::NotFound));
    };
    if used && group_id != Some(d.group_id) {
        return Ok(Err(Refused::GroupInUse));
    }
    sqlx::query(
        "UPDATE automations SET name = $2, group_id = $3, starts_on = $4, tag_id = $5,
                addresser = $6, full_name = $7, reply_to = $8, warmup = $9, update_time = $10
          WHERE id = $1",
    )
    .bind(id)
    .bind(d.name)
    .bind(d.group_id)
    .bind(d.starts_on)
    .bind(d.tag_id)
    .bind(d.addresser)
    .bind(d.full_name)
    .bind(d.reply_to)
    .bind(d.warmup_id.is_some())
    .bind(now)
    .execute(&mut **tx)
    .await?;
    Ok(Ok(active))
}

/// Creates or changes the campaign that sends a step's mail.
async fn save_mail(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Option<i32>,
    d: &Draft<'_>,
    step: &DraftStep<'_>,
    active: bool,
    now: i32,
) -> Result<i32> {
    let task_id = match task_id {
        Some(id) => id,
        None => {
            sqlx::query_scalar(
                "INSERT INTO email_tasks (task_name, addresser, recipient_count, template_id,
                     task_process, pause, unsubscribe, track_open, track_click, threads, active,
                     add_type, create_time, update_time)
                 VALUES ('series', '', 0, 0, $1, $2, 1, 1, 1, 5, 1, $3, $4, $4) RETURNING id",
            )
            .bind(process(active))
            .bind(i16::from(!active))
            .bind(SERIES_MAIL as i16)
            .bind(now)
            .fetch_one(&mut **tx)
            .await?
        }
    };
    sqlx::query(
        "UPDATE email_tasks SET addresser = $2, subject = $3, full_name = $4, reply_to = $5,
                template_id = $6, group_id = $7, update_time = $8 WHERE id = $1",
    )
    .bind(task_id)
    .bind(d.addresser)
    .bind(step.subject)
    .bind(d.full_name)
    .bind(d.reply_to)
    .bind(step.template_id)
    .bind(d.group_id)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    match d.warmup_id {
        Some(warmup) => crate::campaigns::associate_warmup(tx, task_id, warmup).await?,
        None => crate::campaigns::dissociate_warmup(tx, task_id).await?,
    }
    Ok(task_id)
}

fn process(active: bool) -> i16 {
    use ferropost_domain::campaigns::status;
    (if active {
        status::RUNNING
    } else {
        status::PAUSED
    }) as i16
}

async fn delete_mails(conn: &mut PgConnection, task_ids: &[i32]) -> Result<()> {
    sqlx::query("DELETE FROM email_tasks WHERE id = ANY($1)")
        .bind(task_ids)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM bm_campaign_warmup WHERE task_id = ANY($1::int[])")
        .bind(task_ids)
        .execute(conn)
        .await?;
    Ok(())
}

/// Deletes a series with its mails and their results; its name.
pub async fn delete(pg: &PgPool, id: i32) -> Result<Option<String>> {
    let mut tx = pg.begin().await?;
    let mails: Vec<i32> =
        sqlx::query_scalar("SELECT task_id FROM automation_steps WHERE automation_id = $1")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
    let name = sqlx::query_scalar("DELETE FROM automations WHERE id = $1 RETURNING name")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    delete_mails(&mut tx, &mails).await?;
    tx.commit().await?;
    Ok(name)
}

/// Starts or pauses a series and its mails. While it is paused nobody enters
/// and nothing is sent; those in it keep their place.
///
/// `existing` also takes in who is in the group (with the tag) already.
/// Returns how many entered.
pub async fn set_active(pg: &PgPool, id: i32, active: bool, existing: bool) -> Result<i64> {
    let mut tx = pg.begin().await?;
    switch(&mut tx, id, active, "", "").await?;
    let entered = if active && existing {
        sqlx::query_scalar(
            "SELECT automation_enter(ARRAY(
                 SELECT c.id FROM bm_contacts c JOIN automations a ON a.group_id = c.group_id
                  WHERE a.id = $1 ORDER BY c.id), NULL, $1)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?
    } else {
        0
    };
    tx.commit().await?;
    Ok(entered)
}

async fn switch(
    conn: &mut PgConnection,
    id: i32,
    active: bool,
    problem: &str,
    about: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE automations SET active = $2, problem = $3, problem_about = $4 WHERE id = $1",
    )
    .bind(id)
    .bind(active)
    .bind(problem)
    .bind(about)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE email_tasks SET pause = $2, task_process = $3
          WHERE id IN (SELECT task_id FROM automation_steps WHERE automation_id = $1)",
    )
    .bind(id)
    .bind(i16::from(!active))
    .bind(process(active))
    .execute(conn)
    .await?;
    Ok(())
}

/// Pauses the series a mail belongs to, if any, and keeps the reason.
pub(crate) async fn halt(pg: &PgPool, task_id: i32, why: &str, about: &str) -> Result<()> {
    let id: Option<i32> =
        sqlx::query_scalar("SELECT automation_id FROM automation_steps WHERE task_id = $1")
            .bind(task_id)
            .fetch_optional(pg)
            .await?;
    if let Some(id) = id {
        let mut tx = pg.begin().await?;
        switch(&mut tx, id, false, why, about).await?;
        tx.commit().await?;
    }
    Ok(())
}

// ---- Taking people further ------------------------------------------------

/// Rows of `automation_people`: ID and address.
type People = Vec<(i64, String)>;

#[derive(sqlx::FromRow)]
struct Due {
    id: i64,
    email: String,
    automation_id: i32,
    group_id: i32,
    after_step: Option<i32>,
}

#[derive(sqlx::FromRow)]
struct NextStep {
    id: i32,
    task_id: i32,
    only_if: String,
    about_task: Option<i32>,
    about_tag: Option<i32>,
    /// The wait of the step after it; `None` for the last.
    then_wait: Option<i32>,
}

/// Takes a batch of people whose next step is due through it, all or none.
/// Returns how many it looked at; 0 when nobody is due.
pub async fn advance(pg: &PgPool, now: i64) -> Result<usize> {
    let mut tx = pg.begin().await?;
    let due: Vec<Due> = sqlx::query_as(
        "SELECT p.id, p.email, p.automation_id, a.group_id, p.after_step
           FROM automation_people p JOIN automations a ON a.id = p.automation_id
          WHERE p.state = 'running' AND p.due_at <= $1 AND a.active AND a.group_id IS NOT NULL
          ORDER BY p.due_at, p.id LIMIT $2
            FOR UPDATE OF p SKIP LOCKED FOR SHARE OF a SKIP LOCKED",
    )
    .bind(now as i32)
    .bind(BATCH)
    .fetch_all(&mut *tx)
    .await?;
    let looked_at = due.len();
    // Those at the same place go together.
    let mut places: BTreeMap<(i32, i32, Option<i32>), People> = BTreeMap::new();
    for d in due {
        places
            .entry((d.automation_id, d.group_id, d.after_step))
            .or_default()
            .push((d.id, d.email));
    }
    for ((automation, group, after), people) in places {
        pass(&mut tx, automation, group, after, people, now).await?;
    }
    tx.commit().await?;
    Ok(looked_at)
}

fn ids(people: &People) -> Vec<i64> {
    people.iter().map(|(id, _)| *id).collect()
}

fn emails(people: &People) -> Vec<String> {
    people.iter().map(|(_, email)| email.clone()).collect()
}

/// Takes people who are after the same step to the one that follows.
async fn pass(
    tx: &mut Transaction<'_, Postgres>,
    automation: i32,
    group: i32,
    after: Option<i32>,
    mut people: People,
    now: i64,
) -> Result<()> {
    // Who unsubscribed, was blocked or left the group.
    let mailable = crate::campaigns::mailable(&mut **tx, group, &emails(&people)).await?;
    let gone: People = people
        .extract_if(.., |(_, email)| !mailable.contains(email))
        .collect();
    end(tx, &ids(&gone), "left", now).await?;

    // The wait counts from a mail that went out.
    let queued = still_queued(tx, automation, &emails(&people)).await?;
    let later: People = people
        .extract_if(.., |(_, email)| queued.contains(email))
        .collect();
    due_at(tx, &ids(&later), now + MAIL_QUEUED).await?;
    if people.is_empty() {
        return Ok(());
    }

    let Some(step) = step_after(tx, automation, after).await? else {
        // The steps they waited for were removed.
        return end(tx, &ids(&people), "done", now).await;
    };
    let chosen = chosen(tx, &step, group, emails(&people)).await?;
    if !chosen.is_empty() {
        queue_mails(tx, step.task_id, &chosen, now).await?;
    }
    match step.then_wait {
        None => end(tx, &ids(&people), "done", now).await?,
        Some(wait) => due_at(tx, &ids(&people), now + i64::from(wait) * 60).await?,
    }
    sqlx::query("UPDATE automation_people SET after_step = $2 WHERE id = ANY($1)")
        .bind(ids(&people))
        .bind(step.id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Who of `emails` waits for a mail of the series that has not gone out yet.
async fn still_queued(
    tx: &mut Transaction<'_, Postgres>,
    automation: i32,
    emails: &[String],
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT ri.recipient FROM recipient_info ri
           JOIN automation_steps s ON s.task_id = ri.task_id
          WHERE s.automation_id = $1 AND ri.recipient = ANY($2) AND ri.is_sent IN ($3, $4)",
    )
    .bind(automation)
    .bind(emails)
    .bind(recipient::PENDING as i16)
    .bind(recipient::CLAIMED as i16)
    .fetch_all(&mut **tx)
    .await?)
}

async fn step_after(
    tx: &mut Transaction<'_, Postgres>,
    automation: i32,
    after: Option<i32>,
) -> Result<Option<NextStep>> {
    Ok(sqlx::query_as(
        "SELECT s.id, s.task_id, s.only_if, m.task_id AS about_task, s.about_tag,
                LEAD(s.wait_minutes) OVER (ORDER BY s.position) AS then_wait
           FROM automation_steps s LEFT JOIN automation_steps m ON m.id = s.about_step
          WHERE s.automation_id = $1
            AND s.position > COALESCE((SELECT position FROM automation_steps WHERE id = $2), -1)
          ORDER BY s.position LIMIT 1",
    )
    .bind(automation)
    .bind(after)
    .fetch_optional(&mut **tx)
    .await?)
}

/// Adds people to the campaign that sends a step's mail.
async fn queue_mails(
    tx: &mut Transaction<'_, Postgres>,
    task_id: i32,
    emails: &[String],
    now: i64,
) -> Result<()> {
    sqlx::query(
        "WITH queued AS (
             INSERT INTO recipient_info (task_id, recipient, is_sent, sent_time, message_id, create_time)
             SELECT $1, r, 0, 0, '', $2 FROM unnest($3::text[]) AS r
             ON CONFLICT (task_id, recipient) DO NOTHING RETURNING 1)
         UPDATE email_tasks SET recipient_count = recipient_count + (SELECT COUNT(*) FROM queued)
          WHERE id = $1",
    )
    .bind(task_id)
    .bind(now as i32)
    .bind(emails)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Sets when people are looked at again.
async fn due_at(tx: &mut Transaction<'_, Postgres>, ids: &[i64], time: i64) -> Result<()> {
    sqlx::query("UPDATE automation_people SET due_at = $2 WHERE id = ANY($1)")
        .bind(ids)
        .bind(time as i32)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn end(tx: &mut Transaction<'_, Postgres>, ids: &[i64], state: &str, now: i64) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query("UPDATE automation_people SET state = $2, end_time = $3 WHERE id = ANY($1)")
        .bind(ids)
        .bind(state)
        .bind(now as i32)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Who of `emails` gets the step's mail.
async fn chosen(
    tx: &mut Transaction<'_, Postgres>,
    step: &NextStep,
    group: i32,
    mut emails: Vec<String>,
) -> Result<Vec<String>> {
    // What it asks about may be gone; then nobody is sure to match.
    let (found, wanted): (HashSet<String>, bool) = match OnlyIf::parse(&step.only_if) {
        Some(OnlyIf::Everyone) => return Ok(emails),
        None => return Ok(Vec::new()),
        Some(OnlyIf::Tagged(yes)) => {
            let tagged: Vec<String> = sqlx::query_scalar(
                "SELECT c.email FROM bm_contacts c JOIN bm_contact_tags ct ON ct.contact_id = c.id
                  WHERE c.group_id = $1 AND c.email = ANY($2) AND ct.tag_id = $3",
            )
            .bind(group)
            .bind(&emails)
            .bind(step.about_tag)
            .fetch_all(&mut **tx)
            .await?;
            (tagged.into_iter().collect(), yes)
        }
        Some(about @ (OnlyIf::Opened(yes) | OnlyIf::Clicked(yes))) => {
            let got: Vec<String> = sqlx::query_scalar(
                "SELECT recipient FROM recipient_info
                  WHERE task_id = $1 AND recipient = ANY($2) AND is_sent = $3",
            )
            .bind(step.about_task)
            .bind(&emails)
            .bind(recipient::SENT as i16)
            .fetch_all(&mut **tx)
            .await?;
            emails.retain(|email| got.contains(email));
            let reacted: Vec<String> = sqlx::query_scalar(
                "SELECT recipient FROM mailstat_clicked
                  WHERE campaign_id = $1 AND recipient = ANY($2)
                 UNION SELECT recipient FROM mailstat_opened
                  WHERE $3 AND campaign_id = $1 AND recipient = ANY($2)",
            )
            .bind(step.about_task)
            .bind(&emails)
            .bind(matches!(about, OnlyIf::Opened(_)))
            .fetch_all(&mut **tx)
            .await?;
            (reacted.into_iter().collect(), yes)
        }
    };
    emails.retain(|email| found.contains(email) == wanted);
    Ok(emails)
}
