//! AskAI chats: an AI model designs an email template, streamed to the
//! console as server-sent events.
//!
//! - `store` keeps a chat's files, `prompt` says what the model is told,
//!   `model` asks it, `tool` fetches the pages it wants to see, and `events`
//!   passes its answer on.
//! - A chat answers one question at a time, and a model may fetch five pages
//!   per answer. Token counts come from the provider when it reports them.
//! - A provider error is shown in the chat, as the stream's headers are
//!   already sent.

mod events;
mod model;
mod prompt;
mod store;
mod tool;

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use axum::body::{Body, Bytes};
use axum::http::header;
use axum::response::Response;
use ferropost_domain::askai::{ChatMessage, ChatUsage, extract_html};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use events::Output;
use model::{ToolCall, stream_round};
pub use store::{create, html, info, last_usage, messages, set_html, temp, use_model};

use super::openai::ChatModel;
use super::projects::now;
use crate::state::AppState;

/// Pages a model may fetch for one answer.
const MAX_TOOL_CALLS: usize = 5;

static RUNNING: std::sync::Mutex<Vec<(String, Arc<AtomicBool>)>> =
    std::sync::Mutex::new(Vec::new());

/// Stops a running answer; `false` when none runs.
pub fn stop(chat_id: &str) -> bool {
    let running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    match running.iter().find(|(id, _)| id == chat_id) {
        Some((_, go_on)) => {
            go_on.store(false, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

/// A chat being answered, until this is dropped (after a panic too).
struct Claim {
    chat_id: String,
    go_on: Arc<AtomicBool>,
}

impl Drop for Claim {
    fn drop(&mut self) {
        RUNNING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(id, _)| *id != self.chat_id);
    }
}

fn claim(chat_id: &str) -> Option<Claim> {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if running.iter().any(|(id, _)| id == chat_id) {
        return None;
    }
    let go_on = Arc::new(AtomicBool::new(true));
    running.push((chat_id.to_owned(), go_on.clone()));
    Some(Claim {
        chat_id: chat_id.to_owned(),
        go_on,
    })
}

/// A question for a chat's model.
pub struct Ask {
    pub chat_id: String,
    pub model: ChatModel,
    pub question: String,
    pub is_text: bool,
}

/// Answers in the background, streaming to the console; `None` when the
/// chat is already answering.
pub fn respond(state: &AppState, ask: Ask) -> Option<Response> {
    let claim = claim(&ask.chat_id)?;
    let (tx, mut rx) = mpsc::channel::<Bytes>(256);
    let state = state.clone();
    tokio::spawn(async move {
        run(&state, &ask, tx, &claim.go_on).await;
        drop(claim);
    });
    let body = Body::from_stream(futures_util::stream::poll_fn(move |cx| {
        rx.poll_recv(cx).map(|item| item.map(Ok::<_, Infallible>))
    }));
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .header("x-accel-buffering", "no")
        .body(body)
        .ok()
}

/// How an answer ended.
#[derive(Default)]
struct End {
    prompt_chars: usize,
    /// As the provider counted, over all rounds.
    usage: Option<ChatUsage>,
    finish_reason: String,
    /// The model said nothing before the error.
    failed: bool,
}

async fn run(state: &AppState, ask: &Ask, tx: mpsc::Sender<Bytes>, go_on: &AtomicBool) {
    let asked_at = now();
    let mut out = Output::new(tx, &ask.chat_id, ask.is_text);
    let end = answer(state, ask, go_on, &mut out).await;
    if !end.failed
        && let Err(err) = save_answer(state, ask, &out, asked_at, end).await
    {
        tracing::warn!(chat = %ask.chat_id, error = %format!("{err:#}"), "AI answer not saved");
    }
    out.end().await;
}

/// Asks the model, and again with the pages it wanted to see, until it has
/// its answer.
async fn answer(state: &AppState, ask: &Ask, go_on: &AtomicBool, out: &mut Output) -> End {
    let domain = temp(state, &ask.chat_id)
        .map(|t| t.domain)
        .unwrap_or_default();
    let mut messages = prompt::conversation(
        &prompt::system_prompt(state, &domain),
        &messages(state, &ask.chat_id),
        &html(state, &ask.chat_id),
        &ask.question,
    );
    let mut end = End {
        prompt_chars: messages
            .iter()
            .map(|m| m["content"].as_str().map_or(0, str::len))
            .sum(),
        ..End::default()
    };
    let mut calls_left = MAX_TOOL_CALLS;
    for _ in 0..=MAX_TOOL_CALLS {
        let round = match stream_round(&ask.model, &messages, calls_left > 0, go_on, out).await {
            Ok(round) => round,
            Err(err) => {
                end.failed = out.content.is_empty();
                end.finish_reason = "error".to_owned();
                out.text(&format!("\n\nError: {err:#}")).await;
                break;
            }
        };
        if let Some(u) = round.usage {
            let total = end.usage.get_or_insert_with(ChatUsage::default);
            total.prompt_tokens += u.prompt_tokens;
            total.completion_tokens += u.completion_tokens;
            total.total_tokens += u.total_tokens;
        }
        end.finish_reason = round.finish_reason;
        if round.calls.is_empty() {
            break;
        }
        messages.push(json!({
            "role": "assistant",
            "content": Value::Null,
            "tool_calls": round.calls.iter().map(|c| json!({
                "id": c.id, "type": "function",
                "function": {"name": c.name, "arguments": c.arguments},
            })).collect::<Vec<_>>(),
        }));
        for call in &round.calls {
            let reply = run_tool(state, &ask.chat_id, call, &mut calls_left, out).await;
            messages.push(json!({"role": "tool", "tool_call_id": call.id, "content": reply}));
        }
    }
    end
}

/// Does what a tool call asks for, as long as the answer has calls left.
async fn run_tool(
    state: &AppState,
    chat_id: &str,
    call: &ToolCall,
    calls_left: &mut usize,
    out: &mut Output,
) -> String {
    if call.name != tool::TOOL {
        return json!({"error": format!("unknown tool {}", call.name)}).to_string();
    }
    if *calls_left == 0 {
        return json!({"error": "no more pages can be fetched for this answer"}).to_string();
    }
    *calls_left -= 1;
    let url = tool::url_in(&call.arguments);
    out.text(&format!("\n\n<tool>Requesting URL: {url}")).await;
    let page = tool::http_request(state, chat_id, &url).await;
    out.text(" complete</tool>\n\n").await;
    page
}

async fn save_answer(
    state: &AppState,
    ask: &Ask,
    out: &Output,
    asked_at: i64,
    end: End,
) -> Result<()> {
    let html = extract_html(&out.content).unwrap_or_default();
    if !html.is_empty() {
        store::set_html(state, &ask.chat_id, &html).await?;
    }
    let usage = end.usage.unwrap_or_else(|| {
        let prompt = i64::try_from(end.prompt_chars / 4).unwrap_or(i64::MAX);
        let completion = i64::try_from(out.content.len() / 4).unwrap_or(i64::MAX);
        ChatUsage {
            prompt_tokens: prompt,
            completion_tokens: completion,
            total_tokens: prompt + completion,
        }
    });
    let ended = now();
    let question_id = uuid::Uuid::now_v7().to_string();
    let question = ChatMessage {
        message_id: question_id.clone(),
        chat_id: ask.chat_id.clone(),
        role: "user".to_owned(),
        content: ask.question.clone(),
        create_time: asked_at,
        end_time: ended,
        supplier_name: ask.model.supplier.clone(),
        model_id: ask.model.model_id.clone(),
        time_consuming: ended - asked_at,
        ..ChatMessage::default()
    };
    let answer = ChatMessage {
        message_id: uuid::Uuid::now_v7().to_string(),
        chat_id: ask.chat_id.clone(),
        ppid: question_id,
        content: out.content.clone(),
        html_content: html,
        role: "assistant".to_owned(),
        create_time: asked_at,
        end_time: ended,
        reasoning: out.reasoning.clone(),
        supplier_name: ask.model.supplier.clone(),
        model_id: ask.model.model_id.clone(),
        finish_reason: end.finish_reason,
        usage,
        time_consuming: ended - asked_at,
    };
    store::add_messages(state, &ask.chat_id, [question, answer]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_answer_at_a_time() {
        let first = claim("chat-under-test").expect("free");
        assert!(claim("chat-under-test").is_none(), "already answering");
        assert!(stop("chat-under-test"));
        assert!(!first.go_on.load(Ordering::SeqCst));
        drop(first);
        assert!(!stop("chat-under-test"), "released");
    }
}
