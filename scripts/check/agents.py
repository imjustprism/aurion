#!/usr/bin/env python3
"""Check that every agent instruction file is an exact copy of `.rules`.

    python scripts/check/agents.py          fail when a copy differs or is missing
    python scripts/check/agents.py --write  copy `.rules` over every agent file

`.rules` is the one source; the copies exist because each coding agent reads
its own file name.
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from harness.root import ROOT  # noqa: E402

COPIES = ("CLAUDE.md", "AGENTS.md")
"""The agent files that must equal `.rules`, relative to the root."""


def main(argv: list[str]) -> int:
    """Checks or writes the copies; returns the exit status."""
    rules = (ROOT / ".rules").read_bytes()
    bad = 0
    for name in COPIES:
        path = ROOT / name
        if "--write" in argv:
            path.write_bytes(rules)
        elif not path.is_file() or path.read_bytes() != rules:
            print(f"{name}: differs from .rules; run `python scripts/check/agents.py --write`")
            bad += 1
    print(f"agents: {len(COPIES)} copies, {bad} differ")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
