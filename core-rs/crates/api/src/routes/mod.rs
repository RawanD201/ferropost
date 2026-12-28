//! Every route of the API, put together from the route crates.
//!
//! To add one: write its module in the crate it belongs to and merge its
//! router in [`router`], behind the layers it needs.

mod accounts;
mod languages;
mod operation_log;
pub(crate) mod settings;
mod sign_in;
mod two_step;
mod webhooks;

use ferropost_askai::routes::askai;
use ferropost_audience::routes::{
    abnormal_recipient, contact_files, contact_groups, contacts, email_template, group_settings,
    subscription_form, subscriptions, tags,
};
use ferropost_campaigns::routes::{
    automations, campaign_edit, campaign_list, campaign_stats, campaign_test_mail, campaigns,
    overview, send_api, send_api_calls, tracking,
};
use ferropost_mailserver::routes::{
    blocklist, cloudflare, docker_api, domain_edit, domains, mail_apps, mail_bcc, mail_copy,
    mail_forward, mail_services, mailbox_batch, mailboxes, multi_ip, postfix_queue, received_mail,
    relay, ses_events, ssl,
};

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state};

use crate::state::AppState;
use crate::{auth, rbac};

const BODY_LIMIT: usize = 32 * 1024 * 1024;

pub use ferropost_app::now;

/// What the console calls after sign-in, each with its permission.
fn console() -> Router<AppState> {
    Router::new()
        .merge(tags::routes())
        .merge(operation_log::routes())
        .merge(email_template::routes())
        .merge(contact_groups::routes())
        .merge(contact_files::routes())
        .merge(group_settings::routes())
        .merge(contacts::routes())
        .merge(overview::routes())
        .merge(automations::routes())
        .merge(campaigns::routes())
        .merge(campaign_list::routes())
        .merge(campaign_edit::routes())
        .merge(campaign_stats::routes())
        .merge(campaign_test_mail::routes())
        .merge(mailboxes::routes())
        .merge(mailbox_batch::routes())
        .merge(mail_copy::routes())
        .merge(cloudflare::routes())
        .merge(received_mail::routes())
        .merge(abnormal_recipient::routes())
        .merge(send_api::routes())
        .merge(settings::routes())
        .merge(accounts::routes())
        .merge(webhooks::routes())
        .merge(relay::routes())
        .merge(ses_events::routes())
        .merge(mail_services::routes())
        .merge(mail_bcc::routes())
        .merge(mail_forward::routes())
        .merge(postfix_queue::routes())
        .merge(ssl::routes())
        .merge(multi_ip::routes())
        .merge(blocklist::routes())
        .merge(domains::routes())
        .merge(domain_edit::routes())
        .merge(askai::routes())
        .merge(docker_api::routes())
}

pub fn router(state: AppState) -> Router<AppState> {
    // Route layers run outermost-last: auth, then RBAC, then the handler.
    let authenticated = console()
        // Pasted address lists can be large.
        .route_layer(DefaultBodyLimit::max(BODY_LIMIT))
        .route_layer(from_fn_with_state(state.clone(), rbac::require_permission))
        .route_layer(from_fn_with_state(state.clone(), auth::require_auth));

    // A login without a permission check.
    let signed_in = Router::new()
        .merge(languages::signed_in_routes())
        .merge(sign_in::signed_in_routes())
        .merge(accounts::signed_in_routes())
        .merge(two_step::signed_in_routes())
        .route_layer(from_fn_with_state(state, auth::require_auth));

    // Public routes: reached by recipients and other servers, not the console.
    let public = Router::new()
        .merge(tracking::routes())
        .merge(subscriptions::routes())
        .merge(subscription_form::routes())
        .merge(languages::public_routes())
        .merge(sign_in::public_routes())
        .merge(two_step::public_routes())
        // Mail apps looking for their servers.
        .merge(mail_apps::routes())
        // Only for the routes above: the ones below read no body, or check
        // who sent it.
        .route_layer(from_fn(crate::body::small_body))
        // Authenticated by its own cookie (an iframe sends no token).
        .merge(crate::rspamd::routes())
        // Roundcube (PHP-FPM).
        .route("/roundcube", axum::routing::any(crate::webmail::handle))
        .route("/roundcube/", axum::routing::any(crate::webmail::handle))
        .route(
            "/roundcube/{*rest}",
            axum::routing::any(crate::webmail::handle),
        )
        // AskAI's brand images, which mail clients load.
        .route(
            "/media/{file}",
            axum::routing::get(crate::askai::media::serve),
        )
        // Let's Encrypt's HTTP-01 validation.
        .route(
            "/.well-known/acme-challenge/{token}",
            axum::routing::get(crate::acme::challenge),
        )
        // Amazon SES's reports, authenticated by a secret and a signature.
        .merge(ses_events::public_routes())
        // Authenticated by the API key instead of a login.
        .merge(send_api_calls::public_routes());

    Router::new()
        .merge(authenticated)
        .merge(signed_in)
        .merge(public)
}
