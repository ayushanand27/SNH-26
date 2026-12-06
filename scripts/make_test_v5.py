#!/usr/bin/env python3
"""Compose the v5 evaluation set (test_v5) and freeze it with a SHA-256.

test_v5 = the fresh rows from `kisanroute make-split-v5` (test_v5_fresh, never
seen by any run) + every dev_v2 row that is NOT in dev_sweep (the 90 rows the
v5 tier choice was made on). No v5 parameter is chosen on these rows.
Disclosed in docs/EXPERIMENT_V5.md. Refuses to overwrite a frozen file.
"""
import hashlib, json, os, sys

S = "data/splits"
def rows(name):
    return [json.loads(l) for l in open(f"{S}/{name}.jsonl", encoding="utf-8")]

fresh = rows("test_v5_fresh")
sweep_ids = {r["id"] for r in rows("dev_sweep")}
rest = [r for r in rows("dev_v2") if r["id"] not in sweep_ids]
seen, out = set(), []
for r in fresh + rest:
    if r["id"] in seen:
        continue
    seen.add(r["id"])
    out.append(r)
path = f"{S}/test_v5.jsonl"
if os.path.exists(path):
    sys.exit(f"{path} is frozen; refusing to overwrite")
data = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in out).encode("utf-8")
open(path, "wb").write(data)
h = hashlib.sha256(data).hexdigest()
open(path + ".sha256", "w").write(f"{h}  test_v5.jsonl\n")
by = {}
for r in out:
    by[r["route"]] = by.get(r["route"], 0) + 1
meta = {
    "n": len(out), "per_route": by,
    "parts": {"test_v5_fresh": len(fresh), "dev_v2_not_in_dev_sweep": len(rest)},
    "tier_choice_made_on": "dev_sweep (90 rows of dev_v2), disjoint from test_v5",
    "test_v5_sha256": h,
}
open(f"{S}/test_v5.json", "w").write(json.dumps(meta, indent=2) + "\n")
print(meta)
