//! Domain types and pure rules for Ferropost.
//!
//! Nothing in this crate performs IO, so every rule here is unit-testable
//! without a database, network or filesystem.

#![warn(clippy::too_many_lines)]

pub mod askai;
pub mod audit;
pub mod automations;
pub mod blocklist;
pub mod campaigns;
pub mod clock;
pub mod cloudflare;
pub mod contacts;
pub mod domains;
pub mod groups;
pub mod mail;
pub mod mail_apps;
pub mod mail_copy;
pub mod mail_services;
pub mod mailboxes;
pub mod maillog;
pub mod multi_ip;
pub mod overview;
pub mod paging;
pub mod postfix;
pub mod rbac;
pub mod relay;
pub mod roles;
pub mod send_api;
pub mod sending;
pub mod ses;
pub mod settings;
pub mod spam_score;
pub mod spf;
pub mod tags;
pub mod templates;
pub mod tls;
pub mod tracking;
pub mod two_step;
pub mod warmup;
pub mod web;
pub mod webhooks;
