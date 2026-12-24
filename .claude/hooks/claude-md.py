"""Hands CLAUDE.md to the sub-agents that start without it (Explore, Plan).

Claude Code cuts a hook's text at 10,000 characters, so a longer file is an
error here, not a silent loss of its last rules.
"""

import json
import sys
from pathlib import Path

LIMIT = 10_000

rules = (Path(__file__).resolve().parents[2] / "CLAUDE.md").read_text(encoding="utf-8")
text = f"The rules of this project (CLAUDE.md). Follow them.\n\n{rules}"
if len(text) > LIMIT:
    sys.exit(f"CLAUDE.md is {len(text) - LIMIT} characters too long for sub-agents: shorten it.")
print(json.dumps({"hookSpecificOutput": {"hookEventName": "SubagentStart", "additionalContext": text}}))
