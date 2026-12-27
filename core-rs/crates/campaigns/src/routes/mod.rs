//! The sending routes; `ferropost-api` merges each module's router.

pub use ferropost_app::now;

pub mod automations;
pub mod campaign_content;
pub mod campaign_edit;
pub mod campaign_list;
pub mod campaign_stats;
pub mod campaign_test_mail;
pub mod campaigns;
pub mod overview;
pub mod send_api;
pub mod send_api_calls;
pub mod tracking;
