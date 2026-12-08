#!/usr/bin/env python3
"""D59: verdict for the Easy cost run, against thresholds fixed BEFORE the run.

    python scripts/analyze_v6_easy.py [--selftest]

Reads results/test_v6_easy/journal_shipped.jsonl and journal_baseline.jsonl,
pairs rows by id, and writes results/test_v6_easy/analysis.md.
Criterion (D59, written before any run): paired bootstrap (2000 resamples,
seed 42) 95% interval of the cost ratio shipped / baseline has its UPPER bound
below 0.85, AND accuracy difference (shipped - baseline, points) point estimate
>= -3.0. Anything else is reported as "not met". No second run, no tuning.
Correctness comes from the `letter` field against `data/splits/test_v6_easy.jsonl`.
"""
import json, random, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
D = ROOT / "results/test_v6_easy"
RATIO_MAX = 0.85
ACC_MIN = -3.0
N_BOOT, SEED = 2000, 42


def verdict(cs, cb, ok_s, ok_b):
    n = len(cs)
    rng = random.Random(SEED)
    ratios = []
    for _ in range(N_BOOT):
        idx = [rng.randrange(n) for _ in range(n)]
        ratios.append(sum(cs[i] for i in idx) / sum(cb[i] for i in idx))
    ratios.sort()
    lo, hi = ratios[int(0.025 * N_BOOT)], ratios[int(0.975 * N_BOOT) - 1]
    ratio = sum(cs) / sum(cb)
    d = (sum(ok_s) - sum(ok_b)) / n * 100
    met = hi < RATIO_MAX and d >= ACC_MIN
    b_only = sum(1 for x, y in zip(ok_s, ok_b) if y and not x)
    s_only = sum(1 for x, y in zip(ok_s, ok_b) if x and not y)
    return dict(n=n, ratio=ratio, lo=lo, hi=hi, d=d, met=met, s_only=s_only, b_only=b_only,
                cost_s=sum(cs) / n, cost_b=sum(cb) / n, acc_s=sum(ok_s) / n * 100, acc_b=sum(ok_b) / n * 100)


def selftest():
    cs, cb = [0.03] * 50, [0.05] * 50
    ok = [True] * 40 + [False] * 10
    assert verdict(cs, cb, ok, ok)["met"]
    assert not verdict([0.05] * 50, cb, ok, ok)["met"]            # no cost gain
    assert not verdict(cs, cb, [False] * 10 + [True] * 40, [True] * 50)["met"]  # accuracy loss
    print("selftest ok")


def rows(path):
    return {r["id"]: r for r in map(json.loads, path.read_text(encoding="utf-8").splitlines()) if r.get("id")}


def main():
    if "--selftest" in sys.argv:
        return selftest()
    gold = {}
    for l in (ROOT / "data/splits/test_v6_easy.jsonl").read_text(encoding="utf-8").splitlines():
        r = json.loads(l)
        gold[r["id"]] = r["answer"] if "answer" in r else r.get("gold")
    a, b = rows(D / "journal_shipped.jsonl"), rows(D / "journal_baseline.jsonl")
    ids = [i for i in gold if i in a and i in b and not a[i]["provider_failure"] and not b[i]["provider_failure"]]
    if len(ids) < 250:
        sys.exit(f"only {len(ids)} complete pairs of {len(gold)}: finish the run (resumable) first")
    cs, cb = [a[i]["inr"] for i in ids], [b[i]["inr"] for i in ids]
    ok_s = [a[i].get("letter") == gold[i] for i in ids]
    ok_b = [b[i].get("letter") == gold[i] for i in ids]
    v = verdict(cs, cb, ok_s, ok_b)
    out = (
        "# D59: Easy cost run (test_v6_easy)\n\n"
        f"Pairs: {v['n']} of {len(gold)}. Thresholds fixed before the run: cost ratio upper 95% bound < {RATIO_MAX}; accuracy difference >= {ACC_MIN} points.\n\n"
        "| arm | accuracy | mean INR/q |\n|---|--:|--:|\n"
        f"| shipped design | {v['acc_s']:.1f}% | {v['cost_s']:.4f} |\n| fixed Gemini + gate (no retrieval) | {v['acc_b']:.1f}% | {v['cost_b']:.4f} |\n\n"
        f"Cost ratio shipped / fixed: {v['ratio']:.3f} (95% bootstrap {v['lo']:.3f} to {v['hi']:.3f}, 2000 resamples, seed 42, paired).\n"
        f"Accuracy difference: {v['d']:+.1f} points (shipped right only {v['s_only']}, fixed right only {v['b_only']}).\n\n"
        f"**Pre-registered criterion {'MET' if v['met'] else 'NOT MET'}.** Reported as it came; no rerun, no tuning. Easy-routed MCQs only: this says nothing about real pesticide questions.\n"
    )
    (D / "analysis.md").write_text(out, encoding="utf-8")
    print(out)


main()
