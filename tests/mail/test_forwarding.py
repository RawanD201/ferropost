import smtplib
import unittest

import trial


class Forwarding(unittest.TestCase):
    """outside@ goes to friend@other.test and bob; lost@ to an address that is gone."""

    def test_return_address(self):
        """Forwarded mail passes SPF: its return address is on this server's domain."""
        trial.deliver("carl@other.test", "outside@shop.test", "please forward")
        got = trial.left_the_server("please forward")
        self.assertEqual(got["recipients"], ["friend@other.test"])
        self.assertRegex(got["sender"], r"^bounce-[0-9a-f]{32}@shop\.test$")
        self.assertEqual(got["mail"]["From"], "carl@other.test")
        # In a mailbox here nothing changes.
        self.assertEqual(trial.arrived("bob@shop.test", "please forward")["Return-Path"], "<carl@other.test>")

        # A bounce to it finds the sender.
        trial.deliver("", got["sender"], "it came back")
        back = trial.left_the_server("it came back")
        self.assertEqual((back["sender"], back["recipients"]), ("", ["carl@other.test"]))

    def test_made_up_return_address(self):
        with self.assertRaises(smtplib.SMTPRecipientsRefused):
            trial.deliver("", f"bounce-{'0' * 32}@shop.test", "a guess")

    def test_bounces_keep_the_empty_sender(self):
        trial.deliver("", "outside@shop.test", "not delivered")
        self.assertEqual(trial.left_the_server("not delivered")["sender"], "")

    def test_address_that_is_gone(self):
        trial.deliver("carl@other.test", "lost@shop.test", "to nobody")
        notice = trial.wait(
            "a notice for the sender",
            lambda: [
                item
                for item in trial.at_other_server()
                if item["recipients"] == ["carl@other.test"] and "gone@other.test" in item["data"]
            ],
        )[0]
        self.assertEqual(notice["sender"], "")

    def test_mail_of_a_colleague(self):
        trial.send("ann@shop.test", "outside@shop.test", "from ann")
        got = trial.left_the_server("from ann")
        self.assertIn("d=shop.test", got["mail"]["DKIM-Signature"])
        trial.arrived("bob@shop.test", "from ann")
