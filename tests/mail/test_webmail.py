import http.cookiejar
import re
import unittest
import urllib.error
import urllib.parse
import urllib.request

import trial

USER = "finn@shop.test"


class Browser:
    """Roundcube as a person sees it, behind the core at /roundcube/."""

    def __init__(self):
        jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPSHandler(context=trial.TLS), urllib.request.HTTPCookieProcessor(jar)
        )
        self.home = f"https://{trial.address('core')}/roundcube/"

    def open(self, task, action="", form=None, **more):
        where = urllib.parse.urlencode({"_task": task, **({"_action": action} if action else {}), **more})
        headers = {"Referer": self.home}
        data = None
        if form is not None:
            form = {"_token": self.token, "_task": task, "_action": action, **form}
            data = urllib.parse.urlencode(form).encode()
            if "_remote" in form:
                headers["X-Roundcube-Request"] = self.token
        request = urllib.request.Request(f"{self.home}?{where}", data, headers)
        with self.opener.open(request, timeout=40) as response:
            self.address, self.page = response.geturl(), response.read().decode()
        if token := re.search(r'(?:"request_token":"|name="_token" value=")([^"]+)', self.page):
            self.token = token[1]
        return self.page

    def sign_in(self, password):
        self.open("login")
        self.open("login", "login", {"_user": USER, "_pass": password, "_timezone": "UTC", "_url": ""})
        return "_task=mail" in self.address

    def said(self):
        return re.findall(r'display_message\("([^"]*)","(\w+)"', self.page)


class Webmail(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        mailbox = {"domain": "shop.test", "local_part": "finn", "full_name": "Finn", "password": trial.PASSWORD}
        trial.api("mailbox/create", {**mailbox, "quota": 1 << 30, "active": 1, "isAdmin": 0})
        trial.wait_for_webmail()

    def setUp(self):
        self.browser = Browser()

    def test_signing_in(self):
        with self.assertRaises(urllib.error.HTTPError) as refused:
            self.browser.sign_in("guess")
        self.assertEqual(refused.exception.code, 401)
        self.assertTrue(Browser().sign_in(trial.PASSWORD))

    def test_sending(self):
        self.assertTrue(self.browser.sign_in(trial.PASSWORD))
        self.browser.open("mail", "compose")
        written = re.search(r"_id=(\w+)", self.browser.address)[1]
        sender = re.search(r'<option value="(\d+)"[^>]*>[^<]*finn', self.browser.page)[1]
        form = {"_id": written, "_from": sender, "_to": "friend@other.test", "_subject": "from webmail"}
        self.browser.open("mail", "send", {**form, "_message": trial.TEXT, "_is_html": "0"}, _framed="1")
        self.assertIn("sent_successfully", self.browser.page)
        got = trial.left_the_server("from webmail")
        self.assertEqual(got["sender"], USER)
        self.assertIn("d=shop.test", got["mail"]["DKIM-Signature"])
        trial.arrived(USER, "from webmail", folder="Sent")

    def test_holiday_form(self):
        self.assertTrue(self.browser.sign_in(trial.PASSWORD))
        self.browser.open("settings", "plugin.managesieve-vacation")
        self.assertIn('name="vacation_reason"', self.browser.page)
        names = "subject reason status interval interval_type addresses action from datefrom dateto".split()
        values = ["Away", "I am at the sea.", "on", "1", "days", USER, "keep", "", "", ""]
        form = {f"vacation_{name}": value for name, value in zip(names, values)}
        self.browser.open("settings", "plugin.managesieve-vacation", {**form, "_remote": "1"})
        self.assertNotIn("error", self.browser.page.lower())
        trial.deliver("ida@other.test", USER, "are you there")
        reply = trial.left_the_server("Away")
        self.assertEqual(reply["recipients"], ["ida@other.test"])
        self.assertIn("I am at the sea.", reply["mail"].get_content())

    def test_starting_again(self):
        """With the files of its image, and none from the internet."""
        key = "sed -n '/des_key/p' config/config.inc.php"
        before = trial.run_in("webmail", "sh", "-c", f"touch vendor/older-version plugins/of-the-owner; {key}")
        trial.compose("restart", "--timeout", "2", "webmail")
        trial.wait_for_webmail(seconds=20)
        self.assertTrue(self.browser.sign_in(trial.PASSWORD))
        there = trial.run_in("webmail", "sh", "-c", f"ls vendor/older-version plugins/of-the-owner 2>/dev/null; {key}")
        self.assertEqual(there.split(), ["plugins/of-the-owner", *before.split()])
        said = trial.compose("logs", "--no-log-prefix", "webmail")
        self.assertNotIn("composer", said.stdout + said.stderr)

    def test_zz_changing_the_password(self):
        """The last one: the others sign in with the first password."""
        new = "Another-pass-2"
        self.assertTrue(self.browser.sign_in(trial.PASSWORD))
        self.browser.open("settings", "plugin.password")
        form = {"_curpasswd": trial.PASSWORD, "_newpasswd": new, "_confpasswd": new}
        self.browser.open("settings", "plugin.password-save", form)
        trial.sign_in(USER, new).logout()
        with self.assertRaises(trial.imaplib.IMAP4.error):
            trial.sign_in(USER)
