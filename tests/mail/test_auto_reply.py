import smtplib
import time
import unittest

import trial

SCRIPT = """require ["vacation"];
vacation :days 1 :subject "On holiday" :addresses ["dan@shop.test", "dan.alias@shop.test"] "Back on Monday. \u00fc";
"""


class AutoReply(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        trial.api("mail_forward/add", {"address": "dan.alias@shop.test", "goto": "dan@shop.test", "active": 1})
        trial.Sieve("dan@shop.test").use(SCRIPT)

    def replies(self, to):
        return [item for item in trial.at_other_server("On holiday") if item["recipients"] == [to]]

    def test_colleague_gets_one(self):
        trial.send("bob@shop.test", "dan@shop.test", "a question")
        reply = trial.arrived("bob@shop.test", "On holiday")
        self.assertEqual(reply["From"], "dan@shop.test")
        self.assertEqual(reply["Auto-Submitted"], "auto-replied (vacation)")
        self.assertIn("Back on Monday. \u00fc", reply.get_content())
        # Once a day is enough.
        trial.send("bob@shop.test", "dan@shop.test", "another question")
        trial.arrived("dan@shop.test", "another question")
        time.sleep(2)
        self.assertEqual(trial.subjects("bob@shop.test").count("On holiday"), 1)

    def test_stranger_gets_a_signed_one(self):
        trial.deliver("eve@other.test", "dan@shop.test", "are you there")
        reply = trial.wait("a reply", lambda: self.replies("eve@other.test"))[0]
        self.assertIn("d=shop.test", reply["mail"]["DKIM-Signature"])

    def test_alias_answers_as_itself(self):
        trial.deliver("al@other.test", "dan.alias@shop.test", "to the alias")
        reply = trial.wait("a reply", lambda: self.replies("al@other.test"))[0]
        self.assertEqual((reply["sender"], reply["mail"]["From"]), ("dan.alias@shop.test",) * 2)

    def test_machines_get_none(self):
        trial.deliver("list@other.test", "dan@shop.test", "from a list", headers=["List-Id: <a.other.test>"])
        trial.deliver("robot@other.test", "dan@shop.test", "from a robot", headers=["Auto-Submitted: auto-replied"])
        trial.deliver("spam@other.test", "dan@shop.test", "an offer", text=trial.GTUBE_MARKED)
        for subject, folder in (("from a list", "INBOX"), ("from a robot", "INBOX"), ("an offer", "Junk")):
            trial.arrived("dan@shop.test", subject, folder)
        time.sleep(3)
        for sender in ("list", "robot", "spam"):
            self.assertEqual(self.replies(f"{sender}@other.test"), [])

    def test_filters_cannot_forward(self):
        """A stolen password must not send every new mail elsewhere without a trace."""
        trial.Sieve("emil@shop.test").use('redirect "thief@other.test"; keep;')
        trial.deliver("eve@other.test", "emil@shop.test", "a secret")
        trial.arrived("emil@shop.test", "a secret")
        time.sleep(2)
        self.assertEqual([i for i in trial.at_other_server() if "thief@other.test" in i["recipients"]], [])

    def test_its_password_is_no_way_in(self):
        with self.assertRaises(smtplib.SMTPAuthenticationError):
            trial.send("dan@shop.test", "friend@other.test", "x", login="dan@shop.test*auto-reply", password="guess")
