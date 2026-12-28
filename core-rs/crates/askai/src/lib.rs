//! The AskAI part of Ferropost's API, self-hosted: AI providers and their
//! models, brand projects read from their own sites (fetched from this
//! server, private addresses refused), images kept here, and chats that
//! design email templates.

#![warn(clippy::too_many_lines)]

// The shared HTTP layer, under the names the modules use.
pub(crate) use ferropost_app::{audit, base_url, body, de, envelope, fsio, lang, state};

pub mod askai;
pub mod routes;
