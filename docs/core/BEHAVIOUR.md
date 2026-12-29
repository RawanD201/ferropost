# How it behaves

Part of the [core's guide](../../core-rs/README.md).

Rules worth knowing before changing something. Most are there for security or
so mail is never lost or sent twice.

## Access

- **Client IP:** `X-Forwarded-For` and similar headers count only from a peer
  in `FERROPOST_TRUSTED_PROXIES`; from anyone else they could fake an address
  on the IP whitelist.
- **Safe entrance:** a signed `ferropost_entrance` cookie bound to the current
  SafePath. Changing SafePath invalidates it. `/pmta/` (open and click
  tracking) and ACME challenges are exempt.
- **Tokens:** a token lasts 24 hours. While the console is open it gets a new
  one every hour (`/api/session/renew`), for the same session, until 30 days
  after the sign-in: then the password is needed again. If Redis is
  unreachable, the revocation check fails closed. Tokens of
  disabled or deleted accounts stop working within 20 seconds. Logout ends
  the session with all its tokens; a new password, set in the console or with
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

## Contacts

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

## Sending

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

## Mail server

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

## Settings, files and AskAI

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
  else is revalidated with an ETag. A browser that takes Brotli gets the
  compressed copy the build made (`<file>.br`). Nothing else is compressed:
  the length of an answer could tell something about a secret in it.
- **Roundcube:** only `public_html/index.php` runs, and only `plugins`,
  `program` and `skins` are served (Roundcube addresses them through
  `static.php`), without scripts, hidden files and README/composer files. PHP
  sees the visitor's own address. Signing in works only with the login page's
  plain form. At every start it gets the files of its image again
  (`conf/webmail/start.sh`), and none from the internet; its settings, plugins
  and skins on this server stay.
- **Start-up:** applies the schema migrations, syncs the administrator's login
  from `ADMIN_USERNAME`/`ADMIN_PASSWORD` (which `ferropost.sh change-password` relies
  on), issues the first API token, writes rspamd's controller password and
  makes a self-signed console certificate when there is none.
