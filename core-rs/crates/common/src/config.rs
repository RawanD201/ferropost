//! Process configuration.
//!
//! Values shared with the rest of the stack (passwords, ports, SafePath, ...)
//! come from the shared `.env` file. Settings of the core itself use
//! `FERROPOST_*` process environment variables so they never clash with it.

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use ipnet::IpNet;

use crate::envfile::EnvFile;

#[derive(Debug, Clone)]
pub struct Config {
    /// Core directory (`/opt/ferropost/core` in the container). Holds
    /// `languages/`, `public/` and `logs/`.
    pub root: PathBuf,
    pub env: Arc<EnvFile>,
    pub database: DatabaseConfig,
    pub redis: RedisConfig,
    pub ssl_dir: PathBuf,
    pub http_port: u16,
    pub https_port: u16,
    /// Peers allowed to set `X-Forwarded-For`. Empty means nobody, so the
    /// client IP is always the TCP peer.
    pub trusted_proxies: Vec<IpNet>,
    /// The server's public address (`FERROPOST_SERVER_IP`), always allowed through
    /// the IP whitelist. When unset it is looked up online.
    pub server_ip: Option<IpAddr>,
    pub jwt_secret: String,
    pub access_log_dir: PathBuf,
    /// Background jobs this process runs (`FERROPOST_RUST_JOBS`).
    pub rust_jobs: Vec<String>,
    pub maillog_path: PathBuf,
    pub postfix_main_cf: PathBuf,
    /// Postfix configuration shared with its container
    /// (`<root>/../conf/postfix`: `main.cf`, `master.cf`, `conf/`, `sql/`).
    pub postfix_conf_dir: PathBuf,
    /// The shared `conf/` directory (AskAI's providers, projects and chats
    /// live under it).
    pub conf_dir: PathBuf,
    /// Lets AskAI fetch private addresses (development and tests only).
    pub fetch_private: bool,
    /// PHP-FPM's FastCGI socket, serving Roundcube.
    pub php_fpm_socket: PathBuf,
    /// Roundcube's files as this container sees them (`webmail-data`).
    pub webmail_root: PathBuf,
    /// Roundcube's folder as PHP-FPM sees it.
    pub webmail_script_root: String,
    /// rspamd's `local.d` (`<root>/../conf/rspamd/local.d`).
    pub rspamd_local_d: PathBuf,
    /// rspamd's data, DKIM keys included (`<root>/../rspamd-data`).
    pub rspamd_data_dir: PathBuf,
    /// Container restarted when rspamd's DKIM signing changes (`none`
    /// disables).
    pub rspamd_container: String,
    /// rspamd's controller, which serves its web interface
    /// (`FERROPOST_RSPAMD_URL`).
    pub rspamd_url: String,
    /// ACME directory certificates come from (`FERROPOST_ACME_DIRECTORY`,
    /// Let's Encrypt by default).
    pub acme_directory: String,
    /// The root certificate of a private ACME server, PEM
    /// (`FERROPOST_ACME_CA`); without it public roots are trusted.
    pub acme_ca: Option<PathBuf>,
    /// The DNS server to ask instead of the system's
    /// (`FERROPOST_DNS_SERVER`, `<address>:<port>`).
    pub dns_server: Option<SocketAddr>,
    /// Cloudflare's API (`FERROPOST_CLOUDFLARE_API`).
    pub cloudflare_api: String,
    /// Time zone of dashboard charts (`TZ`, as docker-compose sets it).
    pub timezone: String,
    /// Container whose `postqueue` reports the deferred queue; `none`
    /// disables the lookup.
    pub postfix_container: String,
    /// Container where `doveadm` runs (quota recalculation, reloads);
    /// `none` disables those calls.
    pub dovecot_container: String,
    /// The container this service runs in, restarted for the settings
    /// that need it (`none` disables restarts).
    pub core_container: String,
    /// `FERROPOST_DOCKER=none` keeps every call away from the Docker socket
    /// (development, tests).
    pub docker_enabled: bool,
    /// Mail storage shared with Dovecot (`<root>/../vmail-data`).
    pub vmail_dir: PathBuf,
    /// Dovecot configuration shared with its container (`<root>/../conf/dovecot`).
    pub dovecot_conf_dir: PathBuf,
    /// Postfix SMTP for outgoing mail (`postfix:25` in the container).
    pub smtp_host: String,
    pub smtp_port: u16,
    /// Email templates shipped with the core (`<root>/template`).
    pub template_dir: PathBuf,
}

impl Config {
    /// Whether this process runs a background job (`FERROPOST_RUST_JOBS`
    /// lists them, or says `all`).
    pub fn runs_job(&self, job: &str) -> bool {
        self.rust_jobs.iter().any(|j| j == job || j == "all")
    }

    /// The AskAI chats that templates are written in, one folder each.
    pub fn chats_dir(&self) -> PathBuf {
        self.conf_dir.join("chat")
    }
}

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    /// Full URL override (`FERROPOST_DATABASE_URL`), mainly for development.
    pub url: Option<String>,
    pub socket_dir: PathBuf,
    pub user: String,
    pub name: String,
    pub password: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone)]
pub struct RedisConfig {
    /// Full URL override (`FERROPOST_REDIS_URL`), mainly for development.
    pub url: Option<String>,
    pub host: String,
    pub port: u16,
    pub password: Option<String>,
    pub db: u8,
}

impl Config {
    /// Loads configuration from the process environment and the `.env` file.
    pub fn load() -> Result<Self> {
        let root = match std::env::var_os("FERROPOST_ROOT") {
            Some(dir) => PathBuf::from(dir),
            None => std::env::current_dir().context("resolve current directory")?,
        };
        let env_path = std::env::var_os("FERROPOST_ENV_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("../.env"));
        Self::from_sources(root, Arc::new(EnvFile::load(env_path)), |key| {
            std::env::var(key).ok()
        })
    }

    /// Builds configuration from explicit sources; `var` reads process
    /// environment variables. Used directly by tests.
    pub fn from_sources(
        root: PathBuf,
        env: Arc<EnvFile>,
        var: impl Fn(&str) -> Option<String>,
    ) -> Result<Self> {
        let var = |key: &str| var(key).filter(|v| !v.trim().is_empty());
        let text = |key: &str, default: &str| var(key).unwrap_or_else(|| default.to_owned());
        // A default is seen from the core's directory.
        let path =
            |key: &str, default: &str| var(key).map_or_else(|| root.join(default), PathBuf::from);
        let port = |key: &str, shared: &str, default: u16| {
            parse_or(var(key).or_else(|| env.get(shared)), default)
        };
        // In development the services are reached through ports of this computer.
        let in_container = Path::new("/.dockerenv").exists();
        let (smtp_host, rspamd_url) = if in_container {
            ("postfix", "http://rspamd:11334")
        } else {
            ("localhost", "http://127.0.0.1:21334")
        };
        let database = DatabaseConfig::from_sources(&root, &env, var)?;
        let redis = RedisConfig::from_sources(&env, var, in_container)?;

        Ok(Self {
            jwt_secret: jwt_secret(var("FERROPOST_JWT_SECRET"), &database, &redis)?,
            database,
            redis,

            // The web server.
            http_port: port("FERROPOST_HTTP_PORT", "HTTP_PORT", 80)?,
            https_port: port("FERROPOST_HTTPS_PORT", "HTTPS_PORT", 443)?,
            trusted_proxies: parse_trusted_proxies(var("FERROPOST_TRUSTED_PROXIES").as_deref())?,
            server_ip: var("FERROPOST_SERVER_IP")
                .map(|ip| ip.trim().parse::<IpAddr>().map(|ip| ip.to_canonical()))
                .transpose()
                .context("invalid FERROPOST_SERVER_IP")?,
            access_log_dir: path("FERROPOST_ACCESS_LOG_DIR", "logs"),
            php_fpm_socket: path("FERROPOST_PHP_FPM_SOCKET", "../php-sock/php-fpm.sock"),
            webmail_root: path("FERROPOST_WEBMAIL_ROOT", "../webmail-data"),
            webmail_script_root: text("FERROPOST_WEBMAIL_SCRIPT_ROOT", "/var/www/html"),

            // Certificates and DNS.
            ssl_dir: path("FERROPOST_SSL_DIR", "/etc/ssl/mail"),
            acme_directory: text(
                "FERROPOST_ACME_DIRECTORY",
                "https://acme-v02.api.letsencrypt.org/directory",
            ),
            acme_ca: var("FERROPOST_ACME_CA").map(PathBuf::from),
            dns_server: var("FERROPOST_DNS_SERVER")
                .map(|server| server.trim().parse())
                .transpose()
                .context("invalid FERROPOST_DNS_SERVER, expected <address>:<port>")?,
            cloudflare_api: text(
                "FERROPOST_CLOUDFLARE_API",
                "https://api.cloudflare.com/client/v4",
            ),

            // The mail services.
            smtp_host: text("FERROPOST_SMTP_HOST", smtp_host),
            smtp_port: parse_or(var("FERROPOST_SMTP_PORT"), 25)?,
            maillog_path: path("FERROPOST_MAILLOG_PATH", "../logs/postfix/mail.log"),
            conf_dir: path("FERROPOST_CONF_DIR", "../conf"),
            postfix_main_cf: root.join("../conf/postfix/main.cf"),
            postfix_conf_dir: root.join("../conf/postfix"),
            dovecot_conf_dir: root.join("../conf/dovecot"),
            vmail_dir: root.join("../vmail-data"),
            rspamd_local_d: root.join("../conf/rspamd/local.d"),
            rspamd_data_dir: root.join("../rspamd-data"),
            rspamd_url: text("FERROPOST_RSPAMD_URL", rspamd_url),
            template_dir: root.join("template"),

            // Docker.
            docker_enabled: var("FERROPOST_DOCKER").is_none_or(|v| v != "none"),
            core_container: text("FERROPOST_CORE_CONTAINER", "ferropost-core"),
            postfix_container: text("FERROPOST_POSTFIX_CONTAINER", "ferropost-postfix"),
            dovecot_container: text("FERROPOST_DOVECOT_CONTAINER", "ferropost-dovecot"),
            rspamd_container: text("FERROPOST_RSPAMD_CONTAINER", "ferropost-rspamd"),

            // The jobs and what they work with.
            rust_jobs: list(&text("FERROPOST_RUST_JOBS", "all"))
                .map(str::to_owned)
                .collect(),
            timezone: text("TZ", "UTC"),
            fetch_private: var("FERROPOST_FETCH_PRIVATE")
                .is_some_and(|v| matches!(v.trim(), "1" | "true" | "yes")),

            root,
            env,
        })
    }

    /// Normalised console base path (`WEB_BASE_PATH`, then `PUBLIC_PATH`).
    /// Read on each call so changes in `.env` apply without a restart.
    pub fn web_base_path(&self) -> String {
        ["WEB_BASE_PATH", "PUBLIC_PATH"]
            .into_iter()
            .filter_map(|key| std::env::var(key).ok().or_else(|| self.env.get(key)))
            .map(|value| ferropost_domain::web::normalize_base_path(&value))
            .find(|value| !value.is_empty())
            .unwrap_or_default()
    }
}

impl DatabaseConfig {
    fn from_sources(
        root: &Path,
        env: &EnvFile,
        var: impl Fn(&str) -> Option<String>,
    ) -> Result<Self> {
        Ok(Self {
            url: var("FERROPOST_DATABASE_URL"),
            socket_dir: root.join("../postgresql-socket"),
            user: env.get("DBUSER").unwrap_or_else(|| "ferropost".to_owned()),
            name: env.get("DBNAME").unwrap_or_else(|| "ferropost".to_owned()),
            password: env.get("DBPASS").unwrap_or_default(),
            max_connections: parse_or(var("FERROPOST_DB_MAX_CONNECTIONS"), 20)?,
        })
    }
}

impl RedisConfig {
    fn from_sources(
        env: &EnvFile,
        var: impl Fn(&str) -> Option<String>,
        in_container: bool,
    ) -> Result<Self> {
        let (host, port) = if in_container {
            ("redis", 6379)
        } else {
            ("127.0.0.1", 26379)
        };
        Ok(Self {
            url: var("FERROPOST_REDIS_URL"),
            host: host.to_owned(),
            port,
            password: env.get("REDISPASS"),
            db: parse_or(env.get("REDISDB"), 1)?,
        })
    }
}

/// The key sessions are signed with. Without one of its own it is derived as
/// it always was, so tokens issued by older installs stay valid.
fn jwt_secret(own: Option<String>, db: &DatabaseConfig, redis: &RedisConfig) -> Result<String> {
    let secret = own.unwrap_or_else(|| {
        let redis = redis.password.as_deref().unwrap_or_default();
        format!("{}{redis}", db.password)
    });
    if secret.is_empty() {
        bail!("no JWT secret: set DBPASS/REDISPASS in .env or FERROPOST_JWT_SECRET");
    }
    Ok(secret)
}

/// The entries of a comma-separated list.
fn list(value: &str) -> impl Iterator<Item = &str> {
    value.split(',').map(str::trim).filter(|s| !s.is_empty())
}

fn parse_or<T: std::str::FromStr>(value: Option<String>, default: T) -> Result<T>
where
    T::Err: std::fmt::Display,
{
    match value {
        None => Ok(default),
        Some(raw) => raw
            .trim()
            .parse()
            .map_err(|e| anyhow::anyhow!("invalid value {raw:?}: {e}")),
    }
}

/// Parses a comma-separated list of IPs or CIDRs.
pub fn parse_trusted_proxies(value: Option<&str>) -> Result<Vec<IpNet>> {
    list(value.unwrap_or_default())
        .map(|s| {
            s.parse::<IpNet>()
                .or_else(|_| s.parse::<IpAddr>().map(IpNet::from))
                .with_context(|| format!("invalid FERROPOST_TRUSTED_PROXIES entry {s:?}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> Arc<EnvFile> {
        Arc::new(EnvFile::from_map(
            pairs
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect::<HashMap<_, _>>(),
        ))
    }

    #[test]
    fn jwt_secret_from_env_passwords() {
        let cfg = Config::from_sources(
            PathBuf::from("/opt/ferropost/core"),
            env(&[("DBPASS", "db"), ("REDISPASS", "redis")]),
            |_| None,
        )
        .expect("config");
        assert_eq!(cfg.jwt_secret, "dbredis");
        assert_eq!(cfg.http_port, 80);
        assert_eq!(cfg.https_port, 443);
        assert_eq!(cfg.redis.db, 1);
        assert!(cfg.trusted_proxies.is_empty());
        assert!(cfg.runs_job("maillog"), "every job unless told otherwise");
        assert!(cfg.maillog_path.ends_with("logs/postfix/mail.log"));
    }

    #[test]
    fn database_login_from_env() {
        let database = |pairs| {
            let cfg = Config::from_sources(PathBuf::from("/x"), env(pairs), |_| None);
            cfg.expect("config").database
        };
        let default = database(&[("DBPASS", "p")]);
        assert_eq!((&*default.user, &*default.name), ("ferropost", "ferropost"));
        // Older installs keep the database they were made with.
        let older = database(&[("DBPASS", "p"), ("DBUSER", "u"), ("DBNAME", "n")]);
        assert_eq!((&*older.user, &*older.name), ("u", "n"));
    }

    #[test]
    fn missing_secret_is_an_error() {
        let result = Config::from_sources(PathBuf::from("/x"), env(&[]), |_| None);
        assert!(result.is_err());
    }

    #[test]
    fn process_env_overrides() {
        let vars: HashMap<&str, &str> = HashMap::from([
            ("FERROPOST_JWT_SECRET", "override"),
            ("FERROPOST_HTTP_PORT", "8080"),
            ("FERROPOST_TRUSTED_PROXIES", "10.0.0.0/8, 192.168.1.1"),
            ("FERROPOST_RUST_JOBS", "maillog, other"),
            ("FERROPOST_DNS_SERVER", "[::1]:5353"),
        ]);
        let cfg = Config::from_sources(
            PathBuf::from("/x"),
            env(&[("HTTP_PORT", "80"), ("HTTPS_PORT", "8443")]),
            |k| vars.get(k).map(|v| (*v).to_owned()),
        )
        .expect("config");
        assert_eq!(cfg.jwt_secret, "override");
        assert_eq!(cfg.http_port, 8080);
        assert_eq!(cfg.https_port, 8443);
        assert_eq!(cfg.trusted_proxies.len(), 2);
        assert_eq!(cfg.dns_server.map(|server| server.port()), Some(5353));
        assert!(cfg.runs_job("maillog") && cfg.runs_job("other") && !cfg.runs_job("x"));
        let all = Config::from_sources(PathBuf::from("/x"), env(&[]), |k| match k {
            "FERROPOST_RUST_JOBS" => Some("all".to_owned()),
            "FERROPOST_JWT_SECRET" => Some("s".to_owned()),
            _ => None,
        })
        .expect("config");
        assert!(all.runs_job("campaigns") && all.runs_job("log_maintenance"));
    }

    #[test]
    fn invalid_port_is_an_error() {
        let result = Config::from_sources(
            PathBuf::from("/x"),
            env(&[("DBPASS", "a"), ("HTTP_PORT", "eighty")]),
            |_| None,
        );
        assert!(result.is_err());
    }
}
