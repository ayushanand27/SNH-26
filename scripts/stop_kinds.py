#!/usr/bin/env python3
"""G4: count stop kinds per route. Writes results/stop_kinds.md.

Sources: results/dev_v6/derived_stop_kinds.jsonl (made by `KISANROUTE_DERIVE_STOP_KINDS=... kisanroute dev-shipped`,
a replay of the live policy on the stored dev_v6 answers and verdicts), results/media_eval/*.json (recorded live traces:
voice notes and the Velona photo run), results/edge_nokey/journal.jsonl (43 no-key edge cases) and, when it exists,
results/dev_v7/journal.jsonl (the live end-to-end dev run).
"""
import json, glob, collections
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
KINDS = ["plan_complete", "verifier_agreed", "verifier_flagged", "dose_gate_blocked", "label_lookup", "budget", "step_failed"]
def table(title, counter, routes, note):
    cols = KINDS + ["other"]
    o = [f"### {title}", "", note, "", "| route | " + " | ".join(cols) + " | total |", "|---|" + "--:|" * (len(cols) + 1)]
    tot = collections.Counter()
    for r in routes:
        row = collections.Counter()
        for (rt, k), n in counter.items():
            if rt == r: row[k if k in KINDS else "other"] += n
        o.append(f"| {r} | " + " | ".join(str(row[c]) for c in cols) + f" | {sum(row.values())} |"); tot.update(row)
    o.append("| all | " + " | ".join(str(tot[c]) for c in cols) + f" | {sum(tot.values())} |")
    return o
out = ["## How often each stop happens", ""]
c = collections.Counter()
for l in (ROOT / "results/dev_v6/derived_stop_kinds.jsonl").read_text().splitlines():
    r = json.loads(l); c[(r["route"], r["stop_kind"])] += 1
out += table("Dev set, n = 90, live policy replayed on stored answers", c, ["easy", "moderate", "high_risk"],
             "Not a live run: a gate block is `dose_gate_blocked` on any route; otherwise Easy and Moderate are `plan_complete` and High risk is `verifier_agreed` or `verifier_flagged` by the stored verdict. MCQ rows never hit label lookup, the budget or a failed step, so those columns are 0 by construction here; the live end-to-end run (D51) measures them.")
c = collections.Counter(); n = 0
for f in sorted(glob.glob(str(ROOT / "results/media_eval/voice_*.json"))) + sorted(glob.glob(str(ROOT / "results/media_eval/velona_photo_*.json"))):
    d = json.load(open(f)); t = d.get("trace", d)
    if isinstance(t, dict) and t.get("stop_kind"):
        c[((t.get("estimate") or {}).get("route", "?"), t["stop_kind"])] += 1; n += 1
out += [""] + table(f"Recorded live traces: 12 voice notes and 12 photos ({n} traces), `results/media_eval`", c, ["easy", "moderate", "high_risk"],
                    "Real runs of 7 Dec 2026 through the live build. The earlier Groq photo run (`photo_*.json`, mostly HTTP 429) is left out.")
c = collections.Counter()
p = ROOT / "results/edge_nokey/journal.jsonl"
for l in p.read_text(encoding="utf-8").splitlines():
    r = json.loads(l); c[("(no route recorded)", r["stop_kind"])] += 1
kinds = collections.Counter(k for (_, k) in c.elements())
out += ["", "### No model reachable: 43 edge cases with no key (`results/edge_nokey`)", "", "| stop kind | cases |", "|---|--:|"] + [f"| {k} | {v} |" for k, v in sorted(kinds.items())]
out += ["", "`no_model_reachable` is the typed stop for a missing or unreachable provider; `step_failed` is the same hand-off after a model call failed mid-run. Neither is counted in the dev table because no dev row had a provider failure in the stored replays."]
v7 = ROOT / "results/dev_v7/journal.jsonl"
if v7.exists() and v7.stat().st_size:
    c = collections.Counter()
    for l in v7.read_text().splitlines():
        r = json.loads(l)
        if not r.get("provider_failure"): c[(r["route"], r.get("stop_kind") or "other")] += 1
    out += [""] + table("Live, end to end, dev set (D51)", c, ["easy", "moderate", "high_risk"], "From `results/dev_v7/journal.jsonl`.")
(ROOT / "results/stop_kinds.md").write_text("\n".join(out) + "\n", encoding="utf-8")
print("\n".join(out))
