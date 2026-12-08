#!/usr/bin/env python3
"""D52: add the partial held-out row to the documents, only after the report exists.

    python scripts/apply_test_v6_partial.py [--dry]

Reads results/test_v6_partial/report.md. Appends a section to docs/RESULTS.md,
a line to README.md, REQUIREMENTS.md and LIMITATIONS.md (which keeps
"High risk has no held-out run"). Whatever the run measured is written.
Then run python scripts/numbers.py.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPORT = ROOT / "results/test_v6_partial/report.md"
DRY = "--dry" in sys.argv
if not REPORT.exists() or "No completed pairs yet" in REPORT.read_text(encoding="utf-8"):
    sys.exit("results/test_v6_partial/report.md missing or empty: run scripts/heldout_v6.ps1 first. Documents untouched.")
md = REPORT.read_text(encoding="utf-8")
rows = [l for l in md.splitlines() if l.startswith("|")]
MARK = "## Partial held-out run (D52)"


def edit(rel, fn):
    p = ROOT / rel
    old = p.read_text(encoding="utf-8")
    new = fn(old)
    if new == old:
        print(f"NO CHANGE {rel}")
        return
    print(f"edit {rel}")
    if not DRY:
        p.write_text(new, encoding="utf-8")


def results(s):
    s = s.split(MARK)[0].rstrip() + "\n\n"
    return s + MARK + "\n\nFrom `results/test_v6_partial/report.md` (Easy and Moderate only; High risk has no held-out run).\n\n" + "\n".join(rows) + "\n"


def line(s, anchor, text):
    if text in s:
        return s
    return s.replace(anchor, text + "\n" + anchor, 1) if anchor in s else s + "\n" + text + "\n"


edit("docs/RESULTS.md", results)
edit("README.md", lambda s: line(s, "\n## Three honest negatives", "- Partial held-out run (Easy and Moderate only, D52): see [RESULTS.md](docs/RESULTS.md); High risk has no held-out run.\n"))
edit("docs/REQUIREMENTS.md", lambda s: line(s, "\n## 4. Judging criteria", "Partial held-out run on Easy and Moderate (D52): `results/test_v6_partial/report.md`. High risk has no held-out run.\n"))
edit("docs/LIMITATIONS.md", lambda s: s if "Partial held-out run measured" in s else s + "\n- Partial held-out run measured (`results/test_v6_partial/report.md`): High risk has no held-out run.\n")
print("Now: python scripts/numbers.py && python scripts/numbers.py --check")
