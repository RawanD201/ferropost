//! `/api/contact/group/import` and `export`: contacts from files and pasted
//! lines, and files with contacts.

use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use ferropost_domain::audit::LogType;
use ferropost_domain::contacts::{ImportSource, ImportedContact, dedupe, parse_contacts};
use ferropost_store::contacts as store;
use serde::{Deserialize, Serialize};

use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{i64_list, opt_bool, opt_i64};
use crate::envelope::{ApiError, ApiResponse};
use crate::export::{self as files, Format};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/contact/group/import", post(import))
        .route("/api/contact/group/export", post(export))
}

pub(super) const FILE_TYPES: &[&str] = &["csv", "excel", "txt"];

/// What the operation log keeps of an import.
#[derive(Serialize)]
pub(super) struct ImportSummary<'a> {
    pub(super) group_ids: &'a [i32],
    pub(super) contacts: usize,
    pub(super) imported: u64,
}

/// Reads contacts, each address once: the first of several, or with
/// `keep_last` the last. Those marked subscribed get `active` when it is
/// given.
pub(super) async fn read_contacts(
    text: String,
    source: ImportSource,
    active: Option<i32>,
    keep_last: bool,
) -> anyhow::Result<Vec<ImportedContact>> {
    files::off_runtime(move || {
        let mut contacts = parse_contacts(&text, source);
        if let Some(active) = active {
            for contact in contacts.iter_mut().filter(|c| c.active == 1) {
                contact.active = active;
            }
        }
        Ok(dedupe(contacts, keep_last))
    })
    .await
}

#[derive(Debug, Deserialize)]
struct ImportBody {
    #[serde(default, deserialize_with = "i64_list")]
    group_ids: Vec<i64>,
    #[serde(default)]
    file_data: Option<String>,
    #[serde(default)]
    file_type: Option<String>,
    #[serde(default)]
    contacts: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    import_type: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    default_active: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    status: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    overwrite: Option<i64>,
}

#[derive(Serialize)]
struct Imported {
    imported_count: u64,
}

/// Imports a file (`import_type` 1) or pasted lines (2) into each group.
/// With `overwrite: 1`, existing addresses get the imported subscription
/// state and attributes; otherwise they are skipped.
async fn import(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<ImportBody>,
) -> Result<ApiResponse<Imported>, ApiError> {
    let group_ids = validate::id_list("group_ids", &body.group_ids)?;
    let import_type = validate::one_of("import_type", body.import_type, &[1, 2])?;
    let default_active =
        validate::optional_one_of("default_active", body.default_active, &[0, 1], 0)?;
    let status = validate::optional_one_of("status", body.status, &[0, 1], 0)?;
    let overwrite = validate::optional_one_of("overwrite", body.overwrite, &[0, 1], 0)? == 1;
    validate::optional_str_in("file_type", &body.file_type, FILE_TYPES)?;
    let pg = &state.store.pg;
    let tr = |msg: &str| state.i18n.tr(&lang, msg, &[]);

    let groups = ferropost_store::groups::names(pg, &group_ids).await?;
    if let Some(missing) = group_ids
        .iter()
        .find(|id| !groups.iter().any(|(g, _)| g == *id))
    {
        return Err(ApiError::NotFound(state.i18n.tr(
            &lang,
            "Group {} does not exist",
            &[missing],
        )));
    }

    let (text, source) = if import_type == 1 {
        (body.file_data, ImportSource::File)
    } else {
        (body.contacts, ImportSource::Paste)
    };
    let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
        return Err(ApiError::Rejected(tr(if import_type == 1 {
            "File content cannot be empty"
        } else {
            "Contacts content cannot be empty"
        })));
    };

    let default_active = Some(default_active as i32);
    let contacts = read_contacts(text, source, default_active, overwrite).await?;
    if contacts.is_empty() {
        return Err(ApiError::Rejected(tr("No valid contacts found")));
    }

    let mut tx = pg.begin().await.map_err(anyhow::Error::from)?;
    let mut imported = 0;
    for id in &group_ids {
        imported += if overwrite {
            store::upsert(&mut tx, *id, status as i32, &contacts, now()).await?
        } else {
            store::insert_new(&mut tx, *id, status as i32, &contacts, now()).await?
        };
    }
    tx.commit().await.map_err(anyhow::Error::from)?;

    let names: Vec<&str> = groups.iter().map(|(_, name)| name.as_str()).collect();
    let log = format!("Import contacts: {} successfully", names.join(", "));
    let summary = ImportSummary {
        group_ids: &group_ids,
        contacts: contacts.len(),
        imported,
    };
    audit.record_with(LogType::Contacts, &log, &summary).await;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Successfully imported {} contacts", &[&imported]),
        Imported {
            imported_count: imported,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct ExportBody {
    #[serde(default, deserialize_with = "i64_list")]
    group_ids: Vec<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    export_type: Option<i64>,
    #[serde(default)]
    format: Option<String>,
    /// Unsubscribed contacts are exported too unless this is `false`.
    #[serde(default, deserialize_with = "opt_bool")]
    include_unsubscribe: Option<bool>,
}

/// `export_type` 1: one file with every address across the groups;
/// 2: a ZIP with one file per group.
async fn export(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<ExportBody>,
) -> Result<Response, ApiError> {
    let group_ids = validate::id_list("group_ids", &body.group_ids)?;
    let merged = validate::one_of("export_type", body.export_type, &[1, 2])? == 1;
    let format = validate::str_one_of("format", &body.format, &["csv", "excel", "txt"])?;
    let format = Format::parse(format).ok_or_else(|| anyhow::anyhow!("validated above"))?;
    let include_inactive = body.include_unsubscribe.unwrap_or(true);
    let pg = &state.store.pg;
    let groups = ferropost_store::groups::names(pg, &group_ids).await?;

    let (name, bytes) = if merged {
        let rows = store::export_merged(pg, &group_ids, include_inactive).await?;
        (
            files::download_name(format.extension()),
            files::off_runtime(move || files::render(&rows, format)).await?,
        )
    } else {
        let mut entries = Vec::new();
        for (id, group) in &groups {
            let rows = store::export_group(pg, *id, include_inactive).await?;
            if !rows.is_empty() {
                let entry = files::entry_name(group, format.extension(), &entries);
                let content = files::off_runtime(move || files::render(&rows, format)).await?;
                entries.push((entry, content));
            }
        }
        if entries.is_empty() {
            return Err(ApiError::Rejected(state.i18n.tr(
                &lang,
                "No contacts to export",
                &[],
            )));
        }
        (
            files::download_name("zip"),
            files::off_runtime(move || files::zip(&entries)).await?,
        )
    };

    let names: Vec<&str> = groups.iter().map(|(_, n)| n.as_str()).collect();
    let log = format!(
        "Contacts Group exported successfully: {} ",
        names.join(", ")
    );
    audit.record(LogType::ContactsGroup, &log).await;
    Ok(files::download(&name, bytes))
}
