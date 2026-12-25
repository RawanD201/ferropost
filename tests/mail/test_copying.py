import unittest

import trial


def save(folder, subject, *flags):
    text = trial.message("bob@other.test", "cleo@old.test", subject).decode()
    trial.run_in("old", "doveadm", "save", "-u", "cleo", "-r", "1583143200", "-m", folder, input=text)
    if flags:
        trial.run_in("old", "doveadm", "flags", "add", "-u", "cleo", " ".join(flags), "mailbox", folder, "subject", subject)


class Copying(unittest.TestCase):
    """cleo had her mail at old.test and brings it along."""

    def copy(self, **more):
        account = {"mailbox": "cleo@shop.test", "host": "old.test", "username": "cleo", "password": "old-secret"}
        trial.api("mailbox/copy_mail", {**account, "any_certificate": True, **more})

        def ended():
            status = trial.api("mailbox/copy_mail_status?mailbox=cleo@shop.test")
            return status if status["state"] != "running" else None

        return trial.wait("the copy", ended, seconds=60)

    def test_everything_comes_along_once(self):
        trial.run_in("old", "doveadm", "mailbox", "create", "-s", "-u", "cleo", "Work/Projekt Ä")
        save("INBOX", "one")
        save("INBOX", "two", r"\Seen", r"\Flagged")
        save("Work/Projekt Ä", "a plan")
        save("Sent Items", "sent long ago")

        self.assertEqual(self.copy()["state"], "done", self.copy())
        self.assertEqual(trial.subjects("cleo@shop.test")[:2], ["one", "two"])
        self.assertEqual(trial.subjects("cleo@shop.test", "Sent"), ["sent long ago"])
        # Names in IMAP are in UTF-7.
        self.assertEqual(trial.subjects("cleo@shop.test", "Work.Projekt &AMQ-"), ["a plan"])
        with trial.sign_in("cleo@shop.test") as imap:
            imap.select("INBOX", readonly=True)
            details = [part.decode() for part in imap.fetch("1:2", "(FLAGS INTERNALDATE)")[1]]
        self.assertNotIn("Seen", details[0])
        self.assertIn(r"\Seen", details[1])
        self.assertIn(r"\Flagged", details[1])
        self.assertIn("02-Mar-2020", details[0])

        # Later only what is new; what was deleted here stays deleted.
        with trial.sign_in("cleo@shop.test") as imap:
            imap.select("INBOX")
            imap.store("1", "+FLAGS", r"(\Deleted)")
            imap.expunge()
        save("INBOX", "three")
        self.assertEqual(self.copy()["state"], "done")
        self.assertEqual(trial.subjects("cleo@shop.test"), ["two", "three"])

    def test_nothing_without_the_right_password_or_certificate(self):
        self.assertEqual(self.copy(password="guess")["state"], "failed")
        self.assertEqual(self.copy(any_certificate=False)["state"], "failed")
