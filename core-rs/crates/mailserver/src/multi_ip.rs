//! Dedicated sending IPs, and the `multi_ip` job: the host's SNAT rules at
//! start-up.
//!
//! - Host commands run as argument lists in one helper container started
//!   from the core's own image.
//! - Old SNAT rules are removed by specification, not line number, and are
//!   removed even once no dedicated IP is left.
//! - Postfix joins the main network at `<IPV4_NETWORK>.100`, and the
//!   rewritten compose file keeps the blank lines between services.
//! - Applying with no dedicated IP left removes the earlier transports from
//!   `master.cf`.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ferropost_domain::clock;
use ferropost_domain::multi_ip::{self as rules, DedicatedIp};
use ferropost_store::multi_ip::{self as store, DedicatedIpRow};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::postfix::{conf, edit_main_cf_at};
use crate::state::AppState;

/// The job's name in the configuration.
pub const JOB: &str = "multi_ip";
/// Option counting the SNAT rules last installed, so a start-up with none
/// to keep does not start a privileged helper for nothing.
const RULES_OPTION: &str = "ferropost_snat_rules";

static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn as_config(row: &DedicatedIpRow) -> DedicatedIp {
    DedicatedIp {
        domain: row.domain.clone(),
        outbound_ip: row.outbound_ip.clone(),
        network_name: row.network_name.clone(),
        subnet: row.subnet.clone(),
        postfix_ip: row.postfix_ip.clone(),
        aliases: row.aliases.clone(),
        smtp_server_name: row.smtp_server_name.clone(),
    }
}

/// The host directory holding `docker-compose.yml`.
pub async fn host_dir(state: &AppState) -> String {
    let config = state.config.clone();
    state
        .caches
        .compose_dir
        .get_with((), async move { crate::docker::compose_dir(&config).await })
        .await
        .unwrap_or_else(|| {
            state
                .config
                .root
                .parent()
                .unwrap_or(&state.config.root)
                .display()
                .to_string()
        })
}

fn main_ip(state: &AppState) -> String {
    rules::main_postfix_ip(state.config.env.get("IPV4_NETWORK").as_deref())
}

/// Copies a file on the host.
async fn host_copy(state: &AppState, from: &str, to: &str) -> Result<()> {
    for path in [from, to] {
        if !path.starts_with('/') || path.contains(['\n', '\0']) {
            bail!("unexpected host path {path:?}");
        }
    }
    let (code, output) =
        crate::docker::run_on_host(&state.config, &["chroot", "/host_root", "cp", from, to])
            .await?;
    if code != 0 {
        bail!("copying {from} failed (exit {code}): {output}");
    }
    Ok(())
}

/// Writes `docker-compose_addnetwork.yml` next to the host's compose file.
async fn write_compose(state: &AppState, configs: &[DedicatedIp]) -> Result<()> {
    let host = host_dir(state).await;
    let local: PathBuf = state.config.root.join("data");
    let host_data = format!("{host}/core-data");
    tokio::fs::create_dir_all(&local).await?;
    let original = local.join("temp_docker-compose.yml");
    let modified = local.join("temp_docker-compose_addnetwork.yml");
    let outcome = async {
        host_copy(
            state,
            &format!("{host}/docker-compose.yml"),
            &format!("{host_data}/temp_docker-compose.yml"),
        )
        .await?;
        let content = tokio::fs::read_to_string(&original)
            .await
            .context("read the copied docker-compose.yml")?;
        let next = rules::compose_with_networks(&content, configs, &main_ip(state))
            .map_err(|e| anyhow!("{e}"))?;
        tokio::fs::write(&modified, next).await?;
        host_copy(
            state,
            &format!("{host_data}/temp_docker-compose_addnetwork.yml"),
            &format!("{host}/docker-compose_addnetwork.yml"),
        )
        .await
    }
    .await;
    let _ = tokio::fs::remove_file(&original).await;
    let _ = tokio::fs::remove_file(&modified).await;
    outcome
}

/// Writes the dedicated transports and what they need in `main.cf`, or
/// neither.
fn write_postfix_files(
    main: &Path,
    master: &Path,
    configs: &[DedicatedIp],
    main_ip: &str,
) -> Result<()> {
    let mut before = String::new();
    let mut after = String::new();
    edit_main_cf_at(main, |current| {
        before = current.to_owned();
        after = rules::apply_main(current, main_ip);
        after.clone()
    })?;
    let written = crate::master_cf::edit(master, |c| rules::apply_master(c, configs));
    if written.is_err() {
        // Unless something else changed it since.
        let restored = edit_main_cf_at(
            main,
            |now| {
                if now == after { before } else { now.to_owned() }
            },
        );
        if let Err(err) = restored {
            tracing::error!(error = %format!("{err:#}"), "main.cf not put back after a failed multi-IP apply");
        }
    }
    written.map(|_| ())
}

/// What `apply` did, and what to run on the host.
pub struct Applied {
    pub domains: Vec<String>,
    pub command: String,
    pub fix_command: String,
}

/// Writes the compose file and Postfix's files for every active dedicated
/// IP; Postfix's files change only once the compose file is written.
pub async fn apply(state: &AppState) -> Result<Applied> {
    let _one = ONE.lock().await;
    let pg = &state.store.pg;
    let rows = store::active(pg).await?;
    let host = host_dir(state).await;
    let applied = Applied {
        domains: rows.iter().map(|r| r.domain.clone()).collect(),
        command: format!("cd {host} && bash ferropost.sh multi_ip"),
        fix_command: format!("cd {host} && bash ferropost.sh fix_multi_ip "),
    };
    let master_path = conf(state, "master.cf");
    let main_path = conf(state, "main.cf");
    let master = tokio::fs::read_to_string(&master_path)
        .await
        .unwrap_or_default();
    if rows.is_empty() && !master.contains(rules::MASTER_BEGIN) {
        return Ok(applied);
    }
    let pending: Vec<i32> = rows
        .iter()
        .filter(|r| r.status != "applied")
        .map(|r| r.id)
        .collect();
    store::set_status(pg, &pending, "applying").await?;
    let all: Vec<i32> = rows.iter().map(|r| r.id).collect();
    let configs: Vec<DedicatedIp> = rows.iter().map(as_config).collect();

    let outcome = async {
        write_compose(state, &configs).await?;
        let ip = main_ip(state);
        tokio::task::spawn_blocking(move || {
            write_postfix_files(&main_path, &master_path, &configs, &ip)
        })
        .await
        .map_err(|e| anyhow!("write Postfix files: {e}"))?
    }
    .await;
    match outcome {
        Ok(()) => Ok(applied),
        Err(err) => {
            store::set_status(pg, &all, "failed").await?;
            Err(err)
        }
    }
}

/// Checks a domain's DNS: its mail host must resolve to the IP; the SPF
/// record is advice only (`Ok(Some(advice))`).
pub async fn test(state: &AppState, domain: &str, outbound_ip: Ipv4Addr) -> Result<Option<String>> {
    let host = ferropost_store::domains::format_mx(&state.store.pg, domain).await?;
    check_address(domain, &host, outbound_ip).await
}

/// [`test`] for a given mail host (a domain being created has no row
/// yet).
pub async fn check_address(
    domain: &str,
    host: &str,
    outbound_ip: Ipv4Addr,
) -> Result<Option<String>> {
    let addresses: Vec<std::net::IpAddr> = match tokio::time::timeout(
        Duration::from_secs(5),
        tokio::net::lookup_host((host, 25)),
    )
    .await
    {
        Ok(Ok(found)) => found.map(|a| a.ip()).collect(),
        Ok(Err(e)) => bail!(
            "failed to query A record for domain '{domain}': {e}. Please ensure the domain is correctly resolved."
        ),
        Err(_) => bail!("failed to query A record for domain '{domain}': timed out"),
    };
    if !addresses.contains(&std::net::IpAddr::V4(outbound_ip)) {
        bail!(
            "A record validation failed: The resolution result of domain '{domain}' does not contain the specified outbound IP '{outbound_ip}'"
        );
    }
    let Ok(spf) = crate::dns::spf_record(domain).await else {
        return Ok(Some(format!(
            "The SPF record of domain '{domain}' could not be looked up, try again later"
        )));
    };
    Ok(rules::spf_advice(
        spf.as_deref(),
        &outbound_ip.to_string(),
        domain,
        host,
    ))
}

/// Gives a domain a dedicated sending address on the next free network; it
/// is used once applied. Check the address first ([`check_address`]).
pub async fn add_config(state: &AppState, domain: &str, outbound_ip: Ipv4Addr) -> Result<()> {
    let _one = ONE.lock().await;
    let pg = &state.store.pg;
    let used = store::used_subnets(pg).await?;
    let network = state.config.env.get("IPV4_NETWORK");
    let (subnet, postfix_ip) = rules::next_subnet(&used, rules::main_prefix(network.as_deref()))
        .context(
            "No available subnet, maximum number of multi-IP domain configurations supported by the system has been reached",
        )?;
    let ip = outbound_ip.to_string();
    let stamp = clock::local(clock::now(), clock::Form::DIGITS);
    let (smtp_server_name, network_name, aliases) = rules::names(domain, &ip, &stamp);
    store::add(
        pg,
        &store::NewDedicatedIp {
            domain,
            outbound_ip: &ip,
            network_name: &network_name,
            subnet: &subnet,
            postfix_ip: &postfix_ip,
            aliases: &aliases,
            smtp_server_name: &smtp_server_name,
        },
        clock::now(),
    )
    .await?;
    Ok(())
}

/// Replaces the host's SNAT rules with the active configurations'.
pub async fn reapply_rules(state: &AppState) -> Result<usize> {
    let pg = &state.store.pg;
    let pairs: Vec<(String, String)> = store::active(pg)
        .await?
        .into_iter()
        .map(|r| (r.subnet, r.outbound_ip))
        .collect();
    let args = rules::snat_args(&pairs);
    let installed = ferropost_store::options::get(pg, RULES_OPTION)
        .await?
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(0);
    if args.is_empty() && installed == 0 {
        return Ok(0);
    }
    let mut cmd: Vec<&str> = vec![
        "chroot",
        "/host_root",
        "/bin/sh",
        "-c",
        rules::IPTABLES_SCRIPT,
        "sh",
    ];
    cmd.extend(args.iter().map(String::as_str));
    let (code, output) = crate::docker::run_on_host(&state.config, &cmd).await?;
    if code != 0 {
        bail!("iptables failed (exit {code}): {output}");
    }
    let count = args.len() / 2;
    ferropost_store::options::set(pg, RULES_OPTION, &count.to_string()).await?;
    Ok(count)
}

pub fn spawn(state: &AppState, mut shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    tracing::info!("multi_ip job started");
    let state = state.clone();
    vec![tokio::spawn(async move {
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(3)) => {}
            _ = shutdown.changed() => return,
        }
        match reapply_rules(&state).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(rules = n, "SNAT rules installed"),
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "SNAT rules not installed"),
        }
    })]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_both_files_or_neither() {
        let dir = tempfile::tempdir().expect("dir");
        let (main, master) = (dir.path().join("main.cf"), dir.path().join("master.cf"));
        std::fs::write(&main, "myhostname = mail.x.test\n").expect("main.cf");
        let write = || write_postfix_files(&main, &master, &[], "172.66.1.100");
        assert!(write().is_err(), "no master.cf");
        assert_eq!(
            std::fs::read_to_string(&main).expect("read"),
            "myhostname = mail.x.test\n"
        );
        std::fs::write(&master, "smtp inet n - n - - smtpd\n").expect("master.cf");
        write().expect("write");
        let read = |path| std::fs::read_to_string(path).expect("read");
        assert!(read(&main).contains("smtp_bind_address = 172.66.1.100\n"));
        assert!(read(&master).contains(rules::MASTER_BEGIN));
    }
}
