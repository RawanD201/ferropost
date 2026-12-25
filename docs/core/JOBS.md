# Background jobs

Part of the [core's guide](../../core-rs/README.md).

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
