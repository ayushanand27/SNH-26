#!/usr/bin/env python3
"""Freeze data/splits/test_v6_partial.jsonl from local BhashaBench-Krishi (D52).

    python scripts/make_test_v6_partial.py [--regen]

--regen deletes an uncommitted split first (use after the estimator changes, since routes
are labelled with the current estimator); a committed split is never replaced.

Needs data/raw/ (gitignored, gated). Drops every question already in any
committed split (by id and normalised text hash), routes the rest with the
current estimator, keeps 100 Easy + 100 Moderate (fixed seed). Refuses and
writes nothing if either route has fewer than 100 fresh rows.
"""
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
raw = ROOT / "data/raw"
missing = [f for f in ("bbk_raw.jsonl", "kcc_raw.jsonl") if not (raw / f).exists()]
if missing:
    sys.exit(f"missing in data/raw/: {', '.join(missing)}. Put the gated raw files there first.")
exe = ROOT / "target/release/kisanroute"
if not exe.exists():
    exe = ROOT / "target/release/kisanroute.exe"
if not exe.exists():
    sys.exit("build first: cargo build --release -p kisanroute")
out = ROOT / "data/splits/test_v6_partial.jsonl"
sha = ROOT / "data/splits/test_v6_partial.jsonl.sha256"
if "--regen" in sys.argv:
    tracked = subprocess.run(["git", "ls-files", "--error-unmatch", str(out)], cwd=ROOT, capture_output=True).returncode == 0
    if tracked:
        sys.exit("test_v6_partial is committed (frozen): refusing --regen")
    for f in (out, sha, out.with_suffix(".json")):
        f.unlink(missing_ok=True)
r = subprocess.run([str(exe), "--config", str(ROOT / "config.live.toml"), "make-split-v6-partial"], cwd=ROOT)
if r.returncode != 0:
    sys.exit("REFUSED: fewer than 100 fresh Easy or Moderate rows (or another error above). Nothing frozen, no run possible.")
print(f"rows: {sum(1 for _ in out.open(encoding='utf-8'))}")
if not sha.exists():
    sys.exit("split written but its .sha256 file is missing: do not use it")
print(f"sha256 file: {sha.read_text().strip()}")

import json
ids = [json.loads(l)["id"] for l in out.read_text(encoding="utf-8").splitlines() if l.strip()]
idf = ROOT / "data/splits/test_v6_partial.ids.txt"
idf.write_text("# ids only; the question text comes from licensed BhashaBench-Krishi and is not committed.\n# sha256 of the full split file is in test_v6_partial.jsonl.sha256\n" + "\n".join(ids) + "\n", encoding="utf-8")
print(f"wrote {idf.relative_to(ROOT)} ({len(ids)} ids). Commit that file and the .sha256 file only; the .jsonl and .json stay local (gitignored).")
