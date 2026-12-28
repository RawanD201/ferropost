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

## More about the core

| Page | What is in it |
|---|---|
| [How it behaves](../docs/core/BEHAVIOUR.md) | Rules worth knowing before you change something: access, contacts, sending, mail server, settings, files, AskAI |
| [Routes](../docs/core/ROUTES.md) | What each group of routes does |
| [Background jobs](../docs/core/JOBS.md) | What runs by itself, and when |
| [Settings](../docs/core/SETTINGS.md) | `.env` and the `FERROPOST_*` variables |
| [Images, install and update](../docs/core/DEPLOY.md) | How images are built and published, and what the scripts promise |
| [Threat model](../docs/THREAT_MODEL.md) | What is protected, and from whom |

A change to one of these belongs in the same commit as the code.

## Develop and test

[CONTRIBUTING.md](../CONTRIBUTING.md) has the commands. Tests that need
PostgreSQL and Redis run when `FERROPOST_TEST_DATABASE_URL` and
`FERROPOST_TEST_REDIS_URL` are set, and create the database's tables anew.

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

A new table is named after what it holds, in the plural and without a prefix
(`automations`, `mail_copies`). The names with `bm_` and `mailstat_` are from
older versions and stay: renaming a table would break going back to one.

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
   file), and run `python3 core-rs/api-docs.py`. Its check on GitHub also
   fails when no test calls a route.

