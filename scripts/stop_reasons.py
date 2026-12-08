#!/usr/bin/env python3
"""Router stop-reason histogram from a committed experiment folder.

Usage: python scripts/stop_reasons.py results/experiment_v5b
Offline, stdlib only. The kinds mirror crates/core/src/stop.rs::classify.
Rows from runs that predate `stop_reason` (v5 run 1) are counted as "unknown".
"""
import os
import json
import sys
from collections import Counter, defaultdict


def _in_repo(arg):
    """Resolve a path from the command line; refuse anything outside the repo."""
    root = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    p = os.path.realpath(arg)
    if not p.startswith(root + os.sep):
        raise SystemExit(f"refusing a path outside the repository: {arg}")
    return p

RULES = [  # (kind, test) in classify's order; first match wins
    ("abstained", lambda r: r.startswith("abstained")),
    ("plan_complete", lambda r: r == "plan_complete"),
    ("confident", lambda r: r.startswith("confident")),
    ("verifier_agreed", lambda r: r == "verifier agreed"),
    ("evidence_supported", lambda r: r.startswith("evidence supported")),
    ("escalated_recheck_agreed", lambda r: "recheck agreed" in r),
    ("recheck_disagreed", lambda r: "recheck still disagreed" in r),
    ("escalated_no_recheck", lambda r: "no recheck" in r),
    ("escalation_reserve_spent", lambda r: "escalation reserve spent" in r),
    ("dose_table_missing", lambda r: r.startswith("dose gate table missing")),
    ("dose_gate_blocked", lambda r: r.startswith("dose gate")),
    ("input_refused", lambda r: r.startswith("input guard refused")),
    ("no_model_reachable", lambda r: r == "no model reachable"),
    ("label_lookup", lambda r: r.startswith("label lookup")),
    ("calibrated", lambda r: r.startswith("calibrated")),
]


def classify(reason):
    r = reason.strip()
    for kind, test in RULES:
        if test(r):
            return kind
    return "other"


def main():
    folder = _in_repo(sys.argv[1])
    by = defaultdict(Counter)
    for line in open(f"{folder}/router.jsonl", encoding="utf-8"):
        row = json.loads(line)
        reason = row.get("stop_reason") or ""
        kind = row.get("stop_kind") or (classify(reason) if reason else "unknown")
        by[row["route"]][kind] += 1
    print(f"## Router stop kinds: {folder}\n")
    print("| route | stop kind | questions |\n|---|---|--:|")
    for route in sorted(by):
        for kind, n in sorted(by[route].items()):
            print(f"| {route} | {kind} | {n} |")


if __name__ == "__main__":
    main()
