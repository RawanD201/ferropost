"""Runs in the machine: how many mails of the running campaign another server took, and the memory in use.

measure.py <seconds> <warm-up>; prints JSON.
"""

import json
import re
import subprocess
import sys
import time
from pathlib import Path

LOG = Path("/opt/ferropost/logs/postfix/mail.log")
seconds, warm_up = int(sys.argv[1]), int(sys.argv[2])


def delivered():
    return len(re.findall(r"to=<reader\d+@speed\.test>.*status=sent", LOG.read_text(errors="replace")))


def memory():
    fields = {line.split(":")[0]: int(line.split()[1]) for line in Path("/proc/meminfo").open()}
    return (fields["MemTotal"] - fields["MemAvailable"]) // 1024


def busy():
    """Time of all processors: in all, and idle."""
    times = [int(part) for part in Path("/proc/stat").open().readline().split()[1:9]]
    return sum(times), times[3] + times[4]


before, end = delivered(), time.monotonic() + 60
while delivered() == before:
    if time.monotonic() > end:
        sys.exit("No mail of the campaign was delivered in a minute")
    time.sleep(0.5)
time.sleep(warm_up)

peak, first, started, idle = 0, delivered(), time.monotonic(), busy()
while time.monotonic() - started < seconds:
    peak = max(peak, memory())
    time.sleep(0.5)
last, took, after = delivered(), time.monotonic() - started, busy()
print(json.dumps({
    "rate": (last - first) / took,
    "memory": peak,
    "processors": 1 - (after[1] - idle[1]) / (after[0] - idle[0]),
}))
