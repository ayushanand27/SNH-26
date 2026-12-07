#!/usr/bin/env python3
"""Offline check of repo-relative links in tracked Markdown files.

Checks that every relative link target exists and that every #anchor into a
Markdown file matches a heading. External (http, mailto) links are skipped:
CI must not depend on the network. Exit 1 on any broken link.
"""
import re
import subprocess
import sys
from pathlib import Path

LINK = re.compile(r"(?<!!)\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)|!\[[^\]]*\]\(([^)\s]+)\)")
FENCE = re.compile(r"^(```|~~~)")


def slug(heading: str) -> str:
    s = heading.strip().lower()
    s = re.sub(r"[`*_]", "", s)
    s = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", s)
    s = re.sub(r"[^\w\- ]", "", s)
    return s.replace(" ", "-")


def anchors(path: Path) -> set:
    out, seen, fenced = set(), {}, False
    for line in path.read_text(encoding="utf-8").splitlines():
        if FENCE.match(line):
            fenced = not fenced
            continue
        if not fenced and line.startswith("#"):
            base = slug(line.lstrip("#"))
            n = seen.get(base, 0)
            seen[base] = n + 1
            out.add(base if n == 0 else f"{base}-{n}")
    return out


def main() -> int:
    root = Path(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip())
    files = subprocess.check_output(["git", "ls-files", "*.md"], cwd=root, text=True).split()
    bad, checked = [], 0
    for rel in files:
        md = root / rel
        if not md.exists():
            continue
        fenced = False
        for no, line in enumerate(md.read_text(encoding="utf-8").splitlines(), 1):
            if FENCE.match(line):
                fenced = not fenced
                continue
            if fenced:
                continue
            for m in LINK.finditer(line):
                target = m.group(1) or m.group(2)
                if re.match(r"^[a-z][a-z0-9+.-]*:", target, re.I):
                    continue
                path, _, frag = target.partition("#")
                dest = md if not path else (md.parent / path).resolve()
                checked += 1
                if not dest.exists():
                    bad.append(f"{rel}:{no}: missing {target}")
                elif frag and dest.suffix == ".md" and frag.lower() not in anchors(dest):
                    bad.append(f"{rel}:{no}: no heading #{frag} in {path or rel}")
    for b in bad:
        print(b)
    print(f"{checked} relative links checked in {len(files)} files, {len(bad)} broken")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
