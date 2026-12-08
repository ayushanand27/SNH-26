#!/usr/bin/env python3
"""Load driver (stdlib only) for `kisanroute serve`, used where `hey` is not installed.

  python scripts/load_driver.py --url http://127.0.0.1:8080/api/ask --question easy --n 400 --c 4 --out results/load/offline_easy_c4.json

Fires --n POST requests with --c worker threads, records HTTP status and wall time per request, writes a JSON
summary (status split, p50/p95/p99 over the 200s, requests/s). Only point it at 127.0.0.1.
"""
import os
import argparse, json, threading, time, urllib.request, urllib.error
from pathlib import Path


def _in_repo(arg):
    """Resolve a path from the command line; refuse anything outside the repo."""
    root = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    p = os.path.realpath(arg)
    if not p.startswith(root + os.sep):
        raise SystemExit(f"refusing a path outside the repository: {arg}")
    return p
QS = {"easy": "When should I sow wheat in Punjab?",
      "moderate": "How can I store harvested onions for three months?",
      "high_risk": "Which pesticide should I spray for aphids in my mustard and how much per acre?"}

def pct(v, q):
    if not v: return None
    v = sorted(v); k = (len(v) - 1) * q / 100; a = int(k); b = min(a + 1, len(v) - 1)
    return v[a] + (v[b] - v[a]) * (k - a)

def find_all(o, key, num=False):
    """Every value stored under `key` anywhere in the JSON (stop kinds, rupees), so a run that was
    answered instantly without a model call cannot pass as a measurement."""
    out = []
    if isinstance(o, dict):
        for k, v in o.items():
            if k == key and (isinstance(v, (int, float)) if num else isinstance(v, str)): out.append(v)
            else: out += find_all(v, key, num)
    elif isinstance(o, list):
        for v in o: out += find_all(v, key, num)
    return out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="http://127.0.0.1:8080/api/ask"); ap.add_argument("--question", default="easy")
    ap.add_argument("--n", type=int, default=100); ap.add_argument("--c", type=int, default=4); ap.add_argument("--out"); ap.add_argument("--unique", action="store_true", help="append a different note to every question so the on-disk answer cache cannot serve it"); ap.add_argument("--require-model", action="store_true", help="live run: refuse to report unless every request was a 200 with at least one model call and INR above 0")
    a = ap.parse_args()
    def mkbody(i): return json.dumps({"question": QS[a.question] + (f" (ref {i}-{int(time.time())})" if a.unique else ""), "compare_baseline": False}).encode()
    lock = threading.Lock(); todo = [a.n]; res = []; stops = []; spend = [0.0]; per = []
    def worker():
        while True:
            with lock:
                if todo[0] <= 0: return
                todo[0] -= 1; idx = a.n - todo[0]
            t = time.perf_counter()
            try:
                r = urllib.request.Request(a.url, data=mkbody(idx), headers={"Content-Type": "application/json"}, method="POST")
                with urllib.request.urlopen(r, timeout=120) as resp: raw = resp.read(); code = resp.status
                jb = json.loads(raw); kinds = find_all(jb, "stop_kind"); inr = sum(find_all(jb, "total_inr", num=True)); calls = [max(find_all(jb, "calls", num=True) or [0])]
            except urllib.error.HTTPError as e: code = e.code; kinds = []; inr = 0.0; calls = []
            except Exception: code = 0; kinds = []; inr = 0.0; calls = []
            ms = (time.perf_counter() - t) * 1000
            with lock: res.append((code, ms)); stops.extend(kinds); spend[0] += inr; per.append({"code": code, "ms": round(ms, 1), "stop_kind": kinds[0] if kinds else None, "inr": round(inr, 4), "calls": int(calls[0]) if calls else 0})
    t0 = time.perf_counter()
    ts = [threading.Thread(target=worker) for _ in range(a.c)]
    [t.start() for t in ts]; [t.join() for t in ts]
    wall = time.perf_counter() - t0
    codes = {}
    for c, _ in res: codes[str(c)] = codes.get(str(c), 0) + 1
    ok = [m for c, m in res if c == 200]
    out = {"question": a.question, "n": a.n, "concurrency": a.c, "status": codes, "wall_s": round(wall, 3),
           "req_per_s": round(a.n / wall, 2), "p50_ms_200": pct(ok, 50), "p95_ms_200": pct(ok, 95), "p99_ms_200": pct(ok, 99),
           "stop_kinds": {k: stops.count(k) for k in sorted(set(stops))}, "spend_inr_reported": round(spend[0], 4)}
    out["requests"] = per
    bad = [r for r in per if r["code"] != 200 or r["calls"] < 1 or r["inr"] <= 0 or (a.require_model and r["ms"] < 300)]
    mean_inr = sum(r["inr"] for r in per) / len(per) if per else 0.0
    out["mean_inr_per_request"] = round(mean_inr, 4)
    if a.require_model and (bad or mean_inr <= 0):
        out["INVALID"] = f"{len(bad)} of {len(per)} requests were not a 200 with a model call, INR above 0 and a model-sized latency of 300 ms or more (stop kinds {out['stop_kinds']}); this is not a live measurement"
    print(json.dumps({k: v for k, v in out.items() if k != "requests"}))
    if a.out: Path(_in_repo(a.out)).write_text(json.dumps(out, indent=1), encoding="utf-8")
    if "INVALID" in out:
        print("INVALID: " + out["INVALID"], file=__import__("sys").stderr); raise SystemExit(2)
main()
