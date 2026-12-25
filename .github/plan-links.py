#!/usr/bin/env python3
"""Lists open issues that have no place in the plan; needs `gh`.

An epic has a milestone and stands on its own. Every other issue is a
sub-issue of an open epic and has its milestone. Questions are no work.
"""

import json
import os
import subprocess
import sys

QUERY = """query($owner: String!, $name: String!, $endCursor: String) {
  repository(owner: $owner, name: $name) {
    issues(states: OPEN, first: 100, after: $endCursor) {
      pageInfo { hasNextPage endCursor }
      nodes {
        number title milestone { title } labels(first: 20) { nodes { name } }
        parent { number state milestone { title } labels(first: 20) { nodes { name } } }
      }
    }
  }
}"""


def labels(issue):
    return {label["name"] for label in issue["labels"]["nodes"]}


def milestone(issue):
    return (issue["milestone"] or {}).get("title")


def missing(issue):
    """What the issue lacks, or None."""
    if "question" in labels(issue):
        return None
    if not milestone(issue):
        return "no milestone"
    parent = issue["parent"]
    if "epic" in labels(issue):
        return f"an epic below #{parent['number']}" if parent else None
    if not parent:
        return "no epic as its parent"
    if "epic" not in labels(parent):
        return f"its parent #{parent['number']} is no epic"
    if parent["state"] != "OPEN":
        return f"its epic #{parent['number']} is closed"
    if milestone(parent) != milestone(issue):
        return f"another milestone than its epic #{parent['number']}"
    return None


owner, name = os.environ["GITHUB_REPOSITORY"].split("/")
answer = subprocess.run(
    ["gh", "api", "graphql", "--paginate", "--slurp", "-f", f"query={QUERY}", "-f", f"owner={owner}", "-f", f"name={name}"],
    capture_output=True, text=True)
if answer.returncode != 0:
    sys.exit(f"::error::{answer.stderr.strip()}")
issues = [issue for page in json.loads(answer.stdout) for issue in page["data"]["repository"]["issues"]["nodes"]]
wrong = [(issue, reason) for issue in issues if (reason := missing(issue))]
for issue, reason in wrong:
    print(f"::error::#{issue['number']} {issue['title']}: {reason}")
print(f"{len(issues)} open issues, {len(wrong)} without their place")
sys.exit(1 if wrong else 0)
