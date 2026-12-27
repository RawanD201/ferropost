#!/usr/bin/env python3
"""Installs Ferropost on new servers, updates it, reboots them, and brings back a backup.

    python3 tests/vm/run.py               Debian, Ubuntu and Rocky Linux, one after another
    python3 tests/vm/run.py debian        only this one, about ten minutes
    python3 tests/vm/run.py --from v0.1   update from this version
    python3 tests/vm/run.py --keep        leave the machine running

After each step an administrator signs in, and one person sends another a mail
and reads it in the webmail. All mails from the steps before must still be there.

It needs Linux with KVM (/dev/kvm), QEMU, 3 GB of free memory and 8 GB of disk.
The systems are downloaded once, into tests/vm/images, and compared with their
hashes. The machines are reached from this computer only. In them, `prepare.sh`
blocks outgoing mail and Let's Encrypt; nothing is installed before that works.

Only commits are tried, and only those whose images GitHub has published:
building the core takes more memory than these machines have.
"""

import argparse
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from machine import HERE, IMAGES, SYSTEMS, Machine, image, is_published, wait
from people import People

ROOT = HERE.parent.parent
BLOCKED = "test $(iptables -t mangle -S | grep -c -- '-j DROP') = 4"


def git(*args, cwd=ROOT):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()


def core_of(copy, commit):
    """The tag of the core's image in that version."""
    git("checkout", "-q", "--detach", commit, cwd=copy)
    return subprocess.run(["bash", "images.sh", "key", "core"], cwd=copy, capture_output=True, text=True).stdout.strip()


def versions(copy, old, new):
    """Both commits, checked; without `old` the oldest of the last 40 that has images."""
    new = git("rev-parse", f"{new}^{{commit}}")
    core = core_of(copy, new)
    if not (core and is_published("core", core)):
        sys.exit(f"GitHub has no core image for {new[:8]}. Push it, wait for the run of \"Images\", and try again.")
    if old:
        old = git("rev-parse", f"{old}^{{commit}}")
        if not is_published("core", core_of(copy, old)):
            sys.exit(f"GitHub has no core image for {old[:8]}. Choose another version.")
        return old, new
    for commit in reversed(git("rev-list", "--first-parent", "--max-count=40", f"{new}^").split()):
        before = core_of(copy, commit)
        if before and is_published("core", before):
            return commit, new
    sys.exit("Among the last 40 versions there is none to update from. Name one with --from.")


class Trial:
    def __init__(self, system, folder, copy, old, new):
        self.machine = Machine(system, folder)
        self.people = People(self.machine)
        self.copy, self.old, self.new = copy, old, new
        self.steps = []

    def step(self, name, act):
        started = time.monotonic()
        try:
            act()
            self.people.use()
            self.machine.run(BLOCKED)
        except Exception as error:
            self.steps.append((name, "FAILED", time.monotonic() - started))
            print(f"{self.machine.system}: {name} FAILED: {error}", flush=True)
            raise
        self.steps.append((name, "ok", time.monotonic() - started))
        print(f"{self.machine.system}: {name}, {self.steps[-1][2]:.0f} s", flush=True)

    def run(self):
        started = time.monotonic()
        self.machine.start()
        self.machine.run((HERE / "prepare.sh").read_text(), seconds=400)
        self.machine.run(BLOCKED)
        print(f"{self.machine.system}: ready, and closed for mail, {time.monotonic() - started:.0f} s", flush=True)
        self.step("install", self.install)
        self.step("update", self.update)
        self.step("reboot", self.machine.reboot)
        self.step("backup and restore", self.restore)
        if self.machine.system == "rocky":
            self.machine.run("test $(getenforce) = Enforcing; ! grep 'denied.*container' /var/log/audit/audit.log")

    def script(self, script, log, seconds):
        """Runs a script there and shows the end of what it said when it fails."""
        self.machine.run(f"cd /opt/ferropost && {{ {script}; }} > /root/{log}.log 2>&1 < /dev/null || {{ tail -n 25 /root/{log}.log; exit 1; }}", seconds)

    def install(self):
        self.machine.push(self.copy, self.old)
        self.machine.run("git clone -q /root/origin.git /opt/ferropost")
        self.script("bash install.sh --domain ferro.test --TZ UTC", "install", 1500)

    def update(self):
        self.machine.push(self.copy, self.new)
        # A new update.sh asks to be run again.
        self.script("yes | bash update.sh || { grep -q 'run update.sh script again' /root/update.log && yes | bash update.sh; }", "update", 1500)
        there = self.machine.run("cd /opt/ferropost && git merge-base HEAD origin/main")
        assert there == self.new, f"The checkout is at {there} instead of {self.new}"

    def restore(self):
        """What comes after the backup is gone afterwards, everything else is back."""
        self.script("bash ferropost.sh backup /root/saved", "backup", 300)
        self.people.send("after-the-backup")
        wait("the mail after the backup", lambda: "after-the-backup" in self.people.inbox(), 60)
        self.script("yes yes | bash ferropost.sh restore /root/saved/ferropost-*", "restore", 400)

    def explain(self):
        """What the machine says when a step failed."""
        print(self.machine.run(
            "docker ps -a --format '{{.Names}} {{.Status}}'; cd /opt/ferropost && docker compose logs --no-log-prefix --tail 12 2>&1 | cut -c1-240",
            seconds=40, check=False,
        ), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("systems", nargs="*", metavar="system", help=", ".join(SYSTEMS))
    parser.add_argument("--from", dest="old", help="the version to install first")
    parser.add_argument("--to", dest="new", default="HEAD", help="the version to update to")
    parser.add_argument("--keep", action="store_true", help="leave the machine running")
    options = parser.parse_args()
    # Stopped from outside, it switches its machine off, too
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    if unknown := set(options.systems) - set(SYSTEMS):
        parser.error(f"unknown: {', '.join(unknown)}")
    systems = options.systems or list(SYSTEMS)
    if options.keep and len(systems) > 1:
        parser.error("--keep needs one system")
    for system in systems:
        image(system)

    trials = []
    with tempfile.TemporaryDirectory(prefix="trial-", dir=IMAGES, delete=not options.keep) as work:
        copy = Path(work) / "copy"
        git("clone", "-q", "--shared", "--no-checkout", str(ROOT), str(copy))
        old, new = versions(copy, options.old, options.new)
        print(f"From {git('log', '-1', '--format=%h %s', old)}\nto   {git('log', '-1', '--format=%h %s', new)}", flush=True)
        for system in systems:
            folder = Path(work) / system
            folder.mkdir()
            trial = Trial(system, folder, copy, old, new)
            trials.append(trial)
            passed = False
            try:
                trial.run()
                passed = True
            except (Exception, SystemExit) as error:
                print(f"{system}: {type(error).__name__}: {error}", flush=True)
                if trial.steps:
                    trial.explain()
            finally:
                trial.passed = passed
                if options.keep:
                    machine = trial.machine
                    print(f"Still running, process {machine.process.pid}, its files are in {folder}. To enter it:\n"
                          f"  {' '.join(machine.ssh())} root@127.0.0.1\nThe console: {trial.people.address}")
                else:
                    trial.machine.stop()
                    (folder / "disk.qcow2").unlink(missing_ok=True)

    print()
    for trial in trials:
        said = ", ".join(f"{name} {result} ({seconds:.0f} s)" for name, result, seconds in trial.steps)
        print(f"{'passed' if trial.passed else 'FAILED':7}{trial.machine.system}: {said or 'did not get ready'}")
    sys.exit(not all(trial.passed for trial in trials))


if __name__ == "__main__":
    main()
