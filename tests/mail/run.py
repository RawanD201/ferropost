#!/usr/bin/env python3
"""Runs real mail through the images and the configuration of this checkout.

    python3 tests/mail/run.py                  all trials, about two minutes
    python3 tests/mail/run.py test_forwarding  one file
    python3 tests/mail/run.py --keep           leave the servers running

It needs Linux, Docker, and the images: `bash images.sh get` downloads or
builds them. The servers run in a network of their own without a way out, and
their files lie in a temporary folder.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE))

import trial

OWN_IMAGES = ["core", "postfix", "dovecot", "rspamd"]
SERVICES = ["pgsql", "redis", "rspamd", "dovecot", "postfix", "webmail", "core", "other", "old"]
PORTS = {"postfix": [25, 465, 587], "dovecot": [143, 993, 995, 4190], "rspamd": [11332], "core": [443], "other": [25, 8080], "old": [993]}


def prepare(folder):
    """What install.sh makes of a checkout, in `folder`."""
    files = subprocess.run(
        ["git", "ls-files", "-z", "docker-compose.yml", "conf"], cwd=ROOT, check=True, capture_output=True
    ).stdout.split(b"\0")
    for name in filter(None, map(os.fsdecode, files)):
        target = folder / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / name, target)
    (folder / ".env").write_text("".join(f"{key}={value}\n" for key, value in trial.SETTINGS.items()))
    (folder / "ssl").mkdir()
    subprocess.run(
        ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=mail.shop.test",
         "-keyout", folder / "ssl/key.pem", "-out", folder / "ssl/cert.pem"],
        check=True, capture_output=True,
    )
    # Docker's own names have no MX records.
    (folder / "conf/postfix/conf").mkdir()
    (folder / "conf/postfix/conf/extra.cf").write_text(
        "smtp_host_lookup = native\nsmtp_dns_support_level = disabled\n"
    )
    # All agreed test texts: one to refuse, one to mark as spam.
    (folder / "conf/rspamd/local.d/options.inc").write_text('gtube_patterns = "all";\n')


def wait_for_servers():
    for service, ports in PORTS.items():
        for port in ports:
            trial.wait(f"{service}:{port}", lambda: trial.is_open(service, port), seconds=90)


def show_logs(folder):
    print("\n===== what the servers said =====", flush=True)
    for service in SERVICES:
        print(f"--- {service}", flush=True)
        trial.compose("logs", "--no-log-prefix", "--tail", "15", service, check=False, capture_output=False)
    # What became of each mail: at Postfix, in the spam filter, in its mailbox.
    lines = {
        "postfix/mail.log": "message-id=|status=|reject|warning|error",
        "rspamd/rspamd.log": "rspamd_task_write_log|error|warn",
        "dovecot/mail.log": "sieve: |[Ee]rror|[Ww]arning|failed",
    }
    for file, words in lines.items():
        print(f"--- {file}", flush=True)
        subprocess.run(
            ["docker", "run", "--rm", "--network", "none", "-v", f"{folder}/logs:/logs:ro",
             trial.compose_image("redis"), "grep", "-E", words, f"/logs/{file}"]
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("names", nargs="*", help="such as test_forwarding or test_forwarding.Forwarding.test_loop")
    parser.add_argument("--keep", action="store_true", help="leave the servers running")
    options = parser.parse_args()

    for name in OWN_IMAGES:
        if subprocess.run(["docker", "image", "inspect", f"ferropost/{name}:local"], capture_output=True).returncode:
            sys.exit(f"The image ferropost/{name}:local is missing: bash images.sh get {name}")

    folder = Path(tempfile.mkdtemp(prefix="ferropost-trial-"))
    os.environ |= {"TRIAL_FOLDER": str(folder), "TRIAL_FILES": str(HERE)}
    passed = False
    try:
        prepare(folder)
        started = time.monotonic()
        trial.compose("up", "--detach", "--no-build", "--quiet-pull", *SERVICES)
        wait_for_servers()
        trial.set_up()
        print(f"The servers are ready after {time.monotonic() - started:.0f} seconds.", flush=True)
        loader = unittest.defaultTestLoader
        tests = loader.loadTestsFromNames(options.names) if options.names else loader.discover(str(HERE))
        passed = unittest.TextTestRunner(verbosity=2).run(tests).wasSuccessful()
    finally:
        if not passed:
            show_logs(folder)
        if options.keep:
            print(f"Still running, in {folder}. To end it:\n  docker compose -p {trial.PROJECT} down -v")
        else:
            remove(folder)
    sys.exit(not passed)


def remove(folder):
    image = trial.compose_image("redis")
    trial.compose("down", "--volumes", "--timeout", "2", check=False)
    # The servers' files belong to their users.
    subprocess.run(
        ["docker", "run", "--rm", "--network", "none", "-v", f"{folder}:/trial", image,
         "find", "/trial", "-mindepth", "1", "-delete"]
    )
    folder.rmdir()


if __name__ == "__main__":
    main()
