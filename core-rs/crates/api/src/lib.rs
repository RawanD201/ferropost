//! Ferropost's API, put together.
//!
//! Every request passes through [`edge::edge`] (client IP, base path, IP
//! whitelist, safe entrance, access log). The routes come from the crates
//! built on the shared layer (`ferropost-app`): the audience, sending, mail
//! server and AskAI crates, plus settings, sign-in, languages and the
//! operation log here. The console's files are served by
//! [`static_files::fallback`] and Roundcube through PHP-FPM ([`webmail`]).
//!
//! The modules of those crates are re-exported under their old paths, for
//! the server and the tests.

#![warn(clippy::too_many_lines)]

pub mod bootstrap;
pub mod captcha;
pub mod docs;
pub mod fastcgi;
pub mod routes;
pub mod static_files;
pub mod webmail;

// The shared HTTP layer, under the names this crate's modules and the
// tests use.
pub use ferropost_app::{
    access_log, audit, auth, base_url, body, conn, de, dns, docker, edge, envelope, fsio, lang,
    login_guard, maildir, postfix, postfix_queue, proxy, public_page, rbac, rspamd, state,
    system_mail, validate,
};

// AskAI (its crawler is a job the server starts; its images are served here).
pub use ferropost_askai::askai;
// The sender and the send API's queue, started as jobs by the server.
pub use ferropost_campaigns::{api_mail, automations, campaigns};

// The mail server's modules (jobs the server starts, and what settings,
// sign-in and the start-up work use).
pub use ferropost_mailserver::{
    acme, blocklist, certs, cloudflare, dkim, domains, mail_tls, mailbox_jobs, multi_ip, relay,
    service_config,
};

use axum::Router;
use axum::middleware::from_fn_with_state;

pub use ferropost_app::{AppState, ClientIp, ConnInfo};

/// Builds the complete application.
pub fn app(state: AppState) -> Router {
    let router: Router = routes::router(state.clone())
        .fallback(static_files::fallback)
        .with_state(state.clone());

    // The edge layer wraps the whole router (rather than being added with
    // `Router::layer`) so it can rewrite the base path before routing happens.
    let edge = tower::ServiceBuilder::new()
        .layer(from_fn_with_state(state, edge::edge))
        .service(router);
    Router::new().fallback_service(edge)
}
