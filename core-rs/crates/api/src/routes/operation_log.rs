//! `/api/operation_log/*`: `list`, `type_list`, `output/latest`.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::extract::State;
use axum::routing::get;
use ferropost_common::tail::newest_lines;
use ferropost_domain::audit::{LogEntry, LogType};
use ferropost_domain::clock;
use ferropost_domain::paging::{Page, PageRequest};
use ferropost_store::audit::LogFilter;
use serde::Deserialize;

use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/operation_log/list", get(list))
        .route("/api/operation_log/type_list", get(type_list))
        .route("/api/operation_log/output/latest", get(output_latest))
}

/// Lines shown of the core's output.
const OUTPUT_LINES: usize = 1000;

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
    #[serde(default, deserialize_with = "opt_string", rename = "type")]
    log_type: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    start_time: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    end_time: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Page<LogEntry>>, ApiError> {
    let page = validate::id("page", q.page)?;
    let page_size = validate::id("page_size", q.page_size)?;

    let start_time = q.start_time.filter(|t| *t > 0);
    let mut end_time = q.end_time.filter(|t| *t > 0);
    if start_time.is_some() && end_time.is_none() {
        end_time = Some(clock::now());
    }
    let filter = LogFilter {
        keyword: q.keyword,
        log_type: q.log_type.filter(|t| t != "all"),
        start_time,
        end_time,
    };

    let data = ferropost_store::audit::list(
        &state.store.pg,
        &filter,
        PageRequest::new(page.into(), page_size.into()),
    )
    .await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Get operation logs successfully", &[]),
        data,
    ))
}

/// Category keys and labels.
async fn type_list(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> ApiResponse<serde_json::Map<String, serde_json::Value>> {
    let types = LogType::ALL
        .iter()
        .map(|t| (t.key().to_owned(), t.as_str().into()))
        .collect();
    ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Get operation types successfully", &[]),
        types,
    )
}

/// The newest 1000 lines across all output logs.
async fn output_latest(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> Result<ApiResponse<String>, ApiError> {
    let files = log_files(&output_dir(&state));
    if files.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "No log files found",
            &[],
        )));
    }
    let lines = tokio::task::spawn_blocking(move || newest_lines(&files, OUTPUT_LINES))
        .await
        .map_err(|e| anyhow::anyhow!("read output logs: {e}"))?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        lines.join("\n"),
    ))
}

/// Where the core writes `YYYY-MM-DD.log`.
fn output_dir(state: &AppState) -> PathBuf {
    state.config.root.join("../logs/core/out")
}

/// `YYYY-MM-DD.log` files in `dir`, newest first.
fn log_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(clock::Day, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let date = clock::read_day(name.strip_suffix(".log")?)?;
            Some((date, e.path()))
        })
        .collect();
    files.sort_by_key(|(date, _)| std::cmp::Reverse(*date));
    files.into_iter().map(|(_, path)| path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_dated_logs_newest_first() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in [
            "2026-11-13.log",
            "2026-11-15.log",
            "2026-11-14.log",
            "notes.txt",
            "x.log",
        ] {
            std::fs::write(dir.path().join(name), "").expect("write");
        }
        let names: Vec<String> = log_files(dir.path())
            .iter()
            .map(|p| p.file_name().expect("name").to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            ["2026-11-15.log", "2026-11-14.log", "2026-11-13.log"]
        );
        assert!(log_files(&dir.path().join("missing")).is_empty());
    }
}
