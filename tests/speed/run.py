#!/usr/bin/env python3
"""Measures how fast campaigns go out, and how much memory that takes.

    python3 tests/speed/run.py                 servers with 1 and with 2 processors
    python3 tests/speed/run.py --sizes 4x6     4 processors and 6 GB of memory
    python3 tests/speed/run.py --threads 50    with a speed chosen in the campaign

How it is done:

- A new server with Debian, a virtual machine as in tests/vm, gets the images
  GitHub published for the version. What it needs is written there, too.
- The campaign goes to 20,000 contacts: a mail of 12 paragraphs with their
  name and 12 buttons, 18 KB of HTML, signed, with tracked links and
  opens, and an unsubscribe link.
- Every mail goes to one other server beside it, which takes it at once. So
  this measures Ferropost and not the network, and real servers, which answer
  more slowly and limit how much they take, make a campaign slower.
- A mail counts when Postfix wrote that the other server took it. Counting
  starts 10 seconds after the first one, and goes on for 30 seconds.
- Each size is measured three times. The result is the one in the middle; the
  run fails when the fastest and the slowest are more than 10 % apart. Nothing
  else should run on the computer meanwhile.
"""

import argparse
import json
import statistics
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "vm"))

from machine import IMAGES, Machine, is_published, wait
from people import DOMAIN, People
from run import BLOCKED, ROOT, core_of, git

PROJECT = "/opt/ferropost"
SQL = f"cd {PROJECT} && . ./.env && docker exec -i ferropost-pgsql-1 psql -qAt -v ON_ERROR_STOP=1 -U \"$DBUSER\" \"$DBNAME\""

PARAGRAPH = (
    '<p style="margin:0 0 16px;font-family:Arial,sans-serif;font-size:16px;line-height:24px;color:#333">Our winter sale '
    "starts today. Pick from the new range, save up to thirty percent, and have it at your door before the weekend.</p>"
)
BUTTON = '<a href="https://shop.example.org/item/{0}" style="display:inline-block;padding:12px 24px;background:#2f49d1;color:#fff">See item {0}</a>'
MAIL = "<html><body><h1>Hello {{ .Subscriber.name }}</h1>" + "".join(PARAGRAPH * 6 + BUTTON.format(i) for i in range(12)) + "</body></html>"

SAMPLE = f"""
INSERT INTO bm_contact_groups (id, name) VALUES (90, 'Speed');
INSERT INTO email_templates (id, temp_name, content, render) VALUES (90, 'Speed', $mail${MAIL}$mail$, $mail${MAIL}$mail$);
INSERT INTO bm_contacts (email, group_id, active, status, attribs)
SELECT 'reader' || n || '@speed.test', 90, 1, 1, json_build_object('name', 'Reader ' || n) FROM generate_series(1, 20000) n;
"""

# Another server that takes every mail at once
OTHER = f"""set -e
cd {PROJECT}
docker run -d --restart always --name other --network ferropost_ferropost-network --entrypoint smtp-sink \\
    ferropost/postfix:local -u nobody -c 0.0.0.0:2525 1000 > /dev/null
mkdir -p conf/postfix/conf
printf '%s\\n' 'transport_maps = inline:{{speed.test=smtp:[other]:2525}}' 'smtp_host_lookup = native' 'smtp_dns_support_level = disabled' >> conf/postfix/conf/extra.cf
docker compose restart postfix > /dev/null 2>&1
"""


def in_use(machine):
    return int(machine.run("free -m | awk '/^Mem:/ { print $2 - $7 }'"))


def measure(machine, people, threads, seconds):
    task = people.api("batch_mail/task/create", {
        "addresser": f"ann@{DOMAIN}", "subject": "Winter sale", "full_name": "Shop", "template_id": 90, "group_id": 90,
        "start_time": int(time.time()) - 1, "threads": threads, "unsubscribe": 1, "warmup": 0, "track_open": 1, "track_click": 1,
    })
    result = json.loads(machine.run(f"python3 /root/measure.py {seconds} 10", seconds=seconds + 100))
    people.api("batch_mail/task/pause", {"task_id": task["id"]})
    # What is on its way still leaves
    count = "grep -c 'status=sent' /opt/ferropost/logs/postfix/mail.log"
    wait("the campaign to stand still", lambda: machine.run(f"a=$({count}); sleep 4; test $a = $({count}) && echo yes", check=False), 60)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--sizes", nargs="+", default=["1x2", "2x4"], metavar="1x2", help="processors x GB of memory")
    parser.add_argument("--threads", type=int, default=0, help="the campaign's speed; 0, the default, is automatic")
    parser.add_argument("--version", default="HEAD", help="the version to measure")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--seconds", type=int, default=30)
    options = parser.parse_args()
    # Stopped from outside, it switches its machine off, too
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    sizes = [tuple(map(int, size.split("x"))) for size in options.sizes]

    IMAGES.mkdir(exist_ok=True)
    steady = True
    with tempfile.TemporaryDirectory(prefix="speed-", dir=IMAGES) as work:
        folder, copy = Path(work), Path(work) / "copy"
        git("clone", "-q", "--shared", "--no-checkout", str(ROOT), str(copy))
        version = git("rev-parse", f"{options.version}^{{commit}}")
        if not is_published("core", core_of(copy, version)):
            sys.exit(f"GitHub has no core image for {version[:8]}. Push it, wait for the run of \"Images\", and try again.")
        machine = Machine("debian", folder)
        people = People(machine)
        try:
            machine.start()
            machine.run((HERE.parent / "vm/prepare.sh").read_text(), seconds=400)
            machine.run(BLOCKED)
            machine.push(copy, version)
            machine.run(f"git clone -q /root/origin.git {PROJECT} && cd {PROJECT} && bash install.sh --domain {DOMAIN} --TZ UTC > /root/install.log 2>&1 < /dev/null", seconds=1500)
            people.use()
            subprocess.run([*machine.ssh(), "root@127.0.0.1", SQL], input=SAMPLE, text=True, check=True)
            machine.run(OTHER)
            machine.run(f"cat > /root/measure.py <<'END'\n{(HERE / 'measure.py').read_text()}\nEND")
            print(f"{git('log', '-1', '--format=%h %s', version)}\n{model()}\nThe mail has {len(MAIL) / 1000:.0f} KB before links and signature.\n", flush=True)

            for processors, memory in sizes:
                machine.resize(memory * 1024, processors)
                machine.run(BLOCKED)
                wait("the containers", lambda: machine.run("docker ps -q | wc -l") == "8", 120)
                wait("the console", people.sign_in, 90)
                time.sleep(20)
                quiet = in_use(machine)
                rounds = [measure(machine, people, options.threads, options.seconds) for _ in range(options.rounds)]
                rates = sorted(one["rate"] for one in rounds)
                apart = rates[-1] / rates[0] - 1
                steady &= apart <= 0.1
                middle = statistics.median(rates)
                print(f"{processors} processor{'s' * (processors > 1)}, {memory} GB: {middle:.1f} mails a second, "
                      f"{middle * 3600:,.0f} an hour; memory {quiet} MB at rest, {max(one['memory'] for one in rounds)} MB while sending; "
                      f"processors {statistics.mean(one['processors'] for one in rounds):.0%} busy\n"
                      f"    rounds: {', '.join(f'{one["rate"]:.1f}' for one in rounds)}, {apart:.0%} apart", flush=True)
        finally:
            machine.stop()
    if not steady:
        sys.exit("The rounds are more than 10 % apart: something else was running, or the server does not keep its speed.")


def model():
    lines = Path("/proc/cpuinfo").read_text().splitlines()
    return next(line.split(":", 1)[1].strip() for line in lines if line.startswith("model name"))


if __name__ == "__main__":
    main()
