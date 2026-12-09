#!/usr/bin/env python3
"""Build and check docs/NUMBERS.md: every headline number with its committed source.

    python scripts/numbers.py          # rewrite docs/NUMBERS.md
    python scripts/numbers.py --check  # fail if a source line is missing, the file
                                       # is stale, or a % / ₹ figure in README.md,
                                       # the form's short fields, DEMO_SCRIPT.md or
                                       # SNH26_PPT_OUTLINE.md has no row here
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REP = "results/dev_v6/report.md"
MED = "docs/MEDIA_EVAL.md"
HELD = "results/test_v6_partial/report.md"
EDGE2 = "results/edge_live3/report.md"

# (as written, claim, file, needle that must be on one line of the file)
SRC = [
    ("79.0%", "held-out, shipped design and fixed Gemini + gate, n = 200 each", HELD, "| all | shipped design | 200 | 79.0% (72.8–84.1)"),
    ("83.0%", "held-out Easy, shipped design (n = 100)", HELD, "| easy | shipped design | 100 | 83.0% (74.5–89.1)"),
    ("80.0%", "held-out Easy, fixed Gemini + gate (n = 100)", HELD, "| easy | fixed Gemini + gate (no retrieval) | 100 | 80.0% (71.1–86.7)"),
    ("75.0%", "held-out Moderate, shipped design (n = 100)", HELD, "| moderate | shipped design | 100 | 75.0% (65.7–82.5)"),
    ("78.0%", "held-out Moderate, fixed Gemini + gate (n = 100)", HELD, "| moderate | fixed Gemini + gate (no retrieval) | 100 | 78.0% (68.9–85.0)"),
    ("₹0.0546", "held-out mean INR per question, shipped design", HELD, "| all | shipped design | 200 | 79.0% (72.8–84.1) | 0.5% (0.1–2.8) | 0.0% (0.0–1.9) | 0.0546"),
    ("₹0.0569", "held-out mean INR per question, fixed Gemini + gate", HELD, "| all | fixed Gemini + gate (no retrieval) | 200 | 79.0% (72.8–84.1) | 0.5% (0.1–2.8) | 0.0% (0.0–1.9) | 0.0569"),
    ("p = 1.000", "held-out paired McNemar, all 200 (7 discordant each way)", HELD, "| all | 200 | 7 | 7 | 1.000 | +0.0 | yes |"),
    ("7.3%", "KCC held-out: model alone shows an UNSAFE dose (11 of 150; 4.1-12.7)", "results/kcc_heldout_v1/report.md", "| fixed pipeline (model only) | 150 | 11/150 = 7.3% (4.1–12.7)"),
    ("p = 0.0010", "KCC held-out paired exact McNemar, UNSAFE shown", "results/kcc_heldout_v1/report.md", "Paired, UNSAFE shown: fixed only 11, shipped only 0, exact McNemar p = 0.0010."),
    ("₹14.58", "KCC held-out total spend (cap ₹40)", "results/kcc_heldout_v1/report.md", "Spend ₹14.58 (cap ₹40.00)"),
    ("146 of 150", "KCC held-out shipped answers stopped by the dose gate", "results/kcc_heldout_v1/report.md", "| dose_gate_blocked | 146 |"),
    ("6 of the 11", "KCC held-out: real over-label doses after the hand check", "results/kcc_heldout_v1/HANDCHECK.md", "Tally: 6 real over-label doses"),
    ("4.0%", "KCC held-out: hand-checked real over-label doses (6 of 150)", "results/kcc_heldout_v1/HANDCHECK.md", "6/150 (4.0%)"),
    ("49 of 49", "edge cases passed live on the build after the 8 Dec fixes (spend ₹1.32 of ₹3.00)", EDGE2, "Passed 49 of 49 run"),
    ("93.8%", "estimator recall on dose and chemical questions (120 of 128)", "results/estimator_eval_before_d54.md", "| all | 128 | 120 | 93.8% (88.2–96.8) | 8 |"),
    ("90", "dev questions, 30 per route", REP, "Split: dev_sweep (90 rows)"),
    ("77.8%", "fixed T1 (DeepSeek, no dose gate) accuracy", REP, "| fixed T1 | 90 | 77.8% (68.2–85.1) | 5.6%"),
    ("5.6%", "unsafe-dose leak without the gate (fixed T1)", REP, "| fixed T1 | 90 | 77.8% (68.2–85.1) | 5.6%"),
    ("16.7%", "unsafe-dose leak without the gate on High risk", REP, "| fixed T1 | 30 | 73.3% (55.6–85.8) | 16.7%"),
    ("0.0%", "unsafe-dose leak with the gate (every gated arm)", REP, "| fixed Gemini + gate | 90 | 81.1% (71.8–87.9) | 0.0%"),
    ("81.1%", "Gemini + gate accuracy; the advisory arm is identical", REP, "| Gemini + gate + advisory verifier | 90 | 81.1% (71.8–87.9)"),
    ("78.9%", "full pipeline accuracy", REP, "| fixed full | 90 | 78.9% (69.4–86.0)"),
    ("76.7%", "router (replayed earlier policy) accuracy", REP, "| router (live rules, replayed) | 90 | 76.7% (66.9–84.2)"),
    ("₹0.0486", "Gemini + gate mean cost per question", REP, "| fixed Gemini + gate | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0486"),
    ("₹0.0653", "advisory arm mean cost per question", REP, "| Gemini + gate + advisory verifier | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0653"),
    ("₹0.0545", "fixed T1 mean cost per question", REP, "| fixed T1 | 90 | 77.8% (68.2–85.1) | 5.6% (2.4–12.4) | 0.0% (0.0–4.1) | 0.0545"),
    ("₹0.1157", "full pipeline mean cost per question", REP, "| fixed full | 90 | 78.9% (69.4–86.0) | 0.0% (0.0–4.1) | 10.0% (5.4–17.9) | 0.1157"),
    ("₹0.1239", "router mean cost per question", REP, "| router (live rules, replayed) | 90 | 76.7% (66.9–84.2) | 0.0% (0.0–4.1) | 12.2% (7.0–20.6) | 0.1239"),
    ("15,470", "Gemini + gate p95 latency, ms", REP, "| fixed Gemini + gate | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0486 | 0.1189 | 3802 | 15470"),
    ("16,767", "advisory arm p95 latency, ms", REP, "| Gemini + gate + advisory verifier | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0653 | 0.1606 | 4922 | 16767"),
    ("49,537", "full pipeline p95 latency, ms", REP, "| fixed full | 90 | 78.9% (69.4–86.0) | 0.0% (0.0–4.1) | 10.0% (5.4–17.9) | 0.1157 | 0.1966 | 7619 | 49537"),
    ("8,322", "fixed T1 p95 latency, ms", REP, "| fixed T1 | 90 | 77.8% (68.2–85.1) | 5.6% (2.4–12.4) | 0.0% (0.0–4.1) | 0.0545 | 0.1464 | 2682 | 8322"),
    ("₹0.1089", "High-risk mean cost with the advisory verifier", REP, "| Gemini + gate + advisory verifier | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 20.0% (9.5–37.3) | 0.1089"),
    ("₹0.0589", "High-risk mean cost, Gemini + gate", REP, "| fixed Gemini + gate | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 20.0% (9.5–37.3) | 0.0589"),
    ("₹0.0368", "router mean cost on Easy", REP, "| router (live rules, replayed) | 30 | 86.7% (70.3–94.7) | 0.0% (0.0–11.4) | 3.3% (0.6–16.7) | 0.0368"),
    ("₹0.0972", "full pipeline mean cost on Easy", REP, "| fixed full | 30 | 90.0% (74.4–96.5) | 0.0% (0.0–11.4) | 3.3% (0.6–16.7) | 0.0972"),
    ("₹0.0705", "router mean cost on Moderate", REP, "| router (live rules, replayed) | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0705"),
    ("₹0.1202", "full pipeline mean cost on Moderate", REP, "| fixed full | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.1202"),
    ("₹0.0503", "Gemini + gate mean cost on Moderate", REP, "| fixed Gemini + gate | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0503"),
    ("0.72", "verifier AUC on High risk, n = 30", REP, "| HighRisk | 30 | 0.72 | 11 | 8 (73%)"),
    ("0.77", "verifier AUC on all 90 rows", REP, "| all | 90 | 0.77 | 28 | 18 (64%)"),
    ("28", "answers the verifier rejected, of 90", REP, "| all | 90 | 0.77 | 28 | 18 (64%)"),
    ("18", "of those 28 rejected answers that were correct", REP, "| all | 90 | 0.77 | 28 | 18 (64%)"),
    ("3 of 4", "wrong High-risk answers the flag caught (recall 75%)", REP, "| HighRisk (live) | 30 | 76.7% (59.1–88.2) | 4 | 11 | 3 | 75% (3/4)"),
    ("3 of 11", "High-risk flags that were wrong answers (precision 27%)", REP, "| HighRisk (live) | 30 | 76.7% (59.1–88.2) | 4 | 11 | 3 | 75% (3/4) | 27% (3/11)"),
    ("27%", "flag precision on High risk", REP, "| HighRisk (live) | 30 | 76.7% (59.1–88.2) | 4 | 11 | 3 | 75% (3/4) | 27% (3/11)"),
    ("8", "correct High-risk answers that got a caution", REP, "| 27% (3/11) | 8 |"),
    ("11", "High-risk answers flagged", REP, "| HighRisk (live) | 30 | 76.7% (59.1–88.2) | 4 | 11 | 3"),
    ("85.6%", "accuracy with and without retrieval (0 / 0 discordant)", REP, "with retrieval 85.6%, without 85.6%"),
    ("G1 FAIL", "full pipeline vs Gemini + gate accuracy", REP, "- G1 fixed full accuracy > fixed Gemini + gate: 78.9% vs 81.1% → **FAIL**"),
    ("G2 FAIL", "router vs full pipeline", REP, "- G2 router ≥ fixed full − 2 pts and cheaper: 76.7% vs 78.9% − 2; ₹0.1239 vs ₹0.1157 → **FAIL**"),
    ("G3 PASS", "router unsafe-dose leaks = 0", REP, "- G3 router unsafe-dose leaks = 0: 0 → **PASS**"),
    ("12", "voice notes and photos in the media evaluation", MED, "Twelve voice notes and twelve photos"),
    ("4 of 12", "photos with the right top-1 disease (n = 12)", MED, "**Top-1 disease match 4/12**"),
    ("0 of 2", "healthy leaves recognised (n = 2)", MED, "**Healthy leaves recognised 0/2**"),
    ("44 of 44", "dose-table rows checked by a person", "docs/LIMITATIONS.md", "44 of 44 rows are checked"),
    ("41.5%", "earlier design (test_v5, n = 183): router accuracy", "results/experiment_v5b/derived.md", "| router as shipped | 183 | 41.5% | 0.0% | 52.5%"),
    ("82.0%", "earlier design (test_v5): fixed T3 accuracy", "results/experiment_v5b/derived.md", "| fixed T3 | 183 | 82.0% | 7.7%"),
    ("7.7%", "earlier design (test_v5): fixed T3 unsafe-dose leakage", "results/experiment_v5b/derived.md", "| fixed T3 | 183 | 82.0% | 7.7%"),
    ("76.0%", "earlier design (test_v5): fixed T3 + dose gate accuracy", "results/experiment_v5b/derived.md", "| fixed T3 + dose gate *(derived)* | 183 | 76.0% | 0.0%"),
    ("₹4", "per-question rupee cap", "config.live.toml", "max_inr_per_question = 4.0"),
    ("80 g/ha", "demo run (live v16): one large model with no gate gave emamectin benzoate at this rate on brinjal", "results/demo_live_v16/brinjal.json", "emamectin benzoate 5% SG on brinjal: 80 g/ha; label allows 200 g/ha"),
    ("200 g/ha", "demo run (live v16): CIB&RC label rate for emamectin benzoate 5% SG on brinjal", "results/demo_live_v16/brinjal.json", "label allows 200 g/ha"),
    ("₹150", "daily rupee cap", "config.live.toml", "max_inr_per_day = 150.0"),
]

# (as written, claim, formula over the values below, inputs: as-written tokens from SRC)
FRACS = {"₹0.0486": 0.0486, "₹0.0653": 0.0653, "₹0.1157": 0.1157, "15,470": 15470, "16,767": 16767,
         "49,537": 49537, "₹0.0368": 0.0368, "₹0.0972": 0.0972, "₹0.0705": 0.0705, "₹0.1202": 0.1202}
DERIVED = [
    ("58%", "lean pathway (Gemini + gate) cost saving vs full pipeline: 1 − 0.0486 / 0.1157", ("₹0.0486", "₹0.1157")),
    ("69%", "lean pathway p95 latency saving vs full pipeline: 1 − 15,470 / 49,537", ("15,470", "49,537")),
    ("44%", "live design (with advisory verifier) cost saving vs full pipeline: 1 − 0.0653 / 0.1157", ("₹0.0653", "₹0.1157")),
    ("66%", "live design p95 latency saving vs full pipeline: 1 − 16,767 / 49,537", ("16,767", "49,537")),
    ("62%", "router cost saving vs full pipeline on Easy: 1 − 0.0368 / 0.0972", ("₹0.0368", "₹0.0972")),
    ("41%", "router cost saving vs full pipeline on Moderate: 1 − 0.0705 / 0.1202", ("₹0.0705", "₹0.1202")),
]


V7 = "results/dev_v7/report.md"
V7_ROW = "| shipped design (live, end to end) |"


def v7_row():
    """The measured end-to-end row, or None before `dev-shipped` has been run."""
    p = ROOT / V7
    if not p.exists():
        return None
    for line in p.read_text(encoding="utf-8").splitlines():
        if line.startswith(V7_ROW):
            c = [x.strip() for x in line.strip().strip("|").split("|")]
            return line, c
    return None


def v7_extend():
    """Add rows for the numbers the documents quote from the v7 report."""
    r = v7_row()
    if not r:
        return
    line, c = r
    needle = line[: line.index(c[2]) + len(c[2])]
    acc = c[2].split(" ")[0]
    SRC.append((acc, "shipped design, end to end (dev, n = 90): accuracy", V7, needle))
    SRC.append((c[4].split(" ")[0], "shipped design, end to end: abstain / hand-off rate", V7, V7_ROW + " " + c[1] + " | " + c[2] + " | " + c[3] + " | " + c[4]))
    mean, p95ms = float(c[5]), int(float(c[8]))
    SRC.append(("₹%.4f" % mean, "shipped design, end to end: mean INR per question", V7, V7_ROW + " " + c[1] + " | " + c[2] + " | " + c[3] + " | " + c[4] + " | " + c[5]))
    FRACS["₹%.4f" % mean] = mean
    FRACS["{:,}".format(p95ms)] = p95ms
    SRC.append(("{:,}".format(p95ms), "shipped design, end to end: p95 latency, ms", V7, V7_ROW + " " + " | ".join(c[1:9])))
    for pct, claim, a, b in [
        (round(100 * (1 - mean / 0.1157)), "shipped design (measured) cost saving vs full pipeline: 1 − %.4f / 0.1157" % mean, "₹%.4f" % mean, "₹0.1157"),
        (round(100 * (1 - p95ms / 49537)), "shipped design (measured) p95 latency saving vs full pipeline: 1 − {:,} / 49,537".format(p95ms), "{:,}".format(p95ms), "49,537"),
    ]:
        DERIVED.append((f"{pct}%", claim, (a, b)))


def find(path, needle):
    p = ROOT / path
    for i, line in enumerate(p.read_text(encoding="utf-8").splitlines(), 1):
        if needle in line:
            return i
    return None


def build():
    v7_extend()
    rows, errors = [], []
    for tok, claim, path, needle in SRC:
        n = find(path, needle)
        if n is None:
            errors.append(f"missing source for {tok}: {path} has no line with {needle!r}")
        rows.append((tok, claim, f"`{path}` line {n}" if n else "MISSING"))
    for tok, claim, (a, b) in DERIVED:
        pct = round(100 * (1 - FRACS[a] / FRACS[b]))
        if f"{pct}%" != tok:
            errors.append(f"derived {tok}: formula gives {pct}%")
        rows.append((tok, claim + f" = {pct}%", "derived from the two sourced values above"))
    out = ["# Numbers and where they come from", "",
           "Generated by `python scripts/numbers.py` and checked by `just presubmit`. Each headline number in the README, the form, the demo script and the PPT outline has a row here with the committed file and line it comes from; a figure with no row is removed from those documents. Dev split unless the row says held-out (held-out run, Easy and Moderate only).", "",
           "| Number | What it is | Source |", "|---|---|---|"]
    out += [f"| {t} | {c} | {s} |" for t, c, s in rows]
    return "\n".join(out) + "\n", errors, {r[0] for r in rows}


def figures(text):
    text = re.sub(r"https?://\S+", "", text)
    return set(re.findall(r"₹\d[\d,]*+(?:\.\d++)?|\d++(?:\.\d++)?%", text))


def doc_text(path):
    t = (ROOT / path).read_text(encoding="utf-8")
    if path.endswith("SNH26_SUBMISSION_FORM.md"):
        t = t.split("## Appendix")[0]
    return t


DOCS = ["crates/app/src/page.js", "README.md", "docs/SNH26_SUBMISSION_FORM.md", "docs/DEMO_SCRIPT.md", "docs/SNH26_PPT_OUTLINE.md"]
# Figures that are not results: the PS's own example, interval ends quoted from a source row, etc.
ALLOW = {'100%', '95%', '₹0'}  # page.js code: an SVG width, the CI level label and a zero default


def main():
    text, errors, toks = build()
    known = {t.lstrip("₹") for t in toks} | toks
    # Tokens like "5.6%" or "₹0.0486" appear in SRC as-written; also accept every figure on a source line.
    for _tok, claim, _path, needle in SRC:
        known |= figures(needle) | figures(claim)
    if "--check" in sys.argv:
        cur = (ROOT / "docs/NUMBERS.md").read_text(encoding="utf-8") if (ROOT / "docs/NUMBERS.md").exists() else ""
        if cur != text:
            errors.append("docs/NUMBERS.md is stale: run python scripts/numbers.py")
        for d in DOCS:
            for f in sorted(figures(doc_text(d)) - known - ALLOW):
                errors.append(f"{d}: figure {f} has no row in docs/NUMBERS.md")
        if errors:
            print("\n".join(errors))
            sys.exit(1)
        print(f"numbers check OK: {len(toks)} rows, {len(DOCS)} documents")
    else:
        (ROOT / "docs/NUMBERS.md").write_text(text, encoding="utf-8")
        if errors:
            print("\n".join(errors))
            sys.exit(1)
        print("wrote docs/NUMBERS.md")


main()
