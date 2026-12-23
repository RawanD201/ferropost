//! Campaign statistics: `overview`, `send_count` and `stat_chart` of
//! `/api/batch_mail/task/`, and `/api/batch_mail/tracking/*`.

use anyhow::Context;
use axum::Router;
use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use chrono::TimeZone;
use ferropost_domain::overview::rate;
use ferropost_domain::paging::{Page, PageRequest};
use ferropost_store::campaigns::{self as store, LogFilter};
use serde::{Deserialize, Serialize};

use super::campaigns::{int_field, load};
use super::overview;
use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/batch_mail/task/overview", get(overview))
        .route("/api/batch_mail/task/send_count", get(send_count))
        .route("/api/batch_mail/task/stat_chart", get(stat_chart))
        .route("/api/batch_mail/tracking/logs", get(logs))
        .route("/api/batch_mail/tracking/mail_provider", get(mail_provider))
        .route("/api/batch_mail/tracking/recipients", get(recipients))
        .route(
            "/api/batch_mail/tracking/export_recipients",
            get(export_recipients),
        )
}

#[derive(Debug, Deserialize)]
struct RangeQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    start_time: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    end_time: Option<i64>,
}

#[derive(Serialize)]
struct Summary {
    sends: i64,
    delivered: i64,
    bounced: i64,
    opened: i64,
    clicked: i64,
    delivery_rate: f64,
    bounce_rate: f64,
    open_rate: f64,
    click_rate: f64,
}

/// Sending totals over all mail in a window, or over all time when no times
/// are given.
async fn overview(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<RangeQuery>,
) -> Result<ApiResponse<Summary>, ApiError> {
    let start = q.start_time.unwrap_or(0);
    let mut end = q.end_time.unwrap_or(0);
    if start > 0 && end < 0 {
        end = chrono::Utc::now().timestamp();
    }
    let (sends, delivered, bounced, opened, clicked) =
        store::sending_summary(&state.store.pg, start, end).await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Summary {
            sends,
            delivered,
            bounced,
            opened,
            clicked,
            delivery_rate: rate(delivered, sends),
            bounce_rate: rate(bounced, sends),
            open_rate: rate(opened, sends),
            click_rate: rate(clicked, sends),
        },
    ))
}

#[derive(Debug, Deserialize)]
struct SendCountQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    task_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    start_time: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    end_time: Option<i64>,
}

#[derive(Serialize)]
struct MinuteCount {
    minute: i64,
    send_count: i64,
    start_time: i64,
    end_time: i64,
}

#[derive(Serialize)]
struct SendCount {
    task_id: i32,
    start_time: i64,
    end_time: i64,
    total_sent: i64,
    max_per_minute: i64,
    avg_per_minute: f64,
    minute_details: Vec<MinuteCount>,
}

async fn send_count(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<SendCountQuery>,
) -> Result<ApiResponse<SendCount>, ApiError> {
    let id = match q.task_id {
        Some(id) if id > 0 => int_field("task_id", id)?,
        _ => {
            return Err(ApiError::Rejected(state.i18n.tr(
                &lang,
                "Invalid task ID",
                &[],
            )));
        }
    };
    load(&state, &lang, id).await?;
    let now = chrono::Utc::now().timestamp();
    let start = q.start_time.filter(|t| *t > 0).unwrap_or(now - 86_400);
    let end = q.end_time.filter(|t| *t > 0).unwrap_or(now);
    let minutes = store::sends_per_minute(&state.store.pg, id, start, end).await?;
    let total: i64 = minutes.iter().map(|(_, n)| n).sum();
    let max = minutes.iter().map(|(_, n)| *n).max().unwrap_or(0);
    let avg = if minutes.is_empty() {
        0.0
    } else {
        total as f64 / minutes.len() as f64
    };
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Get task send count successfully", &[]),
        SendCount {
            task_id: id,
            start_time: start,
            end_time: end,
            total_sent: total,
            max_per_minute: max,
            avg_per_minute: avg,
            minute_details: minutes
                .into_iter()
                .map(|(minute, send_count)| MinuteCount {
                    minute,
                    send_count,
                    start_time: minute,
                    end_time: minute + 60,
                })
                .collect(),
        },
    ))
}

#[derive(Debug, Deserialize)]
struct StatQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    task_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    start_time: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    end_time: Option<i64>,
}

/// The dashboard (`/api/overview`) for one campaign.
async fn stat_chart(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<StatQuery>,
) -> Result<ApiResponse<overview::Overview>, ApiError> {
    let id = validate::id("task_id", q.task_id)?;
    let scope = overview::scope(overview::OverviewQuery {
        campaign_id: Some(id.into()),
        domain: q.domain,
        start_time: q.start_time,
        end_time: q.end_time,
    })?;
    load(&state, &lang, id).await?;
    let data = overview::build(&state, &scope).await?;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Task statistics retrieved successfully", &[]),
        data,
    ))
}

#[derive(Debug, Deserialize)]
struct LogsQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    task_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    status: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
}

/// Delivery attempts of a campaign's mail: `status` 1 delivered, 0 (the
/// default) bounced, anything else all.
async fn logs(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<LogsQuery>,
) -> Result<ApiResponse<Page<store::DeliveryLog>>, ApiError> {
    let id = validate::id("task_id", q.task_id)?;
    let task = load(&state, &lang, id).await?;
    let now = chrono::Utc::now().timestamp();
    let start = if task.start_time > 0 {
        i64::from(task.start_time)
    } else {
        now - 86_400
    };
    let page = q.page.filter(|p| *p > 0).unwrap_or(1);
    let page_size = q.page_size.filter(|p| *p > 0).unwrap_or(20).min(1000);
    let (total, list) = store::delivery_log(
        &state.store.pg,
        &LogFilter {
            task_id: id,
            outcome: q.status.unwrap_or(0),
            domain: q.domain.as_deref(),
            start,
            end: now,
        },
        page,
        page_size,
    )
    .await?;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Task mail logs retrieved successfully", &[]),
        Page { total, list },
    ))
}

#[derive(Debug, Deserialize)]
struct RecipientsQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    task_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    result: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
}

impl RecipientsQuery {
    /// The result to filter by; all recipients when none is given.
    fn result(&self) -> Result<&str, ApiError> {
        match self.result.as_deref().map(str::trim) {
            None | Some("") => Ok("all"),
            Some(_) => validate::str_one_of("result", &self.result, store::RESULT_FILTERS),
        }
    }

    fn keyword(&self) -> &str {
        self.keyword.as_deref().unwrap_or_default().trim()
    }
}

/// Who a campaign went to, and who received, opened and clicked it.
async fn recipients(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<RecipientsQuery>,
) -> Result<ApiResponse<Page<store::RecipientResult>>, ApiError> {
    let id = validate::id("task_id", q.task_id)?;
    load(&state, &lang, id).await?;
    let page = PageRequest::new(
        q.page.filter(|p| *p > 0).unwrap_or(1),
        q.page_size.filter(|p| *p > 0).unwrap_or(20).min(1000),
    );
    let (total, list) =
        store::recipient_results(&state.store.pg, id, q.result()?, q.keyword(), page).await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Page { total, list },
    ))
}

/// The same list as a CSV file, all pages. Contacts can be imported from it.
async fn export_recipients(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<RecipientsQuery>,
) -> Result<Response, ApiError> {
    let id = validate::id("task_id", q.task_id)?;
    load(&state, &lang, id).await?;
    let result = q.result()?;
    let all = PageRequest {
        limit: i64::MAX,
        offset: 0,
    };
    let (_, rows) = store::recipient_results(&state.store.pg, id, result, q.keyword(), all).await?;
    let name = format!("campaign_{id}_{result}.csv");
    // A million rows keep a processor busy for a while.
    let csv = tokio::task::spawn_blocking(move || recipients_csv(&rows))
        .await
        .map_err(anyhow::Error::from)??;
    Ok((
        [
            (CONTENT_TYPE, "application/octet-stream".to_owned()),
            (CONTENT_DISPOSITION, format!("attachment; filename={name}")),
        ],
        csv,
    )
        .into_response())
}

/// `YYYY-MM-DD HH:MM:SS` in the server's time zone, empty for 0.
fn written_time(at: i64) -> String {
    match chrono::Local.timestamp_opt(at, 0).single() {
        Some(t) if at > 0 => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        _ => String::new(),
    }
}

fn recipients_csv(rows: &[store::RecipientResult]) -> anyhow::Result<Vec<u8>> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record([
        "email", "result", "sent", "opened", "opens", "clicked", "clicks", "reason",
    ])?;
    for row in rows {
        // The reason comes from someone else's server; a spreadsheet would
        // run one that looks like a formula.
        let reason = if row.reason.starts_with(['=', '+', '-', '@', '\t', '\r']) {
            format!("'{}", row.reason)
        } else {
            row.reason.clone()
        };
        writer.write_record([
            row.recipient.clone(),
            row.status.clone(),
            written_time(row.sent_time),
            written_time(row.opened_time),
            row.opens.to_string(),
            written_time(row.clicked_time),
            row.clicks.to_string(),
            reason,
        ])?;
    }
    writer.into_inner().context("finish csv")
}

#[derive(Debug, Deserialize)]
struct ProviderQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    task_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    status: Option<i64>,
}

#[derive(Serialize)]
struct DomainCount {
    domain: String,
    count: i64,
}

async fn mail_provider(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ProviderQuery>,
) -> Result<ApiResponse<Vec<DomainCount>>, ApiError> {
    let id = validate::id("task_id", q.task_id)?;
    load(&state, &lang, id).await?;
    let rows = store::deliveries_by_domain(&state.store.pg, id, q.status.unwrap_or(0)).await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        rows.into_iter()
            .map(|(domain, count)| DomainCount { domain, count })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_recipients() {
        let row = |recipient: &str, reason: &str| store::RecipientResult {
            recipient: recipient.into(),
            status: "bounced".into(),
            sent_time: 0,
            reason: reason.into(),
            opens: 0,
            opened_time: 0,
            clicks: 0,
            clicked_time: 0,
        };
        let csv = recipients_csv(&[row("a@x.com", "550 no, \"never\""), row("b@x.com", "=1+1")])
            .expect("csv");
        assert_eq!(
            String::from_utf8(csv).expect("utf8"),
            "email,result,sent,opened,opens,clicked,clicks,reason\n\
             a@x.com,bounced,,,0,,0,\"550 no, \"\"never\"\"\"\n\
             b@x.com,bounced,,,0,,0,'=1+1\n"
        );
    }
}
