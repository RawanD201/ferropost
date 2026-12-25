# Ferropost core (`core-rs`)

Ferropost is a free email marketing platform and mail server, licensed under
AGPL-3.0 (credits are in [`../NOTICE`](../NOTICE)). `core-rs` is its core,
written in Rust. It serves every route and job itself.

The `ferropost` binary is the whole core: it terminates HTTP/HTTPS on the
console ports, serves the API, the console's files and Roundcube, and runs
the background jobs. The console is a Vue app (`../core/frontend`).

```
browser ─► ferropost :80/:443 ─┬─► native route (Rust)  ─► Postgres / Redis
                               ├─► console files, Roundcube (PHP-FPM)
                               └─► anything else: 404
```

Every request first passes the **edge** (`crates/app/src/edge.rs`). It resolves
the client IP, strips `WEB_BASE_PATH`, enforces the IP whitelist and the safe
entrance (SafePath), and writes the fail2ban access log.

## Layout

| Crate | Purpose |
|---|---|
| `crates/domain` | Types and pure rules (RBAC path mapping, paging, web paths, mail naming), and `clock`: the time now and every form of a date. No IO. |
| `crates/common` | `Config`, the shared `.env` reader, i18n (`../core/languages`). |
| `crates/store` | Postgres (sqlx) and Redis (fred) queries, and the schema migrations. |
| `crates/app` | The HTTP layer every route crate shares: app state, edge, JWT auth, RBAC, response envelope, request parsing, audit log, the proxy to rspamd, access to Docker, Postfix, maildirs and DNS. |
| `crates/audience` | Contacts, groups, tags, email templates, the subscribe and unsubscribe flows and their public form, abnormal recipients. |
| `crates/campaigns` | Campaigns and their sender, the send API and its queue, open and click tracking, the overview. |
| `crates/mailserver` | Domains and DNS records, DKIM, certificates and ACME, relays, mailboxes, BCC and forwarding, Postfix's queue and settings, dedicated IPs, blocklist checks. |
| `crates/askai` | AskAI: AI providers, brand projects read from their sites, chats that design templates. |
| `crates/api` | The whole API put together: the router over the route crates, settings, sign-in, languages, the operation log, the console's files, Roundcube, start-up work. Re-exports the other crates' modules under their old paths. |
| `crates/jobs` | Background jobs that need no app state (mail-log ingestion, aggregation, warmup, log upkeep). |
| `crates/sender` | Mail composition: templates, spintax, signed tracking links, unsubscribe tokens, SMTP to Postfix. |
| `crates/server` | `ferropost` binary: listeners, TLS/SNI certificates, graceful shutdown. |

## Background jobs

Every job runs unless `FERROPOST_RUST_JOBS` names only some of them
(comma-separated).

| Job | Notes |
|---|---|
| `maillog` | Follows `logs/postfix/mail.log` with a file cursor stored in the same transaction as the rows (exactly once; finishes the rotated file, `mail-<date>.log`, which stays uncompressed for a day; on an older install it starts where that one stopped). Copies local deliveries every minute with a one-hour overlap. |
| `warmup` | Hourly (and at start-up): re-scores each sending IP in warmup and each of its eight provider groups from delivery, bounce, open, click and complaint data, then moves the warmup period and progress along. One aggregate query per score; a lock keeps a pass from running twice. |
| `campaigns` | Sends campaigns from the `recipient_info` queue (claims with `SKIP LOCKED`, each submission recorded as it finishes, claims released after a restart), one worker per due campaign, one sender process at a time. Refreshes each campaign's delivery counts every minute, large ones less often (a second per thousand recipients, at most 15 minutes). Pausing and changing the speed act on this sender. |
| `automations` | Takes people through automatic email series: whose next step is due goes into the queue of that step's mail, which `campaigns` sends. |
| `api_mail` | Sends mail queued through the send API (`api_mail_logs`) continuously, woken as soon as the API queues mail, with the same claim-and-settle queue as campaigns. |
| `mailboxes` | At start-up lower-cases addresses and, once per install, writes missing `maildirsize` files, and logs mailboxes with a `+` in the name, which get no mail. Hourly: reads every `maildirsize` into `used_quota` and the domain totals, and mails 90%/95% quota alerts (once a day per level, across restarts). Daily, when the console turned it on: has Dovecot delete the mail that was in Trash or Junk longer than the chosen days. |
| `relay` | At start-up runs a one-off `main.cf` migration for older installs (their marker file) and writes the relays to Postfix. Every 5 minutes tests each active relay's connection and login; the console shows the result. Every 5 minutes also retries a Postfix update that failed. |
| `mail_services` | Five seconds after start-up checks `main.cf` (server name, header checks that hide authenticated senders' IPs, a real `myhostname`) and reloads Postfix only if it changed. Every 5 minutes retries a BCC map update that failed. |
| `ssl` | Every 12 hours renews certificates this server obtained with a third of their lifetime left (uploaded ones in their last week), obtains missing mail host certificates (a failed host is retried after a day), and at start-up gives Dovecot the certificates Postfix's SNI table lists. |
| `multi_ip` | Three seconds after start-up replaces the host's SNAT rules (dedicated network → sending IP) in one privileged helper run, removing stale ones even when no dedicated IP is left. |
| `blacklist` | Once a day (first pass ten minutes after start-up, then 24 hours after the last one, across restarts) checks every mail host's address on the DNS blocklists, three hours apart for up to eight domains, and mails the alert recipients about a listing. Honours the automatic-scan switch. |
| `domains` | At start-up makes missing DKIM keys, rewrites rspamd's `dkim_signing.conf` and its list of hosted domains (`rspamd-data/ferropost_domains`) only if they changed and makes existing private keys readable by rspamd only. Every 5 minutes checks every domain's DNS records (cached for the domain list) and makes keys that went missing. Every 5 minutes also retries an rspamd restart that failed. |
| `askai` | Reads the brand site of every AskAI project not read yet, every 10 minutes (a new project is read at once). |
| `log_maintenance` | Ten minutes after start-up and then daily, gzips the core's logs from before today, keeps the newest thirty of each kind and packs operation-log days older than a month into `.tar.gz`. fail2ban is told about each new day's access log as `ferropost` creates it. |
| `webhooks` | Every 2 seconds sends waiting events to the webhooks' addresses, oldest first and up to 100 per signed request. A failed address is tried again after 30 seconds, doubling up to an hour; its events are dropped after three days. |
| `statistics_retention` | Fifteen minutes after start-up and then daily, deletes delivery, open and click statistics older than the console's setting (two years by default, 0 keeps all), in small batches. Who was written to (`recipient_info`, `api_mail_logs`) stays: unsubscribe links are checked against it. |
| `abnormal_recipient` | Every 30 minutes counts one more failure for each address that bounced since the last pass, as far as the mail log has been stored (latest reason kept, one statement); campaigns skip an address at 3. |

## Routes

| Route | Notes |
|---|---|
| `/api/contact/group/*` (all 12 routes) | Create, import, export, update, delete, list, all, info, merge and counts. Create-and-import is one transaction; imports are one statement each and skip or overwrite duplicates; list counts subscribers in one query; export adds Excel; `info` fills unset subscription settings with the built-in defaults. |
| `/api/contact/*` (all 10 routes) | `delete_filtered` deletes what a filter finds, if the number is still the one the console showed. Edits and moves keep the rows (tags, history) of groups an address stays in; deletes remove tag assignments; bulk tagging is one statement; the trend no longer skips months. |
| `/api/email_template/*` (all 8 routes) | Unique names decided by the constraint; `copy` picks the next free `_bak` name; deleting a missing template is a 404; the content check ignores void elements such as `<br>`. |
| `/api/automation/*` (6 routes) | Automatic email series: list, find (steps with their results), people, save, start or pause, delete. |
| `/api/batch_mail/task/*` (13 routes), `/api/batch_mail/tracking/*` (2) | Campaigns: create, update, delete, list, find, pause, resume, speed, test mail, spam score (rspamd's `/checkv2`, without the rules about the delivery itself), send counts, stats, delivery logs. The `campaigns` job (above) sends them. |
| `/api/login`, `/api/aapanel/sso`, `/api/logout`, `/api/refresh-token`, `/api/get_validate_code` | Signing in and out. Tokens carry a session ID, so logout ends the whole session. |
| `/api/abnormal_recipient/*` (all 8 routes) | Blocklist of failing addresses: list, add, delete, clear, the automatic-scan switch, and the background group scan (MX check) with its log. |
| `/api/languages/get` (public), `/api/languages/set` | The console language. `set` needs a login (no permission). |
| `/subscription/form` (public page) | Hosted form to subscribe to the groups marked as public. |
| `/api/mailbox/*` (all 12 routes) | Create, batch create, update, delete, list, all, export, import, and copying the mail of a mailbox on another IMAP server (start, stop, status). Keeps the maildir and its quota file in step with the database and asks Dovecot to recount usage. The mail of a deleted mailbox stays as `<name>#deleted-<time>`, where a new mailbox with that address does not see it. |
| `/api/received_mail/*` (all 3 routes) | The mail in Inbox and Junk of all mailboxes, newest first: list and search, one message, one attachment. Read from the maildirs and never changed, so mail stays unread for its owner. Administrators only; opening a message goes to the operation log. |
| `/api/batch_mail/api/*` (all 7 routes) | Send-API keys (list, create, update, delete, stats) and queueing mail with one (`send`, `batch_send`: public, `x-api-key` header, error codes 1001–1006). A call may give its own `subject`, `html`, `reply_to` and `attachments` (10 files, 10 MB together, and 1 GB over all recipients of the call); the API's subject and template are used otherwise. |
| `/api/unsubscribe/one_click` (public) | RFC 8058 target of the `List-Unsubscribe` header campaign mail now carries: a POST unsubscribes from the campaign's group, a GET shows the usual page. |
| `/api/unsubscribe`, `/api/unsubscribe/user_group`, `/api/unsubscribe_new` (public) | Also accept older installs' links in people's inboxes, with extra checks. Listing an address's groups needs that address's unsubscribe link. The one-click route sends the group's "you're unsubscribed" mail with a resubscribe link. |
| `/api/subscribe/submit`, `/api/subscribe/confirm` (public) | Forms post as before (form or JSON, values in the query or body). Addresses are validated, attributes are limited and never change an existing contact, double opt-in always goes through confirmation, and one confirmation mail per address and group goes out per 10 minutes. Mail is sent as `noreply@<default domain>`, creating that mailbox on first use. |
| `/pmta/<token>` (open pixel, click redirect) | Also accepts older installs' links. Counts an event and redirects only for mail this server sent, and only to `http`/`https`; stores the clicked URL; activity updates are immediate. |
| `/api/overview`, `/api/overview/failed` | Three queries instead of one per tile and chart; buckets generated in the server time zone (`TZ`) with calendar months; campaign filter counts each message once. |
| `/api/operation_log/*` (all 4 routes) | Usernames by join. Output logs are read backwards from the end, so a page costs only the lines returned and long lines no longer drop a whole file. |
| `/api/relay/*` (all 6 routes) | SMTP relays: list, add, edit, delete, unbound domains, connection test. Writes `master.cf`, `main.cf`, `sasl_passwd` and the pgsql maps, reloading Postfix only when they change, and rspamd's DKIM signing (relayed domains are signed by the provider). The suggested SPF record is the published one with the relay added. |
| `/api/services/*`, `/api/mail_bcc/*`, `/api/mail_forward/*`, `/api/postfix_queue/*` (all 19 routes) | Mail services: the editor for Postfix's, Dovecot's and rspamd's main configuration file (checked by the service before it stays), BCC rules and their Postfix maps, mail forwarding (`alias`), the deferred queue and Postfix's queue settings. |
| `/api/ssl/apply_cert`, `/api/ssl/console_apply_cert`, `/api/ssl/get_cert_list`, `/api/domains/set_ssl`, `/api/domains/get_ssl`, `/.well-known/acme-challenge/*` | Mail host and console certificates: Let's Encrypt over HTTP-01 (challenges answered here) or, for a host in a zone of the connected Cloudflare account, DNS-01; uploads, and installation in Postfix's and Dovecot's SNI. |
| `/api/multi_ip_domain/apply`, `/api/multi_ip_domain/test` | Dedicated sending IPs: writes `docker-compose_addnetwork.yml` on the host and Postfix's transports (undone on failure), and checks a domain's address and SPF records for its IP. |
| `/api/settings/cloudflare*`, `/api/domains/cloudflare*` (5 routes) | Cloudflare: connect an account with an API token (administrators; the token is never sent back), show which records a domain's zone lacks, and set them. Nothing is deleted: an MX record of another service, aliases and doubled records are reported, not changed. |
| `/mail/config-v1.1.xml`, `/.well-known/autoconfig/mail/config-v1.1.xml`, `/autodiscover/autodiscover.xml`, `/mail/apple.mobileconfig` | How Thunderbird, Outlook and Apple Mail find a mailbox's servers. Open to anyone, also past the safe entrance; the answer is the same whether the mailbox exists or not. |
| `/api/domains/*` (the other 8 routes) | Sending domains: create, update, brand flag, delete, list, all, refresh DNS records, default domain. A new domain gets five system mailboxes, its DKIM keys and its mail host certificate. |
| `/api/domain_blocklist/check`, `/api/domain_blocklist/logs` | Checks a mail host on 139 DNS blocklists in the background and serves the check's log. |
| `/api/askai/supplier/*` (all 15 routes) | AI providers and their models, in files under `conf/supplier/` (built-in providers copied from the templates). |
| `/api/askai/project/*` (all 23 routes), `/media/*` (public) | AskAI brand projects in files under `conf/askai/`: details, company profile, style, sitemap, footer, prompt, knowledge base and images. Images are stored and served here. |
| `/api/askai/chat/*` (all 9 routes) | AskAI chats designing email templates, streamed as server-sent events, in files under `conf/chat/`. |
| Console files, `/roundcube/*` | The built console (`public/dist`), the subscription pages (`public/html`) and `index.html` for the console's own routes; Roundcube through PHP-FPM's FastCGI socket. `/swagger` and `/api.json` show the API's documentation while the switch in Settings is on; `python3 core-rs/api-docs.py` generates it from the routes' source, and CI fails when it is out of date. |
| `/rspamd/*` | rspamd's web interface, logged in with the controller password, for admins (a cookie bound to their login session). |
| `/api/settings/*` (all 18 routes) | System settings: the config page, `.env` keys, the IP whitelist, the console certificate, the reverse-proxy URL, the API token, how long statistics and the mail in Trash and Junk are kept, the API docs switch, blacklist switches and the alert mailbox. Applied at once, without a restart, except `RETENTION_DAYS`: the mail containers read it when they are created (`docker compose up -d`). |
| `/api/account/*` (all 7 routes) | Console users: list, add, edit, delete, turn off someone's two-step sign-in (administrators, never with an API token), and one's own account and password. What each role may do is in `crates/domain/src/roles.rs`; a route not named there is for administrators only. The main administrator, whose login is in `.env`, cannot be changed or deleted here. |
| `/api/webhooks/*` (all 5 routes) | Webhooks: list, add, edit, delete, send a test. Events are stored in the transaction that records what they report (see [`docs/WEBHOOKS.md`](../docs/WEBHOOKS.md)). The addresses may be private ones, so a system on the same network can be told; only the HTTP status of an answer is shown. |
| `/api/docker_api/*` (all 3 routes) | The platform's containers: list, usage (as `docker stats` computes it), restart. |
| `/api/file/download`, `/api/file/read` | Not implemented: answers 501. |
| `/api/tags/*` (all 6 routes) | List: one query with a join instead of N+1 group lookups, literal keyword match. Writes: the unique constraint decides duplicates; bulk tagging is one all-or-nothing statement and matches addresses case-insensitively. |

Nothing else is served: an unknown `/api/` route gets the 404 envelope.

## Configuration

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
| `FERROPOST_RUST_JOBS` | `all` | Background jobs to run (see above); `none` for none |
| `TZ` | `UTC` | Time zone of dashboard chart buckets |
| `FERROPOST_POSTFIX_CONTAINER` | `ferropost-postfix` | Container queried for the deferred queue (`none` disables) |
| `FERROPOST_DOVECOT_CONTAINER` | `ferropost-dovecot` | Container where `doveadm` runs (`none` disables) |
| `FERROPOST_ACME_DIRECTORY` | Let's Encrypt | ACME directory certificates come from (e.g. its staging directory) |
| `FERROPOST_ACME_CA` | public roots | Root certificate (PEM file) of a private ACME server |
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

## Develop and test

```bash
cd core-rs
cargo fmt --check && cargo clippy --all-targets   # must be warning-free
cargo test                                        # unit tests, no services needed

# End-to-end tests against real Postgres/Redis (schema is recreated):
docker run -d --rm --name bmrs-test-pg -e POSTGRES_PASSWORD=test -e POSTGRES_USER=ferropost \
  -e POSTGRES_DB=ferropost -p 127.0.0.1:55432:5432 postgres:17-alpine
docker run -d --rm --name bmrs-test-redis -p 127.0.0.1:56379:6379 redis:8.12-alpine --requirepass test
FERROPOST_TEST_DATABASE_URL=postgres://ferropost:test@127.0.0.1:55432/ferropost \
FERROPOST_TEST_REDIS_URL=redis://:test@127.0.0.1:56379/1 cargo test --tests
```

Mail the tests trigger goes to an SMTP sink inside the test process (see
`crates/api/tests/common`), so no mail server is needed and nothing leaves
the machine. The tests build the schema from the store's migrations, the
same ones the server applies.

## Database schema

`crates/store/migrations/` holds the schema; `ferropost` applies it at
start-up (`ferropost_store::migrate`). The first migration applies
to a new database and to an older install's, including the move of relays
from before `bm_relay_config`. Later changes go in new files: an applied
migration must never change.

## Build and deploy

`install.sh` and `update.sh` run `images.sh get`, which downloads the
images GitHub published for the checkout (`core`, `postfix`, `dovecot` and
`rspamd`), or builds them on the server when there are none
(`docker compose build <name>`).

`.github/workflows/images.yml` publishes them as
`ghcr.io/rawand201/ferropost/<name>` for amd64 and arm64 on pushes to `main`,
the core once the Rust tests pass. The tag is a hash of the committed files
the image is made from (`images.sh key <name>`), so a server only gets images
of its own code. With local changes to those files, or with
`FERROPOST_BUILD=1`, it builds instead. The workflow rebuilds every image
weekly under the same tags, for security updates in the base images; run it
by hand with `force` to do so at once.

`Dockerfiles/core/Dockerfile` has three stages:

- **console:** `pnpm install --frozen-lockfile` and `pnpm build` (Node 26,
  pnpm 12.28.0). Dependencies' install scripts stay off; the list is in
  `core/frontend/pnpm-workspace.yaml`, as pnpm stops an install on scripts
  nobody decided on.
- **core:** a static musl `ferropost` (`cargo build --release --locked`). The
  dependencies are compiled first against empty crates, in their own layer,
  so a code change recompiles only the workspace.
- **runtime:** Alpine with supervisord running `ferropost`, fail2ban and
  crond.

The build context is the repository root, which on a server also holds the
mail, the databases, the keys and `.env`; `.dockerignore` is an allowlist of
the files the image copies. Compose names the images `ferropost/<name>:local`
with `pull_policy: never`: it builds one when it is missing and never
pulls it itself, so only `images.sh` can bring in a published one.
`update.sh` gets every new image (mail services and core) while the old
containers keep running, so a failed download or build stops nothing, then
restarts. Before
stopping anything it tags the images being replaced as
`ferropost/<name>:previous`, dumps the database to `backup/` (the last three
are kept) and writes what to go back to in `backup/.rollback`. After the start
it waits for the core to answer (at most five minutes) and for every container
to stay up (at most three). If one does not, it exits with an error and prints
the commands to go back. The images kept by the update before are removed only
after a successful one.

`ferropost backup` and `ferropost restore` are in `ferropost.sh`; a new data
folder has to be added to `BACKUP_FOLDERS` there.

`checks.yml` checks formatting, clippy, the scripts and `docker-compose.yml`
on pull requests and pushes to `main`. `tests.yml` runs the Rust and console
tests, for pull requests and before `images.yml` publishes the core.

An older core starts on a database a newer one migrated (`migrate` leaves
migrations it does not know alone). That is safe while migrations only add
tables and columns; a migration that changes or removes one breaks going
back, and its release notes must say so.

The Dockerfile uses only classic instructions (no cache mounts): without the
buildx plugin, Compose builds with Docker's classic builder.

The scripts need Docker Compose v2 (the `docker compose` plugin, or a
standalone `docker-compose` 2 or later). `install.sh` installs Docker from
Docker's package repositories only; where that fails it stops and points to
Docker's instructions. `.env`, `ferropost.conf` and the private keys are
readable by root only; `update.sh` also applies this to older installs, so
run `docker compose` as root. Roundcube's generated `config.inc.php` and
`config.docker.inc.php` hold the database password too: readable by root and
its web server's group (82).

`ferropost fix_multi_ip` removes the dedicated IP networks from the current
`docker-compose.yml`. `ferropost multi_ip` refuses a generated file made from
another version of it: apply the IPs in the console again first.

The first build compiles every dependency; later ones recompile only
Ferropost's crates (about six minutes on two desktop cores, longer on a slow
server). The largest compiler process, for `ferropost-api`, needs about
2.5 GB of memory, so `images.sh` starts a build only with 3 GB of free memory and swap
(`FERROPOST_BUILD=1` builds anyway); an update leaves the running version in
place. This is why the release profile keeps Cargo's defaults:
thin LTO with one codegen unit needed 3.8 GB.

## Adding a route

1. Put pure rules in `domain`, queries in `store`, and handlers in
   `src/routes/<area>.rs` of the route crate it belongs to (`audience`,
   `campaigns`, `mailserver`, `askai`, or `api` for settings and sign-in).
   Merge its router in `ferropost-api`'s `routes::router`.
2. Keep the envelope: success is `{"success": true, "code": 0, ...}`. Errors
   use HTTP 200 with `code` 401/403/412/500, because the frontend reads the
   body only. Request types default every field; `validate` checks them.
   Messages go through `state.i18n.tr` in English; `../core/languages` has the
   translations.
3. Record writes with the `Audit` extractor. A new area needs its module in
   `MODULES` (`crates/domain/src/rbac.rs`). Other roles than the
   administrator can use it once `crates/domain/src/roles.rs` names it.
4. Work that repeats is a job: a `spawn` guarded by `config.runs_job`.
5. Add unit tests for the rules and an integration test file in
   `crates/api/tests/` (shared harness in `tests/common/`, one test per
   file), and run `python3 core-rs/api-docs.py`.

## How it behaves

Rules worth knowing before changing something. Most are there for security or
so mail is never lost or sent twice.

### Access

- **Client IP:** `X-Forwarded-For` and similar headers count only from a peer
  in `FERROPOST_TRUSTED_PROXIES`; from anyone else they could fake an address
  on the IP whitelist.
- **Safe entrance:** a signed `ferropost_entrance` cookie bound to the current
  SafePath. Changing SafePath invalidates it. `/pmta/` (open and click
  tracking) and ACME challenges are exempt.
- **Tokens:** a refresh token is not accepted as an access token and works
  once. If Redis is unreachable, the revocation check fails closed. Tokens of
  disabled or deleted accounts stop working within 20 seconds. Logout ends
  both tokens; a new password, set in the console or with
  `ferropost.sh change-password`, ends every session opened with the old one, the
  rspamd interface included. The API token is not affected.
- **Sign-in:** failed logins and captchas are counted in Redis per real client
  IP (an IPv6 client is its /64), before the password is checked, so parallel
  logins cannot get around the lock of five. An unknown username takes as long to reject as a wrong
  password. A captcha works once.
- **API token:** only the token issued last works, for a year unless another
  period is chosen. Only an admin who signed in makes a new one or changes the
  admin's login; a token can do neither. Tokens from before that have no
  end; the console says so. It opens no rspamd interface: that needs a login
  session.
- **rspamd interface:** needs an admin's signed cookie bound to the login
  session. The console's cookies and token are not passed to rspamd.
  The cookie lasts a day at most.
- **Operation log:** keeps the request payload only, without headers, tokens,
  passwords or keys.
- **Errors:** internal errors return a generic message and are logged.
  Business errors carry a code (400 rejected, 404 not found, 409 conflict).
  Empty lists are `[]`, and `page_size` is capped at 1000.
- **Connections:** a client may hold 512 open, a trusted proxy any number.
  An HTTP/2 connection may have 32 requests open. Public routes (sign-in,
  subscribe, unsubscribe, tracking) take bodies up to 64 KB, which must arrive
  within 30 seconds.
  One that sends nothing for 30 seconds is closed; HTTP/2
  connections are pinged every minute. Renewed per-domain certificates are
  loaded within 5 minutes, without a restart. Without a default certificate an
  in-memory self-signed one is used.

### Contacts

- **Edits** change only the fields they receive, here and in the other areas.
  Editing or moving a contact keeps the rows of groups it stays in, with their
  tags and history. Deleting a group or a contact also removes its tags'
  assignments.
- **Import:** every address is checked, duplicates are skipped, and a failed
  import leaves no empty group. **Merging** keeps each contact's confirmed
  status and newest attributes.
- **Public groups:** `/subscription/form` shows and joins only groups whose
  "Public subscribe page" setting is on (off by default). A group's own
  subscribe form works either way.
- **Subscribe form:** it is public, so it never changes an existing contact:
  attributes (50 per submission, 1000 characters each, without `<` and `>`, 64 KB in all)
  are kept only for an address new to the group. One confirmation or welcome
  mail per address and group goes out per 10 minutes; `+tag` addresses, and
  Gmail ones that differ in dots, count as one. A client (an IPv6 one is its
  /64) may submit 100 forms in 10 minutes. On a double opt-in list, someone who left is re-added
  only after confirming again. Confirmation links from older installs are
  refused, as they can be forged.
- **Unsubscribe links** are signed with a random secret. Older installs' links
  used a secret derived from fixed defaults, so they are accepted only for an
  address that received that campaign or is in that group. Listing an
  address's groups needs a valid link for it.
- **Abnormal recipients:** a manual block always blocks. The group scan
  accepts domains with only an address record (RFC 5321 implicit MX), treats a
  null MX as unreachable, and never acts on a domain whose lookup failed.

### Sending

- **Templates** use the Go template language (`gtmpl`), as they always did, so
  existing templates render the same. A message is rendered once: template
  syntax inside a contact's own attributes is never run. Templates have
  limits (100 levels of nesting, 3 nested `range`s, 32 MiB of output); one
  that exceeds them counts as failed to render.
- **Outgoing mail** has encoded headers that cannot be injected, a plain-text
  part next to the HTML, and a TLS session to Postfix. The core submits as each
  sender, so mailbox passwords are also stored reversibly (hex of base64);
  they never leave the server.
- **Campaigns:** the queue survives restarts. Right before each batch the
  sender leaves out people who unsubscribed, were blocked or left the group.
  Mail refused with a temporary error is tried up to six times; while Postfix
  is down, or refuses everyone for now, a campaign waits, and pauses after 15
  minutes. An address stored in two letter cases gets one mail. A deleted template, a
  sender without a mailbox or too many failures pause it too. Mail carries
  one-click `List-Unsubscribe` headers, which Gmail and Yahoo require.
- **Warmup** limits apply per provider group; groups only told apart in the
  statistics count as `other`. A warmup campaign is refused
  when the server's public IP is unknown. Recipients over the limit are put
  off to a turn of their own, up to an hour ahead. A finished warmup stays finished.
- **Send API:** a key sends only as mailboxes on its own domain. Expired keys
  are refused, and people who unsubscribed from the API's group are not
  mailed. Mail queued while Postfix is down waits up to 24 hours. An empty IP
  whitelist allows everyone. Switching a key off also holds the mail it
  queued; deleting the key drops it. `batch_send` takes at most 50,000
  recipients and 512 MB of `attribs` over all of them.
- **Tracking links** are signed, and redirect only to `http` or `https`.
  Older installs' links carry their own key, so anyone can forge one: they
  count and redirect only for a message ID this server logged before its
  first migration, which is older than any signed link. Unsubscribe links are
  not click-tracked.
- **Mail log:** each line is counted exactly once, across restarts and
  rotation. Charts use one time zone (`TZ`) and calendar months.

### Mail server

- **Mailboxes:** new passwords are hashed with SHA512-CRYPT; older MD5-CRYPT
  hashes keep working. A password is shown only when the mailbox is created,
  and an export holds hashes: users keep their passwords on a new server, but
  a mailbox that sends campaigns needs a new one there. An imported mailbox
  without a password gets a random one.
- **Mail sessions:** a new password set in the console, switching a mailbox off
  and deleting it (or its domain) end its open IMAP and POP3 sessions.
- **Password guessing:** Dovecot asks the core before each IMAP, POP3 or SMTP
  login (`/__ferropost/login-policy`, with a key made from `REDISPASS`) and
  reports wrong passwords; the webmail counts too, through the Roundcube
  plugin `ferropost_login` (`conf/webmail/plugins`), which reports each failed
  sign-in to the core; five sign-ins per client are checked at a time. 20 different wrong
  passwords within an hour block the client for an hour. The same wrong
  password counts once. Private addresses and the Docker network are never
  blocked. Without the core or Redis, logins go on. With an IPv6
  `BIND_ADDRESS`, Docker shows every client with an internal address, so these
  limits do not apply; the default opens IPv4 only.
- **Dovecot 2.4:** `conf/dovecot/dovecot.conf` holds all settings. The
  container and the core write `conf.d/ferropost/`; your own settings go in
  `conf.d/local.conf`.
- **Sender addresses:** a signed-in user sends only from its own address and
  from aliases, catch-alls and alias domains that deliver to it. Postfix checks
  the envelope sender (`main.cf` says how to turn that off), rspamd that the
  `From:` line names the same address (`Dockerfiles/rspamd/sender.lua`). Mail
  from outside that shows a domain hosted here, or one whose DMARC policy asks
  for it, goes to Junk unless SPF or DKIM proves it. Hosted domains include
  those sent through a relay.
- **Full mailboxes:** Postfix asks Dovecot (`quota-status`, port 10003) and
  refuses mail for a full mailbox with 552. While Dovecot is away mail is
  accepted and queued.
- **Database connections:** Postfix's SQL maps go through `proxymap`
  (`proxy:pgsql:`), which shares its connections between processes.
- **Domains:** a dedicated address is checked before the domain is created.
  Deleting a domain removes its BCC rules, relay binding, dedicated address
  and signing; mail on disk and the DKIM keys stay, so the published records
  still match if it comes back.
- **DNS records** are checked by meaning: SPF is evaluated (RFC 7208) for the
  address mail leaves from, DKIM is compared tag by tag, and two SPF or DMARC
  records fail.
- **DKIM keys** are made here. An existing private key is never replaced; a
  missing public half is derived from it. Private keys belong to rspamd's user,
  mode 0600. Only mail of a signed-in user is signed, never mail that merely
  comes from a private address.
- **Certificates** are renewed with a third of their lifetime left, a failed
  host is retried after a day, and a host without an address record fails
  before Let's Encrypt is asked. An uploaded certificate is kept until its last
  week. A key is installed only with its own certificate, is owner-only, and is
  never sent, logged or listed. Postfix's SNI table is built with `postmap -F`,
  which a `hash:` SNI table needs. Postfix and Dovecot are reloaded, not
  restarted. Not yet run against Let's Encrypt itself.
- **SMTP relays:** passwords are never sent to the console. An edit or test
  without one uses the stored password only for the same server, port and user,
  so it never goes to another server. Two relays on one server each use their
  own login, chosen by sender domain. Port 25 relays use TLS when offered.
- **rspamd away:** Postfix answers "try again" (`smtpd_milters` in `main.cf`)
  instead of taking mail unsigned and unchecked. A new domain or key reloads
  rspamd without such a gap.
- **Blocklists:** links in mail from signed-in users, campaigns included, are
  not looked up (`conf/rspamd/local.d/rbl.conf`); incoming mail is.
- **Failed reloads:** when Postfix, Dovecot or rspamd cannot be reloaded, the
  change (a renewed certificate too) is noted in
  `data/ferropost_reload_*.pending` and retried every five minutes.
- **Dedicated IPs:** host commands run as argument lists in one helper
  container started from the core's own image. SNAT rules are deleted by
  specification, since line numbers move when Docker edits the chain. Postfix
  joins the main network at `<IPV4_NETWORK>.100`.
- **Configuration editor:** a saved `main.cf`, `dovecot.conf` or `rspamd.conf`
  is checked by its service and put back when it fails. Ten backups are kept.
- **Email series:** each step's mail is a campaign (`email_tasks.add_type` 2)
  that never completes and is hidden from the campaign list, so tracking,
  unsubscribing, warmup and results work as for campaigns. Database triggers
  (migration 0015) put people in, so every way into a group counts; everyone
  goes through a series once. A step whose condition does not match is passed
  at once, which makes branches out of a plain list. The next wait starts when
  the mail before it left the queue. A mail that cannot be sent (no mailbox, no
  template) pauses its series, which keeps the reason.
- **Copied mail** is read over IMAP, always encrypted, and written straight into
  the maildir with its date and flags. Nothing changes on the other server.
  The place reached in each folder is kept (table `mail_copy_folders`), so a
  later copy adds only new mail. The password is never stored, so a restart of
  the core ends a copy, and it goes on when someone starts it again. Three
  copies run at a time; messages over 100 MB are left out.
- **Forwarded mail** from outside that leaves the server again gets a return
  address on a domain of this server (`bounce-<random>@…`, table
  `forwarded_senders`), because the next server checks SPF against it. Postfix
  does it with SQL functions (migration 0012) in a detour of its own
  (`forward` and `127.0.0.1:10025` in `master.cf`); `From` and the DKIM
  signature stay, as do copies delivered here. Bounces go back to the original
  sender, whose address Postfix's maps turn to lower case. With several domains
  the oldest one that forwards is used. Unused return addresses go after 30
  days.
- **BCC, forwarding and the queue:** addresses, queue IDs and queue times are
  checked before they reach Postfix. An address has one active BCC rule per
  type, since Postfix copies to one address per key.
- **Blocklists:** lists are asked 16 at a time through the system resolver.
  Spamhaus refuses public resolvers with `127.255.255.x`, which counts as
  invalid: run the core with a local resolver to get answers.

### Settings, files and AskAI

- **`.env` values** are checked against a shell-safe allow-list, since `ferropost.sh`
  sources the file as root. Keys that apply only when `ferropost.sh` recreates the
  containers (ports, time zone, Docker network, fail2ban, database and Redis
  credentials) are refused. The IP whitelist refuses a change that would lock
  out the caller.
- **Docker API:** only the platform's containers are listed or restarted.
- **AskAI** fetches sites from this server, public addresses only, with size
  and time limits. Uploaded images are kept in `data/media/` (PNG, JPEG, GIF,
  WebP and ICO; no SVG). A site that cannot be read is tried three times. Files
  holding API keys are owner-only, and keys are masked in every answer; the
  mask sent back keeps the stored key only for the same scheme, host and port.
- **AskAI chats** answer one question at a time, and a model may fetch five
  pages per answer. HTML in an answer is shown as text; the template preview
  runs in a sandboxed frame without scripts.
- **Console files:** assets under `/static/` are cached for a year, everything
  else is revalidated with an ETag.
- **Roundcube:** only `public_html/index.php` runs, and only `plugins`,
  `program` and `skins` are served (Roundcube addresses them through
  `static.php`), without scripts, hidden files and README/composer files. PHP
  sees the visitor's own address. Signing in works only with the login page's
  plain form.
- **Start-up:** applies the schema migrations, syncs the administrator's login
  from `ADMIN_USERNAME`/`ADMIN_PASSWORD` (which `ferropost.sh change-password` relies
  on), issues the first API token, writes rspamd's controller password and
  makes a self-signed console certificate when there is none.
