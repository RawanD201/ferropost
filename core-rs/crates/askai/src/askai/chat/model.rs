//! One request to the AI model, whose answer is read as it streams in.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use ferropost_domain::askai::ChatUsage;
use serde_json::{Value, json};

use super::events::Output;
use super::tool;
use crate::askai::fetch::read_body;
use crate::askai::openai::{ChatModel, MAX_ANSWER_BYTES};

/// Tool calls read of one round; a provider numbers them itself.
const MAX_ROUND_CALLS: usize = 16;
/// Most read of one streamed answer, its events included.
const MAX_STREAM_BYTES: usize = 64 * 1024 * 1024;

/// A tool call being streamed.
#[derive(Debug, Default, Clone)]
pub(super) struct ToolCall {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) arguments: String,
}

/// What one request brought, besides the text.
#[derive(Debug, Default)]
pub(super) struct Round {
    pub(super) calls: Vec<ToolCall>,
    pub(super) finish_reason: String,
    pub(super) usage: Option<ChatUsage>,
}

fn usage_of(value: &Value) -> Option<ChatUsage> {
    let usage = value.get("usage")?;
    let n = |k: &str| usage.get(k).and_then(Value::as_i64);
    Some(ChatUsage {
        prompt_tokens: n("prompt_tokens")?,
        completion_tokens: n("completion_tokens").unwrap_or(0),
        total_tokens: n("total_tokens").unwrap_or(0),
    })
}

async fn send_request(model: &ChatModel, body: &Value) -> Result<reqwest::Response> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(180))
        .build()?;
    client
        .post(model.endpoint())
        .bearer_auth(&model.api_key)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .body(serde_json::to_vec(body)?)
        .send()
        .await
        .context("the AI provider did not answer")
}

/// Adds an event's pieces of tool calls to those read so far.
fn add_tool_calls(calls: &mut Vec<ToolCall>, pieces: &[Value]) {
    for (position, piece) in pieces.iter().enumerate() {
        let index = piece["index"]
            .as_u64()
            .map_or(position, |i| usize::try_from(i).unwrap_or(usize::MAX));
        if index >= MAX_ROUND_CALLS {
            continue;
        }
        if calls.len() <= index {
            calls.resize(index + 1, ToolCall::default());
        }
        let call = &mut calls[index];
        if let Some(id) = piece["id"].as_str().filter(|i| !i.is_empty()) {
            call.id = id.to_owned();
        }
        let function = &piece["function"];
        if let Some(name) = function["name"].as_str().filter(|n| !n.is_empty()) {
            call.name = name.to_owned();
        }
        if let Some(arguments) = function["arguments"].as_str() {
            call.arguments.push_str(arguments);
        }
    }
}

/// The start of a provider's error answer.
async fn error_text(response: &mut reqwest::Response) -> String {
    let raw = read_body(response, 64 * 1024).await.unwrap_or_default();
    String::from_utf8_lossy(&raw).into_owned()
}

/// Asks the model; an answer that is no success is an error.
async fn ask(model: &ChatModel, messages: &[Value], tools: bool) -> Result<reqwest::Response> {
    let mut body = json!({
        "model": model.model_id,
        "max_completion_tokens": model.max_tokens,
        "messages": messages,
        "temperature": 0.6,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    if tools {
        body["tools"] = json!([tool::definition()]);
    }
    let mut response = send_request(model, &body).await?;
    if response.status() == reqwest::StatusCode::BAD_REQUEST {
        // Providers that do not know `stream_options` refuse the request.
        let text = error_text(&mut response).await;
        if !text.contains("stream_options") {
            bail!(
                "the AI provider answered 400: {}",
                text.chars().take(300).collect::<String>()
            );
        }
        if let Some(map) = body.as_object_mut() {
            map.remove("stream_options");
        }
        response = send_request(model, &body).await?;
    }
    let status = response.status();
    if !status.is_success() {
        let text = error_text(&mut response).await;
        bail!(
            "the AI provider answered {status}: {}",
            text.chars().take(300).collect::<String>()
        );
    }
    Ok(response)
}

impl Round {
    /// Reads one event; its text goes to the console at once.
    async fn read(&mut self, event: &Value, out: &mut Output) {
        if let Some(usage) = usage_of(event) {
            self.usage = Some(usage);
        }
        let choice = &event["choices"][0];
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish_reason = reason.to_owned();
        }
        let delta = &choice["delta"];
        if let Some(calls) = delta["tool_calls"].as_array() {
            add_tool_calls(&mut self.calls, calls);
        }
        if let Some(reasoning) = delta["reasoning_content"]
            .as_str()
            .filter(|r| !r.is_empty())
        {
            out.reasoning(reasoning).await;
        }
        if let Some(text) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            out.text(text).await;
        }
    }
}

/// One streamed request; tool calls are returned, not run.
pub(super) async fn stream_round(
    model: &ChatModel,
    messages: &[Value],
    tools: bool,
    go_on: &AtomicBool,
    out: &mut Output,
) -> Result<Round> {
    let mut response = ask(model, messages, tools).await?;
    let mut round = Round::default();
    let mut pending = Vec::new();
    let mut received = 0usize;
    'stream: while let Some(chunk) = response.chunk().await? {
        received += chunk.len();
        if received > MAX_STREAM_BYTES || pending.len() > MAX_ANSWER_BYTES {
            bail!("the AI provider's answer is too long");
        }
        pending.extend_from_slice(&chunk);
        while let Some(end) = pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = pending.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                break 'stream;
            }
            let Ok(event) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            round.read(&event, out).await;
            if !go_on.load(Ordering::SeqCst) {
                round.finish_reason = "stop".to_owned();
                round.calls.clear();
                break 'stream;
            }
        }
    }
    round.calls.retain(|c| !c.name.is_empty());
    Ok(round)
}

#[cfg(test)]
mod tests {
    use super::super::tool::TOOL;
    use super::*;

    #[test]
    fn tool_calls_are_joined_and_bounded() {
        let mut calls = Vec::new();
        for piece in [
            json!([{"index": 0, "id": "c1", "function": {"name": TOOL, "arguments": "{\"url\":"}}]),
            json!([{"index": 0, "function": {"arguments": " \"x\"}"}}]),
            json!([{"index": u64::MAX, "function": {"name": TOOL}}]),
            json!([{"index": 4_000_000_000_u64, "function": {"name": TOOL}}]),
        ] {
            add_tool_calls(&mut calls, piece.as_array().expect("pieces"));
        }
        assert_eq!(calls.len(), 1, "a made-up index allocates nothing");
        assert_eq!(
            (calls[0].id.as_str(), calls[0].arguments.as_str()),
            ("c1", "{\"url\": \"x\"}")
        );
    }
}
