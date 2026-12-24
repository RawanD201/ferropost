# Ferropost

Ferropost is a self-hosted email marketing platform and mail server: campaigns, contacts, mailboxes and webmail on your own server.

[![Images](https://github.com/RawanD201/ferropost/actions/workflows/images.yml/badge.svg?branch=main)](https://github.com/RawanD201/ferropost/actions/workflows/images.yml)
[![License: AGPL-3.0](https://img.shields.io/github/license/RawanD201/ferropost)](LICENSE)
[![Rust 1.98+](https://img.shields.io/badge/rust-1.98%2B-orange?logo=rust)](core-rs/Cargo.toml)
[![Vue 3](https://img.shields.io/badge/vue-3-42b883?logo=vuedotjs)](core/frontend/package.json)

Ferropost sends newsletters, campaigns and transactional mail from your own domains, and runs the mailboxes for those domains. A web console manages all of it. The core is written in Rust and works with Postfix, Dovecot, Rspamd, Roundcube, PostgreSQL and Redis, which run as containers with Docker Compose.

**Status:** Ferropost is a young project and has no release yet. Installs and updates follow the `main` branch. Try it on a test server first, and keep backups.

## Screenshots

![Overview page of the console in the light theme](docs/images/overview-light.png)

![Campaigns page of the console in the light theme](docs/images/campaigns-light.png)

![Overview page of the console in the dark theme](docs/images/overview-dark.png)

## Table of contents

- [Features](#features)
- [Requirements](#requirements)
- [Installation](#installation)
- [First steps](#first-steps)
- [Configuration](#configuration)
- [Administration](#administration)
- [Backup](#backup)
- [Updating](#updating)
- [Architecture](#architecture)
- [Development](#development)
- [Contributing](#contributing)
- [Security](#security)
- [License and credits](#license-and-credits)

## Features

**Campaigns and sending**

- Campaigns sent now or at a set time, with pause, resume, speed control and test mails
- A spam score for each mail before you send it, with what added points
- Templates from a drag-and-drop editor, your own HTML, or a chat with an AI model (needs your own provider account)
- Send API for transactional mail, with a key per application; a call can use a template or bring its own subject and HTML, and attach files
- Open, click and bounce statistics per campaign and per mailbox provider
- Webhooks that tell your other systems about opens, clicks, bounces, incoming mail and more ([guide](docs/WEBHOOKS.md))
- A list of who received, opened, clicked or bounced each campaign, with CSV export
- An hourly sending limit per campaign, spread evenly over the hour
- Email series that run by themselves: mails sent one after another to everyone who joins a group or gets a tag, with waiting times, and different mails for who opened, clicked or has a tag
- Campaigns sent from several mailboxes in turn, with their own reply address and attachments
- IP warmup that limits how much a new sending address sends

**Contacts**

- Groups, tags, and import and export
- Deletion of all contacts that a filter finds
- Sign-up forms with optional double opt-in
- Unsubscribe pages and one-click unsubscribe headers
- A list of addresses that keep failing, which campaigns skip

**Mail server**

- SMTP, IMAP and POP3 mailboxes with storage limits, and Roundcube webmail
- Old mail copied over from another mail server, with folders, dates and read marks
- Received mail of all mailboxes on one page, for administrators
- Automatic replies while you are away, set up in the webmail under *Settings > Out of Office*
- Automatic deletion of old mail in Trash and Junk, off unless you turn it on
- DKIM keys, and a check of each domain's DNS records
- Mail apps find their settings: Thunderbird and others, Outlook for Windows, and a profile for Apple Mail (not yet tested with the apps themselves)
- One click sets the DNS records of domains at Cloudflare (not yet tested against a live Cloudflare account)
- TLS certificates: uploaded, or requested from Let's Encrypt (not yet tested against the live Let's Encrypt service)
- Spam filtering with Rspamd
- Mail forwarding (many addresses at once), automatic BCC and catch-all addresses; mail forwarded to another provider gets a return address on your domain, so it passes SPF there
- Bounce and spam-complaint reports from Amazon SES, which block those addresses (not yet tested with a real Amazon account)
- SMTP relays and dedicated IP addresses per domain
- Blocklist checks with alerts by mail

**Administration**

- A web console that also works on phones (only the drag-and-drop template editor needs a computer)
- Several console users with roles: administrator, marketing, mail server and viewer
- Two-step sign-in with an authenticator app and recovery codes
- Hidden sign-in path, IP allowlist, limits on failed sign-ins, and fail2ban
- Activity log, server logs, service status and the send queue
- Console in English, German, Brazilian Portuguese, Turkish, Vietnamese, Chinese and Japanese, with a light and a dark theme; the public subscribe and unsubscribe pages and the built-in emails follow the visitor's language

## Requirements

| | |
|---|---|
| System | Tested on Debian 13, Ubuntu 24.04 and Rocky Linux 9. The installer has steps for other Debian and RHEL relatives, which are not tested. |
| Processor | 64-bit x86 (amd64). Images for arm64 are published but not tested. |
| Access | root, and `git` to download the code. The installer adds Docker and Docker Compose v2 if they are missing. |
| Memory and CPU | 2 GB of memory and 1 CPU core at least; 4 GB and 2 cores recommended. A fresh install uses about 0.8 GB with the system, a large campaign 1.2 GB. If no published image matches your checkout, the server builds the images itself: this needs about 3 GB of free memory or swap. |
| Disk | About 4 GB for the system and the images. Mail comes on top, and logs: about 0.5 GB for every 100,000 mails sent in the last 7 days. |
| Domain | A domain whose DNS records you can edit, and a server with a public IP address whose reverse DNS (PTR) you can set. |

These ports must be free and reachable from the internet:

| Port | Use |
|---|---|
| 25 | SMTP: mail from and to other servers |
| 465, 587 | Mail programs send mail |
| 143, 993 | IMAP |
| 110, 995 | POP3 |
| 80 | HTTP; Let's Encrypt needs it to issue certificates, except for domains at a connected Cloudflare account |
| 443 | Console, webmail, API and tracking links |

**Outgoing port 25 must be open too.** Many hosting providers block it: ask yours before you install. If it stays closed, you can send through an SMTP relay on another port.

## Installation

Run this on the server, with your own domain:

```bash
git clone https://github.com/RawanD201/ferropost.git
cd ferropost
sudo bash install.sh --domain example.com
```

| Option | Meaning |
|---|---|
| `-d`, `--domain` | Your domain. `example.com` makes `mail.example.com` the name of the mail server; a longer name such as `mx.example.com` is used as it is. For `example.co.uk`, give `mail.example.co.uk`. |
| `-t`, `--TZ` | Time zone, such as `Europe/Berlin`. The default is the server's own. |
| `-h`, `--help` | Show the options |

The installer:

1. installs Docker if needed;
2. writes the settings and random passwords to `.env`;
3. downloads the images, or builds them, and starts the containers;
4. **turns on the firewall** (ufw or firewalld) and opens the SSH, mail and web ports. Open the ports of other services on the same server yourself.

If port 80 or 443 is in use, the installer picks another port for the console. Let's Encrypt certificates still need port 80.

At the end it prints the console's address, which includes a random sign-in path, and the administrator's username and password. To see them again, run `sudo ferropost default`.

The installer stops before downloading anything if another program uses a mail port it needs. If it fails, solve the problem and run it again: it keeps the settings in `.env`.

The data is kept in the folder you cloned, so do not delete it after the installation.

## First steps

1. **Open the console** at the address the installer printed. The browser warns about the certificate, which is self-signed at first. You can install another one under *Settings > General*.
2. **Add your domain** under *Domains*. Ferropost creates its DKIM keys and a few system mailboxes.
3. **Set the DNS records.** The console shows the exact values and checks them:

   | Type | Host | Purpose |
   |---|---|---|
   | A | `mail.example.com` | Points the mail server's name to your server |
   | MX | `@` | Where mail for the domain is delivered |
   | TXT (SPF) | `@` | Which servers may send for the domain. Keep one SPF record only, and extend it if you have one. |
   | TXT (DKIM) | `default._domainkey` | The key that proves your mail's signature |
   | TXT (DMARC) | `_dmarc` | What receivers do with mail that fails the checks |
   | PTR | Your server's IP address | Must name the mail server. Set it at your hosting provider, not in the domain's DNS. |

   If the domain's DNS is at Cloudflare, connect your account under *Settings > General > Address and certificate*. The records window then sets everything except the PTR record for you.

   Two more records are optional (`autoconfig` and `_autodiscover._tcp`). With them, mail apps set themselves up from the address and password.

4. **Create a mailbox** under *Mailboxes*. For webmail, open the server's address without the console's secret path, or `/roundcube`.
5. **Send a test mail** from the webmail to an address at another provider, and reply to it. Check that both arrive.
6. **Start small.** Add contacts who agreed to get your mail and a template, then create a campaign. Send its test mail first. A new IP address has no reputation, so turn on *IP warmup* in the campaign before you send to large groups.

No setup can guarantee that mail reaches the inbox. That is up to the receiving servers.

## Configuration

Most settings are in the console under *Settings*. The settings of the installation are in `.env`, in the folder you cloned:

| Key | Meaning |
|---|---|
| `ADMIN_USERNAME`, `ADMIN_PASSWORD` | The administrator's login |
| `SafePath` | The console's sign-in path |
| `FERROPOST_HOSTNAME` | Name of the mail server |
| `HTTP_PORT`, `HTTPS_PORT` | Ports of the console (80 and 443) |
| `SMTP_PORT`, `SMTPS_PORT`, `SUBMISSION_PORT`, `IMAP_PORT`, `IMAPS_PORT`, `POP_PORT`, `POPS_PORT` | Mail ports |
| `BIND_ADDRESS` | The server's address the mail and console ports are opened on (`0.0.0.0`: all IPv4 addresses). Read the comment in `.env` before using an IPv6 address. |
| `TZ` | Time zone |
| `IPV4_NETWORK` | First three numbers of the containers' network (`172.66.1`) |
| `RETENTION_DAYS` | Days the logs of the mail services are kept (7) |
| `FERROPOST_TRUSTED_PROXIES` | Addresses of a reverse proxy in front of Ferropost |

Use the `ferropost` commands below to change the login, the sign-in path, the console's HTTPS port or the time zone. After changing ports, `BIND_ADDRESS`, the network, `RETENTION_DAYS` or `FERROPOST_TRUSTED_PROXIES` in `.env` yourself, run `sudo docker compose up -d` in the same folder. Do not change the database name, user or password there: the existing database keeps the old ones.

- **Dovecot:** put your own settings in `conf/dovecot/conf.d/local.conf`. It is read last, and updates leave it alone.
- **Reverse proxy:** see [docs/REVERSE_PROXY.md](docs/REVERSE_PROXY.md).
- **Variables of the core:** see [core-rs/README.md](core-rs/README.md#configuration).

## Administration

The installer adds the `ferropost` command. Run it as root; without arguments it shows a menu.

| Command | What it does |
|---|---|
| `ferropost default` | Show the console's address, username and password |
| `ferropost status` | Show whether each container is running |
| `ferropost start`, `stop`, `restart` | Start, stop or restart all services |
| `ferropost restart-service postfix` | Restart one service: `core`, `postfix`, `dovecot`, `rspamd`, `pgsql`, `redis` or `webmail` |
| `ferropost log-container core 100` | Show the last 100 lines of a container's output |
| `ferropost log-file postfix 100` | Show the last 100 lines of a log file: `core`, `core-access`, `core-error`, `postfix`, `dovecot`, `rspamd` or `fail2ban` |
| `ferropost change-user`, `change-password` | Change the administrator's login |
| `ferropost two-step-off` | Turn two-step sign-in off if you lost the phone and the recovery codes |
| `ferropost change-safe-path` | Change the sign-in path |
| `ferropost change-port` | Change the console's HTTPS port |
| `ferropost change-tz` | Change the time zone |
| `ferropost cancel-ip-limit` | Turn off the IP allowlist if you locked yourself out |
| `ferropost show-record example.com` | Show the DNS records a domain needs |
| `ferropost add-domain example.com` | Add a domain |
| `ferropost add-email user@example.com` | Add a mailbox with a random password |
| `ferropost backup [folder]` | Save the database, mail, keys and settings, by default in `backup/` |
| `ferropost restore <backup>` | Put a backup, or the database dump of an update, back |
| `ferropost update` | Update Ferropost |
| `ferropost help` | List more commands |

## Backup

```bash
sudo ferropost backup              # into backup/, in the folder you cloned
sudo ferropost backup /mnt/disk    # or into another folder
```

This saves the database, mail, keys and settings while everything keeps running. Mail that arrives while it runs may be missing, and mail still waiting in Postfix's queue is not included. The backup holds passwords, private keys and mail: keep a copy on another machine, where nobody else can read it.

```bash
sudo ferropost restore <folder>
```

This puts it back, also on a new server after you installed Ferropost there. It asks first, and moves what was there to `backup/before-restore-<time>`. Campaigns that were waiting or sending are paused, and API mail still waiting is not sent. Test a restore on another server.

## Updating

Back up first, then run:

```bash
sudo ferropost update
```

This merges the newest `main` into your checkout, gets the new images while the old containers keep running, and then restarts everything. If an image cannot be downloaded or built, the running version stays in place. It also saves the database in `backup/` first (the last three dumps are kept), and checks at the end that every service runs.

Where you and the project changed the same lines of a file, the project's version wins. To keep yours, run `sudo bash update.sh --ours` in the folder instead.

**Going back:** if a service does not run after an update, the update says which one, and prints the commands that bring back the version before it: the code, the configuration and all four images. The replaced images stay as `ferropost/<name>:previous`. The database is not changed back; its dump can be restored with `ferropost restore`.

## Architecture

```mermaid
flowchart LR
    Browser["Browser or API client"] -->|"80, 443"| Core["Core (Rust): console, API, jobs"]
    Servers["Other mail servers"] <-->|"25"| Postfix
    Clients["Mail programs"] -->|"465, 587"| Postfix
    Clients -->|"IMAP, POP3"| Dovecot
    Core -->|"campaigns, send API"| Postfix
    Core --> Roundcube
    Roundcube --> Postfix
    Roundcube --> Dovecot
    Postfix <-->|"checks, DKIM"| Rspamd
    Postfix -->|"delivery"| Dovecot
    Core --> Data[("PostgreSQL, Redis")]
```

| Path | Content |
|---|---|
| [`core-rs/`](core-rs/README.md) | The core: web server, API and background jobs (Rust, axum, sqlx) |
| [`core/frontend/`](core/frontend/README.md) | The console (Vue 3, TypeScript, Naive UI) |
| `core/languages/`, `core/template/`, `core/public/html/` | Translations, email templates and public pages |
| `conf/`, `Dockerfiles/` | Configuration and images of the services |

[core-rs/README.md](core-rs/README.md) describes the crates, routes, jobs and rules in detail.

## Development

**Core** (Rust 1.98 or newer):

```bash
cd core-rs
cargo fmt --check && cargo clippy --all-targets
cargo test
```

The end-to-end tests need PostgreSQL and Redis and are skipped without them: see [Develop and test](core-rs/README.md#develop-and-test).

**Console** (the image is built with Node.js 26 and pnpm 12.28):

```bash
cd core/frontend
pnpm install
pnpm dev
pnpm lint && pnpm typecheck && pnpm test
```

`pnpm dev` sends API requests to `https://127.0.0.1`. For another server, set `SERVER_ADDRESS=https://host:port` in `core/frontend/.env.local`.

**Images**, from the repository's root:

```bash
docker compose build core                 # or postfix, dovecot, rspamd
FERROPOST_BUILD=1 bash images.sh get      # build all four
```

## Contributing

Bug reports, ideas and pull requests are welcome.

- Report bugs and suggest changes in the [issues](https://github.com/RawanD201/ferropost/issues). For a larger change, open an issue before you start.
- Send pull requests to `main`. Run the checks above first, and add tests next to the code you change.
- After changing API routes or their fields, run `python3 core-rs/api-docs.py`.
- Follow the [design rules](core/frontend/README.md#design) for the console and the [steps for a new route](core-rs/README.md#adding-a-route) for the API.

## Security

Do not report security problems in public issues. [SECURITY.md](SECURITY.md) explains how to report them privately.

## License and credits

Ferropost is licensed under the [GNU Affero General Public License v3.0](LICENSE).

Parts of Ferropost are derived from [BillionMail](https://github.com/aaPanel/BillionMail) by aaPanel, also AGPL-3.0; see [NOTICE](NOTICE).
