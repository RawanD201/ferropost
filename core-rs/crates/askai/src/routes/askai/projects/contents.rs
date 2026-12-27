//! What a brand has to show: texts, the pages of its site, and pictures.
//! Images are kept on this server, and an uploaded logo becomes the
//! project's logo.

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use ferropost_domain::askai::{ImageInfo, SitemapNode, is_item_id};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ProjectDomain, domain, failed, not_found, ok, required, text};
use crate::askai::media;
use crate::askai::projects::{self, now};
use crate::body::ApiBody;
use crate::de::opt_string;
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/askai/project/create_knowledge_base_file",
            post(create_knowledge),
        )
        .route(
            "/api/askai/project/modify_knowledge_base_file",
            post(modify_knowledge),
        )
        .route(
            "/api/askai/project/remove_knowledge_base_file",
            post(remove_knowledge),
        )
        .route("/api/askai/project/get_sitemap", post(get_sitemap))
        .route(
            "/api/askai/project/add_sitemap_node",
            post(add_sitemap_node),
        )
        .route(
            "/api/askai/project/remove_sitemap_node",
            post(remove_sitemap_node),
        )
        .route("/api/askai/project/upload_image", post(upload_image))
        .route("/api/askai/project/remove_image", post(remove_image))
        .route("/api/askai/project/get_images", post(get_images))
}

#[derive(Debug, Default, Deserialize)]
struct KnowledgeBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    kid: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    content: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct PageBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    uri_path: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ImageBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    alt_text: Option<String>,
    #[serde(default)]
    image_tag: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ImageId {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    image_id: Option<String>,
}

fn id(value: &Option<String>, message: &str) -> Result<String, ApiError> {
    let id = value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| ApiError::Validation(message.to_owned()))?;
    if !is_item_id(id) {
        return Err(ApiError::Validation("invalid id".to_owned()));
    }
    Ok(id.to_owned())
}

async fn create_knowledge(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<KnowledgeBody>,
) -> Result<ApiResponse<Value>, ApiError> {
    let domain = domain(&body.domain)?;
    let title = required("title", "title is required", body.title.as_deref(), 200)?;
    let content = required(
        "content",
        "content is required",
        body.content.as_deref(),
        1_000_000,
    )?;
    let kid = projects::save_knowledge(&state, &domain, None, &title, &content)
        .await
        .map_err(failed)?;
    Ok(ok(
        &state,
        &lang,
        "Knowledge base file created successfully",
        json!({"kid": kid}),
    ))
}

async fn modify_knowledge(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<KnowledgeBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let kid = id(&body.kid, "knowledge base file id is required")?;
    let title = required("title", "title is required", body.title.as_deref(), 200)?;
    let content = required(
        "content",
        "content is required",
        body.content.as_deref(),
        1_000_000,
    )?;
    if !projects::modify_knowledge(&state, &domain, &kid, &title, &content)
        .await
        .map_err(failed)?
    {
        return Err(not_found(&state, &lang, "knowledge base file not found"));
    }
    Ok(ok(
        &state,
        &lang,
        "Knowledge base file modified successfully",
        (),
    ))
}

async fn remove_knowledge(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<KnowledgeBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let kid = id(&body.kid, "knowledge base file id is required")?;
    if !projects::remove_knowledge(&state, &domain, &kid)
        .await
        .map_err(failed)?
    {
        return Err(not_found(&state, &lang, "knowledge base file not found"));
    }
    Ok(ok(
        &state,
        &lang,
        "Knowledge base file removed successfully",
        (),
    ))
}

async fn get_sitemap(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectDomain>,
) -> Result<ApiResponse<Vec<SitemapNode>>, ApiError> {
    let domain = domain(&body.domain)?;
    let map = projects::sitemap(&state, &domain).map_err(failed)?;
    Ok(ok(&state, &lang, "Sitemap retrieved successfully", map))
}

async fn add_sitemap_node(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<PageBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let title = required("title", "title is required", body.title.as_deref(), 200)?;
    let path = required(
        "uri_path",
        "uri path is required",
        body.uri_path.as_deref(),
        2000,
    )?;
    projects::update(
        &state,
        &domain,
        projects::SITEMAP,
        |map: &mut Vec<SitemapNode>| match map.iter_mut().find(|n| n.uri_path == path) {
            Some(node) => {
                node.title = title;
                node.update_time = now();
            }
            None => map.push(SitemapNode {
                title,
                uri_path: path,
                update_time: now(),
            }),
        },
    )
    .await
    .map_err(failed)?;
    Ok(ok(&state, &lang, "Sitemap node added successfully", ()))
}

async fn remove_sitemap_node(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<PageBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let path = required(
        "uri_path",
        "uri path is required",
        body.uri_path.as_deref(),
        2000,
    )?;
    projects::update(
        &state,
        &domain,
        projects::SITEMAP,
        |map: &mut Vec<SitemapNode>| {
            map.retain(|n| n.uri_path != path);
        },
    )
    .await
    .map_err(failed)?;
    Ok(ok(&state, &lang, "Sitemap node removed successfully", ()))
}

async fn upload_image(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ImageBody>,
) -> Result<ApiResponse<Value>, ApiError> {
    let domain = domain(&body.domain)?;
    let image = body
        .image
        .as_deref()
        .filter(|i| !i.trim().is_empty())
        .ok_or_else(|| ApiError::Validation("image is required".to_owned()))?;
    let filename = required(
        "filename",
        "filename is required",
        body.filename.as_deref(),
        255,
    )?;
    let alt = required(
        "alt_text",
        "alt text is required",
        body.alt_text.as_deref(),
        500,
    )?;
    let tag = text("image_tag", body.image_tag.as_deref(), 100)?
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "image".to_owned());
    let bytes = media::decode(image).map_err(|e| ApiError::Validation(format!("{e:#}")))?;
    let stored = media::store(&state, &bytes)
        .await
        .map_err(|e| ApiError::Validation(format!("{e:#}")))?;
    let info = ImageInfo {
        image_id: stored.id.clone(),
        image_url: stored.url.clone(),
        filename,
        alt_text: alt,
        image_tag: tag.clone(),
        update_time: now(),
        size: String::new(),
    };
    projects::update(
        &state,
        &domain,
        projects::IMAGES,
        |list: &mut Vec<ImageInfo>| {
            list.push(info);
        },
    )
    .await
    .map_err(failed)?;
    // An uploaded logo is the project's logo.
    let url = stored.url.clone();
    projects::edit_project(&state, &domain, |p| match tag.as_str() {
        "primary logo" => p.primary_logo = url,
        "secondary logo" => p.secondary_logo = url,
        "favicon" => p.favicon = url,
        _ => {}
    })
    .await
    .map_err(failed)?;
    Ok(ok(
        &state,
        &lang,
        "Image uploaded successfully",
        json!({"url": stored.url}),
    ))
}

async fn remove_image(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ImageId>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let image_id = id(&body.image_id, "image id is required")?;
    let removed = projects::update(
        &state,
        &domain,
        projects::IMAGES,
        |list: &mut Vec<ImageInfo>| {
            let position = list.iter().position(|i| i.image_id == image_id)?;
            Some(list.remove(position))
        },
    )
    .await
    .map_err(failed)?;
    let image = removed.ok_or_else(|| not_found(&state, &lang, "image not found"))?;
    media::remove(&state, &image).await;
    Ok(ok(&state, &lang, "Image removed successfully", ()))
}

async fn get_images(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectDomain>,
) -> Result<ApiResponse<Vec<ImageInfo>>, ApiError> {
    let domain = domain(&body.domain)?;
    let images = projects::images(&state, &domain).map_err(failed)?;
    Ok(ok(&state, &lang, "Images retrieved successfully", images))
}
