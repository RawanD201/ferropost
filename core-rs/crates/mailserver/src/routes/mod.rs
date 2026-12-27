//! The mail server routes; `ferropost-api` merges each module's router.

pub use ferropost_app::now;

pub mod blocklist;
pub mod cloudflare;
pub mod docker_api;
pub mod domain_edit;
pub mod domains;
pub mod mail_apps;
pub mod mail_bcc;
pub mod mail_copy;
pub mod mail_forward;
pub mod mail_services;
pub mod mailbox_batch;
pub mod mailboxes;
pub mod multi_ip;
pub mod postfix_queue;
pub mod received_mail;
pub mod relay;
mod relay_fields;
mod relay_spf;
pub mod ses_events;
pub mod ssl;
