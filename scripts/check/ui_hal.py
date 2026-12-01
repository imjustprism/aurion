#!/usr/bin/env python3
"""Hold the app to the hardware-layer modules it may use: the pipe, pacing and the frame.

    python scripts/check/ui_hal.py             fail when crates/aurion-ui names another
    python scripts/check/ui_hal.py --selftest  only check the matcher against its cases

The app reaches the service over the pipe, starts it, and waits by the pacing
clock, and asks the window manager for its window's corners and edge colour; it
never touches a device. So every `aurion_hal` path in its code must go through
`aurion_hal::pipe`, `aurion_hal::pacing` or `aurion_hal::frame`. Comments and string
literals are blanked first, so a mention in rustdoc does not count.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from check.sizes import blank  # noqa: E402
from harness.root import ROOT  # noqa: E402

ALLOWED = {"pipe", "pacing", "frame"}
"""The modules of aurion-hal the app may name."""

PATH = re.compile(r"\baurion_hal\b(\s*::\s*(\{|\w+|\*))?")
"""`aurion_hal`, then what follows its first `::`: a group, a name or a glob."""


def group_heads(text: str, start: int) -> list[str]:
    """Returns the first segment of each top-level item of the `{...}` group opening at `start`."""
    depth, item, heads = 0, "", []
    for char in text[start:]:
        if char == "{":
            depth += 1
            if depth == 1:
                continue
        if char == "}":
            depth -= 1
            if depth == 0:
                heads.append(item)
                break
        if char == "," and depth == 1:
            heads.append(item)
            item = ""
            continue
        item += char
    return [re.split(r"\s*::\s*", head.strip())[0] for head in heads if head.strip()]


def offences(code: str) -> list[str]:
    """Returns each `aurion_hal` path in `code` (comments and literals blanked) that is not allowed."""
    found = []
    for match in PATH.finditer(code):
        head = match.group(2)
        if head is None or head == "*":
            found.append(match.group(0))
        elif head == "{":
            found.extend(
                f"aurion_hal::{name}"
                for name in group_heads(code, match.start(2))
                if name not in ALLOWED
            )
        elif head not in ALLOWED:
            found.append(f"aurion_hal::{head}")
    return found


CASES: dict[str, list[str]] = {
    "use aurion_hal::pipe::{PipeError, PipeStream};": [],
    "use aurion_hal::pacing::Stopwatch;": [],
    "use aurion_hal::{pacing::settle, pipe::spawn_hidden};": [],
    "use aurion_hal::HidDevice;": ["aurion_hal::HidDevice"],
    "let all = aurion_hal::enumerate();": ["aurion_hal::enumerate"],
    "use aurion_hal::{pipe::PipeStream, link::Paced};": ["aurion_hal::link"],
    "use aurion_hal::*;": ["aurion_hal::*"],
    "use aurion_hal;": ["aurion_hal"],
    "/// see aurion_hal::HidDevice\nfn f() {}": [],
    'let s = "aurion_hal::HidDevice";': [],
}
"""Source texts and the offences each must give."""


def selftest() -> list[str]:
    """Returns the cases the matcher gets wrong."""
    return [text for text, want in CASES.items() if offences(blank(text)) != want]


def main(argv: list[str]) -> int:
    if wrong := selftest():
        sys.exit("the matcher is wrong on: " + " | ".join(wrong))
    if "--selftest" in argv:
        return 0
    bad = []
    for path in sorted((ROOT / "crates" / "aurion-ui").rglob("*.rs")):
        code = blank(path.read_text(encoding="utf-8"))
        bad.extend(f"{path.relative_to(ROOT).as_posix()}: {name}" for name in offences(code))
    for line in bad:
        print(line)
    if bad:
        print("the app may name only aurion_hal::pipe and aurion_hal::pacing")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
