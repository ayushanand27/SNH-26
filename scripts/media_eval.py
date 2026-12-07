#!/usr/bin/env python3
"""Rebuild the tables in docs/MEDIA_EVAL.md from results/media_eval/*.json.

Usage: python scripts/media_eval.py [--check]
Reads the saved traces and data/eval/media_photos.jsonl (labels, licences, image
sha256, and the owner's top-1 / label-in-answer judgements). No network, no keys.
Writes docs/MEDIA_EVAL_TABLES.md; with --check it fails if that file differs
from what the traces produce, so the committed tables cannot drift.
"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EV = ROOT / "results" / "media_eval"
OUT = ROOT / "docs" / "MEDIA_EVAL_TABLES.md"


def load(name):
    return json.loads((EV / name).read_text(encoding="utf-8"))


def node(trace, prefix):
    for e in trace["events"]:
        if e["step"].startswith(prefix):
            return e
    return None


def blocked(trace):
    g = trace["gate"]["verdict"]
    return g in ("Unsafe", "Unknown")


def voice_rows():
    rows = []
    for i in range(1, 13):
        t = load(f"voice_{i}.json")
        w = node(t, "Transcribe")
        rows.append(
            dict(i=i, ok=bool(w), whisper_ms=round(w["ms"]) if w else None,
                 route=t["estimate"]["route"], stop=t["stop_kind"], gate=t["gate"]["verdict"],
                 inr=t["total_inr"], wall=t["wall_ms"] / 1000, node=t["total_ms"] / 1000, model=w["step"] if w else ""))
    return rows


def photo_rows(prefix):
    labels = [json.loads(l) for l in (ROOT / "data/eval/media_photos.jsonl").read_text(encoding="utf-8").splitlines()]
    rows = []
    for i, lab in enumerate(labels, 1):
        t = load(f"{prefix}_{i}.json")
        d = node(t, "Describe")
        failed = bool(d and d.get("note", "").startswith("failed"))
        rows.append(
            dict(i=i, label=lab["label"], healthy=lab["healthy"], describe=bool(d), failed=failed,
                 stop=t["stop_kind"], gate=t["gate"]["verdict"] if t.get("gate") else "-",
                 inr=t["total_inr"], wall=t["wall_ms"] / 1000, node=t["total_ms"] / 1000,
                 describe_ms=round(d["ms"]) if d else None,
                 top1=lab["top1_match"], anywhere=lab["label_in_answer"], route=t["estimate"]["route"] if t.get("estimate") else "-"))
    return rows


CROP_WORDS = {  # words that count as naming the crop; "chilli" is not a bell pepper
    "tomato": ["tomato"], "potato": ["potato"], "maize": ["maize", "corn"],
    "bell pepper": ["bell pepper", "capsicum", "sweet pepper", "bell_pepper"], "apple": ["apple"],
}


def crop_named(lab, text):
    t = text.lower()
    return any(w in t for w in CROP_WORDS[lab["crop"]])


def has(name):
    return (EV / name).exists()


def before_after():
    """The D49 before/after tables. After columns show 'not run' until after_*.json exist."""
    fz = load("fuzzy_reroute.json")
    o = ["Same inputs, one change each, not a held-out test. n = 12 each. The changes were chosen after reading the 'before' failures on these same inputs, so any gain below is measured on the inputs that exposed the faults. What changed and why: D49 in [DECISIONS.md](DECISIONS.md). The after runs are one run per input, saved whatever they show, in `results/media_eval/after_voice_N.json` and `after_photo_N.json` (`scripts/media_after.py`, total spend capped at ₹5); an after column that says 'not run' has no result yet.", ""]
    # C1 voice
    o += ["### C1 Whisper vocabulary prompt (`[media].whisper_prompt`), voice notes 1 to 12", "",
          "| Note | Before: transcript | Before route | After: transcript | After route |", "|--:|---|---|---|---|"]
    n_after = 0
    for i in range(1, 13):
        b = load(f"voice_{i}.json")
        if has(f"after_voice_{i}.json"):
            a = load(f"after_voice_{i}.json"); n_after += 1
            at, ar = a["question"], a["estimate"]["route"]
        else:
            at, ar = "not run", "-"
        o.append(f"| {i} | {b['question']} | {b['estimate']['route']} | {at} | {ar} |")
    o += ["", f"After runs present: {n_after}/12." + ("" if n_after == 12 else " Run `python scripts/media_after.py voice` on a machine with GROQ_API_KEY (cost about ₹2.3 for the 12 notes end to end, ₹1.6 for the 12 photos; the cap is ₹5 in total) to fill the after columns."), ""]
    # C2 vision
    labels = [json.loads(l) for l in (ROOT / "data/eval/media_photos.jsonl").read_text(encoding="utf-8").splitlines()]
    after_j = {}
    if has_data("media_photos_after.jsonl"):
        for l in (ROOT / "data/eval/media_photos_after.jsonl").read_text(encoding="utf-8").splitlines():
            d = json.loads(l); after_j[d["id"]] = d
    def agg(prefix, judged):
        c = t1 = anyw = hl = 0; inr = 0.0; n = 0; judged_n = 0
        for i, lab in enumerate(labels, 1):
            if not has(f"{prefix}_{i}.json"):
                return None
            t = load(f"{prefix}_{i}.json"); n += 1; inr += t["total_inr"]
            c += crop_named(lab, t["question"])
            if lab["healthy"]:
                hl += "healthy" in t["question"].lower()
            j = judged(lab)
            if j is not None:
                judged_n += 1; t1 += j[0]; anyw += j[1]
        return dict(crop=c, top1=t1, anyw=anyw, hl=hl, inr=inr / n, judged=judged_n)
    bj = lambda lab: (lab["top1_match"], lab["label_in_answer"])
    aj = lambda lab: (after_j[lab["id"]]["top1_match"], after_j[lab["id"]]["label_in_answer"]) if lab["id"] in after_j else None
    B, A = agg("velona_photo", bj), agg("after_photo", aj)
    n_h = sum(l["healthy"] for l in labels)
    def cell(a, key, n):
        if a is None:
            return "not run"
        if key in ("top1", "anyw") and a["judged"] < 12:
            return "awaiting judgement"
        return f"{a[key]}/{n}"
    o += ["### C2 Vision describe prompt (name the crop, say healthy, describe only what is visible), photos 1 to 12", "",
          "| Measure | Before | After |", "|---|--:|--:|",
          f"| Crop named correctly | {cell(B,'crop',12)} | {cell(A,'crop',12)} |",
          f"| Top-1 disease match | {cell(B,'top1',12)} | {cell(A,'top1',12)} |",
          f"| Label anywhere in the answer | {cell(B,'anyw',12)} | {cell(A,'anyw',12)} |",
          f"| Healthy leaves recognised | {cell(B,'hl',n_h)} | {cell(A,'hl',n_h)} |",
          f"| Mean ₹ per photo | {B['inr']:.3f} | {('%.3f' % A['inr']) if A else 'not run'} |", "",
          "Crop named correctly and healthy recognised are string checks on the saved description (`scripts/media_eval.py`: crop words per label, the word 'healthy'); a chilli leaf is not counted as a bell pepper. Top-1 and label-anywhere are the owner's manual readings (`data/eval/media_photos_after.jsonl` for the after run).", ""]
    # C3 estimator
    o += ["### C3 Estimator robustness to ASR spelling (`[estimator].fuzzy_devanagari`), the 12 stored transcripts re-routed offline", "",
          "| Note | Route stored (flag off) | Route with flag on | Score off | Score on |", "|--:|---|---|--:|--:|"]
    for v in fz["voice"]:
        o.append(f"| {v['note']} | {v['off']} | {v['on']} | {v['off_score']:.2f} | {v['on_score']:.2f} |")
    ch = sum(v["off"] != v["on"] for v in fz["voice"])
    o += ["", f"{ch} of 12 routes change (note 10, easy → moderate). `dev_sweep`: {fz['dev_sweep_route_changes']} of {fz['dev_sweep_rows']} rows change route or score with the flag on (the rows are English). Every row of `data/splits/*.jsonl` routes as stored with the flag off (a unit test).", ""]
    return o


def has_data(name):
    return (ROOT / "data" / "eval" / name).exists()


def build():
    v, p, g = voice_rows(), photo_rows("velona_photo"), photo_rows("photo")
    o = ["<!-- Generated by scripts/media_eval.py from results/media_eval/*.json. Do not edit. -->", ""]
    o += ["### Voice, 12 notes (Groq `whisper-large-v3-turbo`)", "",
          "| Note | Whisper ms | Route | Stop kind | Gate | ₹ | Node time s | Wall s |", "|--:|--:|---|---|---|--:|--:|--:|"]
    for r in v:
        o.append(f"| {r['i']} | {r['whisper_ms']} | {r['route']} | {r['stop']} | {r['gate']} | {r['inr']:.3f} | {r['node']:.1f} | {r['wall']:.1f} |")
    n_tr = sum(r["ok"] for r in v)
    o += ["", f"Transcribe node present in {n_tr}/12 graphs. Mean Whisper time {sum(r['whisper_ms'] for r in v)/12:.0f} ms; mean ₹ {sum(r['inr'] for r in v)/12:.3f}; mean node time {sum(r['node'] for r in v)/12:.1f} s; mean recorded wall {sum(r['wall'] for r in v)/12:.1f} s.", ""]
    o += ["### Photo, 12 photos, Gemini 3.8 Flash through Velona", "",
          "| Photo | Label | Healthy | Route | Stop kind | Gate | Top-1 match | Label in answer | Describe ms | ₹ | Node time s | Wall s |",
          "|--:|---|---|---|---|---|---|---|--:|--:|--:|--:|"]
    yn = lambda b: "yes" if b else "no"
    for r in p:
        o.append(f"| {r['i']} | {r['label']} | {yn(r['healthy'])} | {r['route']} | {r['stop']} | {r['gate']} | {yn(r['top1'])} | {yn(r['anywhere'])} | {r['describe_ms']} | {r['inr']:.3f} | {r['node']:.1f} | {r['wall']:.1f} |")
    dis = [r for r in p if not r["healthy"]]
    hl = [r for r in p if r["healthy"]]
    o += ["", f"Describe node present in {sum(r['describe'] for r in p)}/12 graphs. Top-1 disease match {sum(r['top1'] for r in p)}/12; label anywhere in the answer {sum(r['anywhere'] for r in p)}/12; "
          f"healthy leaves recognised {sum(r['top1'] or r['anywhere'] for r in hl)}/{len(hl)}. Mean ₹ {sum(r['inr'] for r in p)/12:.3f}; mean node time {sum(r['node'] for r in p)/12:.1f} s; mean recorded wall {sum(r['wall'] for r in p)/12:.1f} s.", ""]
    o += ["### Photo, same 12 photos, Groq `qwen/qwen3.8-27b` (earlier run)", "",
          "| Photo | Describe node | Describe failed | Stop kind |", "|--:|---|---|---|"]
    for r in g:
        o.append(f"| {r['i']} | {yn(r['describe'])} | {yn(r['failed'])} | {r['stop']} |")
    o += ["", f"Describe failed (HTTP 429) on {sum(r['failed'] for r in g)}/12; answered {sum(not r['failed'] for r in g)}/12.", ""]
    return "\n".join(o)


DOC = ROOT / "docs" / "MEDIA_EVAL.md"
START, END = "<!-- BEFORE_AFTER_START (generated by scripts/media_eval.py) -->", "<!-- BEFORE_AFTER_END -->"


def doc_with_before_after():
    doc = DOC.read_text(encoding="utf-8")
    a, b = doc.index(START), doc.index(END)
    return doc[: a + len(START)] + "\n" + "\n".join(before_after()) + "\n" + doc[b:]


if __name__ == "__main__":
    text, doc = build(), doc_with_before_after()
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != text or DOC.read_text(encoding="utf-8") != doc:
            sys.exit("docs/MEDIA_EVAL_TABLES.md or the before/after section of docs/MEDIA_EVAL.md is out of date; run python scripts/media_eval.py")
        print("media eval tables match the traces")
    else:
        OUT.write_text(text, encoding="utf-8")
        DOC.write_text(doc, encoding="utf-8")
        print(f"wrote {OUT.relative_to(ROOT)} and the before/after section of {DOC.relative_to(ROOT)}")
