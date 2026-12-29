# Routes

Part of the [core's guide](../../core-rs/README.md).

| Route | Notes |
|---|---|
| `/api/contact/group/*` | Create, import, export, update, delete, list, all, info and the number of contacts with certain tags. Create-and-import is one transaction; imports are one statement each and skip or overwrite duplicates; list counts subscribers in one query; export adds Excel; `info` fills unset subscription settings with the built-in defaults. |
| `/api/contact/*` | `delete_filtered` deletes what a filter finds, if the number is still the one the console showed. Edits keep the rows (tags, history) of groups an address stays in; deletes remove tag assignments; bulk tagging is one statement; the trend no longer skips months. |
| `/api/email_template/*` | Unique names decided by the constraint; `copy` picks the next free `_bak` name; deleting a missing template is a 404. Deleting the last template of an AskAI chat deletes the chat. |
| `/api/automation/*` | Automatic email series: list, find (steps with their results), people, save, start or pause, delete. |
| `/api/batch_mail/task/*`, `/api/batch_mail/tracking/*` | Campaigns: create, update, delete, list, find, pause, resume, speed, test mail, spam score (rspamd's `/checkv2`, without the rules about the delivery itself), stats, delivery logs. The [`campaigns` job](JOBS.md) sends them. |
| `/api/login`, `/api/aapanel/sso`, `/api/session/renew`, `/api/logout`, `/api/get_validate_code` | Signing in, staying signed in and signing out. Tokens carry a session ID, so logout ends the whole session. |
| `/api/abnormal_recipient/*` | Blocklist of failing addresses: list, add, delete, clear, the automatic-scan switch, and the background group scan (MX check) with its log. |
| `/api/languages/get` (public), `/api/languages/set` | The console language. `set` needs a login (no permission). |
| `/subscription/form` (public page) | Hosted form to subscribe to the groups marked as public. |
| `/api/mailbox/*` | Create, batch create, update, delete, list, all, export, import, and copying the mail of a mailbox on another IMAP server (start, stop, status). Keeps the maildir and its quota file in step with the database and asks Dovecot to recount usage. The mail of a deleted mailbox stays as `<name>#deleted-<time>`, where a new mailbox with that address does not see it. |
| `/api/received_mail/*` | The mail in Inbox and Junk of all mailboxes, newest first: list and search, one message, one attachment. Read from the maildirs and never changed, so mail stays unread for its owner. Administrators only; opening a message goes to the operation log. |
| `/api/batch_mail/api/*` | Send-API keys (list, create, update, delete, stats) and queueing mail with one (`send`, `batch_send`: public, `x-api-key` header, error codes 1001–1006). A call may give its own `subject`, `html`, `reply_to` and `attachments` (10 files, 10 MB together, and 1 GB over all recipients of the call); the API's subject and template are used otherwise. |
| `/api/unsubscribe/one_click` (public) | RFC 8058 target of the `List-Unsubscribe` header campaign mail now carries: a POST unsubscribes from the campaign's group, a GET shows the usual page. |
| `/api/unsubscribe`, `/api/unsubscribe/user_group`, `/api/unsubscribe_new` (public) | Also accept older installs' links in people's inboxes, with extra checks. Listing an address's groups needs that address's unsubscribe link. The one-click route sends the group's "you're unsubscribed" mail with a resubscribe link. |
| `/api/subscribe/submit`, `/api/subscribe/confirm` (public) | Forms post as before (form or JSON, values in the query or body). Addresses are validated, attributes are limited and never change an existing contact, double opt-in always goes through confirmation, and one confirmation mail per address and group goes out per 10 minutes. Mail is sent as `noreply@<default domain>`, creating that mailbox on first use. |
| `/pmta/<token>` (open pixel, click redirect) | Also accepts older installs' links. Counts an event and redirects only for mail this server sent, and only to `http`/`https`; stores the clicked URL; activity updates are immediate. |
| `/api/overview`, `/api/overview/failed` | Three queries instead of one per tile and chart; buckets generated in the server time zone (`TZ`) with calendar months; campaign filter counts each message once. |
| `/api/operation_log/*` | Usernames by join. The output log is read backwards from the end, so it costs only the lines returned. |
| `/api/relay/*` | SMTP relays: list, add, edit, delete, unbound domains, connection test. Writes `master.cf`, `main.cf`, `sasl_passwd` and the pgsql maps, reloading Postfix only when they change, and rspamd's DKIM signing (relayed domains are signed by the provider). The suggested SPF record is the published one with the relay added. |
| `/api/services/*`, `/api/mail_bcc/*`, `/api/mail_forward/*`, `/api/postfix_queue/*` | Mail services: the editor for Postfix's, Dovecot's and rspamd's main configuration file (checked by the service before it stays), BCC rules and their Postfix maps, mail forwarding (`alias`), the deferred queue and Postfix's queue settings. |
| `/api/ssl/apply_cert`, `/api/ssl/console_apply_cert`, `/api/domains/set_ssl`, `/api/domains/get_ssl`, `/.well-known/acme-challenge/*` | Mail host and console certificates: Let's Encrypt over HTTP-01 (challenges answered here) or, for a host in a zone of the connected Cloudflare account, DNS-01; uploads, and installation in Postfix's and Dovecot's SNI. |
| `/api/multi_ip_domain/apply`, `/api/multi_ip_domain/test` | Dedicated sending IPs: writes `docker-compose_addnetwork.yml` on the host and Postfix's transports (undone on failure), and checks a domain's address and SPF records for its IP. |
| `/api/settings/cloudflare*`, `/api/domains/cloudflare*` | Cloudflare: connect an account with an API token (administrators; the token is never sent back), show which records a domain's zone lacks, and set them. Nothing is deleted: an MX record of another service, aliases and doubled records are reported, not changed. |
| `/mail/config-v1.1.xml`, `/.well-known/autoconfig/mail/config-v1.1.xml`, `/autodiscover/autodiscover.xml`, `/mail/apple.mobileconfig` | How Thunderbird, Outlook and Apple Mail find a mailbox's servers. Open to anyone, also past the safe entrance; the answer is the same whether the mailbox exists or not. |
| `/api/domains/*` | Sending domains: create, update, delete, list, all, refresh DNS records, default domain. A new domain gets five system mailboxes, its DKIM keys and its mail host certificate. |
| `/api/domain_blocklist/check`, `/api/domain_blocklist/logs` | Checks a mail host on 139 DNS blocklists in the background and serves the check's log. |
| `/api/askai/supplier/*` | AI providers and their models, in files under `conf/supplier/` (built-in providers copied from the templates). |
| `/api/askai/project/*`, `/media/*` (public) | AskAI brand projects in files under `conf/askai/`: details, company profile, style, sitemap, footer, knowledge base and images. Images are stored and served here. |
| `/api/askai/chat/*` | AskAI chats designing email templates, streamed as server-sent events, in files under `conf/chat/`. |
| Console files, `/roundcube/*` | The built console (`public/dist`), the subscription pages (`public/html`) and `index.html` for the console's own routes; Roundcube through PHP-FPM's FastCGI socket. `/swagger` and `/api.json` show the API's documentation while the switch in Settings is on; `python3 core-rs/api-docs.py` generates it from the routes' source, and CI fails when it is out of date. |
| `/rspamd/*` | rspamd's web interface, logged in with the controller password, for admins (a cookie bound to their login session). |
| `/api/settings/*` | System settings: the config page, `.env` keys, the IP whitelist, the console certificate, the reverse-proxy URL, the API token, how long statistics and the mail in Trash and Junk are kept, the API docs switch, blacklist switches and the alert mailbox. Applied at once, without a restart, except `RETENTION_DAYS`: the mail containers read it when they are created (`docker compose up -d`). |
| `/api/account/*` | Console users: list, add, edit, delete, turn off someone's two-step sign-in (administrators, never with an API token), and one's own account and password. What each role may do is in `crates/domain/src/roles.rs`; a route not named there is for administrators only. The main administrator, whose login is in `.env`, cannot be changed or deleted here. |
| `/api/webhooks/*` | Webhooks: list, add, edit, delete, send a test. Events are stored in the transaction that records what they report (see [`docs/WEBHOOKS.md`](../WEBHOOKS.md)). The addresses may be private ones, so a system on the same network can be told; only the HTTP status of an answer is shown. |
| `/api/docker_api/*` | The platform's containers: list, restart. |
| `/api/tags/*` | List: one query with a join instead of N+1 group lookups, literal keyword match. Writes: the unique constraint decides duplicates; bulk tagging is one all-or-nothing statement and matches addresses case-insensitively. |

Nothing else is served: an unknown `/api/` route gets the 404 envelope.

## Routes the console does not call

They are for somebody else. `python3 core-rs/api-docs.py --check` fails for a route that the console does not call and that is not listed here, so none stays without a user.

| Route | Who calls it |
|---|---|
| `/api/aapanel/sso` | aaPanel, which signs in the person using it. #103 decides whether it stays. |
| `/api/abnormal_recipient/add` | Other programs: block an address that they know to be bad. |
| `/api/askai/project/get_images`, `/api/askai/project/remove_image` | The console as soon as #202 is done: the pictures AskAI found on a brand's website. |
| `/api/batch_mail/api/batch_send`, `/api/batch_mail/api/send` | Other programs that send mail with a key (see [`docs/SEND_API.md`](../SEND_API.md)). |
| `/api/batch_mail/task/speed` | Other programs: change the speed of a campaign while it is sent. |
| `/api/contact/delete`, `/api/contact/edit`, `/api/contact/list` | Other programs, which know a person by the address. The console works with single rows, one for each group a person is in (`*_ndp`). |
| `/api/postfix_queue/flush` | Other programs: try all waiting mail again, or that of one domain, after a disturbance. |
| `/api/ses/events/{token}` | Amazon SNS, which reports what happened to mail sent through Amazon SES. |
| `/api/subscribe/confirm` | The link in the mail that confirms a subscription. |
| `/api/unsubscribe/one_click` | Mail providers, for the unsubscribe button beside a mail. |
