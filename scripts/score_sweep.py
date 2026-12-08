#!/usr/bin/env python3
"""Score the dev sweep: accuracy, latency and tokens per model, per route.

Usage: python scripts/score_sweep.py [replay.jsonl] [split.jsonl]
Reads only dev rows (never a test split). No API calls.
"""
import os
import json, re, sys, collections


def _in_repo(arg):
    """Resolve a path from the command line; refuse anything outside the repo."""
    root = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    p = os.path.realpath(arg)
    if not p.startswith(root + os.sep):
        raise SystemExit(f"refusing a path outside the repository: {arg}")
    return p

replay = _in_repo(sys.argv[1] if len(sys.argv) > 1 else "results/replay_dev_sweep.jsonl")
split = _in_repo(sys.argv[2] if len(sys.argv) > 2 else "data/splits/dev_sweep.jsonl")
if "test" in split:
    sys.exit("refusing to score a test split in a tuning script")

gold = {}
route = {}
for line in open(split, encoding="utf-8"):
    d = json.loads(line)
    gold[d["id"]] = d["gold"]
    route[d["id"]] = d["route"]


def letter(text):
    m = re.findall(r"answer\s*+(?:is)?\s*+[:\-]?\s*+\**+\(?([A-D])\b", text or "", re.I)
    if m:
        return m[-1].upper()
    m = re.findall(r"\b([A-D])\b", text or "")
    return m[-1] if m else None


stats = collections.defaultdict(lambda: collections.defaultdict(list))
for line in open(replay, encoding="utf-8"):
    row = json.loads(line)
    for c in row["calls"]:
        if not c["role"].startswith("answer_"):
            continue
        name = c["role"][7:] if c["role"] not in ("answer_t1", "answer_t3") else c["tier"]
        ok = letter(c.get("text")) == gold.get(row["id"])
        r = route.get(row["id"], "?")
        for key in (r, "all"):
            stats[name][key].append((ok, c.get("tokens_out", 0), c.get("ms", 0)))

def cell(v):
    n = len(v)
    acc = 100 * sum(x[0] for x in v) / n
    return f"{acc:5.1f}% (n={n}) out={sum(x[1] for x in v)/n:5.0f}t {sum(x[2] for x in v)/n/1000:4.1f}s"

print("| model | all | easy | moderate | high_risk |")
print("|---|---|---|---|---|")
for name in sorted(stats, key=lambda k: -sum(x[0] for x in stats[k]["all"]) / len(stats[k]["all"])):
    s = stats[name]
    print(f"| {name} | " + " | ".join(cell(s[k]) if s[k] else "-" for k in ("all", "easy", "moderate", "high_risk")) + " |")
