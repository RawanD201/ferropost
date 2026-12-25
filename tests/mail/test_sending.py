import imaplib
import smtplib
import socket
import ssl
import unittest

import trial


class Sending(unittest.TestCase):
    def test_mail_leaves_signed(self):
        for port in (465, 587):
            with self.subTest(port=port):
                trial.send("ann@shop.test", "friend@other.test", f"hello through {port}", port=port)
                got = trial.left_the_server(f"hello through {port}")
                self.assertEqual(got["sender"], "ann@shop.test")
                signature = "".join(got["mail"]["DKIM-Signature"].split())
                self.assertIn(";d=shop.test;", signature)
                records = trial.api("domains/list?page=1&page_size=10&keyword=shop.test")["list"][0]["dns_records"]
                selector = signature.split(";s=")[1].split(";")[0]
                self.assertTrue(records["dkim"]["host"].startswith(f"{selector}._domainkey"), records["dkim"])

    def test_address_of_the_sender_stays_private(self):
        own = socket.create_connection((trial.address("postfix"), 25)).getsockname()[0]
        trial.send("ann@shop.test", "friend@other.test", "from home")
        trial.send("ann@shop.test", "bob@shop.test", "from home")
        for mail in (trial.left_the_server("from home")["mail"], trial.arrived("bob@shop.test", "from home")):
            self.assertNotIn(own, mail.as_string())
            self.assertNotIn("Authenticated sender", mail.as_string())

    def test_signing_in(self):
        with self.assertRaises(smtplib.SMTPAuthenticationError):
            trial.send("ann@shop.test", "friend@other.test", "wrong", password="guess")
        with self.assertRaises(imaplib.IMAP4.error):
            trial.sign_in("ann@shop.test", "guess")

    def test_no_password_without_encryption(self):
        for port in (25, 587):
            with smtplib.SMTP(trial.address("postfix"), port, timeout=10) as smtp:
                smtp.ehlo()
                self.assertTrue(smtp.has_extn("starttls"))
                self.assertFalse(smtp.has_extn("auth"), port)
        with imaplib.IMAP4(trial.address("dovecot"), 143) as imap:
            with self.assertRaises(imaplib.IMAP4.error):
                imap.login("ann@shop.test", trial.PASSWORD)

    def test_only_own_addresses(self):
        trial.send("sales@shop.test", "friend@other.test", "as an alias", login="ann@shop.test")
        self.assertEqual(trial.left_the_server("as an alias")["sender"], "sales@shop.test")
        for sender in ("bob@shop.test", "boss@shop.test", "somebody@other.test"):
            with self.subTest(sender), self.assertRaises(smtplib.SMTPRecipientsRefused):
                trial.send(sender, "friend@other.test", "as somebody else", login="ann@shop.test")
        self.assertEqual(trial.at_other_server("as somebody else"), [])

    def test_domain_that_only_sends(self):
        trial.send("news@away.test", "friend@other.test", "from away", login="ann@shop.test")
        self.assertIn("d=away.test", trial.left_the_server("from away")["mail"]["DKIM-Signature"])

    def test_old_encryption(self):
        def version(service, port, wanted):
            context = ssl._create_unverified_context()
            context.set_ciphers("ALL:@SECLEVEL=0")
            context.minimum_version = context.maximum_version = wanted
            with socket.create_connection((trial.address(service), port), 10) as plain:
                with context.wrap_socket(plain) as secure:
                    return secure.version()

        for service, port in (("postfix", 465), ("dovecot", 993)):
            self.assertEqual(version(service, port, ssl.TLSVersion.TLSv1_2), "TLSv1.2")
            self.assertEqual(version(service, port, ssl.TLSVersion.TLSv1_3), "TLSv1.3")
            with self.assertRaises(OSError):
                version(service, port, ssl.TLSVersion.TLSv1_1)
