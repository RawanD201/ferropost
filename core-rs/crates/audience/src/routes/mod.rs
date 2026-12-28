//! The audience routes; `ferropost-api` merges each module's router.

pub use ferropost_app::now;

pub mod abnormal_recipient;
pub mod contact_files;
pub mod contact_groups;
pub mod contacts;
pub mod email_template;
pub mod group_settings;
pub mod subscription_form;
pub mod subscriptions;
pub mod tags;
