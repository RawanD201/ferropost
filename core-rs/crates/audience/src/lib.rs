//! The audience part of Ferropost's API: contacts, groups and tags, email
//! templates, the subscribe and unsubscribe flows with their public form,
//! and recipients whose mail keeps bouncing.

#![warn(clippy::too_many_lines)]

// The shared HTTP layer, under the names the modules use.
pub(crate) use ferropost_app::{
    audit, base_url, body, conn, de, dns, envelope, lang, public_page, state, system_mail, validate,
};

pub mod export;
pub mod routes;
pub mod templates;
