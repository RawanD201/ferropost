# Solving common problems

Look for what you see, then follow the steps. All commands run on the server, as root.

## Where to look

| Question | In the console | On the server |
|---|---|---|
| Does everything run? | *Settings > Services* | `ferropost status` |
| Why was a mail not delivered? | *Overview*, "Mail that was not delivered" | `ferropost log-file postfix 100` |
| What is still waiting, and why? | *Settings > Send queue* | |
| Are the DNS records right? | *Domains > DNS records* | `ferropost show-record example.com` |
| Is the server on a blocklist? | *Domains*, column *Blocklists* | |
| What did Ferropost itself complain about? | *Logs > Server log* | `ferropost log-file core 100` |
| Who changed what? | *Logs > Activity* | |

## Installing and signing in

### "Other programs use ports Ferropost needs"

Another mail server is running, often Postfix or Exim from the system itself. The installer lists the ports and the programs. Remove the program or switch it off for good, then run `install.sh` again:

```bash
systemctl disable --now postfix exim4
```

### The installer cannot get the images, or runs out of memory

It first downloads finished images. If GitHub cannot be reached, or you changed the code, the server builds them itself, which needs about 3 GB of free memory and a few GB of disk. Check the connection and `df -h`, add swap on a small server, and run `install.sh` again. It keeps your settings.

### The console does not open

- **You see the webmail:** the console opens only under its secret path. `ferropost default` prints the whole address, the username and the password.
- **Nothing answers:** many hosting providers have a firewall of their own, outside the server. Open the ports from the [README](../README.md#requirements) there too.
- **You are refused since you turned on the IP allowlist:** `ferropost cancel-ip-limit` turns it off.
- **You forgot the password, or lost the phone for two-step sign-in:** `ferropost change-password` or `ferropost two-step-off`.

### The browser or the mail program warns about the certificate

A new server has a certificate it made itself. Get a free one: for the console under *Settings > General > Address and certificate*, for a mail domain under *Domains*, column *Certificate*.

If Let's Encrypt refuses:

1. The A record of the mail server's name, such as `mail.example.com`, must point to this server.
2. Port 80 must be reachable from the internet, also through your provider's firewall.
3. At Cloudflare, that record must be set to "DNS only" (grey cloud).

If port 80 cannot be opened and your DNS is at Cloudflare, connect your account in the settings: certificates then work without it.

Use the mail server's name in mail programs too, not the IP address and not `example.com`.

## Sending

### Nothing leaves: "Connection timed out" in the send queue

Your provider blocks outgoing port 25. Many do on new servers. Test it:

```bash
timeout 5 bash -c '</dev/tcp/gmail-smtp-in.l.google.com/25' && echo open || echo blocked
```

If it says `blocked`, ask the provider to open the port. If they do not, send through another provider under *SMTP relays*; it uses port 587 or 465.

### Refused: the address has no PTR record (Gmail: `5.7.25`)

The reverse DNS of your IP address is missing or names something else. Set it to the mail server's name where you rent the server, not in the domain's DNS. *Domains > DNS records* shows the value and checks it. It can take some hours.

### Refused as unauthenticated (Gmail: `5.7.26`)

SPF, DKIM or DMARC is missing or wrong. Open *Domains > DNS records* and press *Check records*. Common causes:

- Two SPF records. A domain may have only one: put both into one line.
- The DKIM value was cut off. Some DNS providers take no long values: choose the 1024-bit key.
- The domain also sends through a relay that the SPF record does not name.

### Refused because of a blocklist (Outlook: `S3140`, or a link to a list)

Someone sent spam from this IP address, perhaps before you had it. Run the check under *Domains*. Follow the link of the list to be taken off, or ask your provider for another address. If you did send mail to people who did not ask for it, stop that first: you would be listed again.

### Mail arrives, but as spam

No setting can guarantee the inbox. What helps, in this order:

1. All records under *DNS records* are verified, PTR included.
2. The IP address is on no blocklist.
3. You start slowly. A new address is unknown: turn on *IP warmup* in campaigns.
4. You write only to people who asked for it, and remove addresses that bounce.
5. The mail has text, not only one large picture, and the links lead to your own domain.

### Many mails wait with `421` or "rate limited"

The receiving server takes only so much from you for now. This is normal for a new address. Leave the queue alone: Postfix tries again by itself. Lower *Sending speed* in the campaign or turn on *IP warmup*.

## Receiving

### No mail comes in

1. The MX record names the mail server (`mail.example.com`), and its A record this server. At Cloudflare: "DNS only".
2. Port 25 is open from outside. Test from another computer: `nc -vz mail.example.com 25`.
3. The mailbox exists and is not full: *Mailboxes*.
4. Look in the Junk folder. *Received mail* shows Inbox and Junk of all mailboxes.
5. `ferropost log-file postfix 200` shows each attempt. Nothing there means that the sender never reached the server.

If another provider receives the domain's mail, switch on *Another server receives this domain's mail* for the domain. Otherwise your own mail to that domain stays on this server.

### A mail program cannot sign in

- The username is the whole address, `ann@example.com`.
- The server is the mail server's name for both ways: IMAP on port 993, SMTP on port 465 (both with SSL/TLS), or 587 with STARTTLS.
- Port 25 is not for mail programs.

If it works in the webmail, the password is right and only the program's settings are wrong.

## Running

### After an update a service does not start

The update prints the commands that bring the version before it back; run them. `ferropost log-container core 100` shows what a service says. See [Updating](../README.md#updating).

### The disk fills up

See what grows, in the folder you cloned: `du -sh * | sort -h`. Usual answers:

- **Mail:** delete old mail from Trash and Junk by itself under *Settings > General*, and set limits for the mailboxes.
- **Logs:** lower the number of days under *Mail service logs* in the same place.
- **Old images and dumps:** `ferropost clear` and the folder `backup/`.

## Still stuck?

[Open an issue](https://github.com/RawanD201/ferropost/issues/new/choose) with the lines of the log that belong to the problem. Take out passwords and the addresses of real people first.
