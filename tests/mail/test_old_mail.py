import re
import time
import unittest

import trial


def save(folder, subject):
    trial.run_in(
        "dovecot", "doveadm", "save", "-u", "bob@shop.test", "-m", folder,
        input=trial.message("a@other.test", "bob@shop.test", subject, headers=["X-Old: 1"]).decode(),
    )


def expunge(mailbox, *search):
    """As the core calls it (`clean_folders`), with seconds instead of days."""
    done = trial.compose("exec", "-T", "dovecot", "doveadm", "expunge", "-u", mailbox, *search, check=False)
    return done.returncode


class OldMail(unittest.TestCase):
    def test_only_what_is_old_in_trash_and_junk(self):
        trial.run_in("dovecot", "doveadm", "mailbox", "create", "-u", "bob@shop.test", "Trash.Kept")
        for folder in ("Sent", "Trash", "Junk", "Trash.Kept"):
            save(folder, "old")
        save("Sent", "deleted just now")
        time.sleep(6)
        save("Trash", "fresh")
        # An old mail somebody deletes today is new in Trash.
        trial.run_in(
            "dovecot", "doveadm", "move", "-u", "bob@shop.test", "Trash", "mailbox", "Sent", "subject", "deleted just now"
        )

        trash, junk = (["(", "mailbox", box, "savedbefore", age, ")"] for box, age in (("Trash", "5s"), ("Junk", "9d")))
        self.assertEqual(expunge("bob@shop.test", *trash, "OR", *junk), 0)
        self.assertEqual(trial.subjects("bob@shop.test", "Trash"), ["fresh", "deleted just now"])
        self.assertEqual(trial.subjects("bob@shop.test", "Junk"), ["old"])
        self.assertEqual(expunge("bob@shop.test", "mailbox", "Junk", "savedbefore", "5s"), 0)
        self.assertEqual(trial.subjects("bob@shop.test", "Junk"), [])
        for folder in ("Sent", "Trash.Kept"):
            self.assertEqual(trial.subjects("bob@shop.test", folder), ["old"], folder)

    def test_mailbox_nobody_opened_yet(self):
        new = {"domain": "shop.test", "local_part": "new", "full_name": "New", "password": trial.PASSWORD}
        trial.api("mailbox/create", {**new, "quota": 1 << 30, "active": 1, "isAdmin": 0})
        self.assertEqual(expunge("new@shop.test", "mailbox", "Trash", "savedbefore", "30d"), 0)
        self.assertNotEqual(expunge("nobody@shop.test", "mailbox", "Trash", "savedbefore", "30d"), 0)

    def test_words_are_the_cores(self):
        """The search above is the one the core builds."""
        source = (trial.ROOT / "core-rs/crates/domain/src/mailboxes.rs").read_text()
        self.assertTrue(re.search(r'\["\(", "mailbox", folder, "savedbefore", &age, "\)"\]', source))
