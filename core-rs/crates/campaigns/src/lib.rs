//! The sending part of Ferropost's API: campaigns and the sender that works
//! through their queue, automatic email series, the send API and its queue,
//! open and click tracking, and the dashboard overview.

#![warn(clippy::too_many_lines)]

// The shared HTTP layer, under the names the modules use.
pub(crate) use ferropost_app::{
    audit, base_url, body, conn, de, edge, envelope, lang, postfix_queue, rspamd, state, validate,
};

pub mod api_mail;
pub mod automations;
pub mod campaigns;
mod compose;
mod delivery;
pub mod routes;
