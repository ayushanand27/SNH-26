#!/usr/bin/env python3
"""I3: write docs/DOSE_REVIEW_SHEET.csv, the 40 checked rows of data/dose_table.csv for a re-check.

Read-only on the table. `date_checked` is the window the table's own header gives; per-row dates were not
recorded. The last three columns are empty on purpose. A re-check by the project owner is not an
independent second reviewer and is labelled that way in DOSE_EVIDENCE.md and LIMITATIONS.md.
"""
import csv, io
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
src = [l for l in (ROOT / "data/dose_table.csv").read_text(encoding="utf-8").splitlines() if not l.startswith("#")]
rows = [r for r in csv.DictReader(io.StringIO("\n".join(src))) if r["checked"].strip().lower() == "yes"]
cols = ["chemical", "crop", "pest", "formulation", "dose", "unit", "source_page", "date_checked", "checked_by", "recheck_by", "recheck_date", "recheck_result"]
with open(ROOT / "docs/DOSE_REVIEW_SHEET.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.writer(f); w.writerow(cols)
    for r in rows:
        dose = r["dose_min"] if r["dose_min"] == r["dose_max"] else f'{r["dose_min"]}-{r["dose_max"]}'
        w.writerow([r["chemical"], r["crop"], r["pest"], r["formulation"], dose, r["dose_unit"], r["source_page"],
                    "3-6 Dec 2026 (table header; per-row date not recorded)", "project owner (not independent)", "", "", ""])
print(len(rows), "rows")
