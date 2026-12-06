#!/usr/bin/env python3
"""Apply the second-pass MUP comparison in docs/DOSE_EVIDENCE.md to data/dose_table.csv.

Run only after the test_v4 runs finish (the gate must not change mid-experiment).
  python scripts/apply_dose_verification.py          # dry run, prints the changes
  python scripts/apply_dose_verification.py --write  # edits the CSV in place

Rows that match the MUP exactly get checked=yes. Three rows get their waiting days
corrected to the MUP value first (lambda-cyhalothrin cotton 21 d, dimethoate cotton
24 d, spinosad cotton 10 d) and stay unchecked until a person confirms them.
Chlorpyrifos rows stay unchecked (the MUP gives no waiting period).
"""
import csv, io, sys

PATH = "data/dose_table.csv"
# (chemical, formulation, crop, first word of pest) -> source page
MATCH = {
    ("thiamethoxam", "25% WG", "cotton", None): 52,
    ("thiamethoxam", "25% WG", "okra", None): 52,
    ("lambda-cyhalothrin", "5% EC", "brinjal", None): 39,
    ("emamectin benzoate", "5% SG", "okra", None): 25,
    ("emamectin benzoate", "5% SG", "brinjal", None): 25,
    ("emamectin benzoate", "5% SG", "cabbage", None): 25,
    ("fipronil", "5% SC", "chilli", None): 29,
    ("fipronil", "5% SC", "cabbage", None): 29,
    ("fipronil", "5% SC", "cotton", None): 30,
    ("chlorantraniliprole", "18.5% SC", "cotton", None): 12,
    ("chlorantraniliprole", "18.5% SC", "sugarcane", None): 12,
    ("acetamiprid", "20% SP", "chilli", None): 3,
    ("acetamiprid", "20% SP", "okra", None): 3,
    ("acetamiprid", "20% SP", "cotton", "whitefly"): 3,
}
# rows whose waiting days must first be corrected: key -> (waiting days, page)
FIX = {
    ("lambda-cyhalothrin", "5% EC", "cotton"): ("21", 38),
    ("dimethoate", "30% EC", "cotton"): ("24", 24),
    ("spinosad", "45% SC", "cotton"): ("10", 47),
}

def main(write):
    lines = open(PATH, encoding="utf-8", newline="").read().split("\n")
    out, changes = [], []
    header = None
    for line in lines:
        if line.startswith("#") or not line.strip():
            out.append(line); continue
        row = next(csv.reader([line.rstrip("\r")]))
        if header is None:
            header = row; out.append(line); continue
        d = dict(zip(header, row))
        key3 = (d["chemical"], d["formulation"], d["crop"])
        if d["checked"] != "yes":
            for (c, f, cr, pest), page in MATCH.items():
                if key3 == (c, f, cr) and (pest is None or d["pest"].startswith(pest)):
                    d["checked"], d["source_page"] = "yes", f"MUP 30.09.2026 p{page}"
                    changes.append(f"verify  {key3} {d['pest'][:30]}")
            if key3 in FIX:
                days, page = FIX[key3]
                d["waiting_days"], d["source_page"] = days, f"MUP 30.09.2026 p{page}"
                changes.append(f"fix wait {key3} -> {days} d (stays checked=no)")
        buf = io.StringIO(); csv.writer(buf, lineterminator="").writerow([d[h] for h in header])
        out.append(buf.getvalue())
    print("\n".join(changes)); print(len(changes), "changes")
    if write:
        open(PATH, "w", encoding="utf-8", newline="").write("\n".join(out))

main("--write" in sys.argv)
