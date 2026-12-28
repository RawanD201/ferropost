# Contributing to Ferropost

Bug reports, ideas and pull requests are welcome.

- **A bug, an idea or a question:** open an [issue](https://github.com/RawanD201/ferropost/issues/new/choose).
- **A weakness in security:** never in an issue. [SECURITY.md](SECURITY.md) says how to report it privately.
- **A change:** every change belongs to an open issue. Open one first if there is none, and wait for an answer before you start on something large.

How work is planned (milestones, epics, issues) is written under "Planning" in [CLAUDE.md](CLAUDE.md). The rules there hold for people and for AI agents.

## What you need

- Git, Docker and Python 3
- Rust 1.98 or newer, with `rustfmt` and `clippy`, and a C compiler
- Node.js 26 and [pnpm](https://pnpm.io/installation) 12

You need no mail server and no domain. The tests send no mail to the outside.

## The core

```bash
git clone https://github.com/RawanD201/ferropost.git
cd ferropost/core-rs
cargo fmt --check
cargo clippy --all-targets
```

Most tests need PostgreSQL and Redis; without them `cargo test` skips those. Start both once:

```bash
docker run -d --rm --name ferropost-test-pg -p 127.0.0.1:55432:5432 \
  -e POSTGRES_USER=ferropost -e POSTGRES_PASSWORD=test -e POSTGRES_DB=ferropost postgres:17-alpine
docker run -d --rm --name ferropost-test-redis -p 127.0.0.1:56379:6379 \
  redis:8.12-alpine --requirepass test
```

Then run all tests. They empty this database each time:

```bash
export FERROPOST_TEST_DATABASE_URL=postgres://ferropost:test@127.0.0.1:55432/ferropost
export FERROPOST_TEST_REDIS_URL=redis://:test@127.0.0.1:56379/1
cargo test
```

One file only: `cargo test -p ferropost-api --test settings`. Stop both services with `docker stop ferropost-test-pg ferropost-test-redis`.

[core-rs/README.md](core-rs/README.md) explains the crates and has the steps for [a new route](core-rs/README.md#adding-a-route).

## The console

```bash
cd ferropost/core/frontend
pnpm install
pnpm lint
pnpm typecheck
pnpm test
pnpm test:e2e   # in Chrome, with the core and sample data; needs Docker
```

`pnpm dev` starts the console on your computer. It needs a running core: set its address as `SERVER_ADDRESS=https://host:port` in `core/frontend/.env.local`.

Follow the [design rules](core/frontend/README.md#design). Every new text goes into all seven languages; a test fails when one is missing.

## The mail services

After a change in `conf/`, `docker-compose.yml` or a mail image, run real mail through all of them. It takes about a minute, needs Linux and Docker, and nothing can leave its network:

```bash
cd ferropost
bash images.sh get
python3 tests/mail/run.py
```

One file only: `python3 tests/mail/run.py test_forwarding`. With `--keep` the servers stay up, to look around in them. A new trial goes into the file of its subject in `tests/mail/`; [trial.py](tests/mail/trial.py) has the steps they share.

## Installing and updating

After a change in `install.sh`, `update.sh`, `ferropost.sh`, `scripts/` or `docker-compose.yml`, try it on new servers. They are virtual machines on your computer, so it needs Linux with KVM and QEMU, 3 GB of free memory and 8 GB of disk:

```bash
python3 tests/vm/run.py          # Debian, Ubuntu and Rocky Linux
python3 tests/vm/run.py debian   # only one, about fifteen minutes
```

Each machine gets an older version, is updated to your newest commit, restarted, and brought back from a backup. After every step people sign in and send each other mail. The first machine also runs every command of `ferropost`. The machines cannot send mail to the outside or ask Let's Encrypt for certificates. `--from` and `--to` choose the versions, `--keep` leaves the machine running. If your commit changes an image, push it first and wait until GitHub has built it.

`python3 tests/speed/run.py` measures in the same way how fast campaigns go out, and how much memory that takes. What exactly is measured stands at the top of [run.py](tests/speed/run.py).

## Sending a pull request

1. Run the checks above and add tests next to the code you change.
2. After changing API routes or their fields, run `python3 core-rs/api-docs.py`.
3. Send it to `main` and write the issue's number in the text, for example `Fixes #123`. Without a number the check "Plan" fails.

GitHub runs all checks again. Your work is published under the project's license, [AGPL-3.0](LICENSE).
