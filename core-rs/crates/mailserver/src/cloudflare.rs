//! Domains whose DNS is at Cloudflare: their mail records set through its
//! API, and the DNS challenge for certificates, which needs no port 80.
//!
//! The API token is kept in the options and never sent to the console. See
//! `ferropost_domain::cloudflare` for what is changed and what is left alone.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ferropost_domain::cloudflare::{self as rules, Action, Existing, Step};
use ferropost_store::options::{self, CLOUDFLARE_TOKEN};
use futures_util::{StreamExt, TryStreamExt};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state::AppState;

const TIMEOUT: Duration = Duration::from_secs(15);
/// Cloudflare's "automatic" time to live.
const TTL_AUTO: u32 = 1;
/// The shortest it takes, for a challenge.
const TTL_CHALLENGE: u32 = 60;
/// How long a challenge may take to show up at the zone's name servers.
const CHALLENGE_WAIT: Duration = Duration::from_secs(60);

/// One change to a zone at a time: two at once would add a record twice.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A zone the token may see.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Zone {
    #[serde(skip_serializing)]
    pub id: String,
    pub name: String,
    /// `active`, or `pending` until the domain uses Cloudflare's servers.
    #[serde(default)]
    pub status: String,
    #[serde(default, skip_serializing)]
    name_servers: Vec<String>,
}

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    errors: Vec<Problem>,
    #[serde(default)]
    result: Value,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(default)]
    message: String,
}

pub struct Cloudflare {
    http: reqwest::Client,
    api: String,
    token: String,
}

impl Cloudflare {
    pub fn new(state: &AppState, token: &str) -> Result<Self> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            api: state.config.cloudflare_api.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
        })
    }

    /// The client with the stored token, if there is one.
    pub async fn stored(state: &AppState) -> Result<Option<Self>> {
        options::get_string(&state.store.pg, CLOUDFLARE_TOKEN)
            .await?
            .map(|token| Self::new(state, &token))
            .transpose()
    }

    async fn call<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<T> {
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.api))
            .bearer_auth(&self.token)
            .query(query);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let answer = request
            .send()
            .await
            .map_err(|e| anyhow!("Cloudflare cannot be reached: {}", e.without_url()))?;
        let status = answer.status();
        let text = answer
            .bytes()
            .await
            .map_err(|e| anyhow!("Cloudflare's answer was cut off: {}", e.without_url()))?;
        let reply: Reply = serde_json::from_slice(&text)
            .map_err(|_| anyhow!("Cloudflare answered with status {status}"))?;
        if !reply.success {
            let reasons: Vec<&str> = reply
                .errors
                .iter()
                .map(|e| e.message.as_str())
                .filter(|m| !m.is_empty())
                .collect();
            if reasons.is_empty() {
                bail!("Cloudflare answered with status {status}");
            }
            bail!("Cloudflare: {}", reasons.join("; "));
        }
        serde_json::from_value(reply.result).context("Cloudflare's answer is not understood")
    }

    /// The zones the token may see, up to 50.
    pub async fn zones(&self) -> Result<Vec<Zone>> {
        self.call(Method::GET, "/zones", &[("per_page", "50")], None)
            .await
    }

    /// The zone that holds `name`, if the token may see it.
    pub async fn zone_of(&self, name: &str) -> Result<Option<Zone>> {
        for candidate in rules::zone_candidates(name) {
            let found: Vec<Zone> = self
                .call(Method::GET, "/zones", &[("name", &candidate)], None)
                .await?;
            if let Some(zone) = found
                .into_iter()
                .find(|z| z.name.eq_ignore_ascii_case(&candidate))
            {
                return Ok(Some(zone));
            }
        }
        Ok(None)
    }

    async fn records(&self, zone: &Zone, name: &str) -> Result<Vec<Existing>> {
        self.call(
            Method::GET,
            &format!("/zones/{}/dns_records", zone.id),
            &[("name", name), ("per_page", "100")],
            None,
        )
        .await
    }

    async fn add(&self, zone: &Zone, record: Value) -> Result<String> {
        let added: Existing = self
            .call(
                Method::POST,
                &format!("/zones/{}/dns_records", zone.id),
                &[],
                Some(record),
            )
            .await?;
        Ok(added.id)
    }

    async fn remove(&self, zone: &Zone, id: &str) -> Result<()> {
        let _: Value = self
            .call(
                Method::DELETE,
                &format!("/zones/{}/dns_records/{id}", zone.id),
                &[],
                None,
            )
            .await?;
        Ok(())
    }

    async fn carry_out(&self, zone: &Zone, step: &Step) -> Result<()> {
        let content = match step.kind.as_str() {
            "TXT" => rules::quote_txt(&step.value),
            _ => step.value.clone(),
        };
        let mut record = json!({
            "type": step.kind,
            "name": step.name,
            "content": content,
            "ttl": TTL_AUTO,
        });
        match step.kind.as_str() {
            "MX" => record["priority"] = json!(rules::MX_PRIORITY),
            // The proxy only carries web traffic.
            "A" | "AAAA" | "CNAME" => record["proxied"] = json!(false),
            // `priority weight port target`, which Cloudflare wants apart.
            "SRV" => {
                let parts: Vec<&str> = step.value.split_whitespace().collect();
                let [priority, weight, port, target] = parts.as_slice() else {
                    bail!("not an SRV value: {}", step.value);
                };
                let number = |text: &str| text.parse::<u16>().context("SRV value");
                record["data"] = json!({
                    "priority": number(priority)?,
                    "weight": number(weight)?,
                    "port": number(port)?,
                    "target": target,
                });
                if let Some(fields) = record.as_object_mut() {
                    fields.remove("content");
                }
            }
            _ => {}
        }
        match (step.action, &step.id) {
            (Action::Add, _) => self.add(zone, record).await.map(|_| ()),
            (Action::Change, Some(id)) => {
                let _: Value = self
                    .call(
                        Method::PATCH,
                        &format!("/zones/{}/dns_records/{id}", zone.id),
                        &[],
                        Some(record),
                    )
                    .await?;
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// What a domain's zone needs, with its records checked against DNS now.
pub async fn plan(
    state: &AppState,
    cloudflare: &Cloudflare,
    zone: &Zone,
    domain: &str,
) -> Result<Vec<Step>> {
    let records = crate::domains::refresh(state, domain).await;
    let dedicated = ferropost_store::multi_ip::for_domain(&state.store.pg, domain)
        .await?
        .and_then(|row| row.outbound_ip.parse().ok());
    let ips: Vec<std::net::IpAddr> = [crate::edge::server_public_ip(state).await, dedicated]
        .into_iter()
        .flatten()
        .collect();
    let existing: Vec<Existing> = futures_util::stream::iter(rules::names(domain, &records))
        .map(|name| async move { cloudflare.records(zone, &name).await })
        .buffered(4)
        .try_concat()
        .await?;
    Ok(rules::plan(&zone.name, domain, &records, &ips, &existing))
}

/// A step and how it went.
#[derive(Serialize)]
pub struct Outcome {
    #[serde(flatten)]
    pub step: Step,
    /// Why Cloudflare refused it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Carries out what [`plan`] finds. One refused record does not stop the
/// others.
pub async fn apply(
    state: &AppState,
    cloudflare: &Cloudflare,
    zone: &Zone,
    domain: &str,
) -> Result<Vec<Outcome>> {
    let _one = ONE.lock().await;
    let mut outcomes = Vec::new();
    for step in plan(state, cloudflare, zone, domain).await? {
        let error = cloudflare
            .carry_out(zone, &step)
            .await
            .err()
            .map(|e| format!("{e:#}"));
        outcomes.push(Outcome { step, error });
    }
    Ok(outcomes)
}

/// The DNS challenge for a host whose zone the stored token may edit.
pub struct Challenger {
    cloudflare: Cloudflare,
    zone: Zone,
    added: Vec<String>,
}

impl Challenger {
    /// `None` when the host's DNS is elsewhere, or Cloudflare does not
    /// answer: the challenge is then answered over HTTP.
    pub async fn for_host(state: &AppState, host: &str) -> Option<Self> {
        let found = async {
            let Some(cloudflare) = Cloudflare::stored(state).await? else {
                return Ok(None);
            };
            let zone = cloudflare.zone_of(host).await?;
            anyhow::Ok(zone.map(|zone| (cloudflare, zone)))
        }
        .await;
        match found {
            // A pending zone answers nobody yet.
            Ok(Some((cloudflare, zone))) if zone.status == "active" => Some(Self {
                cloudflare,
                zone,
                added: Vec::new(),
            }),
            Ok(_) => None,
            Err(err) => {
                tracing::warn!(%host, error = %format!("{err:#}"), "no DNS challenge");
                None
            }
        }
    }

    /// Publishes the challenge and waits until the zone's name servers
    /// give it out.
    pub async fn put(&mut self, host: &str, value: &str) -> Result<()> {
        let name = format!("_acme-challenge.{host}");
        let id = self
            .cloudflare
            .add(
                &self.zone,
                json!({
                    "type": "TXT",
                    "name": name,
                    "content": rules::quote_txt(value),
                    "ttl": TTL_CHALLENGE,
                }),
            )
            .await?;
        self.added.push(id);
        // Not shown in time: Let's Encrypt has the last word.
        let _ = tokio::time::timeout(CHALLENGE_WAIT, async {
            let Some(servers) = crate::dns::NameServers::find(&self.zone.name_servers).await else {
                return;
            };
            while !servers.txt(&name).await.iter().any(|text| text == value) {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        })
        .await;
        Ok(())
    }

    /// Takes the challenges away again.
    pub async fn clean_up(self) {
        for id in &self.added {
            if let Err(err) = self.cloudflare.remove(&self.zone, id).await {
                tracing::warn!(zone = %self.zone.name, error = %format!("{err:#}"),
                    "DNS challenge not removed");
            }
        }
    }
}
