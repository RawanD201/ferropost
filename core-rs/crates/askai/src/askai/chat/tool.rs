//! The `http_request` tool: a model may look at web pages, which are fetched
//! from this server (public addresses only, see `fetch`).

use md5::{Digest, Md5};
use serde_json::{Value, json};

use super::store::folder;
use crate::askai::{fetch, page};
use crate::state::AppState;

pub(super) const TOOL: &str = "http_request";
const TOOL_PAGE_BYTES: usize = 2 * 1024 * 1024;
const TOOL_TEXT: usize = 20_000;

pub(super) fn definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": TOOL,
            "description": "Request and retrieve webpage content from a specified URL\n\t\tArgs:\n\t\t\turl: <string> url of the webpage to retrieve\n\t\tReturns:\n\t\t\tstring: json title and body of the webpage content.\n\t\t",
            "strict": true,
            "parameters": {
                "type": "object",
                "properties": {"url": {"type": "string", "description": "The URL of the webpage to retrieve"}},
                "required": ["url"],
                "additionalProperties": false,
            },
        },
    })
}

/// The URL a call asks for.
pub(super) fn url_in(arguments: &str) -> String {
    serde_json::from_str::<Value>(arguments)
        .ok()
        .and_then(|a| a["url"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// A page's text, or why there is none, as JSON (cached in the chat's
/// `temp/`).
pub(super) async fn http_request(state: &AppState, chat_id: &str, url: &str) -> String {
    let cache = folder(state, chat_id).ok().map(|dir| {
        dir.join("temp")
            .join(hex::encode(Md5::digest(url.as_bytes())))
    });
    if let Some(cache) = &cache
        && let Ok(cached) = std::fs::read_to_string(cache)
        && cached.len() > 100
    {
        return cached;
    }
    let page = match fetch::get(state, url, TOOL_PAGE_BYTES).await {
        Ok(page) => page::read_page(page.text(), page.url).await,
        Err(err) => Err(err),
    };
    let answer = match page {
        Ok(read) => json!({
            "url": read.url,
            "title": read.title,
            "description": read.description,
            "content": read.markdown.chars().take(TOOL_TEXT).collect::<String>(),
        })
        .to_string(),
        Err(err) => return json!({"url": url, "error": format!("{err:#}")}).to_string(),
    };
    if let Some(cache) = cache
        && let Some(dir) = cache.parent()
        // Not a removed chat's whole folder again.
        && (dir.is_dir() || std::fs::create_dir(dir).is_ok())
    {
        let _ = crate::fsio::write_atomic(&cache, answer.as_bytes(), 0o600);
    }
    answer
}
