//! The other containers, through the Docker socket.
//!
//! Only the platform's own containers can be inspected or restarted: the
//! socket reaches every container on the host.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use bollard::Docker;
use bollard::exec::{CreateExecOptions, StartExecResults};
use bollard::query_parameters::{ListContainersOptions, RestartContainerOptions};
use ferropost_common::Config;
use futures_util::StreamExt;
use serde::Serialize;

const TIMEOUT: Duration = Duration::from_secs(30);

/// The platform's services as `<project>-<service>`; Compose names their
/// containers `<project>-<service>-<n>`.
pub const PLATFORM: [&str; 7] = [
    "ferropost-pgsql",
    "ferropost-redis",
    "ferropost-rspamd",
    "ferropost-dovecot",
    "ferropost-postfix",
    "ferropost-webmail",
    "ferropost-core",
];

/// Whether one of a container's names is `service`'s: the name itself or
/// with Compose's number (`ferropost-postfix-1`).
fn runs_service(names: &[String], service: &str) -> bool {
    names.iter().any(|name| {
        name.trim_start_matches('/')
            .strip_prefix(service)
            .is_some_and(|rest| {
                rest.is_empty()
                    || rest
                        .strip_prefix('-')
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
    })
}

/// The ID of the running container of `service`: Docker itself knows a
/// container only by its full name. Without a match `service` is returned,
/// which may be an ID.
async fn running_container(docker: &Docker, service: &str) -> Result<String> {
    let filters = std::collections::HashMap::from([("name".to_owned(), vec![service.to_owned()])]);
    let list = docker
        .list_containers(Some(ListContainersOptions {
            filters: Some(filters),
            ..Default::default()
        }))
        .await
        .context("list containers")?;
    Ok(list
        .into_iter()
        .find(|c| runs_service(c.names.as_deref().unwrap_or_default(), service))
        .and_then(|c| c.id)
        .unwrap_or_else(|| service.to_owned()))
}

/// Runs `cmd` as root in `container` and returns its standard output.
/// `none` as the container name (development, tests) does nothing.
pub async fn exec(container: &str, cmd: &[&str]) -> Result<String> {
    if container == "none" {
        return Ok(String::new());
    }
    tokio::time::timeout(TIMEOUT, run(container, cmd))
        .await
        .with_context(|| format!("{} in {container} timed out", cmd.join(" ")))?
}

async fn run(container: &str, cmd: &[&str]) -> Result<String> {
    Ok(run_full(container, cmd).await?.0)
}

/// Runs `cmd` and fails unless it exits with 0, with its error output in
/// the message. `none` does nothing.
pub async fn exec_ok(container: &str, cmd: &[&str]) -> Result<String> {
    if container == "none" {
        return Ok(String::new());
    }
    let (stdout, stderr, code) = tokio::time::timeout(TIMEOUT, run_full(container, cmd))
        .await
        .with_context(|| format!("{} in {container} timed out", cmd.join(" ")))??;
    if code != Some(0) {
        bail!(
            "{} in {container} failed (exit {}): {}",
            cmd.join(" "),
            code.map_or_else(|| "unknown".to_owned(), |c| c.to_string()),
            stderr.trim()
        );
    }
    Ok(stdout)
}

/// Standard output, standard error and exit code of `cmd`, for callers
/// that read a failure themselves. `none` succeeds with no output.
pub async fn exec_status(container: &str, cmd: &[&str]) -> Result<(String, String, Option<i64>)> {
    if container == "none" {
        return Ok((String::new(), String::new(), Some(0)));
    }
    tokio::time::timeout(TIMEOUT, run_full(container, cmd))
        .await
        .with_context(|| format!("{} in {container} timed out", cmd.join(" ")))?
}

/// Standard output, standard error and exit code of `cmd`.
async fn run_full(container: &str, cmd: &[&str]) -> Result<(String, String, Option<i64>)> {
    // Anything else is a wrong setting; Docker is not asked about it.
    if !container
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_.-/".contains(&b))
    {
        bail!("{container:?} is not a container name");
    }
    use bollard::container::LogOutput;
    let docker = Docker::connect_with_unix_defaults().context("connect to docker")?;
    let exec = docker
        .create_exec(
            &running_container(&docker, container).await?,
            CreateExecOptions {
                cmd: Some(cmd.to_vec()),
                user: Some("root"),
                attach_stdout: Some(true),
                attach_stderr: Some(true),
                ..Default::default()
            },
        )
        .await
        .context("create exec")?;
    let StartExecResults::Attached { mut output, .. } = docker.start_exec(&exec.id, None).await?
    else {
        return Ok((String::new(), String::new(), None));
    };
    let (mut stdout, mut stderr) = (String::new(), String::new());
    while let Some(chunk) = output.next().await {
        match chunk? {
            LogOutput::StdErr { message } => stderr.push_str(&String::from_utf8_lossy(&message)),
            other => stdout.push_str(&other.to_string()),
        }
    }
    let code = docker.inspect_exec(&exec.id).await?.exit_code;
    Ok((stdout, stderr, code))
}

fn connect(config: &Config) -> Result<Docker> {
    if !config.docker_enabled {
        bail!("Docker is disabled (FERROPOST_DOCKER=none)");
    }
    Docker::connect_with_unix_defaults().context("connect to docker")
}

/// A container as the console's service list reads it (Docker's own field
/// names).
#[derive(Debug, Clone, Serialize)]
pub struct Container {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "Names")]
    pub names: Vec<String>,
    #[serde(rename = "Image")]
    pub image: String,
    #[serde(rename = "State")]
    pub state: String,
    #[serde(rename = "Status")]
    pub status: String,
    #[serde(rename = "Created")]
    pub created: i64,
}

impl Container {
    /// The platform service this container runs, if it is one of ours.
    pub fn service(&self) -> Option<&'static str> {
        PLATFORM
            .into_iter()
            .find(|service| runs_service(&self.names, service))
    }
}

/// The platform's containers, running or not.
pub async fn platform_containers(config: &Config) -> Result<Vec<Container>> {
    let docker = connect(config)?;
    let filters = std::collections::HashMap::from([(
        "name".to_owned(),
        PLATFORM.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
    )]);
    let list = tokio::time::timeout(
        TIMEOUT,
        docker.list_containers(Some(ListContainersOptions {
            all: true,
            filters: Some(filters),
            ..Default::default()
        })),
    )
    .await
    .context("listing containers timed out")??;
    Ok(list
        .into_iter()
        .map(|c| Container {
            id: c.id.unwrap_or_default(),
            names: c.names.unwrap_or_default(),
            image: c.image.unwrap_or_default(),
            state: c.state.map(|s| s.to_string()).unwrap_or_default(),
            status: c.status.unwrap_or_default(),
            created: c.created.unwrap_or_default(),
        })
        .filter(|c| c.service().is_some())
        .collect())
}

/// A platform container by its ID (or an unambiguous ID prefix).
pub async fn platform_container(config: &Config, id: &str) -> Result<Option<Container>> {
    let id = id.trim();
    if id.len() < 4 {
        return Ok(None);
    }
    let mut found = platform_containers(config)
        .await?
        .into_iter()
        .filter(|c| c.id.starts_with(id));
    let first = found.next();
    Ok(first.filter(|_| found.next().is_none()))
}

pub async fn restart(config: &Config, id: &str) -> Result<()> {
    let docker = connect(config)?;
    tokio::time::timeout(
        Duration::from_secs(60),
        docker.restart_container(
            id,
            Some(RestartContainerOptions {
                t: Some(10),
                ..Default::default()
            }),
        ),
    )
    .await
    .context("restart timed out")??;
    Ok(())
}

/// Restarts the container after a moment, so the reply that asked for it
/// still goes out (the container may be this one).
pub fn restart_soon(config: &Config, id: String) {
    let config = config.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if let Err(err) = restart(&config, &id).await {
            tracing::error!(container = %id, error = %format!("{err:#}"), "restart failed");
        }
    });
}

/// Restarts the platform container named `name` now (`none` does nothing).
pub async fn restart_named(config: &Config, name: &str) -> Result<()> {
    if name == "none" || !config.docker_enabled {
        return Ok(());
    }
    let container = platform_containers(config)
        .await?
        .into_iter()
        .find(|c| runs_service(&c.names, name))
        .with_context(|| format!("container {name} not found"))?;
    restart(config, &container.id).await
}

/// Makes rspamd read its configuration and keys again without a moment in
/// which Postfix cannot reach it; restarts the container if that fails.
pub async fn reload_rspamd(config: &Config) -> Result<()> {
    let container = &config.rspamd_container;
    let reload = ["supervisorctl", "signal", "HUP", "rspamd"];
    if let Err(err) = exec_ok(container, &reload).await {
        tracing::warn!(error = %format!("{err:#}"), "rspamd not reloaded, restarting it");
        return restart_named(config, container).await;
    }
    Ok(())
}

/// The image for a one-off helper on the host: the core container's own
/// (already present), else the Alpine release the core image is built on.
async fn helper_image(config: &Config, docker: &Docker) -> Result<String> {
    if config.core_container != "none"
        && let Ok(list) = platform_containers(config).await
        && let Some(core) = list
            .into_iter()
            .find(|c| runs_service(&c.names, &config.core_container))
        && let Ok(inspected) = docker
            .inspect_container(
                &core.id,
                None::<bollard::query_parameters::InspectContainerOptions>,
            )
            .await
        && let Some(image) = inspected.image
    {
        return Ok(image);
    }
    // The core image's base (Dockerfiles/core); only `chroot` and `sh` are used.
    const ALPINE_TAG: &str = "3.25";
    let fallback = format!("alpine:{ALPINE_TAG}");
    if docker
        .inspect_image(
            &fallback,
            None::<bollard::query_parameters::InspectImageOptions>,
        )
        .await
        .is_err()
    {
        let mut pull = docker.create_image(
            Some(bollard::query_parameters::CreateImageOptions {
                from_image: Some("alpine".to_owned()),
                tag: Some(ALPINE_TAG.to_owned()),
                ..Default::default()
            }),
            None,
            None,
        );
        while let Some(step) = pull.next().await {
            step.with_context(|| format!("pull {fallback}"))?;
        }
    }
    Ok(fallback)
}

/// Runs `cmd` on the host: in a throw-away privileged container that
/// mounts the host's root at `/host_root`, so `chroot /host_root <program>`
/// runs the host's own program. The command is an argument list, never a
/// shell string. Returns the exit code and the combined output.
pub async fn run_on_host(config: &Config, cmd: &[&str]) -> Result<(i64, String)> {
    use bollard::models::{ContainerCreateBody, HostConfig};
    let docker = connect(config)?;
    let image = helper_image(config, &docker).await?;
    let created = docker
        .create_container(
            None::<bollard::query_parameters::CreateContainerOptions>,
            ContainerCreateBody {
                image: Some(image),
                cmd: Some(cmd.iter().map(|c| (*c).to_owned()).collect()),
                entrypoint: Some(Vec::new()),
                working_dir: Some("/host_root".to_owned()),
                labels: Some(std::collections::HashMap::from([(
                    "ferropost.helper".to_owned(),
                    "host".to_owned(),
                )])),
                host_config: Some(HostConfig {
                    privileged: Some(true),
                    binds: Some(vec!["/:/host_root".to_owned()]),
                    network_mode: Some("host".to_owned()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .context("create host helper")?;
    let id = created.id;
    let outcome = async {
        docker
            .start_container(
                &id,
                None::<bollard::query_parameters::StartContainerOptions>,
            )
            .await
            .context("start host helper")?;
        let mut wait =
            docker.wait_container(&id, None::<bollard::query_parameters::WaitContainerOptions>);
        let mut code = -1;
        while let Some(status) = wait.next().await {
            match status {
                Ok(s) => code = s.status_code,
                // A non-zero exit arrives as an error carrying the code.
                Err(bollard::errors::Error::DockerContainerWaitError { code: c, .. }) => code = c,
                Err(e) => return Err(anyhow::Error::from(e).context("wait for host helper")),
            }
        }
        let mut logs = docker.logs(
            &id,
            Some(bollard::query_parameters::LogsOptions {
                stdout: true,
                stderr: true,
                ..Default::default()
            }),
        );
        let mut output = String::new();
        while let Some(chunk) = logs.next().await {
            output.push_str(&chunk?.to_string());
        }
        Ok::<_, anyhow::Error>((code, output.trim().to_owned()))
    };
    let result = tokio::time::timeout(Duration::from_secs(120), outcome)
        .await
        .context("host helper timed out");
    let _ = docker
        .remove_container(
            &id,
            Some(bollard::query_parameters::RemoveContainerOptions {
                force: true,
                ..Default::default()
            }),
        )
        .await;
    result?
}

/// The directory on the host that holds `docker-compose.yml`, for the
/// `ferropost.sh` commands the console shows.
pub async fn compose_dir(config: &Config) -> Option<String> {
    if config.core_container == "none" {
        return None;
    }
    let docker = connect(config).ok()?;
    let filters =
        std::collections::HashMap::from([("name".to_owned(), vec![config.core_container.clone()])]);
    let list = tokio::time::timeout(
        Duration::from_secs(5),
        docker.list_containers(Some(ListContainersOptions {
            all: true,
            filters: Some(filters),
            ..Default::default()
        })),
    )
    .await
    .ok()?
    .ok()?;
    list.into_iter()
        .filter(|c| {
            runs_service(
                c.names.as_deref().unwrap_or_default(),
                &config.core_container,
            )
        })
        .filter_map(|c| c.labels)
        .find_map(|labels| {
            labels
                .get("com.docker.compose.project.working_dir")
                .cloned()
        })
        .filter(|dir| !dir.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_names() {
        let c = |name: &str| Container {
            id: "abc".into(),
            names: vec![format!("/{name}")],
            image: String::new(),
            state: "running".into(),
            status: String::new(),
            created: 0,
        };
        assert_eq!(c("ferropost-core-1").service(), Some("ferropost-core"));
        assert_eq!(c("ferropost-core").service(), Some("ferropost-core"));
        for other in [
            "someone-elses-db",
            "my-ferropost-core-1",
            "ferropost-core-backup",
            "ferropost-core-",
        ] {
            assert_eq!(c(other).service(), None, "{other}");
        }
    }
}
