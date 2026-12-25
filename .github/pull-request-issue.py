#!/usr/bin/env python3
"""Fails when the text of a pull request names no open issue.

Reads the text from BODY and the repository from GITHUB_REPOSITORY; needs `gh`.
"""

import json
import os
import re
import subprocess
import sys

repo = os.environ["GITHUB_REPOSITORY"]
# The hints of the form are comments and hold no real number.
text = re.sub(r"<!--.*?(-->|\Z)", "", os.environ.get("BODY", ""), flags=re.S)
numbers = re.findall(rf"(?:(?<![\w/&])#|https://github\.com/{re.escape(repo)}/issues/)(\d+)\b", text, flags=re.I)

said = []
for number in dict.fromkeys(numbers[:10]):
    answer = subprocess.run(["gh", "api", f"repos/{repo}/issues/{number}"], capture_output=True, text=True)
    if answer.returncode != 0:
        said.append(f"#{number} could not be read: {answer.stderr.strip()}")
        continue
    issue = json.loads(answer.stdout)
    if "pull_request" in issue:
        said.append(f"#{number} is a pull request")
    elif issue["state"] != "open":
        said.append(f"#{number} is closed")
    else:
        print(f"Belongs to #{number}: {issue['title']}")
        sys.exit()

print("::error::This pull request names no open issue. Write its number in the text, for example "
      f"\"Fixes #123\"; open an issue first if there is none. {'; '.join(said)}")
sys.exit(1)
