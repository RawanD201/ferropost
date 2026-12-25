import smtplib
import unittest

import trial


class WithoutDatabase(unittest.TestCase):
    """Runs last: Postfix asks a database that was away only after a minute again."""

    def test_mail_is_put_off_not_refused(self):
        trial.compose("stop", "--timeout", "5", "pgsql")
        # Neither of a domain Postfix has just asked for
        for to in ("new.person@shop.test", "somebody@another.test"):
            with self.assertRaises(smtplib.SMTPRecipientsRefused) as put_off:
                trial.deliver("eve@other.test", to, "please wait")
            code, reason = put_off.exception.recipients[to]
            self.assertIn(code, range(400, 500), reason)
