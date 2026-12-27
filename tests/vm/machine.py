"""A server that is thrown away: a virtual machine that only this computer reaches."""

import functools
import hashlib
import http.server
import json
import socket
import subprocess
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
IMAGES = HERE / "images"

# Versions with a date never change. For a newer one, take its address and
# hash from the list of checksums beside it.
SYSTEMS = {
    "debian": (
        "https://cloud.debian.org/images/cloud/trixie/20261217-2695/debian-13-genericcloud-amd64-20261217-2695.qcow2",
        "sha512", "95353a3ba8480eb3560ccbb6cff82738d9d0fb066cc30fff9ce8d6978468f8cb"
        "82d5b935b8f150d3f481f33dba62be6b2236e7a79111e33569762269867a2e42",
    ),
    "ubuntu": (
        "https://cloud-images.ubuntu.com/minimal/releases/noble/release-20261211/ubuntu-24.04-minimal-cloudimg-amd64.img",
        "sha256", "998917f30f02a11770923b651ee0b8526b54096b375981b4b3d1fbf232e59b60",
    ),
    "rocky": (
        "https://download.rockylinux.org/pub/rocky/9/images/x86_64/Rocky-9-GenericCloud-Base-9.9-20261112.0.x86_64.qcow2",
        "sha256", "4f88f4209de50813d8054ab97309e7169a580206a0c4ea04f375d36c4846d50e",
    ),
}

# The machine's ports that this computer reaches: SSH, SMTP, IMAP, the console
PORTS = (22, 465, 993, 443)


def wait(what, test, seconds):
    end = time.monotonic() + seconds
    while True:
        try:
            if result := test():
                return result
        except (OSError, subprocess.SubprocessError) as error:
            what = f"{what.split(' (')[0]} ({error})"
        if time.monotonic() > end:
            raise TimeoutError(f"still waiting after {seconds} seconds for {what}")
        time.sleep(1)


def image(system):
    """The system's disk, downloaded once and compared with its hash every time."""
    address, kind, wanted = SYSTEMS[system]
    file = IMAGES / address.rsplit("/", 1)[1]
    if not file.exists():
        IMAGES.mkdir(exist_ok=True)
        print(f"{system}: downloading {address}", flush=True)
        part = file.with_suffix(".part")
        subprocess.run(["curl", "-fL", "--retry", "5", "-C", "-", "-sS", "-o", part, address], check=True)
        part.rename(file)
    with file.open("rb") as content:
        if hashlib.file_digest(content, kind).hexdigest() != wanted:
            raise SystemExit(f"{file} is not the file that was published. Delete it and look why.")
    return file


def free_port():
    with socket.socket() as one:
        one.bind(("127.0.0.1", 0))
        return one.getsockname()[1]


class Machine:
    def __init__(self, system, folder):
        self.system, self.folder = system, folder
        self.ports = {port: free_port() for port in PORTS}
        self.process = None

    def start(self, memory=2800, processors=3):
        """Starts it for the first time, with a new disk and a key made for it."""
        disk, key = self.folder / "disk.qcow2", self.folder / "key"
        subprocess.run(
            ["qemu-img", "create", "-q", "-f", "qcow2", "-b", image(self.system), "-F", "qcow2", disk, "30G"], check=True
        )
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "trial", "-f", key], check=True)
        settings = self._settings(key.with_suffix(".pub").read_text().strip())
        try:
            self._boot(memory, processors, "-smbios", f"type=1,serial=ds=nocloud;s=http://10.0.2.2:{settings.server_port}/")
        finally:
            settings.shutdown()

    def _boot(self, memory, processors, *more):
        forwards = "".join(f",hostfwd=tcp:127.0.0.1:{here}-:{there}" for there, here in self.ports.items())
        self.process = subprocess.Popen(
            ["qemu-system-x86_64", "-enable-kvm", "-cpu", "host", "-m", str(memory), "-smp", str(processors),
             "-display", "none", "-serial", f"file:{self.folder / 'screen.log'}",
             "-drive", f"file={self.folder / 'disk.qcow2'},if=virtio,cache=unsafe",
             "-netdev", f"user,id=n,ipv6=off{forwards}", "-device", "virtio-net-pci,netdev=n", *more],
            stdin=subprocess.DEVNULL,
        )
        wait("the machine to answer", self.answers, 150)

    def resize(self, memory, processors):
        """Switches it off and on again with another size."""
        self.run("sync; systemctl poweroff", check=False)
        self.process.wait(60)
        self._boot(memory, processors)

    def _settings(self, key):
        """What the machine asks for when it starts for the first time."""
        folder = self.folder / "settings"
        folder.mkdir()
        (folder / "meta-data").write_text("instance-id: trial\nlocal-hostname: trial\n")
        (folder / "vendor-data").write_text("")
        (folder / "user-data").write_text(
            f'#cloud-config\ndisable_root: false\nssh_pwauth: false\npackage_update: false\n'
            f'users:\n  - name: root\n    ssh_authorized_keys: ["{key}"]\n'
        )

        class Quiet(http.server.SimpleHTTPRequestHandler):
            def log_message(self, *_):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=folder))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        return server

    def ssh(self):
        """The command line that reaches it; its key was made a moment ago and is nowhere else."""
        return ["ssh", "-q", "-i", str(self.folder / "key"), "-p", str(self.ports[22]), "-o", "BatchMode=yes",
                "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "ConnectTimeout=5",
                "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=8"]

    def run(self, script, seconds=60, check=True):
        """Runs a script there; returns what it says, and with `check` insists on success."""
        done = subprocess.run([*self.ssh(), "root@127.0.0.1", "bash -s"], input=script, text=True,
                              capture_output=True, timeout=seconds)
        if check and done.returncode:
            raise RuntimeError(f"exit {done.returncode}: {(done.stdout + done.stderr).strip()[-1500:]}")
        return done.stdout.strip()

    def answers(self):
        if self.process.poll() is not None:
            raise SystemExit("The machine did not start, see above.")
        return self.run("echo yes", seconds=8, check=False) == "yes"

    def push(self, repository, commit):
        """Makes `commit` the newest version in the machine's /root/origin.git."""
        subprocess.run(
            ["git", "push", "-q", "-f", "ssh://root@127.0.0.1/root/origin.git", f"{commit}:refs/heads/main"],
            cwd=repository, check=True, env={"PATH": "/usr/bin:/bin", "GIT_SSH_COMMAND": " ".join(self.ssh())},
        )

    def reboot(self):
        boot = "cat /proc/sys/kernel/random/boot_id"
        before = self.run(boot)
        self.run("systemctl reboot", check=False)
        wait("the machine to come back", lambda: self.run(boot, seconds=8, check=False) not in ("", before), 150)

    def stop(self):
        if self.process and self.process.poll() is None:
            self.process.terminate()
            self.process.wait(20)


def is_published(name, key):
    """Whether GitHub has built this image already (.github/workflows/images.yml)."""
    repository = f"rawand201/ferropost/{name}"
    with urllib.request.urlopen(f"https://ghcr.io/token?scope=repository:{repository}:pull", timeout=20) as answer:
        token = json.load(answer)["token"]
    request = urllib.request.Request(
        f"https://ghcr.io/v2/{repository}/manifests/{key}", method="HEAD",
        headers={"Authorization": f"Bearer {token}", "Accept": "application/vnd.oci.image.index.v1+json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=20):
            return True
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return False
        raise
