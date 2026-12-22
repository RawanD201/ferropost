# Ferropost

Open-source email marketing platform & mail server (AGPL-3.0; credits in `NOTICE`). Handles bulk sending, campaigns, contact management, warmup, and analytics. The core is Rust (`core-rs/`). `update.sh` converts installs that still use BillionMail's names.

## Project Structure

```
core/
├── frontend/src/
│   ├── views/          # Page components
│   ├── components/     # Reusable UI components
│   ├── store/          # Pinia store modules
│   ├── api/modules/    # API client modules
│   ├── router/         # Vue Router + module routes
│   ├── hooks/          # Composables
│   ├── utils/          # Utilities (base, data, time, storage)
│   ├── features/       # Feature-specific components (EmailEditor)
│   └── i18n/           # Internationalization (en, zh, ja)
├── languages/          # Translations
├── public/html/        # Public subscribe and unsubscribe pages
├── template/           # Email templates
└── manifest/           # Console version
core-rs/                # The core (see core-rs/README.md)
├── crates/domain/      # Pure types and rules, no IO
├── crates/common/      # Config, shared .env reader, i18n
├── crates/store/       # Postgres (sqlx) + Redis (fred) queries, schema migrations
├── crates/app/         # Shared HTTP layer: AppState, edge, auth/RBAC, envelope, request parsing, Docker/Postfix access
├── crates/audience/    # Contacts, groups, tags, templates, subscriptions
├── crates/campaigns/   # Campaigns and their sender, send API, tracking, overview
├── crates/mailserver/  # Domains, DKIM, certificates, relays, mailboxes, Postfix, dedicated IPs, blocklists
├── crates/askai/       # AskAI providers, projects, chats
├── crates/sender/      # Mail composition: templates, tracking links, unsubscribe tokens, SMTP to Postfix
├── crates/api/         # Router over the route crates, settings, sign-in, console files, Roundcube
├── crates/jobs/        # Background jobs that need no app state
└── crates/server/      # ferropost binary: listeners, TLS/SNI
conf/                   # Mail service configs (postfix, dovecot, rspamd, redis)
Dockerfiles/            # Container definitions
```

## Stack

- **Backend:** Rust (edition 2024), axum, sqlx, fred, PostgreSQL, Redis
- **Frontend:** Vue 3, TypeScript, Pinia, Naive UI, Vitest, pnpm
- **Mail:** Postfix, Dovecot, Rspamd
- **Deploy:** Docker Compose; `images.sh` downloads the images GitHub published for the checkout's exact sources (`.github/workflows/images.yml`: core, postfix, dovecot, rspamd; `checks.yml` and `tests.yml` check pull requests) or builds them (`Dockerfiles/<name>/Dockerfile`; the core's context is the repository root with the allowlist in `.dockerignore`). A new file or folder the core image copies goes in `.dockerignore` and in `Sources` in `images.sh`

## Organization Rules

- Routes → `src/routes/` of a route crate (`audience`, `campaigns`, `mailserver`, `askai`; settings and sign-in in `api`), merged in `crates/api/src/routes/mod.rs`
- Pure rules → `crates/domain`, queries → `crates/store`
- After changing routes or their fields: `python3 core-rs/api-docs.py`
- Frontend views → `core/frontend/src/views/`, one dir per feature; follow the "Design" section of `core/frontend/README.md` (colours only from `styles/variables.scss`, Lucide icons, shared `bt-*` components)
- Tests → next to source files (Rust unit tests, `*.test.ts`); API tests in `core-rs/crates/api/tests/`, one per file
- Single responsibility per file, descriptive names

## Code Quality

After editing ANY file, run:

```bash
# Frontend
cd core/frontend && pnpm run lint && pnpm run typecheck

# Rust
cd core-rs && cargo fmt --check && cargo clippy --all-targets
```

Fix ALL errors before continuing.

## Testing

```bash
# Frontend
cd core/frontend && pnpm test

# Rust (unit; e2e needs FERROPOST_TEST_DATABASE_URL/FERROPOST_TEST_REDIS_URL, see core-rs/README.md)
cd core-rs && cargo test
```

## Bug Memory Rules

- NEVER use the bare domain for mail infrastructure (DNS, certs, DKIM, dedicated IPs). Resolve the mail hostname (e.g. `mail.example.com`) with `ferropost_store::domains::mail_hostname` (DB `a_record`, then `ferropost_domain::mail::mx_hostname_fallback`).
- A new API area needs its module in `MODULES` in `core-rs/crates/domain/src/rbac.rs`.
- Keep the `{success, code, msg, data}` envelope (errors on HTTP 200): the console reads the body only.
- A background job starts behind `config.runs_job("<job>")`; all jobs run by default.
- Tests must never reach the Docker daemon, Let's Encrypt or a real mail server (see `crates/api/tests/common`).

## Commands

- `/test` - Run full test suite
- `/fix` - Lint + typecheck + auto-fix with parallel agents
- `/commit` - Quality checks + AI commit + push
- `/update-app` - Update deps + fix deprecations
