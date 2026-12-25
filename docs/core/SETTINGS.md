# Settings of the core

Part of the [core's guide](../../core-rs/README.md).

Shared settings come from the `.env` at the repository root (`DBPASS`, `REDISPASS`,
`REDISDB`, `HTTP_PORT`, `HTTPS_PORT`, `SafePath`, `IP_WHITELIST_ENABLE`,
`WEB_BASE_PATH`). Changes to `.env` take effect within about 2 seconds,
without a restart. Settings of the core itself use `FERROPOST_*` process variables:

| Variable | Default | Purpose |
|---|---|---|
| `FERROPOST_ROOT` | current dir | Core directory (`languages/`, `public/`, `logs/`) |
| `FERROPOST_ENV_FILE` | `$FERROPOST_ROOT/../.env` | Shared env file |
| `FERROPOST_DATABASE_URL` | unix socket `../postgresql-socket` | Override for development |
| `FERROPOST_REDIS_URL` | `redis:6379` (container) / `127.0.0.1:26379` | Override for development |
| `FERROPOST_HTTP_PORT` / `FERROPOST_HTTPS_PORT` | `.env` values, then 80/443 | Listener ports |
| `FERROPOST_SSL_DIR` | `/etc/ssl/mail` | Default and per-domain certificates |
| `FERROPOST_CONF_DIR` | `$FERROPOST_ROOT/../conf` | Configuration files shared with the mail services |
| `FERROPOST_DB_MAX_CONNECTIONS` | 20 | Size of the database connection pool |
| `FERROPOST_TRUSTED_PROXIES` | none | CIDRs allowed to set `X-Forwarded-For` (e.g. a reverse proxy in front). In `.env`, passed on by `docker-compose.yml` |
| `FERROPOST_SERVER_IP` | looked up online (kept for an hour; a failed lookup is retried after a minute) | Public IP always allowed by the whitelist. In `.env`, as above |
| `FERROPOST_JWT_SECRET` | `DBPASS`+`REDISPASS` | Signs the login tokens |
| `FERROPOST_ACCESS_LOG_DIR` | `$FERROPOST_ROOT/logs` | fail2ban access log directory |
| `FERROPOST_RUST_JOBS` | `all` | [Background jobs](JOBS.md) to run; `none` for none |
| `TZ` | `UTC` | Time zone of dashboard chart buckets |
| `FERROPOST_POSTFIX_CONTAINER` | `ferropost-postfix` | Container queried for the deferred queue (`none` disables) |
| `FERROPOST_DOVECOT_CONTAINER` | `ferropost-dovecot` | Container where `doveadm` runs (`none` disables) |
| `FERROPOST_ACME_DIRECTORY` | Let's Encrypt | ACME directory certificates come from (e.g. its staging directory) |
| `FERROPOST_ACME_CA` | public roots | Root certificate (PEM file) of a private ACME server |
| `FERROPOST_DNS_SERVER` | the system's | DNS server to ask, as `<address>:<port>` (tests use a stand-in) |
| `FERROPOST_CLOUDFLARE_API` | Cloudflare's | Address of Cloudflare's API (tests use a stand-in) |
| `FERROPOST_RSPAMD_URL` | `http://rspamd:11334` (container) / `http://127.0.0.1:21334` | rspamd's controller, behind `/rspamd/` |
| `FERROPOST_RSPAMD_CONTAINER` | `ferropost-rspamd` | Reloaded when DKIM keys or signing change (`none` disables) |
| `FERROPOST_CORE_CONTAINER` | `ferropost-core` | This container; its image runs the dedicated-IP helper on the host (`none` disables) |
| `FERROPOST_FETCH_PRIVATE` | off | Lets AskAI fetch private addresses (development and tests only) |
| `FERROPOST_PHP_FPM_SOCKET` | `$FERROPOST_ROOT/../php-sock/php-fpm.sock` | PHP-FPM serving Roundcube |
| `FERROPOST_WEBMAIL_ROOT` / `FERROPOST_WEBMAIL_SCRIPT_ROOT` | `$FERROPOST_ROOT/../webmail-data` / `/var/www/html` | Roundcube's files here and as PHP-FPM sees them |
| `FERROPOST_DOCKER` | on | `none` keeps every call away from the Docker socket (tests, development) |
| `FERROPOST_MAILLOG_PATH` | `$FERROPOST_ROOT/../logs/postfix/mail.log` | Postfix log to ingest |
| `FERROPOST_SMTP_HOST` / `FERROPOST_SMTP_PORT` | `postfix` (container) / `localhost`, 25 | Where subscription mail is submitted |
| `RUST_LOG` | `info` | Log filter |
