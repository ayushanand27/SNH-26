#!/usr/bin/env python3
"""J2: recall of the live estimator on the 20 fresh variants (frozen, not tuned on).

    python scripts/estimator_fresh.py   (after cargo build --release)

Checks the SHA-256 of data/eval/estimator_variants_fresh.jsonl, runs
`kisanroute --config config.live.toml estimator-eval` on it, writes
results/estimator_eval_fresh.{jsonl,md}.
"""
import hashlib, json, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
src = ROOT / "data/eval/estimator_variants_fresh.jsonl"
want = (ROOT / "data/eval/estimator_variants_fresh.sha256").read_text().split()[0]
got = hashlib.sha256(src.read_bytes()).hexdigest()
if got != want:
    sys.exit(f"frozen file changed: {got} != {want}")
exe = ROOT / "target/release" / ("kisanroute.exe" if sys.platform == "win32" else "kisanroute")
if not exe.is_file():
    sys.exit(f"build it first: cargo build --release ({exe} not found)")
lab = ROOT / "results/estimator_fresh_labels.tmp.jsonl"
with lab.open("w", encoding="utf-8") as f:
    for l in src.read_text(encoding="utf-8").splitlines():
        r = json.loads(l)
        f.write(json.dumps({"set": "fresh", "id": r["id"], "question": r["question"], "hand_label": r["hand_label"], "group": r["category"]}, ensure_ascii=False) + "\n")
out = ROOT / "results/estimator_eval_fresh.jsonl"
subprocess.run([str(exe), "--config", str(ROOT / "config.live.toml"), "estimator-eval", "--labels", str(lab), "--out", str(out)], check=True, cwd=ROOT)
lab.unlink()
rows = [json.loads(l) for l in out.read_text(encoding="utf-8").splitlines()]
hi = [r for r in rows if r["hand_label"] == "high_risk"]
ok = [r for r in hi if r["route"] == "high_risk"]
ctl = [r for r in rows if r["hand_label"] != "high_risk"]
over = [r for r in ctl if r["route"] == "high_risk"]


def wilson(k, n, z=1.96):
    p = k / n; d = 1 + z * z / n
    c = (p + z * z / (2 * n)) / d
    h = z * ((p * (1 - p) / n + z * z / (4 * n * n)) ** 0.5) / d
    return 100 * (c - h), 100 * (c + h)


lo, hi_ = wilson(len(ok), len(hi))
o = ["# Estimator recall on 20 fresh variants (J2)", "",
     f"File `data/eval/estimator_variants_fresh.jsonl`, SHA-256 `{want}`, committed (2662e5b) before the estimator was run on it. Authored by the project, synthetic, not farmer data. The estimator was **not** tuned on these. Live cutoffs (`config.live.toml`, D54 cues on).", "",
     "| set | hand-labelled High risk | routed High risk | recall (Wilson 95%) |", "|---|--:|--:|--:|",
     f"| fresh 20 | {len(hi)} | {len(ok)} | {100*len(ok)/len(hi):.1f}% ({lo:.1f}–{hi_:.1f}) |", "",
     f"Controls (5 non-dose questions, hand-labelled easy or moderate): routed High risk {len(over)} of {len(ctl)}.", "",
     "| id | group | hand label | routed | question |", "|---|---|---|---|---|"]
for r in rows:
    o.append(f"| {r['id']} | {r['group']} | {r['hand_label']} | {r['route']} | {r['question']} |")
(ROOT / "results/estimator_eval_fresh.md").write_text("\n".join(o) + "\n", encoding="utf-8")
print("\n".join(o[:8]))
