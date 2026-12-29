# Threat Model

What Ferropost protects, from whom, and what it leaves out on purpose. It is for people who review the code or change it. How to report a weakness is in [SECURITY.md](../SECURITY.md); the detailed rules are in [How it behaves](core/BEHAVIOUR.md).

## What Is Worth Protecting

- **Mail** in the mailboxes (`vmail-data/`) and in the queue
- **The right to send**: someone who sends through this server uses up its good name with other mail servers
- **Contacts**, their attributes and what they opened and clicked
- **Secrets**: the logins of the console, mailbox and relay passwords, DKIM keys, TLS keys, API keys, the keys of AI providers and Cloudflare
- **The server itself**

## Who Is Trusted With What

| Who | May do | Must never |
|---|---|---|
| Anyone on the internet | Deliver mail to addresses here, open the public pages, follow links in mails | Read anything, send mail to others, see the contacts |
| A recipient of a campaign | Unsubscribe and see the lists they are on, with the signed link from their mail | See or change another person's data |
| A mailbox user | Read their own mail, send as the addresses of their login | Send as anyone else, reach the console |
| Holder of a send API key | Send mail from one domain, only from the IP addresses the key names, if it names any | Read contacts, use the rest of the API |
| Console role `viewer` | Look at campaigns, contacts and templates | Change anything |
| Console role `marketing` | Contacts, templates, campaigns, automations, AskAI chats | Change domains, mailboxes, settings or users |
| Console role `mail_server` | Domains, mailboxes, forwarding, relays, the queue | Change settings or users, read contacts |
| Administrator | Everything in the console | |
| Holder of the API token | What an administrator may do | Change logins or users, or renew the token |

The roles are in `core-rs/crates/domain/src/roles.rs`. An area that no role names is open to administrators only.

## Where Input Comes From

| Entry | Who can reach it | What an attacker could want | What stands against it |
|---|---|---|---|
| Console sign-in | Anyone, unless the safe entrance or the IP allowlist is on | A session | Limit on failures per client, captcha, optional second step, the same time for unknown names. A session ends with a new password, and 30 days after the sign-in at the latest |
| Console API | Signed-in users | More rights than their role has | The role is checked for every route; nothing is allowed by default |
| Send API | Holders of a key | Send as another domain, fill the queue | The key and the caller's IP address are checked before the body is read; limits on recipients and size |
| Subscribe, unsubscribe and tracking links | Anyone | Flood an inbox, change the subscription of others, send people to another site | Signed links, limits per client and per address; the lists of an address are only shown to someone with a link from its mail |
| Amazon SES events | Anyone who knows the secret address | Mark contacts as bounced | Secret in the address and Amazon's signature |
| Webmail | Anyone | A mailbox, or PHP files that are not meant to be run | Only `index.php` runs; wrong passwords block the client for an hour |
| SMTP, port 25 | Every mail server | Relay mail, deliver malware or forged senders | No relaying without a sign-in; Rspamd checks SPF, DKIM and DMARC; mail waits while Rspamd is away |
| SMTP, ports 465 and 587 | Mailbox users | Send as somebody else | Encryption is required; the sender must belong to the login |
| IMAP and POP3 | Mailbox users | A mailbox | Wrong passwords block the client for an hour, together with the webmail's |
| Imported contacts, uploaded images | Signed-in users | Scripts in the console, broken files | Addresses are checked; images only in known formats, SVG is refused |
| Mail templates | Signed-in users | Scripts that run as an administrator, templates that never end | Previews run no scripts; the editor keeps formatting only; the console's page allows only its own scripts; limits on templates |
| Websites that AskAI fetches | The site's owner, and a model that chose the address | Reach the containers or the private network | Public addresses only, checked again after each redirect |
| Mail copied from another server | That server | Write outside the mailbox | Folder names are cleaned, links in the mailbox are refused |
| Relays | The relay's operator, or someone on the way | The relay's password | The certificate must match the relay's name, unless an administrator allows any |

## Inside the Server

Only the mail and web ports are open to the outside. PostgreSQL and Redis listen on `127.0.0.1` and need a password. The database's socket needs none: only the core can use it.

Other users of the server cannot enter the installation folder. Keep it that way (`chmod o-rwx`): sockets, logs and settings are in there.

Each service runs in its own container, with only the rights listed in `docker-compose.yml`. The **core** is the exception that matters: it holds Docker's socket, because it reloads the mail services and manages dedicated IP addresses. Whoever controls the core controls the server. It uses the socket for the containers of Ferropost only, and runs fixed commands with checked values.

`install.sh`, `update.sh` and `ferropost.sh`, with their files in `scripts/`, run as root and read `.env`. The console writes some values there, so each is checked against a short list of allowed characters.

## What Is Not Protected Against

- **Root on the server**, and anyone who can use Docker there. They can read everything.
- **Other programs on the same server**, in part. They cannot open the installation folder, but they can reach the internal network of the containers, where Dovecot takes mail for the mailboxes without the spam filter. Give Ferropost a server of its own if you can.
- **An administrator** who wants to do harm. The operation log shows what was done, but an administrator can reach the server through the console.
- **The GitHub repository.** An update installs what is on `main` and the images GitHub built from it. Whoever can push there can run code on every server that updates.
- **Access to the disk or a backup.** Mail, contacts and backups are not encrypted. Mailbox passwords are stored twice: as a hash for signing in, and in a form the core can read, because campaigns sign in as the mailbox that sends them. Encrypt the disk if this matters to you.
- **Reading mail on the way to other servers.** Mail between servers is encrypted when the other side offers it, as everywhere. Its certificate is not checked.
- **Requests to private addresses by trusted roles.** Administrators choose the addresses of webhooks and AI providers, and the `mail_server` role those of relays and of servers to copy mail from. Private addresses are allowed there, because many people run these services in their own network.
- **Finding out whether an address is on a list, with that list's subscribe form.** It tells the visitor when the address is subscribed already.
- **Large attacks that fill the line.** The limits protect the server's memory and its processes, not its connection.

## When You Change Something

- A new route is open to administrators only, until `roles.rs` names it. A public one has to be added to `core-rs/crates/domain/src/web.rs`: say there why it is public, and limit how often one client can use it.
- Values that end up in a file of Postfix, Dovecot, Rspamd or in `.env` need a check for the characters allowed there. A line break is enough to add an option.
- A request to an address that a user or a website chose goes through `core-rs/crates/askai/src/askai/fetch.rs`.
- Text from outside is shown as text. Mail is shown in a frame without scripts (`bt-preview`).
- The browser runs only scripts that come as files of Ferropost (`CONSOLE_POLICY` and `PUBLIC_PAGE_POLICY` in `core-rs/crates/domain/src/web.rs`). A page holds no script and no `onclick` of its own.
- Update this page when an entry, a role or a limit changes.
