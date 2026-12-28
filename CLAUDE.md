# Ferropost

Open-source email marketing platform & mail server (AGPL-3.0; credits in `NOTICE`). Handles bulk sending, campaigns, contact management, warmup, and analytics. The core is Rust (`core-rs/`). `update.sh` converts installs that still use BillionMail's names.

## Planning

All work is planned on GitHub as **Milestone → Epic → Issue**.

- **Never start a new task without an open issue that covers it.** If there is none, create it first. This holds for people, the main agent and every sub-agent, and for problems found on the way.
- **Milestone:** a state the project reaches. **Epic:** an issue with the label `epic` and a goal; it belongs to one milestone. **Issue:** work that can be finished and checked on its own; it is a sub-issue of one epic and has the epic's milestone. Nothing is without its link.
- An issue says why, what to do, and when it is done. It names files and numbers, so that somebody new can start with it.
- Larger plans are made in three rounds: scan the project and set milestones; look again, deeper, and split them into epics; review each epic and split it into issues.
- The plan is never complete. Work found later becomes a new issue, epic or milestone at once, not a note in the code or a chat.
- Take milestones in their order and `high priority` first. For `needs decision`, ask the owner and write the answer in the issue before starting. `needs server` waits for the public test server.
- If an issue turns out to be wrong, correct it before going on. When everything under "Done when" is checked, tick it and close the issue through the commit (`Fixes #12`). Close an epic when its goal is reached.
- `.github/workflows/plan.yml` stops a pull request that names no open issue and looks every week for issues without their epic or milestone.
- Dependabot's pull requests (`.github/dependabot.yml`) need no issue. An update that needs changes in the code does.
- Weaknesses go into a private report (`SECURITY.md`), never into an issue, a commit message or a comment before the fix is out.

```bash
gh issue list --milestone "Core refactoring" --label "high priority"
gh issue create --title "…" --body-file issue.md --label core --milestone "<the epic's>" --parent <epic>
gh issue create --title "…" --body-file epic.md --label epic --milestone "<milestone>"
```

## Agents

- These rules hold for every agent. General and custom sub-agents load this file themselves; Explore and Plan get it from the hook in `.claude/settings.json`. Agents in `.claude/agents/` never set `omitClaudeMd`.
- Whoever starts a sub-agent names the issue it works on and the files it may change. Two agents never change the same file at the same time.
- A sub-agent does nothing outside its issue. It reports other work it finds, and the main agent creates the issues, so that none exists twice.
- The `web-fetch` agent cannot get this file. It reads public pages only: give it no private details.
- Keep this file up to date in the same commit that changes how work is done. Milestones, epics and issues must not contradict it. It stays under 9,500 characters, because hooks cut at 10,000.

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
│   └── i18n/           # Console texts (en, zh, ja, de, tr, pt, vi)
├── languages/          # Server texts, same seven languages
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
scripts/                # common.sh: shared by install.sh, update.sh, ferropost.sh; ferropost/: its commands
tests/mail/             # Trials: real mail through the images and conf/
tests/vm/, tests/speed/ # Trial installations in virtual machines; how fast campaigns go out
Dockerfiles/            # Container definitions
docs/                   # Guides for users, the threat model, pictures; docs/core/ holds the core's rules, routes, jobs and settings
.claude/                # Shared Claude Code settings: the hook that gives sub-agents this file
```

## Stack

- **Backend:** Rust (edition 2024), axum, sqlx, fred, PostgreSQL, Redis
- **Frontend:** Vue 3, TypeScript, Pinia, Naive UI, Vitest, pnpm
- **Mail:** Postfix, Dovecot, Rspamd
- **Deploy:** Docker Compose; `images.sh` downloads the images GitHub published for the checkout's exact sources (`.github/workflows/images.yml`: core, postfix, dovecot, rspamd; `checks.yml`, `tests.yml` and `mail.yml` check pull requests, `packages.yml` compares the packages with the lists of known weaknesses) or builds them (`Dockerfiles/<name>/Dockerfile`; the core's context is the repository root with the allowlist in `.dockerignore`). A new file or folder the core image copies goes in `.dockerignore` and in `Sources` in `images.sh`

## Organization Rules

- Routes → `src/routes/` of a route crate (`audience`, `campaigns`, `mailserver`, `askai`; settings and sign-in in `api`), merged in `crates/api/src/routes/mod.rs`
- Pure rules → `crates/domain`, queries → `crates/store` (a text put together with its `sql!`, never `format!`), the time and the forms of dates → `ferropost_domain::clock` only
- After changing routes or their fields: `python3 core-rs/api-docs.py`
- A change in behaviour changes its rule in `docs/core/` in the same commit
- Frontend views → `core/frontend/src/views/`, one dir per feature; follow the "Design" section of `core/frontend/README.md` (colours only from `styles/variables.scss`, Lucide icons, shared `bt-*` components)
- Tests → next to source files (Rust unit tests, `*.test.ts`); API tests in `core-rs/crates/api/tests/`, one per file
- A new text goes into all seven languages: `core/frontend/src/i18n/lang/`, `core/languages/*/server.json`, and `core/public/html/page-texts.js` for the public pages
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

# Console in a browser, with the core and sample data; a new page goes into e2e/pages.ts
cd core/frontend && pnpm test:e2e

# Mail services, after a change in conf/, docker-compose.yml or a mail image
python3 tests/mail/run.py

# Installing, updating, backup, after a change in the *.sh files (KVM, 15 minutes)
python3 tests/vm/run.py debian

# Rust (unit; e2e needs FERROPOST_TEST_DATABASE_URL/FERROPOST_TEST_REDIS_URL, see CONTRIBUTING.md)
cd core-rs && cargo test
```

## Bug Memory Rules

- NEVER use the bare domain for mail infrastructure (DNS, certs, DKIM, dedicated IPs). Resolve the mail hostname (e.g. `mail.example.com`) with `ferropost_store::domains::mail_hostname` (DB `a_record`, then `ferropost_domain::mail::mx_hostname_fallback`).
- A new API area needs its module in `MODULES` in `core-rs/crates/domain/src/rbac.rs`.
- Keep the `{success, code, msg, data}` envelope (errors on HTTP 200): the console reads the body only.
- A background job starts behind `config.runs_job("<job>")`; all jobs run by default.
- Versions of Node.js, pnpm and Rust are set only in `Dockerfiles/core/Dockerfile`; workflows read them through `.github/actions/`. Actions are pinned to a commit.
- An exception for a package goes into `core-rs/deny.toml` or `core/frontend/pnpm-workspace.yaml` with reason, date and issue.
- An image holds only what runs in it. `.github/scan-image.sh` stops one with a serious weakness that has a fix; exceptions go into `.trivyignore`. The images from Docker Hub are scanned every week (`packages.yml`).
- A new entry from outside, role or limit goes into `docs/THREAT_MODEL.md`.
- Tests must never reach the Docker daemon, Let's Encrypt or a real mail server (see `crates/api/tests/common`).
