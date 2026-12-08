#!/usr/bin/env python3
"""Re-cost a finished experiment at different per-token prices. No model calls.

Usage: python3 scripts/recost.py results/experiment_v3_clean [--rate 92.35]

Prices are USD per 1M tokens (input, output). OLD is what config.toml used when the
runs were recorded; NEW is Groq's published table (console.groq.com/docs/models,
read 6 Dec 2026). The token counts are the ones the providers billed, stored in
replay.jsonl (fixed arms) and calls.jsonl (router). First the script re-derives the
stored INR at the OLD prices as a check, then prints the NEW figures.
"""
import os
import json
import sys
from collections import defaultdict
from pathlib import Path


def _in_repo(arg):
    """Resolve a path from the command line; refuse anything outside the repo."""
    root = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    p = os.path.realpath(arg)
    if not p.startswith(root + os.sep):
        raise SystemExit(f"refusing a path outside the repository: {arg}")
    return p

OLD = {"T1": (0.075, 0.30), "T3": (0.15, 0.60)}
NEW = {"T1": (0.17, 0.36), "T3": (0.33, 0.71)}


def cost(tier, tin, tout, table, rate):
    pi, po = table[tier]
    return (tin * pi + tout * po) / 1e6 * rate


def main():
    d = Path(_in_repo(sys.argv[1]))
    rate = float(sys.argv[sys.argv.index("--rate") + 1]) if "--rate" in sys.argv else 92.35
    res = json.load(open(d / "results.json", encoding="utf-8"))
    pq = res["per_question"]
    ok = {r["id"] for r in pq["fixed T3"] if not r["provider_failure"]}
    rep = {}
    for line in open(d / "replay.jsonl", encoding="utf-8"):
        r = json.loads(line)
        if r["id"] in ok:
            rep[r["id"]] = {c["role"]: c for c in r["calls"]}
    ids = sorted(rep)
    n = len(ids)

    def per_arm(table):
        out = {}
        for name, roles in [("fixed T1", ["answer_t1"]), ("fixed T3", ["answer_t3"]),
                            ("fixed T3+verify", ["answer_t3", "verify"])]:
            tot = 0.0
            for i in ids:
                for ro in roles:
                    c = rep[i][ro]
                    tot += cost(c["tier"], c["tokens_in"], c["tokens_out"], table, rate)
            out[name] = tot / n
        return out

    # Router: aligned by order, as in derived_analysis.py.
    jr = [json.loads(x) for x in open(d / "router.jsonl", encoding="utf-8")]
    jr = [r for r in jr if not r.get("provider_failure")]
    by_q, order = defaultdict(list), []
    for x in open(d / "calls.jsonl", encoding="utf-8"):
        c = json.loads(x)
        if c["node"] in ("answer_t1", "answer_t3", "verify"):
            continue
        if c["qid"] not in by_q:
            order.append(c["qid"])
        by_q[c["qid"]].append(c)
    costed = [r for r in jr if r["inr"] > 0]
    router = None
    if len(costed) == len(order):
        def rcost(table):
            tot = 0.0
            for r, q in zip(costed, order):
                if r["id"] in ok:
                    tot += sum(cost(c["tier"], c["tokens_in"], c["tokens_out"], table, rate) for c in by_q[q])
            return tot / n
        router = (rcost(OLD), rcost(NEW))

    old, new = per_arm(OLD), per_arm(NEW)
    stored = {k: sum(r["inr"] for r in pq[k] if r["id"] in ok) / n for k in pq}
    print(f"# Re-costed {d.name} (n={n}, USD/INR {rate})\n")
    print("| Arm | stored mean ₹ | re-derived at old prices | at Groq's published prices | change |")
    print("|---|--:|--:|--:|--:|")
    for k in ["fixed T1", "fixed T3", "fixed T3+verify"]:
        print(f"| {k} | {stored[k]:.4f} | {old[k]:.4f} | {new[k]:.4f} | ×{new[k] / old[k]:.2f} |")
    if router:
        print(f"| router as shipped | {stored['router as shipped']:.4f} | {router[0]:.4f} | {router[1]:.4f} | ×{router[1] / router[0]:.2f} |")
    print("\nA stored value far from its re-derived column means the alignment or the old price table is wrong; do not use the new column then.")


if __name__ == "__main__":
    main()
