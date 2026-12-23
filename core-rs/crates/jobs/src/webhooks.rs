//! Tells other systems about events (`webhook_events`), oldest first and up
//! to a hundred at a time. A system that does not answer with a 2xx status
//! gets the same events again later, so it can see one twice; each has an ID.

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Result, bail};
use ferropost_domain::webhooks::{TEST, signature};
use ferropost_store::campaigns::SenderLock;
use ferropost_store::webhooks::{self as store, Waiting, Webhook};
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::watch;
use tokio::task::JoinSet;

/// Job name, as `FERROPOST_RUST_JOBS` takes it.
pub const JOB: &str = "webhooks";
const EVERY: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(15);
const BATCH: i64 = 100;
/// Requests to one system before the others' settings are read again.
const ROUNDS: usize = 50;
const EXPIRE_EVERY: Duration = Duration::from_secs(3600);

/// Redirects are not followed: a signed request is for the given address.
pub fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(TIMEOUT)
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Ferropost/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

/// Posts events to a webhook; anything but a 2xx answer is an error. The
/// answer's text is left out: the address may be one inside the network.
async fn post(client: &reqwest::Client, webhook: &Webhook, events: &[Waiting]) -> Result<()> {
    let events: Vec<_> = events
        .iter()
        .map(|e| json!({"id": e.id, "event": e.event, "time": e.create_time, "data": e.data}))
        .collect();
    let body = json!({ "events": events }).to_string();
    let now = chrono::Utc::now().timestamp();
    let answer = client
        .post(&webhook.url)
        .header("Content-Type", "application/json")
        .header(
            "X-Ferropost-Signature",
            signature(&webhook.secret, now, &body),
        )
        .body(body)
        .send()
        .await;
    match answer {
        Ok(r) if r.status().is_success() => Ok(()),
        Ok(r) => bail!("HTTP {}", r.status()),
        Err(err) if err.is_timeout() => bail!("no answer within {} seconds", TIMEOUT.as_secs()),
        Err(err) => {
            // The cause says more than "error sending request".
            let err = anyhow::Error::from(err.without_url());
            bail!("{}", err.root_cause())
        }
    }
}

/// Sends the event of the console's test button.
pub async fn test(webhook: &Webhook) -> Result<()> {
    let event = Waiting {
        id: 0,
        event: TEST.to_owned(),
        data: json!({"message": "This is a test from Ferropost"}),
        create_time: chrono::Utc::now().timestamp(),
    };
    post(&client()?, webhook, &[event]).await
}

/// Delivers what waits for one webhook, until it fails or nothing is left.
async fn deliver(pg: &PgPool, client: &reqwest::Client, webhook: &Webhook) -> Result<()> {
    for _ in 0..ROUNDS {
        let events = store::waiting(pg, webhook.id, BATCH).await?;
        if events.is_empty() {
            break;
        }
        let result = post(client, webhook, &events).await;
        let now = chrono::Utc::now().timestamp();
        if let Err(err) = result {
            tracing::debug!(webhook = webhook.id, error = %format!("{err:#}"), "webhook failed");
            return store::failed(pg, webhook, &err.to_string(), now).await;
        }
        let ids: Vec<i64> = events.iter().map(|e| e.id).collect();
        store::delivered(pg, webhook.id, &ids, now).await?;
    }
    Ok(())
}

pub async fn run(pg: PgPool, mut shutdown: watch::Receiver<bool>) {
    let client = match client() {
        Ok(client) => client,
        Err(err) => {
            tracing::error!(error = %format!("{err:#}"), "webhooks are not sent");
            return;
        }
    };
    let lock = loop {
        match SenderLock::try_take(&pg, "ferropost:webhooks").await {
            Ok(Some(lock)) => break lock,
            Ok(None) => {}
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "webhook lock failed"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(30)) => {}
            _ = shutdown.changed() => return,
        }
    };
    let mut tasks: JoinSet<i32> = JoinSet::new();
    // A slow system must not hold up the others.
    let mut busy: HashSet<i32> = HashSet::new();
    let mut tidied: Option<tokio::time::Instant> = None;
    loop {
        tokio::select! {
            () = tokio::time::sleep(EVERY) => {}
            _ = shutdown.changed() => break,
        }
        while let Some(done) = tasks.try_join_next() {
            match done {
                Ok(id) => drop(busy.remove(&id)),
                Err(err) => {
                    tracing::error!(%err, "webhook delivery stopped");
                    busy.clear();
                }
            }
        }
        let now = chrono::Utc::now().timestamp();
        if tidied.is_none_or(|at| at.elapsed() > EXPIRE_EVERY) {
            tidied = Some(tokio::time::Instant::now());
            match store::expire(&pg, now).await {
                Ok(0) => {}
                Ok(events) => tracing::warn!(events, "events no webhook took were dropped"),
                Err(err) => tracing::warn!(error = %format!("{err:#}"), "old events not dropped"),
            }
        }
        match store::due(&pg, now).await {
            Ok(due) => {
                for webhook in due {
                    if !busy.insert(webhook.id) {
                        continue;
                    }
                    let (pg, client) = (pg.clone(), client.clone());
                    tasks.spawn(async move {
                        if let Err(err) = deliver(&pg, &client, &webhook).await {
                            tracing::warn!(webhook = webhook.id, error = %format!("{err:#}"), "webhook events not read");
                        }
                        webhook.id
                    });
                }
            }
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "webhooks not read"),
        }
    }
    // An answered request is recorded, or the events would go out twice.
    let _ = tokio::time::timeout(TIMEOUT, async {
        while tasks.join_next().await.is_some() {}
    })
    .await;
    if let Err(err) = lock.release().await {
        tracing::debug!(error = %format!("{err:#}"), "webhook unlock failed");
    }
}
