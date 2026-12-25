import unittest

import trial

# From the other server, so that only its address is blocked and not this machine's.
REQUESTS = """
import http.client, ssl, sys
server, path, count = sys.argv[1], sys.argv[2], int(sys.argv[3])
link = http.client.HTTPSConnection(server, timeout=5, context=ssl._create_unverified_context())
for _ in range(count):
    try:
        link.request("GET", path)
        link.getresponse().read()
    except OSError:
        break  # blocked on the way
"""
OPEN = "import socket; socket.create_connection(('core', 443), 1)"


def is_blocked():
    return trial.compose("exec", "-T", "other", "python", "-c", OPEN, check=False).returncode != 0


class Blocking(unittest.TestCase):
    """Fail2ban once ran, counted and reported blocks, and blocked nobody."""

    def tearDown(self):
        trial.run_in("core", "fail2ban-client", "unban", "--all")

    def too_many(self, path, limit, jail):
        self.assertFalse(is_blocked())
        # Fewer than the limit are fine
        trial.run_in("other", "python", "-c", REQUESTS, "core", path, str(limit // 2))
        self.assertFalse(is_blocked())
        trial.run_in("other", "python", "-c", REQUESTS, "core", path, str(limit))
        trial.wait("the block", is_blocked)
        address = trial.address("other")
        self.assertIn(address, trial.run_in("core", "fail2ban-client", "status", jail))
        # Others still get in
        trial.api("settings/get_version")

        trial.run_in("core", "fail2ban-client", "set", jail, "unbanip", address)
        trial.wait("the end of the block", lambda: not is_blocked())

    def test_console(self):
        self.too_many("/api/languages/get", 1000, "core-accesslimit")

    def test_webmail(self):
        trial.wait_for_webmail()
        self.too_many("/roundcube/nothing", 600, "roundcube-accesslimit")
