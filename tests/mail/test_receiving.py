import smtplib
import unittest

import trial


class Receiving(unittest.TestCase):
    def refuses(self, to, subject="refused", **more):
        """For good: after a temporary error the sender would try for days."""
        with self.assertRaises((smtplib.SMTPRecipientsRefused, smtplib.SMTPDataError)) as refused:
            trial.deliver("eve@other.test", to, subject, **more)
        error = refused.exception
        code = error.smtp_code if isinstance(error, smtplib.SMTPDataError) else error.recipients[to][0]
        self.assertGreaterEqual(code, 500, error)

    def test_mail_arrives(self):
        trial.deliver("eve@other.test", "ann@shop.test", "hello ann")
        mail = trial.arrived("ann@shop.test", "hello ann")
        self.assertIn("This is line 7 of a letter", mail.get_content())
        self.assertEqual(mail["Return-Path"], "<eve@other.test>")

    def test_alias_and_tag(self):
        trial.deliver("eve@other.test", "sales@shop.test", "to the alias")
        trial.arrived("ann@shop.test", "to the alias")
        trial.deliver("eve@other.test", "bob+orders@shop.test", "to a tag")
        trial.arrived("bob@shop.test", "to a tag")

    def test_no_mail_for_others(self):
        self.refuses("friend@other.test")
        self.refuses("nobody@shop.test")
        # Not a pattern for the database
        self.refuses("a%@shop.test")
        self.refuses("an_@shop.test")

    def test_no_mail_for_a_domain_that_only_sends(self):
        self.refuses("news@away.test")

    def test_spam(self):
        self.refuses("ann@shop.test", text=trial.GTUBE)
        trial.deliver("eve@other.test", "ann@shop.test", "marked", text=trial.GTUBE_MARKED)
        trial.arrived("ann@shop.test", "marked", folder="Junk")
        self.assertNotIn("marked", trial.subjects("ann@shop.test"))

    def test_full_mailbox(self):
        full = {"domain": "shop.test", "local_part": "full", "full_name": "Full", "password": trial.PASSWORD}
        trial.api("mailbox/create", {**full, "quota": 3000, "quota_active": 1, "active": 1, "isAdmin": 0})
        # The mail that goes over the limit still comes in.
        for subject in ("fits", "the last one"):
            trial.deliver("eve@other.test", "full@shop.test", subject)
            trial.arrived("full@shop.test", subject)
        with self.assertRaises(smtplib.SMTPRecipientsRefused) as refused:
            trial.deliver("eve@other.test", "full@shop.test", "one too many")
        self.assertEqual(refused.exception.recipients["full@shop.test"][0], 552)

    def test_junk_teaches_the_filter(self):
        """Moving mail to Junk and back runs the scripts that teach Rspamd."""
        trial.deliver("eve@other.test", "dan@shop.test", "for the filter")
        trial.arrived("dan@shop.test", "for the filter")

        def learned():
            text = trial.run_in("rspamd", "rspamc", "stat")
            return next(int(line.split(":")[1]) for line in text.splitlines() if "learned" in line.lower())

        before = learned()
        for source, target in (("INBOX", "Junk"), ("Junk", "INBOX")):
            with trial.sign_in("dan@shop.test") as imap:
                imap.select(source)
                number = imap.search(None, "SUBJECT", '"for the filter"')[1][0]
                self.assertEqual(imap.uid("MOVE", imap.fetch(number, "(UID)")[1][0].split()[-1].rstrip(b")"), target)[0], "OK")
            before = trial.wait(f"Rspamd learned from {target}", lambda: learned() > before and learned())
