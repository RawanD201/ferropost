import json
import subprocess
import unittest

import trial


class Network(unittest.TestCase):
    def test_no_mail_can_leave(self):
        """No server here has a way to the internet, or a port on this machine."""
        services = json.loads(trial.compose("config", "--format", "json").stdout)["services"]
        running = trial.compose("ps", "--quiet").stdout.split()
        self.assertEqual(len(running), len(services))
        for container in running:
            details = json.loads(subprocess.check_output(["docker", "inspect", container]))[0]
            self.assertEqual(details["HostConfig"]["PortBindings"] or {}, {}, details["Name"])
            self.assertEqual(len(details["NetworkSettings"]["Networks"]), 1, details["Name"])
        for service in ("postfix", "core", "webmail"):
            # The first column after the name is the destination, the third the gateway.
            routes = [line.split() for line in trial.run_in(service, "cat", "/proc/net/route").splitlines()[1:]]
            self.assertTrue(routes)
            self.assertEqual({route[2] for route in routes}, {"00000000"}, service)

    def test_core_has_no_docker(self):
        self.assertIn("not a socket", trial.run_in("core", "sh", "-c", "[ -S /var/run/docker.sock ] || echo not a socket"))
