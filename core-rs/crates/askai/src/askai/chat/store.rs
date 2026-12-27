//! A chat's files in `conf/chat/<id>/`, in the format older installs use,
//! so their chats stay readable. Chat ids are checked before they become
//! folder names (an id like `../` would reach, and removing the chat delete,
//! any folder).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use ferropost_domain::askai::{
    ChatInfo, ChatMessage, ChatUsage, TempChat, extract_html, is_item_id,
};

use crate::askai::files::{read, read_for_edit, write};
use crate::askai::openai::ChatModel;
use crate::askai::projects::now;
use crate::state::AppState;

static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A chat's folder.
pub fn folder(state: &AppState, chat_id: &str) -> Result<PathBuf> {
    if !is_item_id(chat_id) {
        bail!("invalid chat id");
    }
    Ok(state.config.chats_dir().join(chat_id))
}

pub fn temp(state: &AppState, chat_id: &str) -> Option<TempChat> {
    read(&folder(state, chat_id).ok()?.join("config.json"))
}

fn stored_info(state: &AppState, chat_id: &str) -> Option<ChatInfo> {
    read(&folder(state, chat_id).ok()?.join("info.json"))
}

pub fn messages(state: &AppState, chat_id: &str) -> Vec<ChatMessage> {
    folder(state, chat_id)
        .ok()
        .and_then(|dir| read(&dir.join("message.json")))
        .unwrap_or_default()
}

/// A chat with its messages.
pub fn info(state: &AppState, chat_id: &str) -> Option<ChatInfo> {
    let mut info = stored_info(state, chat_id)?;
    info.messages = messages(state, chat_id);
    Some(info)
}

/// A new chat. Returns its id.
pub async fn create(state: &AppState, domain: &str, add_type: i64, title: &str) -> Result<String> {
    let id = uuid::Uuid::now_v7().to_string();
    let dir = folder(state, &id)?;
    let at = now();
    let _writes = WRITES.lock().await;
    write(
        &dir.join("config.json"),
        &TempChat {
            chat_id: id.clone(),
            domain: domain.to_owned(),
            add_type,
            temp_name: title.to_owned(),
            create_time: at,
            update_time: at,
            ..TempChat::default()
        },
    )?;
    write(
        &dir.join("info.json"),
        &ChatInfo {
            chat_id: id.clone(),
            domain: domain.to_owned(),
            title: title.to_owned(),
            create_time: at,
            update_time: at,
            ..ChatInfo::default()
        },
    )?;
    Ok(id)
}

/// The chat's template HTML: `code.html`, else the HTML in its last answer.
pub fn html(state: &AppState, chat_id: &str) -> String {
    if let Ok(dir) = folder(state, chat_id)
        && let Ok(html) = std::fs::read_to_string(dir.join("code.html"))
    {
        return html;
    }
    messages(state, chat_id)
        .last()
        .and_then(|m| {
            if m.html_content.is_empty() {
                extract_html(&m.content)
            } else {
                Some(m.html_content.clone())
            }
        })
        .unwrap_or_default()
}

/// Fails for a chat removed in the meantime (while it was answering), which
/// a late write must not bring back.
fn still_there(dir: &Path) -> Result<()> {
    if !dir.is_dir() {
        bail!("Chat not found");
    }
    Ok(())
}

/// Saves the template HTML, in the chat and in the template made from it.
pub async fn set_html(state: &AppState, chat_id: &str, content: &str) -> Result<()> {
    let dir = folder(state, chat_id)?;
    {
        let _writes = WRITES.lock().await;
        still_there(&dir)?;
        crate::fsio::write_atomic(&dir.join("code.html"), content.as_bytes(), 0o644)?;
    }
    ferropost_store::templates::set_chat_content(
        &state.store.pg,
        chat_id,
        content,
        crate::routes::now(),
    )
    .await?;
    Ok(())
}

/// The token counts of the last answer.
pub fn last_usage(state: &AppState, chat_id: &str) -> ChatUsage {
    messages(state, chat_id)
        .last()
        .map(|m| m.usage)
        .unwrap_or_default()
}

/// Adds a question and its answer to the chat.
pub(super) async fn add_messages(
    state: &AppState,
    chat_id: &str,
    new: [ChatMessage; 2],
) -> Result<()> {
    let dir = folder(state, chat_id)?;
    let path = dir.join("message.json");
    let _writes = WRITES.lock().await;
    still_there(&dir)?;
    let mut all: Vec<ChatMessage> = read_for_edit(&path)?.unwrap_or_default();
    all.extend(new);
    write(&path, &all)
}

/// Remembers the model a chat uses.
pub async fn use_model(state: &AppState, chat_id: &str, model: &ChatModel) -> Result<()> {
    let path = folder(state, chat_id)?.join("info.json");
    let _writes = WRITES.lock().await;
    let mut info: ChatInfo = read_for_edit(&path)?.context("Chat not found")?;
    info.supplier_name = model.supplier.clone();
    info.model_id = model.model_id.clone();
    info.update_time = now();
    write(&path, &info)
}
