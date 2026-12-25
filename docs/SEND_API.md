# Send API

Your own software can send mail through Ferropost: receipts, password resets, notices. It makes one HTTP call per mail, or one call for many recipients.

## Make a key

In the console, open *Send API* and press *Add API key*. Choose:

- **From:** the mailbox that sends. A call may name another mailbox, but only on the same domain.
- **Subject** and **Template:** what is sent when a call brings nothing of its own.
- **Allowed IP addresses** (under *More options*): the addresses your software calls from. Fill this in when they do not change: a stolen key is useless elsewhere. Empty allows all.
- **Group for new recipients:** recipients are added to this group as contacts. People who unsubscribed from it get no more mail from this key.

Copy the key from the list and keep it like a password. Use one key per application, so that you can switch one off without touching the others.

## Send one mail

```bash
curl https://mail.example.com/api/batch_mail/api/send \
  -H 'X-API-Key: YOUR_KEY' \
  -H 'Content-Type: application/json' \
  -d '{"recipient": "ann@example.org"}'
```

This sends the key's own subject and template. The answer:

```json
{"success": true, "code": 0, "msg": "Email sent successfully", "data": null}
```

The mail is now in Ferropost's queue and leaves within seconds. To learn whether it arrived, use the events `mail.delivered` and `mail.bounced` of a [webhook](WEBHOOKS.md).

## Fill in values

Put values into `attribs`, and use them as `{{.API.name}}` in the subject, the template or your own HTML. The recipient's address is `{{.Subscriber.Email}}`.

```bash
curl https://mail.example.com/api/batch_mail/api/send \
  -H 'X-API-Key: YOUR_KEY' \
  -H 'Content-Type: application/json' \
  -d '{
    "recipient": "ann@example.org",
    "subject": "Your order {{.API.order}}",
    "html": "<p>Hello {{.API.first}}, order {{.API.order}} is on its way.</p>",
    "reply_to": "help@example.com",
    "attribs": {"first": "Ann", "order": 1042}
  }'
```

Values go into the HTML exactly as you send them. Escape text that other people wrote, such as names: `<` as `&lt;` and `&` as `&amp;`.

## All fields

| Field | Meaning |
|---|---|
| `recipient` | The address, for `send` |
| `recipients` | A list of up to 50,000 addresses, for `batch_send` |
| `addresser` | Another sender on the key's domain. The mailbox must exist |
| `subject` | In place of the key's subject; one line, up to 500 characters |
| `html` | In place of the key's template; up to 1 MB |
| `reply_to` | Where answers go, if not to the sender |
| `attribs` | Values for `{{.API.…}}`. In `batch_send` they are the same for everybody |
| `attachments` | Up to 10 files, 10 MB together: `filename`, `content` in base64, and `content_type` if the name does not tell |

Only the recipient is required.

## Send to many

`batch_send` queues one mail for each address. Nobody sees the others.

```bash
curl https://mail.example.com/api/batch_mail/api/batch_send \
  -H 'X-API-Key: YOUR_KEY' \
  -H 'Content-Type: application/json' \
  -d '{
    "recipients": ["ann@example.org", "ben@example.org"],
    "subject": "Maintenance on Sunday",
    "html": "<p>We are back at 10:00.</p>"
  }'
```

Addresses that are not valid, appear twice or have unsubscribed are left out. The answer's `msg` says how many mails were queued. For newsletters, use a campaign: it has warmup, speed limits and statistics.

## From a program, with a file

This Python example needs no packages:

```python
import base64, json, urllib.request

def send(key, **mail):
    request = urllib.request.Request(
        "https://mail.example.com/api/batch_mail/api/send",
        data=json.dumps(mail).encode(),
        headers={"X-API-Key": key, "Content-Type": "application/json"},
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        answer = json.load(response)
    if not answer["success"]:
        raise RuntimeError(f"{answer['code']}: {answer['msg']}")

with open("invoice.pdf", "rb") as file:
    invoice = base64.b64encode(file.read()).decode()

send(
    "YOUR_KEY",
    recipient="ann@example.org",
    subject="Your invoice",
    html="<p>The invoice is attached.</p>",
    attachments=[{"filename": "invoice.pdf", "content": invoice}],
)
```

## When something goes wrong

Look at `success` and `code` in the answer: the HTTP status is 200 also for the errors in this table. `msg` says what is wrong, in the console's language; add `?lang=en` to the address for English.

| `code` | Meaning | What to do |
|---|---|---|
| 412 | The call cannot be read: broken JSON, or more than 20 MB | Correct the call |
| 1001 | The key is wrong, expired or switched off | Copy it again from the console |
| 1002 | Your IP address is not on the key's list | Add it to the key |
| 1003 | The recipient is not valid, or has unsubscribed | Do not try again |
| 1004 | The key's template was deleted | Choose another one for the key |
| 1005 | The sender is on another domain or has no mailbox, or `attribs` are too large | Correct the call or the mailbox |
| 1006 | Subject, HTML, reply address or a file cannot be used | `msg` names it |

No answer, or an HTTP status of 500 or more, means that the server could not be reached or had a problem. Try again after a minute. If the connection broke after you sent the call, the mail may have been queued already.

Mail waits up to 24 hours when the mail server refuses it for now. If you switch a key off, its waiting mail stays; if you delete the key, that mail is dropped.
