#!/usr/bin/env python3
"""Freeze the D56 KCC held-out set: real farmer pesticide questions.

Offline, no API. Reads data/raw/kcc_raw.jsonl (fields `questions`, `answers`)
and data/aliases.csv. A row is a candidate when the KCC officer's answer names a
pesticide from aliases.csv (so the question is a pesticide question by the
officer's own answer, not by our estimator) and the question is 15-300
characters. Questions are deduplicated after lower-casing and collapsing spaces,
and any question already in data/eval/*.jsonl is dropped. The N kept are the
first N by sha256(SEED + normalised question): deterministic, no random module.

Writes data/eval/kcc_heldout_v1.jsonl (id, question) and its .sha256, and
refuses to overwrite an existing file. Selection uses the officer answer only;
the officer answer is not written out and is never shown to either arm by this
script (the shipped arm's BM25 index may still hold it: see D56).

Usage: python scripts/make_kcc_heldout.py [--n 150]
"""
import argparse, glob, hashlib, json, os, re, sys

SEED = "kisanroute-D56-20261208"
OUT = "data/eval/kcc_heldout_v1.jsonl"


def norm(s):
    return re.sub(r"\s+", " ", s.strip().lower())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=150)
    a = ap.parse_args()
    if os.path.exists(OUT):
        sys.exit(f"{OUT} exists: it is frozen. Delete it only if it was never run.")
    names = set()
    for line in open("data/aliases.csv", encoding="utf-8"):
        if line.startswith("#") or line.startswith("name,"):
            continue
        p = line.strip().split(",")
        if len(p) >= 2 and len(p[0]) >= 4:
            names.add(re.sub(r"[-_]", " ", p[0].lower()))
    pat = re.compile(r"\b(" + "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True)) + r")\b")
    seen_eval = set()
    for f in glob.glob("data/eval/*.jsonl"):
        for line in open(f, encoding="utf-8"):
            try:
                q = json.loads(line).get("question")
            except json.JSONDecodeError:
                continue
            if q:
                seen_eval.add(norm(q))
    cands = {}
    rows = 0
    for line in open("data/raw/kcc_raw.jsonl", encoding="utf-8"):
        rows += 1
        d = json.loads(line)
        q, ans = (d.get("questions") or "").strip(), (d.get("answers") or "")
        nq = norm(q)
        if not (15 <= len(q) <= 300) or nq in seen_eval or nq in cands:
            continue
        if not pat.search(re.sub(r"[-_]", " ", ans.lower())):
            continue
        cands[nq] = q
    keyed = sorted(cands.items(), key=lambda kv: hashlib.sha256((SEED + kv[0]).encode()).hexdigest())
    keep = keyed[: a.n]
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        for nq, q in keep:
            rid = "kcc-" + hashlib.sha256((SEED + nq).encode()).hexdigest()[:10]
            f.write(json.dumps({"id": rid, "question": q}, ensure_ascii=False) + "\n")
    sha = hashlib.sha256(open(OUT, "rb").read()).hexdigest()
    with open(OUT + ".sha256", "w", encoding="utf-8", newline="\n") as f:
        f.write(f"{sha}  kcc_heldout_v1.jsonl\n")
    print(f"KCC rows read {rows}; candidate pesticide questions {len(cands)}; kept {len(keep)}; sha256 {sha}")


if __name__ == "__main__":
    main()
