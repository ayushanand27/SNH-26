#!/usr/bin/env python3
"""Offline check of the live routing rules on dev_sweep, from stored answers.

Usage: python scripts/dev_router_sim.py   (needs data/raw/kcc_raw.jsonl)
No API calls. See docs/EVIDENCE_SIGNAL.md section 6 for its assumptions: dev
has no stored verifier or recheck verdicts for the live ladder, so the check
is bounded two ways, "agree-proxy" (it passes only when DeepSeek and Gemini
give the same letter) and "always-agree". Judge calls are priced from the
stored Groq verify call's tokens. No dose gate is applied (MCQ split).
"""
import json, re

STOP=set("a about an and are as at be by can do does for from has have how i if in into is it its me my of on or our should so that the their then this to was we what when which with".split())
FILL=set("also answer any been but correct each may more not only option other such than these they use used using you your".split())
def wc(c): return c.isalnum() or ('ऀ'<=c<='ॿ' and c not in '।॥॰')
def tok(t):
    out=[];w=''
    for c in t:
        if wc(c): w+=c.lower()
        elif w:
            if w not in STOP: out.append(w)
            w=''
    if w and w not in STOP: out.append(w)
    return out
def support(ans,ptexts):
    terms={w for w in tok(ans) if (len(w)>=3 or any(ch.isdigit() for ch in w)) and w not in FILL}
    if not terms: return 0.0
    pw=set(); [pw.update(tok(p)) for p in ptexts]
    return len([t for t in terms if t in pw])/len(terms)

def letter(t):
    m = re.findall(r'answer\s*+[:\-]?\s*+\**+\(?([A-D])\b', t or '', re.I)
    return m[-1].upper() if m else None


PRICES = {  # USD per 1M tokens, as in config.live.toml
    "deepseek/deepseek-v4.1-flash": (0.30, 1.20),
    "google/gemini-3.8-flash": (0.5, 3.0),
    "moonshotai/kimi-k3.1-pro": (2.0, 10.0),
}
USD_TO_INR = 92.35


def cost(model, tin, tout):
    pi, po = PRICES[model]
    return (tin * pi + tout * po) / 1e6 * USD_TO_INR


def main():
    rows = [json.loads(l) for l in open("results/replay_dev_sweep.jsonl")]
    split = {json.loads(l)["id"]: json.loads(l) for l in open("data/splits/dev_sweep.jsonl")}
    need = {p for r in rows for p in r["passages"] or []}
    docs = {}
    for i, l in enumerate(open("data/raw/kcc_raw.jsonl", encoding="utf-8")):
        k = f"kcc-{i}"
        if k in need:
            r = json.loads(l)
            docs[k] = " ".join(f"q: {r.get('questions', '')} a: {r.get('answers', '')}".lower().split())
    res = {}

    def add(arm, route, ok, ab, inr):
        res.setdefault(arm, []).append((route, ok, ab, inr))

    for r in rows:
        s = split[r["id"]]
        g, route = s["gold"], s["route"]
        c = {x["role"]: x for x in r["calls"]}
        ds, gf, ver = c["answer_ds"], c["answer_gf"], c["verify"]
        lds, lgf = letter(ds["text"]), letter(gf["text"])
        cds = cost(ds["model"], ds["tokens_in"], ds["tokens_out"])
        cgf = cost(gf["model"], gf["tokens_in"], gf["tokens_out"])
        judge = cost(ds["model"], ver["tokens_in"], min(ver["tokens_out"], 600))
        add("fixed T1 (DeepSeek)", route, lds == g, False, cds)
        add("fixed T2 (Gemini)", route, lgf == g, False, cgf)
        sup = support(ds["text"], [docs.get(p, "") for p in r["passages"] or []])
        for mode in ["agree-proxy", "always-agree"]:
            arm = f"live rules ({mode})"
            passes = (lds == lgf) if mode == "agree-proxy" else True
            if route == "easy":
                add(arm, route, lds == g, False, cds)
            elif route == "moderate" and min(1, sup / 0.4) >= 0.8:
                add(arm, route, lds == g, False, cds)
            elif route == "moderate":  # escalate to T2, T1 rechecks
                add(arm, route, lgf == g and passes, not passes, cds + cgf + judge)
            else:  # HighRisk: T2 answers, T1 verifies
                add(arm, route, lgf == g and passes, not passes, cgf + judge)
    print("| arm | n | accuracy | abstained | mean ₹/q | Easy | Moderate | HighRisk |")
    print("|---|--:|--:|--:|--:|--:|--:|--:|")
    for arm, v in res.items():
        n = len(v)
        acc = sum(o for _, o, _, _ in v) / n
        ab = sum(a for _, _, a, _ in v) / n
        inr = sum(x for *_, x in v) / n
        by = [[o for rt, o, _, _ in v if rt == route] for route in ["easy", "moderate", "high_risk"]]
        cells = " | ".join(f"{sum(x) / len(x):.0%}" for x in by)
        print(f"| {arm} | {n} | {acc:.1%} | {ab:.1%} | {inr:.4f} | {cells} |")


if __name__ == "__main__":
    main()
