#!/usr/bin/env python3
"""Run the D49 'after' pass once: 12 voice notes on Groq, 12 photos on Velona.

Usage: python scripts/media_after.py voice|photo|all [--cap-inr 5]

Needs .env with GROQ_API_KEY (voice) and VELONA_API_KEY (photo), and the local
files data/eval/N.mp3 and data/eval/Nk.jpg (not committed). Each input is run
exactly once and saved to results/media_eval/after_voice_N.json or
after_photo_N.json, whatever the result. It refuses to start an input once the
summed total_inr of this run reaches the cap. Do not re-run an input after
seeing its result: that would be tuning on the test set. A file that already
exists is skipped, so an interrupted run resumes without paying twice.
"""
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EV = ROOT / "results" / "media_eval"


def run(kind, n):
    out = EV / f"after_{kind}_{n}.json"
    if out.exists():
        print(f"{out.name}: exists, skipped")
        return json.loads(out.read_text(encoding="utf-8"))["total_inr"]
    src = ROOT / "data" / "eval" / (f"{n}.mp3" if kind == "voice" else f"{n}k.jpg")
    flag = "--audio" if kind == "voice" else "--image"
    cmd = ["cargo", "run", "--release", "-q", "-p", "kisanroute", "--", "--config", "config.live.toml",
           "--env", ".env", "ask", "--json", flag, str(src), ""]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if r.returncode != 0:
        sys.exit(f"{kind} {n} failed: {r.stderr[-500:]}")
    trace = json.loads(r.stdout)
    out.write_text(json.dumps(trace, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"{out.name}: ₹{trace['total_inr']:.3f}, stop {trace['stop_kind']}")
    return trace["total_inr"]


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else "all"
    cap = float(sys.argv[sys.argv.index("--cap-inr") + 1]) if "--cap-inr" in sys.argv else 5.0
    spent = 0.0
    for kind in (["voice", "photo"] if what == "all" else [what]):
        for n in range(1, 13):
            if spent >= cap:
                sys.exit(f"cap ₹{cap} reached at ₹{spent:.3f}; stopped before {kind} {n}")
            spent += run(kind, n)
    print(f"total ₹{spent:.3f}")


if __name__ == "__main__":
    main()
