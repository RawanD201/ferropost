//! The answer on its way to the console, as server-sent events.

use axum::body::Bytes;
use serde::Serialize;
use tokio::sync::mpsc;

use crate::askai::projects::now;

/// One event of the answer.
#[derive(Serialize)]
struct Event<'a> {
    think_start: bool,
    think_end: bool,
    is_think: bool,
    content: &'a str,
    reasoning: &'a str,
    is_html: bool,
    role: &'static str,
    is_end: bool,
    update_time: i64,
}

/// Writes the answer to the console as it comes, and keeps it.
pub(super) struct Output {
    tx: mpsc::Sender<Bytes>,
    chat_id: String,
    is_text: bool,
    pub(super) content: String,
    pub(super) reasoning: String,
    thinking: bool,
}

impl Output {
    pub(super) fn new(tx: mpsc::Sender<Bytes>, chat_id: &str, is_text: bool) -> Self {
        Self {
            tx,
            chat_id: chat_id.to_owned(),
            is_text,
            content: String::new(),
            reasoning: String::new(),
            thinking: false,
        }
    }

    async fn emit(&self, content: &str, reasoning: &str, flags: (bool, bool, bool), is_end: bool) {
        let bytes = if self.is_text {
            Bytes::from(
                if reasoning.is_empty() {
                    content
                } else {
                    reasoning
                }
                .to_owned(),
            )
        } else {
            let event = Event {
                think_start: flags.0,
                think_end: flags.1,
                is_think: flags.2,
                content,
                reasoning,
                is_html: self.content.matches("```").count() % 2 == 1,
                role: "assistant",
                is_end,
                update_time: now(),
            };
            Bytes::from(format!(
                "id: {}\ndata: {}\n\n",
                self.chat_id,
                serde_json::to_string(&event).unwrap_or_default()
            ))
        };
        if bytes.is_empty() {
            return;
        }
        // The answer is saved even if the console went away.
        let _ = self.tx.send(bytes).await;
    }

    pub(super) async fn text(&mut self, text: &str) {
        if self.thinking {
            self.thinking = false;
            self.content.push('\n');
            self.emit("\n", "", (false, true, false), false).await;
        }
        self.content.push_str(text);
        self.emit(text, "", (false, false, false), false).await;
    }

    pub(super) async fn reasoning(&mut self, text: &str) {
        let start = !self.thinking;
        self.thinking = true;
        self.reasoning.push_str(text);
        self.emit("", text, (start, false, true), false).await;
    }

    pub(super) async fn end(&self) {
        self.emit("", "", (false, false, false), true).await;
    }
}
