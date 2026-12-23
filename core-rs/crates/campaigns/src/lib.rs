//! The sending part of Ferropost's API: campaigns and the sender that works
//! through their queue, the send API and its queue, open and click tracking,
//! and the dashboard overview.

// The shared HTTP layer, under the names the modules use.
pub(crate) use ferropost_app::{
    audit, base_url, body, conn, de, edge, envelope, lang, postfix_queue, rspamd, state, validate,
};

pub mod api_mail;
pub mod campaigns;
mod delivery;
pub mod routes;
