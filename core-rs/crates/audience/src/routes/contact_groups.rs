//! `/api/contact/group/*`: groups of contacts. Their subscription settings
//! are in `group_settings`, reading and writing files in `contact_files`.

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::contacts::ImportSource;
use ferropost_domain::groups::{GroupBrief, GroupListItem, TagLogic};
use ferropost_domain::paging::{Page, PageRequest};
use serde::{Deserialize, Serialize};

use super::contact_files::{FILE_TYPES, ImportSummary, read_contacts};
use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, i64_list, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/contact/group/create", post(create))
        .route("/api/contact/group/delete", post(delete))
        .route("/api/contact/group/list", get(list))
        .route("/api/contact/group/all", get(all))
        .route(
            "/api/contact/group/tag_contact_count",
            post(tag_contact_count),
        )
}

pub(super) const NAME_MAX: usize = 255;

#[derive(Serialize)]
struct GroupId {
    group_id: i32,
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateBody {
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    /// Not kept in the operation-log snapshot: it can be megabytes.
    #[serde(default, skip_serializing)]
    file_data: Option<String>,
    #[serde(default)]
    file_type: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    create_type: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    double_optin: Option<i64>,
    /// Of the imported contacts: 1 confirmed, 0 not (campaigns skip them).
    #[serde(default, deserialize_with = "opt_i64")]
    status: Option<i64>,
}

/// The group a file goes into, with its name.
async fn existing(
    state: &AppState,
    lang: &str,
    group_id: Option<i64>,
) -> Result<(i32, String), ApiError> {
    let id = validate::optional_id("group_id", group_id)?.ok_or_else(|| {
        ApiError::Rejected(state.i18n.tr(
            lang,
            "Group ID is required for importing to existing group",
            &[],
        ))
    })?;
    let name = ferropost_store::groups::name(&state.store.pg, id)
        .await?
        .ok_or_else(|| {
            ApiError::NotFound(state.i18n.tr(lang, "Group {} does not exist", &[&id]))
        })?;
    Ok((id, name))
}

/// `create_type` 1: create a group; 2: create a group and import a file;
/// 3: import a file into an existing group. Creating and importing happen
/// in one transaction, so a failed import leaves no empty group behind.
async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(mut body): ApiBody<CreateBody>,
) -> Result<ApiResponse<GroupId>, ApiError> {
    let create_type = validate::one_of("create_type", body.create_type, &[1, 2, 3])?;
    let double_optin = validate::optional_one_of("double_optin", body.double_optin, &[0, 1], 0)?;
    let status = validate::optional_one_of("status", body.status, &[0, 1], 1)?;
    validate::optional_str_in("file_type", &body.file_type, FILE_TYPES)?;
    let file = body
        .file_data
        .take()
        .filter(|text| create_type != 1 && !text.trim().is_empty());
    let pg = &state.store.pg;
    let tr = |msg: &str| state.i18n.tr(&lang, msg, &[]);
    // Before the transaction, which would stay open meanwhile.
    let contacts = match file {
        Some(text) => Some(read_contacts(text, ImportSource::File, None, false).await?),
        None => None,
    };

    let mut tx = pg.begin().await.map_err(anyhow::Error::from)?;
    let (group_id, group_name) = if create_type == 3 {
        existing(&state, &lang, body.group_id).await?
    } else {
        let name = validate::required("name", &body.name)?;
        validate::max_len("name", name, NAME_MAX)?;
        let description = body.description.as_deref().unwrap_or_default();
        let id =
            ferropost_store::groups::create(&mut tx, name, description, double_optin as i16, now())
                .await?
                .ok_or_else(|| ApiError::Conflict(tr("The group name already exists")))?;
        (id, name.to_owned())
    };

    if create_type == 1 || (create_type == 2 && contacts.is_none()) {
        tx.commit().await.map_err(anyhow::Error::from)?;
        let log = format!("Created group :{group_name} successfully");
        audit.record(LogType::ContactsGroup, &log).await;
        return Ok(ApiResponse::ok(
            tr("Group created successfully"),
            GroupId { group_id },
        ));
    }
    let Some(contacts) = contacts else {
        return Err(ApiError::Rejected(tr("File content cannot be empty")));
    };
    if contacts.is_empty() {
        return Err(ApiError::Rejected(tr("No valid contacts found in file")));
    }
    // Duplicates are skipped, so a file can be imported into an existing
    // group again.
    let imported =
        ferropost_store::contacts::insert_new(&mut tx, group_id, status as i32, &contacts, now())
            .await?;
    tx.commit().await.map_err(anyhow::Error::from)?;

    let (log, msg) = if create_type == 2 {
        (
            format!("Created group :{group_name} successfully"),
            "Group created and contacts imported successfully",
        )
    } else {
        (
            format!("Imported contacts into group :{group_name} successfully"),
            "Contacts imported to existing group successfully",
        )
    };
    let summary = ImportSummary {
        group_ids: &[group_id],
        contacts: contacts.len(),
        imported,
    };
    audit
        .record_with(LogType::ContactsGroup, &log, &summary)
        .await;
    Ok(ApiResponse::ok(tr(msg), GroupId { group_id }))
}

#[derive(Debug, Deserialize)]
struct GroupIdsBody {
    #[serde(default, deserialize_with = "i64_list")]
    group_ids: Vec<i64>,
}

#[derive(Serialize)]
struct DeleteResult {
    success_count: u32,
    failed_count: u32,
}

#[derive(Serialize)]
struct DeleteSnapshot<'a> {
    group_ids: &'a [i32],
    deleted: &'a [String],
}

async fn delete(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<GroupIdsBody>,
) -> Result<ApiResponse<DeleteResult>, ApiError> {
    let group_ids = validate::id_list("group_ids", &body.group_ids)?;
    let mut deleted = Vec::new();
    let mut failed_count = 0;
    for id in &group_ids {
        match ferropost_store::groups::delete(&state.store.pg, *id).await {
            Ok(Some(name)) => deleted.push(name),
            Ok(None) => failed_count += 1,
            Err(err) => {
                tracing::error!(group = id, error = %format!("{err:#}"), "delete group");
                failed_count += 1;
            }
        }
    }

    let log = format!("Deleted group successfully: {}", deleted.join(", "));
    let snapshot = DeleteSnapshot {
        group_ids: &group_ids,
        deleted: &deleted,
    };
    audit
        .record_with(LogType::ContactsGroup, &log, &snapshot)
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Groups deleted successfully", &[]),
        DeleteResult {
            success_count: u32::try_from(deleted.len()).unwrap_or(u32::MAX),
            failed_count,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Page<GroupListItem>>, ApiError> {
    let page = validate::id("page", q.page)?;
    let page_size = validate::id("page_size", q.page_size)?;
    let pg = &state.store.pg;
    ferropost_store::groups::backfill_tokens(pg).await?;
    let keyword = q
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty());
    let data =
        ferropost_store::groups::list(pg, keyword, PageRequest::new(page.into(), page_size.into()))
            .await?;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Group list retrieved successfully", &[]),
        data,
    ))
}

#[derive(Debug, Deserialize)]
struct AllQuery {
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
}

#[derive(Serialize)]
struct GroupList {
    list: Vec<GroupBrief>,
}

async fn all(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<AllQuery>,
) -> Result<ApiResponse<GroupList>, ApiError> {
    let list = ferropost_store::groups::all(&state.store.pg, q.keyword.as_deref()).await?;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Get all contact groups successfully", &[]),
        GroupList { list },
    ))
}

#[derive(Serialize)]
struct Total {
    total: i64,
}

#[derive(Debug, Deserialize)]
struct TagCountBody {
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
    #[serde(default, deserialize_with = "i64_list")]
    tag_ids: Vec<i64>,
    #[serde(default)]
    tag_logic: Option<String>,
}

/// Recipients of a group for a tag filter. Without tags this counts every
/// subscribed address; with tags only confirmed ones count.
async fn tag_contact_count(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<TagCountBody>,
) -> Result<ApiResponse<Total>, ApiError> {
    let group_id = validate::id("group_id", body.group_id)?;
    let logic = validate::str_one_of("tag_logic", &body.tag_logic, &["AND", "OR", "NOT"])?;
    let logic = TagLogic::parse(logic).ok_or_else(|| anyhow::anyhow!("validated above"))?;
    let pg = &state.store.pg;

    let total = if body.tag_ids.is_empty() {
        ferropost_store::groups::active_contact_count(pg, &[group_id]).await?
    } else {
        let tag_ids = validate::id_list("tag_ids", &body.tag_ids)?;
        ferropost_store::groups::tag_contact_count(pg, group_id, &tag_ids, logic).await?
    };
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Successfully retrieved contact count", &[]),
        Total { total },
    ))
}
