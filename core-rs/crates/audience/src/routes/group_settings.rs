//! `/api/contact/group/info`, `update` and `update_unsubscribe`: a group's
//! name and what people see who subscribe to it or leave it.

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::groups::GroupListItem;
use ferropost_store::Write;
use ferropost_store::groups::GroupChanges;
use serde::{Deserialize, Serialize};

use super::contact_groups::NAME_MAX;
use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_i64};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/contact/group/info", get(info))
        .route("/api/contact/group/update", post(update))
        .route(
            "/api/contact/group/update_unsubscribe",
            post(update_unsubscribe),
        )
}

#[derive(Debug, Deserialize, Serialize)]
struct UpdateBody {
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    double_optin: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    public_form: Option<i64>,
    #[serde(default)]
    welcome_mail_html: Option<String>,
    #[serde(default)]
    welcome_mail_drag: Option<String>,
    #[serde(default)]
    confirm_mail_html: Option<String>,
    #[serde(default)]
    confirm_mail_drag: Option<String>,
    #[serde(default)]
    success_url: Option<String>,
    #[serde(default)]
    confirm_url: Option<String>,
    #[serde(default)]
    already_url: Option<String>,
    #[serde(default)]
    welcome_subject: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    send_welcome_email: Option<i64>,
    #[serde(default)]
    confirm_subject: Option<String>,
}

/// Non-empty strings are applied. Flags left out of the request keep their
/// value.
async fn update(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<UpdateBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("group_id", body.group_id)?;
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if let Some(name) = name {
        validate::max_len("name", name, NAME_MAX)?;
    }
    let mut changes = GroupChanges::default();
    if let Some(name) = name {
        changes.text.push(("name", name));
    }
    for (column, value) in [
        ("description", &body.description),
        ("welcome_mail_html", &body.welcome_mail_html),
        ("welcome_mail_drag", &body.welcome_mail_drag),
        ("confirm_mail_html", &body.confirm_mail_html),
        ("confirm_mail_drag", &body.confirm_mail_drag),
        ("success_url", &body.success_url),
        ("confirm_url", &body.confirm_url),
        ("already_url", &body.already_url),
        ("welcome_subject", &body.welcome_subject),
        ("confirm_subject", &body.confirm_subject),
    ] {
        if let Some(value) = value.as_deref()
            && (!value.is_empty() || clearable(column))
        {
            changes.text.push((column, value));
        }
    }
    for (column, value) in [
        ("double_optin", body.double_optin),
        ("public_form", body.public_form),
        ("send_welcome_email", body.send_welcome_email),
    ] {
        if value.is_some() {
            let flag = validate::one_of(column, value, &[0, 1])?;
            changes.flags.push((column, flag as i16));
        }
    }

    let old_name = apply_group_changes(&state, &lang, id, &changes).await?;
    let log = match name {
        Some(name) => format!("Updated group: {name} successfully"),
        None => format!("Update the subscription link Settings for group: {old_name} "),
    };
    audit.record_with(LogType::ContactsGroup, &log, &body).await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Group updated successfully", &[]),
        (),
    ))
}

#[derive(Debug, Deserialize, Serialize)]
struct UnsubscribeBody {
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
    #[serde(default)]
    unsubscribe_mail_html: Option<String>,
    #[serde(default)]
    unsubscribe_mail_drag: Option<String>,
    #[serde(default)]
    unsubscribe_subject: Option<String>,
    #[serde(default)]
    unsubscribe_redirect_url: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    send_unsubscribe_email: Option<i64>,
}

async fn update_unsubscribe(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<UnsubscribeBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("group_id", body.group_id)?;
    let mut changes = GroupChanges::default();
    for (column, value) in [
        ("unsubscribe_mail_html", &body.unsubscribe_mail_html),
        ("unsubscribe_mail_drag", &body.unsubscribe_mail_drag),
        ("unsubscribe_subject", &body.unsubscribe_subject),
        ("unsubscribe_redirect_url", &body.unsubscribe_redirect_url),
    ] {
        if let Some(value) = value.as_deref()
            && (!value.is_empty() || clearable(column))
        {
            changes.text.push((column, value));
        }
    }
    if body.send_unsubscribe_email.is_some() {
        let flag = validate::one_of(
            "send_unsubscribe_email",
            body.send_unsubscribe_email,
            &[0, 1],
        )?;
        changes.flags.push(("send_unsubscribe_email", flag as i16));
    }

    let name = apply_group_changes(&state, &lang, id, &changes).await?;
    let log = format!("Update the Unsubscribe Settings for group: {name} ");
    audit.record_with(LogType::ContactsGroup, &log, &body).await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Group updated successfully", &[]),
        (),
    ))
}

/// Links and subjects have a default to go back to when they are emptied; an
/// empty name or mail is not taken.
fn clearable(column: &str) -> bool {
    column.ends_with("_url") || column.ends_with("_subject") || column == "description"
}

/// Shared tail of both update endpoints. Returns the group's name before
/// the update. A missing group is a 404.
async fn apply_group_changes(
    state: &AppState,
    lang: &str,
    id: i32,
    changes: &GroupChanges<'_>,
) -> Result<String, ApiError> {
    let tr = |msg: &str| state.i18n.tr(lang, msg, &[]);
    if changes.is_empty() {
        return Err(ApiError::Rejected(tr("No fields to update")));
    }
    let pg = &state.store.pg;
    let old_name = ferropost_store::groups::name(pg, id)
        .await?
        .ok_or_else(|| ApiError::NotFound(tr("Group not found")))?;
    match ferropost_store::groups::update(pg, id, changes, now()).await? {
        Write::Done => Ok(old_name),
        Write::NotFound => Err(ApiError::NotFound(tr("Group not found"))),
        Write::Duplicate => Err(ApiError::Conflict(tr("The group name already exists"))),
    }
}

#[derive(Debug, Deserialize)]
struct InfoQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
}

/// A group with its subscription settings, filling unset ones with the
/// defaults the subscribe flow uses (the console shows them as such).
async fn info(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<InfoQuery>,
) -> Result<ApiResponse<GroupListItem>, ApiError> {
    use crate::templates::{
        Kind, default_mail, default_subject, is_default_mail, is_default_subject,
        subscribe_form_code,
    };
    let id = validate::id("group_id", q.group_id)?;
    let pg = &state.store.pg;
    ferropost_store::groups::backfill_tokens(pg).await?;
    let mut g = ferropost_store::groups::get(pg, id)
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(&lang, "Group not found", &[])))?;
    let host = crate::base_url::global(&state).await;

    let fill = |value: &mut String, default: String| {
        if value.is_empty() {
            *value = default;
        }
    };
    if is_default_mail(&state, Kind::Welcome, &g.welcome_mail_html) {
        (g.welcome_mail_html, g.welcome_mail_drag) = default_mail(&state, Kind::Welcome, &lang);
    }
    if is_default_mail(&state, Kind::Confirm, &g.confirm_mail_html) {
        (g.confirm_mail_html, g.confirm_mail_drag) = default_mail(&state, Kind::Confirm, &lang);
    }
    if is_default_mail(&state, Kind::Unsubscribe, &g.unsubscribe_mail_html) {
        (g.unsubscribe_mail_html, g.unsubscribe_mail_drag) =
            default_mail(&state, Kind::Unsubscribe, &lang);
    }
    fill(&mut g.success_url, format!("{host}/subscribe_success.html"));
    fill(&mut g.confirm_url, format!("{host}/subscribe_confirm.html"));
    fill(
        &mut g.already_url,
        format!("{host}/already_subscribed.html"),
    );
    fill(
        &mut g.unsubscribe_redirect_url,
        format!("{host}/unsubscribe_success.html"),
    );
    fill(
        &mut g.subscribe_form,
        subscribe_form_code(&state, &host, &g.token, &lang),
    );
    for (kind, subject) in [
        (Kind::Welcome, &mut g.welcome_subject),
        (Kind::Confirm, &mut g.confirm_subject),
        (Kind::Unsubscribe, &mut g.unsubscribe_subject),
    ] {
        if is_default_subject(&state, kind, subject) {
            *subject = default_subject(&state, kind, &lang);
        }
    }

    let domain = ferropost_store::subscriptions::default_sender_domain(pg)
        .await?
        .unwrap_or_default();
    let subscribe_link = format!("{host}/subscribe_form.html?token={}", g.token);
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Group info retrieved successfully", &[]),
        GroupListItem {
            group: g,
            total_count: 0,
            active_count: 0,
            unsubscribe_count: 0,
            subscribe_link,
            sender: format!("noreply@{domain}"),
        },
    ))
}
