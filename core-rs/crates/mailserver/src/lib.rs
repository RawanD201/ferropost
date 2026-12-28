//! The mail server part of Ferropost's API: sending domains and their DNS
//! records, DKIM keys, certificates (ACME and uploads) and their place in
//! Postfix and Dovecot, relays, mailboxes, BCC and forwarding, Postfix's
//! queue and settings, dedicated sending IPs, and blocklist checks.

#![warn(clippy::too_many_lines)]

// The shared HTTP layer, under the names the modules use.
pub(crate) use ferropost_app::{
    audit, auth, base_url, body, de, dns, docker, edge, envelope, fsio, lang, maildir, postfix,
    state, system_mail, validate,
};

pub mod acme;
pub mod blocklist;
pub mod certs;
pub mod cloudflare;
pub mod dkim;
pub mod domains;
pub mod mail_copy;
pub mod mail_tls;
pub mod mailbox_jobs;
pub mod mailboxes;
mod master_cf;
pub mod multi_ip;
pub mod received;
pub mod relay;
pub mod routes;
pub mod service_config;
