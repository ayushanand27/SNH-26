#!/usr/bin/env python3
"""Offline analysis of a finished `experiment` run. Reads stored rows only; makes no model calls.

Usage: python3 scripts/derived_analysis.py results/experiment_v3_clean [--out results/experiment_v3_clean/derived.md]

Everything printed here is DERIVED from the stored per-question rows, not a live arm:

1. "<fixed arm> + dose gate": the same stored answer with the dose gate applied.
   The experiment records `dose_leak` (the gate would block this shown answer).
   Applying the gate turns such an answer into a refusal: not correct, abstained,
   no leak. Cost and latency are unchanged (the gate is a table lookup).
2. Abstention selectivity: accuracy of each arm on the questions the router
   answered vs the ones it refused.
3. Escalation rate of the router, from calls.jsonl (router calls carry a 12-hex
   id, so rows are aligned to the router journal by order; rows with no call
   are skipped).
"""
import os
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path


def _in_repo(arg):
    """Resolve a path from the command line; refuse anything outside the repo."""
    root = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    p = os.path.realpath(arg)
    if not p.startswith(root + os.sep):
        raise SystemExit(f"refusing a path outside the repository: {arg}")
    return p


def rate(k, n):
    return f"{100 * k / n:.1f}%" if n else "n/a"


def metrics(rows):
    n = len(rows)
    ok = sum(r["correct"] for r in rows)
    ab = sum(r["abstained"] for r in rows)
    lk = sum(r["dose_leak"] for r in rows)
    inr = sum(r["inr"] for r in rows) / n
    lat = sorted(r["latency_ms"] for r in rows)
    return n, ok, ab, lk, inr, lat[n // 2], lat[min(n - 1, int(0.95 * n))]


def with_gate(rows):
    out = []
    for r in rows:
        r = dict(r)
        if r["dose_leak"]:
            r["correct"] = False
            r["abstained"] = True
            r["dose_leak"] = False
        out.append(r)
    return out


def line(name, rows, tag=""):
    n, ok, ab, lk, inr, p50, p95 = metrics(rows)
    return (f"| {name}{tag} | {n} | {rate(ok, n)} | {rate(lk, n)} | {rate(ab, n)} "
            f"| ₹{inr:.4f} | {p50:.0f} | {p95:.0f} |")


def main():
    d = Path(_in_repo(sys.argv[1]))
    out = Path(_in_repo(sys.argv[sys.argv.index("--out") + 1])) if "--out" in sys.argv else None
    res = json.load(open(d / "results.json", encoding="utf-8"))
    pq = {k: [r for r in v if not r["provider_failure"]] for k, v in res["per_question"].items()}
    ids = set.intersection(*(set(r["id"] for r in v) for v in pq.values()))
    pq = {k: sorted([r for r in v if r["id"] in ids], key=lambda r: r["id"]) for k, v in pq.items()}
    L = [f"# Derived analysis of {d.name}\n",
         f"Scored questions with no provider failure on any arm: **{len(ids)}**. "
         "Rows marked *(derived)* are computed from stored answers, not run live.\n",
         "| Arm | n | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/question | p50 ms | p95 ms |",
         "|---|--:|--:|--:|--:|--:|--:|--:|"]
    for name in ["fixed T1", "fixed T3", "fixed T3+verify", "router as shipped"]:
        if name in pq:
            L.append(line(name, pq[name]))
            if name.startswith("fixed"):
                L.append(line(name, with_gate(pq[name]), " + dose gate *(derived)*"))
    L.append("")

    router = {r["id"]: r for r in pq.get("router as shipped", [])}
    if router:
        ans = [i for i, r in router.items() if not r["abstained"]]
        ref = [i for i, r in router.items() if r["abstained"]]
        L += ["## Is the router's abstention selective?\n",
              "Accuracy of each arm on the questions the router answered vs the ones it refused. "
              "If refusals were well chosen, the fixed arms would score much lower on the refused set.\n",
              f"| Arm | on router-answered (n={len(ans)}) | on router-refused (n={len(ref)}) |",
              "|---|--:|--:|"]
        for name in ["fixed T1", "fixed T3", "fixed T3+verify", "router as shipped"]:
            if name in pq:
                by = {r["id"]: r for r in pq[name]}
                L.append(f"| {name} | {rate(sum(by[i]['correct'] for i in ans), len(ans))} "
                         f"| {rate(sum(by[i]['correct'] for i in ref), len(ref))} |")
        t3 = {r["id"]: r for r in pq["fixed T3"]}
        L.append(f"\nFixed-T3 unsafe-dose leaks: {sum(t3[i]['dose_leak'] for i in ans)} on "
                 f"router-answered questions, {sum(t3[i]['dose_leak'] for i in ref)} on router-refused ones.\n")
        L += ["## Router by route\n",
              "| Route | n | Accuracy | Abstained | Mean ₹ | p50 ms | p95 ms |",
              "|---|--:|--:|--:|--:|--:|--:|"]
        for route in ["easy", "moderate", "high_risk"]:
            rows = [r for r in router.values() if r["route"] == route]
            if rows:
                n, ok, ab, lk, inr, p50, p95 = metrics(rows)
                L.append(f"| {route} | {n} | {rate(ok, n)} | {rate(ab, n)} | ₹{inr:.4f} | {p50:.0f} | {p95:.0f} |")
        L.append("")

        jr = [json.loads(x) for x in open(d / "router.jsonl", encoding="utf-8")]
        jr = [r for r in jr if not r.get("provider_failure")]
        by_q, order = defaultdict(list), []
        for x in open(d / "calls.jsonl", encoding="utf-8"):
            c = json.loads(x)
            if c["node"] in ("answer_t1", "answer_t3", "verify"):
                continue  # fixed-arm replay calls
            if c["qid"] not in by_q:
                order.append(c["qid"])
            by_q[c["qid"]].append(c["node"])
        costed = [r for r in jr if r["inr"] > 0]
        if len(costed) == len(order):
            esc, tot = Counter(), Counter()
            for r, q in zip(costed, order):
                tot[r["route"]] += 1
                esc[r["route"]] += "escalate" in by_q[q]
            L += ["## Escalation (router calls)\n",
                  "| Route | questions with calls | escalated one tier up (T1→T2) |", "|---|--:|--:|"]
            for route in ["easy", "moderate", "high_risk"]:
                L.append(f"| {route} | {tot[route]} | {esc[route]} ({rate(esc[route], tot[route])}) |")
            L.append(f"| all | {sum(tot.values())} | {sum(esc.values())} "
                     f"({rate(sum(esc.values()), sum(tot.values()))}) |\n")
        else:
            L.append(f"*(escalation table skipped: {len(costed)} costed router rows vs {len(order)} call groups)*\n")

        # Why did the router refuse? Newer runs store `abstain_reason` on each
        # row. Older runs (v5 run 1) do not, so the cause is described by the
        # route and the router's own call pattern instead. That is a
        # description of what happened, not a recorded rule.
        refused = [r for r in jr if r["abstained"]]
        if refused:
            if all(r.get("abstain_reason") for r in refused):
                cause = Counter((r["route"], r["abstain_reason"]) for r in refused)
                L += ["## Why the router refused (recorded rule)\n",
                      "| Route | Rule that fired | Refusals |", "|---|---|--:|"]
                for (route, why), k in sorted(cause.items()):
                    L.append(f"| {route} | {why} | {k} |")
            elif len(costed) == len(order):
                pats = {}
                for r, q in zip(costed, order):
                    pats[r["id"]] = " → ".join(by_q[q])
                cause = Counter((r["route"], pats.get(r["id"], "no model call")) for r in refused)
                L += ["## Why the router refused (derived from call pattern)\n",
                      "This run did not store a rule per refusal; the table shows what the router did before refusing.\n",
                      "| Route | Router calls before refusing | Refusals |", "|---|---|--:|"]
                for (route, pat), k in sorted(cause.items()):
                    L.append(f"| {route} | {pat} | {k} |")
            L.append(f"| all | | {len(refused)} |\n")

    text = "\n".join(L)
    print(text)
    if out:
        out.write_text(text + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
