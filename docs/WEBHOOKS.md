# Webhooks

A webhook tells another system when something happens in Ferropost: a mail is opened, a mail bounces, a mailbox receives a message. Add one in the console under *Settings > Webhooks*: enter the address, choose the events, and press *Test*.

## The request

Ferropost sends a `POST` request with a JSON body. One request holds up to 100 events, oldest first:

```json
{
  "events": [
    {
      "id": 1042,
      "event": "mail.bounced",
      "time": 1798005574,
      "data": {
        "recipient": "ann@example.com",
        "sender": "news@example.org",
        "message_id": "1798005566088.6f1c…@example.org",
        "campaign_id": 7,
        "code": "5.1.1",
        "reason": "host mx.example.com said: 550 5.1.1 User unknown"
      }
    }
  ]
}
```

`time` is in Unix seconds. Fields that do not apply are left out.

| Event | When | `data` |
|---|---|---|
| `mail.delivered` | The recipient's server took the mail | `recipient`, `sender`, `message_id`, `campaign_id` or `api_id` |
| `mail.bounced` | The recipient's server refused the mail for good | The same, with `code` and `reason`. Reports from Amazon SES have `recipient`, `reason` and `source` |
| `mail.received` | A message arrived in one of your mailboxes (also in Junk) | `recipient`, `sender`, `message_id` |
| `mail.opened` | The mail was opened; every time, not only the first | `recipient`, `message_id`, `campaign_id` or `api_id` |
| `mail.clicked` | A link in it was clicked; every time | The same, with `url` |
| `mail.complained` | The recipient marked it as spam (Amazon SES only) | `recipient`, `reason`, `source` |
| `contact.subscribed` | Someone subscribed through a form, after confirming if the group asks for it | `email`, `group_id` |
| `contact.unsubscribed` | Someone unsubscribed | `email`, `group_id` |
| `server.blocklisted` | A check found your mail server on a blocklist | `host`, `ip`, `lists` |

`campaign_id` is set for campaigns, and `api_id` for mail sent through the send API. Mail that people write in the webmail or a mail program has neither.

## Your answer

Answer with any `2xx` status within 15 seconds. Do slow work after answering.

After any other answer, a redirect included, Ferropost sends the same events again: after 30 seconds, then after a longer and longer time, up to an hour. Newer events wait behind them. Events that nobody accepted for three days are dropped.

An event can arrive twice, for example when your answer got lost. If that matters, remember each `id` you handled.

## Checking the signature

Anyone who knows your address can post to it. Each request from Ferropost carries a signature made with the webhook's secret, which the console shows when you edit the webhook:

```
X-Ferropost-Signature: t=1798005575,v1=5257a869…
```

`v1` is the HMAC-SHA256 of the time, a dot and the raw body, in hexadecimal. In Python:

```python
import hashlib, hmac, time

def is_from_ferropost(header: str, body: bytes, secret: str) -> bool:
    parts = dict(part.split("=", 1) for part in header.split(","))
    signed = parts["t"].encode() + b"." + body
    expected = hmac.new(secret.encode(), signed, hashlib.sha256).hexdigest()
    recent = abs(time.time() - int(parts["t"])) < 300
    return recent and hmac.compare_digest(expected, parts["v1"])
```

Use the body exactly as it arrived, before your framework parses it.

The button *Test* sends one event named `test` with the `id` 0.
