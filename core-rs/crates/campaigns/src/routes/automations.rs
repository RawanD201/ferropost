//! `/api/automation/*`: automatic email series.

use std::collections::HashSet;

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::automations::{MAX_NAME, MAX_STEPS, MAX_WAIT_MINUTES, OnlyIf, Start};
use ferropost_domain::paging::{Page, PageRequest};
use ferropost_store::automations::{
    self as store, Automation, Draft, DraftStep, Person, Refused, Step,
};
use serde::{Deserialize, Serialize};

use super::campaign_content;
use super::campaign_edit::server_warmup;
use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_bool, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/automation/list", get(list))
        .route("/api/automation/find", get(find))
        .route("/api/automation/people", get(people))
        .route("/api/automation/save", post(save))
        .route("/api/automation/set_active", post(set_active))
        .route("/api/automation/delete", post(delete))
}

fn rejected(state: &AppState, lang: &str, why: &str) -> ApiError {
    ApiError::Rejected(state.i18n.tr(lang, why, &[]))
}

async fn load(state: &AppState, lang: &str, id: i32) -> Result<Automation, ApiError> {
    store::get(&state.store.pg, id)
        .await?
        .ok_or_else(|| not_found(state, lang))
}

fn not_found(state: &AppState, lang: &str) -> ApiError {
    ApiError::NotFound(state.i18n.tr(lang, "The series no longer exists", &[]))
}

// ---- Reading --------------------------------------------------------------

#[derive(Serialize)]
struct Info {
    id: i32,
    name: String,
    /// 0 once its group was deleted.
    group_id: i32,
    group_name: String,
    /// `joined` or `tagged`.
    starts_on: String,
    tag_id: i32,
    tag_name: String,
    addresser: String,
    full_name: String,
    reply_to: String,
    warmup: bool,
    active: bool,
    /// Why it paused by itself; empty when someone paused it.
    problem: String,
    create_time: i32,
    step_count: i64,
    /// People in it now.
    running: i64,
    done: i64,
    /// Unsubscribed, blocked or removed on the way.
    left: i64,
}

fn info(state: &AppState, lang: &str, a: Automation) -> Info {
    let problem = match (a.problem.as_str(), a.problem_about.as_str()) {
        ("", _) => String::new(),
        (why, "") => state.i18n.tr(lang, why, &[]),
        (why, about) => state.i18n.tr(lang, why, &[&about]),
    };
    Info {
        id: a.id,
        name: a.name,
        group_id: a.group_id,
        group_name: a.group_name,
        starts_on: a.starts_on,
        tag_id: a.tag_id,
        tag_name: a.tag_name,
        addresser: a.addresser,
        full_name: a.full_name,
        reply_to: a.reply_to,
        warmup: a.warmup,
        active: a.active,
        problem,
        create_time: a.create_time,
        step_count: a.steps,
        running: a.running,
        done: a.done,
        left: a.left_early,
    }
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
    /// People only: `running`, `done` or `left`.
    #[serde(default, deserialize_with = "opt_string")]
    state: Option<String>,
}

impl ListQuery {
    fn page(&self) -> PageRequest {
        PageRequest::new(self.page.unwrap_or(1), self.page_size.unwrap_or(10))
    }

    fn keyword(&self) -> &str {
        self.keyword.as_deref().map(str::trim).unwrap_or_default()
    }
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Page<Info>>, ApiError> {
    let found = store::list(&state.store.pg, q.keyword(), q.page()).await?;
    let list = found
        .list
        .into_iter()
        .map(|a| info(&state, &lang, a))
        .collect();
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Page {
            total: found.total,
            list,
        },
    ))
}

#[derive(Serialize)]
struct StepInfo {
    id: i32,
    /// Minutes after the step before it, or after the start.
    wait_minutes: i32,
    /// `everyone`, `opened`, `not_opened`, `clicked`, `not_clicked`,
    /// `tagged` or `not_tagged`.
    only_if: String,
    /// The step (counted from 1) whose mail `only_if` is about; 0 for none.
    about_step: usize,
    about_tag: i32,
    /// The campaign that sends its mail, for its results.
    task_id: i32,
    template_id: i32,
    template_name: String,
    subject: String,
    sent: i64,
    bounced: i32,
    opened: i64,
    clicked: i64,
    /// People whose next step this is.
    waiting: i64,
}

#[derive(Serialize)]
struct Found {
    #[serde(flatten)]
    info: Info,
    steps: Vec<StepInfo>,
}

fn step_infos(steps: Vec<Step>) -> Vec<StepInfo> {
    let ids: Vec<i32> = steps.iter().map(|s| s.id).collect();
    steps
        .into_iter()
        .map(|s| StepInfo {
            id: s.id,
            wait_minutes: s.wait_minutes,
            only_if: s.only_if,
            about_step: ids
                .iter()
                .position(|id| *id == s.about_step)
                .map_or(0, |at| at + 1),
            about_tag: s.about_tag,
            task_id: s.task_id,
            template_id: s.template_id,
            template_name: s.template_name,
            subject: s.subject,
            sent: s.sent,
            bounced: s.bounced,
            opened: s.opened,
            clicked: s.clicked,
            waiting: s.waiting,
        })
        .collect()
}

async fn find(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Found>, ApiError> {
    let id = validate::id("id", q.id)?;
    let series = load(&state, &lang, id).await?;
    let steps = store::steps(&state.store.pg, id).await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Found {
            info: info(&state, &lang, series),
            steps: step_infos(steps),
        },
    ))
}

async fn people(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Page<Person>>, ApiError> {
    let id = validate::id("id", q.id)?;
    validate::optional_str_in("state", &q.state, &["running", "done", "left"])?;
    let which = q.state.as_deref().map(str::trim).unwrap_or_default();
    let found = store::people(&state.store.pg, id, which, q.keyword(), q.page()).await?;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), found))
}

// ---- Changing -------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize)]
struct SaveBody {
    /// Left out to create one, which starts paused.
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    name: Option<String>,
    /// Stays the same once people are in the series.
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
    /// `joined` (default) or `tagged`.
    #[serde(default, deserialize_with = "opt_string")]
    starts_on: Option<String>,
    /// The tag that starts it, for `tagged`.
    #[serde(default, deserialize_with = "opt_i64")]
    tag_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    addresser: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    full_name: Option<String>,
    /// Where replies go; empty: to the sender.
    #[serde(default)]
    reply_to: Option<String>,
    /// Keeps to the warmup limits of the server's IP.
    #[serde(default, deserialize_with = "opt_bool")]
    warmup: Option<bool>,
    #[serde(default)]
    steps: Vec<StepBody>,
}

#[derive(Debug, Deserialize, Serialize)]
struct StepBody {
    /// Left out for a new step.
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
    /// Minutes after the step before it, or after the start.
    #[serde(default, deserialize_with = "opt_i64")]
    wait_minutes: Option<i64>,
    /// `everyone` (default), `opened`, `not_opened`, `clicked`,
    /// `not_clicked`, `tagged` or `not_tagged`.
    #[serde(default, deserialize_with = "opt_string")]
    only_if: Option<String>,
    /// The earlier step (counted from 1) whose mail `only_if` is about.
    #[serde(default, deserialize_with = "opt_i64")]
    about_step: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    about_tag: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    template_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    subject: Option<String>,
}

#[derive(Serialize)]
struct Saved {
    id: i32,
}

/// `value`, or `default` when it is absent or empty; one of `allowed`.
fn choice<'a>(
    field: &str,
    value: &'a Option<String>,
    allowed: &[&str],
    default: &'a str,
) -> Result<&'a str, ApiError> {
    validate::optional_str_in(field, value, allowed)?;
    Ok(value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(default))
}

/// A step as checked by itself, `at` its place in the list.
fn draft_step(at: usize, body: &StepBody) -> Result<DraftStep<'_>, ApiError> {
    let wait = body.wait_minutes.unwrap_or(0);
    if !(0..=MAX_WAIT_MINUTES).contains(&wait) {
        return Err(ApiError::Validation(format!(
            "The wait_minutes value `{wait}` must be between 0 and {MAX_WAIT_MINUTES}"
        )));
    }
    let only_if = choice("only_if", &body.only_if, OnlyIf::NAMES, "everyone")?;
    let condition = OnlyIf::parse(only_if).unwrap_or(OnlyIf::Everyone);
    let about = if condition.about_mail() {
        let step = validate::id("about_step", body.about_step)? as usize;
        if step > at {
            return Err(ApiError::Validation(format!(
                "The about_step value `{step}` must be an earlier step"
            )));
        }
        Some(step - 1)
    } else {
        None
    };
    let about_tag = if condition.about_tag() {
        Some(validate::id("about_tag", body.about_tag)?)
    } else {
        None
    };
    Ok(DraftStep {
        id: validate::optional_id("id", body.id)?,
        wait_minutes: wait as i32,
        only_if,
        about,
        about_tag,
        template_id: validate::id("template_id", body.template_id)?,
        subject: validate::required("subject", &body.subject)?,
    })
}

fn draft_steps(steps: &[StepBody]) -> Result<Vec<DraftStep<'_>>, ApiError> {
    if steps.len() > MAX_STEPS {
        return Err(ApiError::Validation(format!(
            "A series can have at most {MAX_STEPS} steps"
        )));
    }
    let steps = steps
        .iter()
        .enumerate()
        .map(|(at, step)| draft_step(at, step))
        .collect::<Result<Vec<_>, _>>()?;
    let mut seen = HashSet::new();
    if steps.iter().filter_map(|s| s.id).any(|id| !seen.insert(id)) {
        return Err(ApiError::Validation(
            "A step can be in the series only once".to_owned(),
        ));
    }
    Ok(steps)
}

/// Whether the templates, the group and the tags of a series exist.
async fn check_parts(
    state: &AppState,
    lang: &str,
    group_id: i32,
    tag_id: Option<i32>,
    steps: &[DraftStep<'_>],
) -> Result<(), ApiError> {
    let pg = &state.store.pg;
    let templates: Vec<i32> = steps.iter().map(|s| s.template_id).collect();
    let known = ferropost_store::campaigns::template_names(pg, &templates).await?;
    if templates.iter().any(|id| !known.contains_key(id)) {
        return Err(rejected(state, lang, "Template not found"));
    }
    let groups = ferropost_store::campaigns::group_names(pg, &[group_id]).await?;
    if groups.is_empty() {
        return Err(rejected(state, lang, "Must select a contact group"));
    }
    let of_steps = steps.iter().filter_map(|s| s.about_tag);
    let tags: Vec<i32> = of_steps.chain(tag_id).collect();
    if !store::tags_in_group(pg, group_id, &tags).await? {
        return Err(rejected(
            state,
            lang,
            "A tag of the series does not belong to its group",
        ));
    }
    Ok(())
}

async fn save(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<SaveBody>,
) -> Result<ApiResponse<Saved>, ApiError> {
    let id = validate::optional_id("id", body.id)?;
    let name = validate::required("name", &body.name)?;
    validate::max_len("name", name, MAX_NAME)?;
    let group_id = validate::id("group_id", body.group_id)?;
    let starts_on = choice("starts_on", &body.starts_on, Start::NAMES, "joined")?;
    let tag_id = match Start::parse(starts_on) {
        Some(Start::Tagged) => Some(validate::id("tag_id", body.tag_id)?),
        _ => None,
    };
    let addresser = validate::required("addresser", &body.addresser)?;
    let reply_to = campaign_content::reply_to(&body.reply_to)?.unwrap_or_default();
    if body.steps.is_empty() {
        return Err(rejected(&state, &lang, "A series needs at least one mail"));
    }
    let steps = draft_steps(&body.steps)?;

    check_sender(&state, &lang, addresser).await?;
    check_parts(&state, &lang, group_id, tag_id, &steps).await?;
    let warmup_id = match body.warmup {
        Some(true) => Some(server_warmup(&state, &lang).await?),
        _ => None,
    };
    let draft = Draft {
        name,
        group_id,
        starts_on,
        tag_id,
        addresser,
        full_name: body.full_name.as_deref().unwrap_or_default().trim(),
        reply_to: &reply_to,
        warmup_id,
        steps,
    };
    let id = store::save(&state.store.pg, id, &draft, now())
        .await?
        .map_err(|why| match why {
            Refused::NotFound => not_found(&state, &lang),
            Refused::Changed => rejected(
                &state,
                &lang,
                "Someone else changed the series meanwhile. Open it again",
            ),
            Refused::GroupInUse => rejected(
                &state,
                &lang,
                "People are in the series, so its group cannot be changed",
            ),
        })?;
    audit
        .record_with(
            LogType::Task,
            &format!("Save series :{name} successfully"),
            &body,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Series saved", &[]),
        Saved { id },
    ))
}

async fn check_sender(state: &AppState, lang: &str, address: &str) -> Result<(), ApiError> {
    let mailbox = ferropost_store::mailboxes::encoded_password(&state.store.pg, address).await?;
    if mailbox.is_none() {
        return Err(ApiError::Rejected(state.i18n.tr(
            lang,
            "{} is not a mailbox this server can send from",
            &[&address],
        )));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct ActiveBody {
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
    #[serde(default, deserialize_with = "opt_bool")]
    active: Option<bool>,
    /// Also takes in who is in the group (with the tag) already.
    #[serde(default, deserialize_with = "opt_bool")]
    existing: Option<bool>,
}

#[derive(Serialize)]
struct Entered {
    /// People of the group who entered the series.
    entered: i64,
}

async fn set_active(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<ActiveBody>,
) -> Result<ApiResponse<Entered>, ApiError> {
    let id = validate::id("id", body.id)?;
    let active = body
        .active
        .ok_or_else(|| ApiError::Validation("The active field is required".to_owned()))?;
    let series = load(&state, &lang, id).await?;
    if active {
        if series.group_id == 0 {
            return Err(rejected(
                &state,
                &lang,
                "The group of the series was deleted",
            ));
        }
        if Start::parse(&series.starts_on) == Some(Start::Tagged) && series.tag_id == 0 {
            return Err(rejected(
                &state,
                &lang,
                "The tag that starts the series was deleted",
            ));
        }
        check_sender(&state, &lang, &series.addresser).await?;
    }
    let existing = body.existing.unwrap_or(false);
    let entered = store::set_active(&state.store.pg, id, active, existing).await?;
    let (did, done) = if active {
        ("Start", "Series started")
    } else {
        ("Pause", "Series paused")
    };
    audit
        .record(
            LogType::Task,
            &format!("{did} series :{} successfully", series.name),
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, done, &[]),
        Entered { entered },
    ))
}

#[derive(Debug, Deserialize)]
struct IdBody {
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
}

async fn delete(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<IdBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("id", body.id)?;
    let name = store::delete(&state.store.pg, id)
        .await?
        .ok_or_else(|| not_found(&state, &lang))?;
    audit
        .record(
            LogType::Task,
            &format!("Delete series :{name} successfully"),
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Series deleted", &[]),
        (),
    ))
}
