//! Background jobs that need no app state. `FERROPOST_RUST_JOBS` can limit
//! which jobs run; by default all do.

#![warn(clippy::too_many_lines)]

pub mod abnormal;
pub mod log_maintenance;
pub mod maillog;
pub mod statistics_retention;
pub mod warmup;
pub mod webhooks;

use std::time::Duration;

use ferropost_common::Config;
use ferropost_domain::clock;
use ferropost_store::Store;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Job names, as `FERROPOST_RUST_JOBS` takes them.
pub const MAILLOG: &str = "maillog";
pub const WARMUP: &str = "warmup";
pub const ABNORMAL_RECIPIENT: &str = "abnormal_recipient";

const AGGREGATE_EVERY: Duration = Duration::from_secs(60);

/// Starts the jobs this process owns. They stop when `shutdown` flips.
pub fn spawn(
    config: &Config,
    store: &Store,
    shutdown: watch::Receiver<bool>,
) -> Vec<JoinHandle<()>> {
    let mut tasks = Vec::new();
    if config.runs_job(MAILLOG) {
        let tailer = maillog::Tailer::new(
            config.maillog_path.clone(),
            config.postfix_main_cf.clone(),
            store.pg.clone(),
        );
        tasks.push(tokio::spawn(tailer.run(shutdown.clone())));
        tasks.push(tokio::spawn(aggregate(store.pg.clone(), shutdown.clone())));
        tracing::info!(path = %config.maillog_path.display(), "maillog jobs started");
    }
    if config.runs_job(ABNORMAL_RECIPIENT) {
        tasks.push(tokio::spawn(abnormal::run(
            store.pg.clone(),
            shutdown.clone(),
        )));
        tracing::info!("bounce statistics job started");
    }
    if config.runs_job(WARMUP) {
        tasks.push(tokio::spawn(warmup::run(
            store.pg.clone(),
            shutdown.clone(),
        )));
        tracing::info!("warmup job started");
    }
    if config.runs_job(log_maintenance::JOB) {
        tasks.push(tokio::spawn(log_maintenance::run(
            config.root.join("../logs/core"),
            shutdown.clone(),
        )));
        tracing::info!("log housekeeping job started");
    }
    if config.runs_job(statistics_retention::JOB) {
        tasks.push(tokio::spawn(statistics_retention::run(
            store.pg.clone(),
            shutdown.clone(),
        )));
        tracing::info!("statistics retention job started");
    }
    if config.runs_job(webhooks::JOB) {
        tasks.push(tokio::spawn(webhooks::run(store.pg.clone(), shutdown)));
        tracing::info!("webhook job started");
    }
    tasks
}

/// Every minute: copies deliveries between your own domains into the sending
/// stats, and corrects those Amazon SES reported as bounced.
async fn aggregate(pg: sqlx::PgPool, mut shutdown: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            () = tokio::time::sleep(AGGREGATE_EVERY) => {}
            _ = shutdown.changed() => return,
        }
        if let Err(err) = ferropost_store::ses::apply(&pg, clock::now()).await {
            tracing::warn!(error = %format!("{err:#}"), "reports of Amazon SES not applied");
        }
        match ferropost_store::maillog::aggregate_local(&pg, clock::now_millis()).await {
            Ok(0) => {}
            Ok(added) => tracing::debug!(added, "local deliveries aggregated"),
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "maillog aggregation failed"),
        }
    }
}
