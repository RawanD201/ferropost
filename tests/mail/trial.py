"""What the trials share: the servers' addresses, the core's API, mail in and out."""

import base64
import email
import email.policy
import functools
import http.client
import imaplib
import json
import os
import smtplib
import socket
import ssl
import subprocess
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
PROJECT = "ferropost-trial"
SETTINGS = {
    "ADMIN_USERNAME": "admin1",
    "ADMIN_PASSWORD": "Admin-pass-1",
    "FERROPOST_HOSTNAME": "mail.shop.test",
    "DBNAME": "ferropost",
    "DBUSER": "ferropost",
    "DBPASS": "trial-db-pass",
    "REDISPASS": "trial-redis-pass",
    "HTTP_PORT": "80",
    "HTTPS_PORT": "443",
    "TZ": "UTC",
}
# Of every mailbox here
PASSWORD = "Mailbox-pass-1"

# The certificate is made for the trial.
TLS = ssl.create_default_context()
TLS.check_hostname = False
TLS.verify_mode = ssl.CERT_NONE


def wait(what, test, seconds=30):
    """Asks until `test` answers something, and returns that."""
    end = time.monotonic() + seconds
    while True:
        try:
            if result := test():
                return result
            error = None
        except (OSError, imaplib.IMAP4.error, http.client.HTTPException) as err:
            error = err
        if time.monotonic() > end:
            raise AssertionError(f"{what}: not after {seconds} seconds ({error or 'nothing came'})")
        time.sleep(0.3)


# ---- Docker -------------------------------------------------------------------


def compose(*args, check=True, capture_output=True, **more):
    folder = os.environ["TRIAL_FOLDER"]
    command = ["docker", "compose", "-p", PROJECT, "--project-directory", folder, "-f", ROOT / "docker-compose.yml"]
    command += ["-f", Path(__file__).with_name("compose.yml"), "--env-file", f"{folder}/.env", *args]
    done = subprocess.run(command, capture_output=capture_output, text=True, **more)
    if check and done.returncode:
        raise AssertionError(f"docker compose {' '.join(map(str, args))}: {done.stderr or done.stdout}")
    return done


@functools.cache
def compose_image(service):
    return json.loads(compose("config", "--format", "json").stdout)["services"][service]["image"]


@functools.cache
def address(service):
    """The server's address in the closed network, which this machine can reach."""
    container = compose("ps", "--quiet", service).stdout.strip()
    form = "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}"
    return subprocess.run(
        ["docker", "inspect", "--format", form, container], check=True, capture_output=True, text=True
    ).stdout.strip()


def is_open(service, port):
    with socket.create_connection((address(service), port), 2):
        return True


def run_in(service, *command, **more):
    return compose("exec", "-T", service, *command, **more).stdout


# ---- the core -----------------------------------------------------------------

_token = None


def api(path, body=None):
    """The data of the core's answer; an error is raised with its message."""
    request = urllib.request.Request(
        f"https://{address('core')}/api/{path}",
        json.dumps(body).encode() if body is not None else None,
        {"content-type": "application/json", "authorization": f"Bearer {_token}"},
    )
    with urllib.request.urlopen(request, context=TLS, timeout=30) as response:
        answer = json.load(response)
    if not answer["success"]:
        raise AssertionError(f"{path}: {answer['msg']}")
    return answer["data"]


def set_up():
    """The administrator's first steps: domains, mailboxes and forwards."""
    global _token
    admin = {"username": SETTINGS["ADMIN_USERNAME"], "password": SETTINGS["ADMIN_PASSWORD"]}
    _token = wait("signing in", lambda: api("login", admin))["token"]
    api("domains/create", {"domain": "shop.test", "hostname": "mail.shop.test"})
    # Its mail is received elsewhere
    api("domains/create", {"domain": "away.test", "hostname": "mail.away.test", "receives_mail": 0})
    for name in ("ann", "bob", "cleo", "dan", "emil"):
        mailbox = {"domain": "shop.test", "local_part": name, "full_name": name.title(), "password": PASSWORD}
        api("mailbox/create", {**mailbox, "quota": 1 << 30, "active": 1, "isAdmin": 0})
    for name, goto in {
        "sales@shop.test": "ann@shop.test",
        "news@away.test": "ann@shop.test",
        "outside@shop.test": "friend@other.test,bob@shop.test",
        "lost@shop.test": "gone@other.test",
    }.items():
        api("mail_forward/add", {"address": name, "goto": goto, "active": 1})
    # On a server the core does this through Docker.
    compose("restart", "--timeout", "2", "rspamd")
    address.cache_clear()
    wait("Rspamd", lambda: is_open("rspamd", 11332))


def wait_for_webmail(seconds=90):
    """Roundcube copies its files at every start."""
    page = f"https://{address('core')}/roundcube/?_task=login"
    wait("webmail", lambda: urllib.request.urlopen(page, context=TLS, timeout=30).read(), seconds)


# ---- mail ---------------------------------------------------------------------

# Texts every spam filter knows, by agreement: refused, and marked as spam.
GTUBE = "XJS*C4JDBQADN1.NSBN3*2IDNEN*GTUBE-STANDARD-ANTI-UBE-TEST-EMAIL*C.34X"
GTUBE_MARKED = GTUBE.replace("X", "Y", 1)
# Like something a person wrote, so the spam filter has no reason to act.
TEXT = "\r\n".join(f"This is line {n} of a letter about the order from last week." for n in range(1, 30))


def message(sender, to, subject, text=TEXT, headers=()):
    lines = [f"From: {sender or 'mailer-daemon@other.test'}", f"To: {to}", f"Subject: {subject}"]
    lines += [f"Message-ID: <{subject.replace(' ', '-')}.{time.time_ns()}@{(sender or '@other.test').split('@')[1]}>"]
    lines += [f"Date: {email.utils.formatdate()}", "MIME-Version: 1.0", "Content-Type: text/plain; charset=utf-8"]
    return "\r\n".join([*lines, *headers, "", text, ""]).encode()


def deliver(sender, to, subject, **more):
    """Mail from a server of somebody else. Refused mail raises smtplib's errors."""
    with smtplib.SMTP(address("postfix"), 25, timeout=30) as smtp:
        smtp.sendmail(sender, [to], message(sender, to, subject, **more))


def send(sender, to, subject, login=None, password=PASSWORD, port=587, **more):
    """Mail of somebody who has a mailbox here."""
    host = address("postfix")
    smtp = smtplib.SMTP_SSL(host, port, context=TLS, timeout=30) if port == 465 else smtplib.SMTP(host, port, timeout=30)
    with smtp:
        if port != 465:
            smtp.starttls(context=TLS)
        smtp.login(login or sender, password)
        smtp.sendmail(sender, [to], message(sender, to, subject, **more))


def sign_in(mailbox, password=PASSWORD):
    imap = imaplib.IMAP4_SSL(address("dovecot"), 993, ssl_context=TLS, timeout=30)
    imap.login(mailbox, password)
    return imap


def mails(mailbox, folder="INBOX"):
    """Everything in a folder, the oldest first."""
    with sign_in(mailbox) as imap:
        if imap.select(f'"{folder}"', readonly=True)[0] != "OK":
            return []
        numbers = imap.search(None, "ALL")[1][0].split()
        found = [imap.fetch(n, "(BODY.PEEK[])")[1][0][1] for n in numbers]
    return [email.message_from_bytes(data, policy=email.policy.default) for data in found]


def subjects(mailbox, folder="INBOX"):
    return [mail["Subject"] for mail in mails(mailbox, folder)]


def arrived(mailbox, subject, folder="INBOX"):
    """The mail with this subject, as soon as it is there."""
    what = f"{subject!r} for {mailbox} in {folder}"
    try:
        return wait(what, lambda: [mail for mail in mails(mailbox, folder) if mail["Subject"] == subject])[0]
    except AssertionError as missing:
        raise AssertionError(f"{missing}\n{whereabouts(mailbox, subject)}") from None


def whereabouts(mailbox, subject):
    """Where a mail is that did not arrive, and why."""
    for folder in ("INBOX", "Junk"):
        for mail in mails(mailbox, folder):
            if mail["Subject"] == subject:
                return f"It is in {folder}: {mail['X-Spamd-Result']}"
    return f"It is in no folder. Still in the queue:\n{run_in('postfix', 'postqueue', '-p')}"


def at_other_server(subject=None):
    """What the server of somebody else got: sender, recipients and mail."""
    with urllib.request.urlopen(f"http://{address('other')}:8080", timeout=10) as response:
        got = json.load(response)
    for item in got:
        item["mail"] = email.message_from_string(item["data"], policy=email.policy.default)
    return [item for item in got if subject is None or item["mail"]["Subject"] == subject]


def left_the_server(subject):
    return wait(f"{subject!r} at the other server", lambda: at_other_server(subject))[0]


class Sieve:
    """Signs in to ManageSieve, where mail programs keep people's own filters."""

    def __init__(self, mailbox):
        self.socket = socket.create_connection((address("dovecot"), 4190), 10)
        self.offered = self.read()
        self.ask("STARTTLS")
        self.socket = TLS.wrap_socket(self.socket)
        self.read()
        secret = base64.b64encode(f"\0{mailbox}\0{PASSWORD}".encode()).decode()
        self.ask(f'AUTHENTICATE "PLAIN" "{secret}"')

    def read(self):
        lines, stream = [], self.socket.makefile("rb")
        while line := stream.readline().decode().strip():
            lines.append(line)
            if line.startswith(("OK", "NO", "BYE")):
                break
        return lines

    def ask(self, command):
        self.socket.sendall(f"{command}\r\n".encode())
        answer = self.read()
        if not answer or not answer[-1].startswith("OK"):
            raise AssertionError(f"ManageSieve: {answer}")

    def use(self, script):
        self.ask(f'PUTSCRIPT "trial" {{{len(script.encode())}+}}\r\n{script}')
        self.ask('SETACTIVE "trial"')
        self.socket.close()
