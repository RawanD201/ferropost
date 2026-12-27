"""What the administrator and two mail users do on a server, with what they must see."""

import http.cookiejar
import imaplib
import json
import re
import smtplib
import socket
import ssl
import subprocess
import time
import urllib.parse
import urllib.request

from machine import wait

DOMAIN = "ferro.test"
PASSWORD = "Trial-pass-1"
HOST = "127.0.0.1"
CONTAINERS = {"core", "dovecot", "pgsql", "postfix", "redis", "rspamd", "webmail"}


class People:
    def __init__(self, machine):
        self.machine = machine
        self.tls = ssl._create_unverified_context()
        self.browser = urllib.request.build_opener(
            urllib.request.HTTPSHandler(context=self.tls),
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
        )
        self.address = f"https://{HOST}:{machine.ports[443]}/"
        self.token = None
        self.mails = []

    def open(self, path, form=None, **headers):
        body = urllib.parse.urlencode(form).encode() if form else None
        with self.browser.open(urllib.request.Request(self.address + path, body, headers), timeout=40) as answer:
            return answer.geturl(), answer.read().decode()

    def api(self, path, body=None):
        headers = {"Content-Type": "application/json", "Authorization": f"Bearer {self.token}"}
        data = json.dumps(body).encode() if body is not None else None
        with self.browser.open(urllib.request.Request(f"{self.address}api/{path}", data, headers), timeout=60) as answer:
            answer = json.load(answer)
        assert answer["success"], f"{path}: {answer['msg']}"
        return answer["data"]

    def settings(self):
        lines = self.machine.run("grep -E '^(ADMIN_USERNAME|ADMIN_PASSWORD|SafePath)=' /opt/ferropost/.env").splitlines()
        return dict(line.split("=", 1) for line in lines)

    def all_run(self):
        """Every container runs, and none was started again since they came up together."""
        said = self.machine.run(
            "docker ps -q | xargs -r docker inspect --format "
            "'{{index .Config.Labels \"com.docker.compose.service\"}} {{.State.Status}} {{.RestartCount}}'"
        )
        states = {line.split(" ", 1)[0]: line.split(" ", 1)[1] for line in said.splitlines()}
        return states.keys() == CONTAINERS and all(state == "running 0" for state in states.values())

    def sign_in(self):
        settings = self.settings()
        self.token = None
        self.open(settings["SafePath"])
        account = {"username": settings["ADMIN_USERNAME"], "password": settings["ADMIN_PASSWORD"]}
        self.token = self.api("login", account)["token"]
        return True

    def set_up(self):
        """A domain with a certificate, and two people with a mailbox."""
        self.api("domains/create", {
            "domain": DOMAIN, "hostname": f"mail.{DOMAIN}", "mailboxes": 50, "mailboxQuota": 1 << 30,
            "quota": 10 << 30, "rateLimit": 100, "active": 1, "email": "", "urls": [], "hasbrandinfo": 0,
        })
        for name in ("ann", "bob"):
            self.api("mailbox/create", {
                "domain": DOMAIN, "full_name": name, "local_part": name, "password": PASSWORD,
                "active": 1, "isAdmin": 0, "quota": 1 << 30, "quota_active": 1,
            })
        key, certificate = self.machine.folder / "mail.key", self.machine.folder / "mail.pem"
        subprocess.run(
            ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "60", "-subj", f"/CN=mail.{DOMAIN}",
             "-addext", f"subjectAltName=DNS:mail.{DOMAIN}", "-keyout", key, "-out", certificate],
            check=True, capture_output=True,
        )
        self.certificate = ssl.PEM_cert_to_DER_cert(certificate.read_text())
        self.api("domains/set_ssl", {"domain": DOMAIN, "certificate": certificate.read_text(), "key": key.read_text()})
        wait("rspamd to sign the domain's mail", self.signs, 90)

    def signs(self):
        """Whether a mail sent now is signed with DKIM; rspamd reads the new key a moment after the domain is made."""
        subject = f"ready-{len(self.mails) + 1}"
        self.send(subject)
        self.mails.append(subject)
        wait("Bob to get it", lambda: subject in self.inbox(), 60)
        return self.inbox()[subject]

    def served_certificate(self, port):
        with socket.create_connection((HOST, self.machine.ports[port]), timeout=10) as plain, \
                self.tls.wrap_socket(plain, server_hostname=f"mail.{DOMAIN}") as secure:
            return secure.getpeercert(True)

    def send(self, subject):
        """Ann writes to Bob with a mail app."""
        with smtplib.SMTP_SSL(HOST, self.machine.ports[465], context=self.tls, timeout=60) as smtp:
            smtp.login(f"ann@{DOMAIN}", PASSWORD)
            smtp.sendmail(f"ann@{DOMAIN}", [f"bob@{DOMAIN}"], "\r\n".join([
                f"From: Ann <ann@{DOMAIN}>", f"To: bob@{DOMAIN}", f"Subject: {subject}",
                f"Message-ID: <{subject}@{DOMAIN}>", "", "Hello", "",
            ]))

    def inbox(self):
        """The subjects in Bob's inbox, and whether each mail is signed with DKIM."""
        box = imaplib.IMAP4_SSL(HOST, self.machine.ports[993], ssl_context=self.tls, timeout=20)
        try:
            box.login(f"bob@{DOMAIN}", PASSWORD)
            count = int(box.select(readonly=True)[1][0])
            heads = box.fetch(f"1:{count}", "(BODY.PEEK[HEADER])")[1] if count else []
        finally:
            box.logout()
        heads = [part[1].decode() for part in heads if isinstance(part, tuple)]
        return {re.search(r"(?m)^Subject: (\S+)", head)[1]: "DKIM-Signature:" in head for head in heads}

    def webmail(self):
        page = self.open("roundcube/?_task=login")[1]
        token = re.search(r'(?:"request_token":"|name="_token" value=")([^"]+)', page)[1]
        address, page = self.open("roundcube/?_task=login", {
            "_token": token, "_task": "login", "_action": "login", "_timezone": "UTC", "_url": "",
            "_user": f"bob@{DOMAIN}", "_pass": PASSWORD,
        }, Referer=f"{self.address}roundcube/")
        assert "_task=mail" in address, "Bob cannot sign in to the webmail"
        return True

    def use(self):
        """A usual day; everything from the days before has to be there still."""
        wait("the containers to run", self.all_run, 180)
        wait("the console", self.sign_in, 90)
        if not self.mails:
            self.set_up()
        for port in (465, 993):
            wait(f"the domain's own certificate on port {port}",
                 lambda: self.served_certificate(port) == self.certificate, 60)
        subject = f"day-{len(self.mails) + 1}-{int(time.time())}"
        wait("Ann to send", lambda: self.send(subject) or True, 60)
        self.mails.append(subject)
        wait("Bob to get it", lambda: subject in self.inbox(), 60)
        inbox = self.inbox()
        assert list(inbox) == self.mails, f"Bob has {list(inbox)} instead of {self.mails}"
        assert inbox[subject], "The mail is not signed with DKIM"
        wait("the webmail", self.webmail, 40)
        assert [one["domain"] for one in self.api("domains/list?page=1&page_size=10")["list"]] == [DOMAIN]
        self.api("overview?domain=&start_time=0&end_time=4000000000")
        assert self.all_run(), "A container was started again meanwhile"
