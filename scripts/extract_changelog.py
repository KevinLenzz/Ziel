#!/usr/bin/env python3
"""Print the CHANGELOG.md section for a release tag (for example v0.1.0)."""

from __future__ import annotations

import re
import sys
from pathlib import Path


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: extract_changelog.py TAG")
    version = sys.argv[1].removeprefix("v")
    text = Path("CHANGELOG.md").read_text(encoding="utf-8")
    pattern = re.compile(
        rf"^## \[{re.escape(version)}\][^\n]*\n.*?(?=^## \[|\Z)",
        re.MULTILINE | re.DOTALL,
    )
    match = pattern.search(text)
    if not match:
        raise SystemExit(f"CHANGELOG.md has no section for {version}")
    sys.stdout.write(match.group(0).strip() + "\n")


if __name__ == "__main__":
    main()
