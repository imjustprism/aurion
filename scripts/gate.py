#!/usr/bin/env python3
"""Run every check Aurion's rules name, in order, and stop at the first failure.

    python scripts/gate.py          the full gate: green before every commit
    python scripts/gate.py --fast   skip tests and docs
    python scripts/gate.py --list   print the steps

Each step is one command. The gate checks the command's own exit status and
prints how long each step took. Tools that are not installed fail the gate
with the command that installs them, never pass silently.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from harness.root import ROOT  # noqa: E402

PY = sys.executable
"""The interpreter running the gate, used for the Python checks."""

STEPS: list[tuple[str, list[str], bool]] = [
    ("rules copies", [PY, "scripts/check/agents.py"], False),
    ("format", ["cargo", "fmt", "--all", "--check"], False),
    ("comments", [PY, "scripts/check/strip_comments.py", "--check"], False),
    ("typos", ["typos"], False),
    ("sizes", [PY, "scripts/check/sizes.py"], False),
    ("dupes", [PY, "scripts/check/dupes.py"], False),
    ("ui hal", [PY, "scripts/check/ui_hal.py"], False),
    (
        "clippy",
        ["cargo", "clippy", "--workspace", "--all-targets", "--all-features", "--", "-D", "warnings"],
        False,
    ),
    ("tests", ["cargo", "test", "--workspace", "--all-features"], True),
    ("docs", ["cargo", "doc", "--workspace", "--no-deps", "--document-private-items"], True),
    ("deny", ["cargo", "deny", "check", "bans", "licenses", "sources"], False),
    ("commits", [PY, "scripts/check/commits.py"], False),
]
"""Each step as (name, command, slow); slow steps are skipped under `--fast`."""

INSTALL = {
    "typos": "cargo install typos-cli",
    "cargo deny": "cargo install cargo-deny",
}
"""How to install a tool a step needs, keyed by the command's start."""


def missing(cmd: list[str]) -> str | None:
    """Returns the install hint when the step's tool is not on PATH, else None."""
    if cmd[0] == "cargo" and cmd[1] == "deny":
        found = shutil.which("cargo-deny")
        return None if found else INSTALL["cargo deny"]
    if cmd[0] in INSTALL and shutil.which(cmd[0]) is None:
        return INSTALL[cmd[0]]
    return None


def main(argv: list[str]) -> int:
    """Runs the steps; returns 0 when all pass."""
    fast = "--fast" in argv
    if "--list" in argv:
        for name, cmd, slow in STEPS:
            print(f"{name:14} {' '.join(cmd)}{'  (skipped by --fast)' if slow else ''}")
        return 0
    env_docs = {"RUSTDOCFLAGS": "-D warnings"}
    for name, cmd, slow in STEPS:
        if slow and fast:
            print(f"-- {name}: skipped (--fast)")
            continue
        if hint := missing(cmd):
            print(f"FAIL {name}: tool not installed; run `{hint}`")
            return 1
        start = time.monotonic()
        env = {**os.environ, **env_docs} if name == "docs" else None
        done = subprocess.run(cmd, cwd=ROOT, env=env, check=False)
        took = time.monotonic() - start
        if done.returncode != 0:
            print(f"FAIL {name} ({took:.1f}s): {' '.join(cmd)}")
            return done.returncode
        print(f"ok   {name} ({took:.1f}s)")
    print("gate: green" + (" (fast)" if fast else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
