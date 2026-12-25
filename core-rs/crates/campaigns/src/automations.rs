//! Takes people through automatic email series (see
//! `ferropost_store::automations`), as the job `automations`. The mails go
//! out through the campaign sender.

use std::time::Duration;

use ferropost_domain::clock;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::state::AppState;

/// Job name, as `runs_job` takes it.
pub const JOB: &str = "automations";

const POLL: Duration = Duration::from_secs(10);

/// Starts the job when this process owns it. Several processes may run it:
/// each takes other people.
pub fn spawn(state: &AppState, mut shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    let pg = state.store.pg.clone();
    vec![tokio::spawn(async move {
        loop {
            // At once, while there is more to do.
            loop {
                let now = clock::now();
                match ferropost_store::automations::advance(&pg, now).await {
                    Ok(0) => break,
                    Ok(people) => tracing::debug!(people, "automatic series went on"),
                    Err(err) => {
                        tracing::warn!(error = %format!("{err:#}"), "automatic series failed");
                        break;
                    }
                }
                if *shutdown.borrow() {
                    return;
                }
            }
            tokio::select! {
                () = tokio::time::sleep(POLL) => {}
                _ = shutdown.changed() => return,
            }
        }
    })]
}
