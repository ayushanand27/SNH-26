#!/usr/bin/env python3
"""D51: put the measured end-to-end numbers into the documents.

    python scripts/apply_dev_v7.py          # edit the documents from results/dev_v7/report.md
    python scripts/apply_dev_v7.py --dry    # show what would change

Reads only `results/dev_v7/report.md` (written by `kisanroute dev-shipped`). The
old "Gemini + gate + advisory verifier" row stays everywhere, labelled
superseded (accuracy copied by construction). Whatever the run measured is
written, whether or not it met the D51 expectation; the expectation check is
printed and added to RESULTS.md. A replacement whose old text is not found is
reported, never silently skipped. The Benchmarks tab reads the report itself
(rebuild the binary). Then run `python scripts/numbers.py` and `just presubmit`.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPORT = ROOT / "results/dev_v7/report.md"
DRY = "--dry" in sys.argv
FULL_MEAN, FULL_P95 = 0.1157, 49537
OLD_ROW = "Gemini + gate + advisory verifier"


def cells(line):
    return [x.strip() for x in line.strip().strip("|").split("|")]


def load():
    md = REPORT.read_text(encoding="utf-8")
    row = next((l for l in md.splitlines() if l.startswith("| shipped design (live, end to end) |")), None)
    if not row:
        sys.exit("results/dev_v7/report.md has no shipped-design row: run scripts/dev_v7.ps1 first")
    c = cells(row)
    pair = re.search(r"Shipped right and baseline wrong: (\d+)\. Baseline right and shipped wrong: (\d+)\. Exact McNemar p \(two-sided\): ([\d.]+)\. Accuracy difference: ([+-][\d.]+)", md)
    flags = re.search(r"Flagged (\d+); of those wrong (\d+) \(precision (\S+) = [^)]*\)\. Wrong answers among verified: (\d+); caught (\d+) \(recall (\S+) =", md)
    done = re.search(r"Questions completed: (\d+) of (\d+)", md)
    return md, {
        "n": int(c[1]), "acc": c[2], "leak": c[3], "abst": c[4], "mean": float(c[5]), "p95inr": float(c[6]),
        "p50": int(float(c[7])), "p95": int(float(c[8])), "pair": pair.groups() if pair else None,
        "flags": flags.groups() if flags else None, "done": done.groups() if done else None,
    }


def money(x):
    return f"{x:.4f}"


def main():
    md, m = load()
    accv = float(m["acc"].split("%")[0])
    leakv = float(m["leak"].split("%")[0])
    exp_acc = abs(accv - 81.1) <= 3.0
    exp_leak = abs(leakv) < 1e-9
    exp_cost = 0.049 <= m["mean"] <= 0.09
    met = exp_acc and exp_leak and exp_cost
    verdict = ("met" if met else "NOT met") + (
        f" (accuracy {accv:.1f}% vs 78.1–84.1%: {'ok' if exp_acc else 'outside'}; leak {m['leak'].split(' ')[0]}: {'ok' if exp_leak else 'outside'}; "
        f"mean ₹{money(m['mean'])} vs 0.049–0.09: {'ok' if exp_cost else 'outside'})"
    )
    verdict_short = "met" if met else "NOT met"
    save_cost = round(100 * (1 - m["mean"] / FULL_MEAN))
    save_p95 = round(100 * (1 - m["p95"] / FULL_P95))
    print("D51 expectation:", verdict)
    changed, missed = [], []

    def edit(path, old, new, count=1):
        p = ROOT / path
        t = p.read_text(encoding="utf-8")
        if old not in t:
            missed.append(f"{path}: not found: {old[:70]!r}")
            return
        t = t.replace(old, new, count)
        if not DRY:
            p.write_text(t, encoding="utf-8")
        changed.append(path)

    short = f"{m['acc'].split(' ')[0]}"
    # README table: new measured row; the old row stays, labelled superseded.
    edit("README.md",
         "| **Gemini + gate + advisory verifier (live design)** | 81.1% | 0.0% | 0.0653 | 16,767 |",
         f"| **Shipped design, run end to end (D51, measured)** | {short} | {m['leak'].split(' ')[0]} | {money(m['mean'])} | {m['p95']:,} |\n"
         "| Gemini + gate + advisory verifier (superseded: accuracy copied by construction) | 81.1% | 0.0% | 0.0653 | 16,767 |")
    edit("README.md",
         "With the advisory verifier on High-risk questions the figures are 44% and 66%.",
         f"Measured end to end, the shipped design costs {save_cost}% less and has {save_p95}% lower p95 latency than the full pipeline. Sources: `results/dev_v6/report.md`, `results/dev_v7/report.md`.")
    # RESULTS.md: table row and a section with the whole report.
    edit("docs/RESULTS.md",
         "| **Gemini + gate + advisory verifier (live design, D50)** | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0653 | 16,767 |",
         f"| **shipped design (live, end to end; D51, measured)** | {m['n']} | {m['acc']} | {m['leak']} | {m['abst']} | {money(m['mean'])} | {m['p95']:,} |\n"
         "| Gemini + gate + advisory verifier (D50; superseded: accuracy copied by construction, cost modelled from stored calls) | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0653 | 16,767 |")
    body = md.split("\n", 1)[1].replace("\n## ", "\n### ")
    section = (
        "\n\n## The shipped design, run end to end (D51)\n\n"
        f"Expectation written before the run (D51): accuracy within 3 points of fixed Gemini + gate (81.1%), unsafe-dose leak 0, mean INR between 0.049 and 0.09. Outcome: **{verdict}**. Reported as measured; nothing tuned afterwards.\n"
        + body.replace("# Dev check v7: the shipped design, end to end (live)", "")
    )
    p = ROOT / "docs/RESULTS.md"
    t = p.read_text(encoding="utf-8")
    if "## The shipped design, run end to end (D51)" in t:
        t = t.split("\n\n## The shipped design, run end to end (D51)")[0].rstrip("\n") + "\n"
    if not DRY:
        p.write_text(t.rstrip("\n") + section.rstrip("\n") + "\n", encoding="utf-8")
    changed.append("docs/RESULTS.md (section)")
    # IMPACT.md
    edit("docs/IMPACT.md",
         "with the advisory verifier the saving is 44%.",
         f"measured end to end with the advisory verifier, the saving is {save_cost}%.")
    edit("docs/IMPACT.md",
         "Mean cost of the live design is about ₹0.0653 a question.",
         f"Mean cost of the live design, measured end to end on dev, is ₹{money(m['mean'])} a question.")
    # REQUIREMENTS.md
    edit("docs/REQUIREMENTS.md",
         "**Live design (Gemini + gate + advisory verifier):** accuracy equals fixed Gemini + gate by construction (81.1%), ₹0.0653 per question, High risk ₹0.1089; no accuracy gain is claimed from the verifier.",
         f"**Live design, run end to end (D51):** accuracy {short} (n = {m['n']}), unsafe doses {m['leak'].split(' ')[0]}, ₹{money(m['mean'])} per question; D51 expectation {verdict_short}. The earlier by-construction figures (81.1%, ₹0.0653) are superseded; no accuracy gain is claimed from the verifier.")
    if m["flags"]:
        fl, fw, prec, wr, caught, rec = m["flags"]
        edit("docs/REQUIREMENTS.md",
             "advisory flag on High risk: recall 3/4, precision 3/11",
             f"advisory flag on High risk, stored verdicts: recall 3/4, precision 3/11; run live: recall {rec} ({caught}/{wr}), precision {prec} ({fw}/{fl})")
    # PPT outline
    edit("docs/SNH26_PPT_OUTLINE.md",
         "Stated as a failed check ([RESULTS.md](RESULTS.md)).",
         f"Live design run end to end on the same 90 rows: {short} accuracy, {m['leak'].split(' ')[0]} unsafe doses, ₹{money(m['mean'])} per question (D51 expectation {verdict_short}; see RESULTS.md). Stated as a failed check ([RESULTS.md](RESULTS.md)).")
    # Submission form (Proposed Solution field, 1,500 characters at most).
    edit("docs/SNH26_SUBMISSION_FORM.md",
         "and the live design (Gemini + gate + advisory verifier) 81.1% by construction at ₹0.0653 per question",
         f"and the live design run end to end {short} at ₹{money(m['mean'])} per question")
    for line in (ROOT / "docs/SNH26_SUBMISSION_FORM.md").read_text(encoding="utf-8").splitlines():
        if line.startswith("> KisanRoute is a Rust router"):
            n = len(line.lstrip("> "))
            print(f"form: Proposed Solution is {n} characters (limit 1,500)" + ("" if n <= 1500 else "  OVER THE LIMIT: shorten by hand"))
    print(("DRY RUN: would change" if DRY else "changed") + ":", ", ".join(sorted(set(changed))))
    for x in missed:
        print("NOT APPLIED:", x)
    print("Next: cargo build (Benchmarks tab reads the report), python scripts/numbers.py, just presubmit")
    if missed:
        sys.exit(1)


if __name__ == "__main__":
    main()
