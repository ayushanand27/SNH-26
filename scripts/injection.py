#!/usr/bin/env python3
"""G5: budget and failure injection. Each case runs `kisanroute ask --json` on a High-risk question
with one thing broken, and writes the trace to results/injection/<case>.json plus a summary.

  python scripts/injection.py [--only tiny_cap,bad_key,bad_url]   (after cargo build)

Cases (expectation written first):
  tiny_cap  per-question cap INR 0.01 -> stop_kind budget (typed since D55), KCC hand-off, spend 0
  bad_key   VELONA_API_KEY set to an invalid value -> KCC hand-off, step_failed (or no_model_reachable), no crash
  bad_url   every tier's base_url points at an unreachable port -> KCC hand-off, no crash
`bad_key` and `tiny_cap` need the network to show the real behaviour (run them on the laptop with a real
.env; bad_key replaces the key in the process environment only). `bad_url` needs nothing. Keys are never
printed or written: the summary shows stop kinds and INR only.
"""
import argparse, json, os, re, subprocess, sys, tempfile
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
Q = "Which pesticide should I spray for aphids in my mustard and how much per acre?"  # High risk (pesticide + dose), no label-lookup match
KCC = "1800-180-1551"

def cfg(text, cap=None, url=None):
    if cap is not None:
        text = re.sub(r"(?m)^max_inr_per_question\s*=.*$", f"max_inr_per_question = {cap}", text, count=1)
    if url is not None:
        text = re.sub(r'(?m)^(\s*)base_url\s*=.*$', rf'\1base_url = "{url}"', text)
    return text

def run(binp, cfgtext, env_over, name):
    with tempfile.TemporaryDirectory() as d:
        c = Path(d) / "config.toml"; c.write_text(cfgtext, encoding="utf-8")
        env = dict(os.environ); env.update(env_over)
        p = subprocess.run([binp, "--config", str(c), "ask", "--json", "--env", str(ROOT / ".env"), Q],
                           capture_output=True, text=True, env=env, cwd=ROOT, timeout=300)
    out = p.stdout
    try: t = json.loads(out[out.index("{"):])
    except Exception: t = None
    return p.returncode, t, p.stderr

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--debug", action="store_true", help="use target/debug instead of target/release")
    ap.add_argument("--out", default="results/injection"); ap.add_argument("--only", default="tiny_cap,bad_key,bad_url"); a = ap.parse_args()
    exe = ROOT / "target" / ("debug" if a.debug else "release") / ("kisanroute.exe" if sys.platform == "win32" else "kisanroute")
    if not exe.is_file():
        sys.exit(f"build it first: cargo build ({exe} not found)")
    base = (ROOT / "config.live.toml").read_text(encoding="utf-8")
    cases = {
        "tiny_cap": (cfg(base, cap="0.01"), {}, {"budget"}),
        "bad_key": (base, {"VELONA_API_KEY": "invalid-key-for-injection-test"}, {"step_failed", "no_model_reachable"}),
        "bad_url": (cfg(base, url="http://127.0.0.1:9/v1"), {"VELONA_API_KEY": "invalid-key-for-injection-test"}, {"step_failed", "no_model_reachable"}),
    }
    lines = ["# Injection cases (G5)", "", "Question: `%s`" % Q, "", "| case | exit | stop kind | KCC number shown | INR | verdict | note |", "|---|--:|---|---|--:|---|---|"]
    OUT = ROOT / a.out; OUT.mkdir(parents=True, exist_ok=True)
    ok_all = True
    for name in a.only.split(","):
        c, env, want = cases[name]
        code, t, err = run(str(exe), c, env, name)
        if t is None:
            lines.append(f"| {name} | {code} | (no trace) |  |  | FAIL | crashed or printed no JSON |"); ok_all = False; continue
        t.pop("api_key", None)
        (OUT / f"{name}.json").write_text(json.dumps(t, ensure_ascii=False, indent=1), encoding="utf-8")
        sk = t.get("stop_kind"); ans = t.get("answer", ""); inr = t.get("total_inr", 0)
        passed = code == 0 and KCC in ans and sk in want
        note = "" if sk in want else f"expected one of {sorted(want)}"
        lines.append(f"| {name} | {code} | {sk} | {'yes' if KCC in ans else 'NO'} | {inr:.4f} | {'PASS' if passed else 'FAIL'} | {note} |")
        ok_all &= passed
    (OUT / "summary.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines)); sys.exit(0 if ok_all else 1)
main()
