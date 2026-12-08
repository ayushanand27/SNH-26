#!/usr/bin/env python3
"""Freeze data/splits/test_v6_partial.jsonl from local BhashaBench-Krishi (D52).

    python scripts/make_test_v6_partial.py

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
r = subprocess.run([str(exe), "make-split-v6-partial"], cwd=ROOT)
if r.returncode != 0:
    sys.exit("REFUSED: fewer than 100 fresh Easy or Moderate rows (or another error above). Nothing frozen, no run possible.")
out = ROOT / "data/splits/test_v6_partial.jsonl"
sha = ROOT / "data/splits/test_v6_partial.sha256"
print(f"rows: {sum(1 for _ in out.open(encoding='utf-8'))}")
print(f"sha256 file: {sha.read_text().strip() if sha.exists() else 'missing'}")
