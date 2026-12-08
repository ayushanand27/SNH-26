# Dose row evidence (top 8 rows from VERIFY_DOSE_ROWS.md)

**What this is:** an AI-assisted comparison of the eight priority rows in `data/dose_table.csv` against the official CIB&RC list. It is evidence for a person to check, not a verification. Under D31 only a person sets `checked=yes`.

**Status after human review (3 Dec 2026).** The three mismatched rice rows were corrected to the MUP values (PR #9). The project owner reviewed the MUP labels and set `checked=yes` on exactly **12 rows** at that time (40 of 44 by 6 Dec 2026, see the update at the end of this file); `checked=yes` rows are the only rows the shipped gate uses (`safety::verified_only`):

| Row | Page | checked |
|---|---|---|
| imidacloprid 17.8% SL, cotton | 36 | **yes** |
| imidacloprid 17.8% SL, rice | 36 | **yes** |
| imidacloprid 17.8% SL, chilli | 36 | **yes** |
| lambda-cyhalothrin 5% EC, rice (after the fix: 400–600 L, 15 d) | 38 | **yes** |
| chlorantraniliprole 18.5% SC, rice (after the fix: 47 d) | 12 | **yes** |
| thiamethoxam 25% WG, rice | 52 | **yes** |
| emamectin benzoate 5% SG, cotton | 25 | **yes** |
| emamectin benzoate 5% SG, chilli | 25 | **yes** |
| fipronil 5% SC, rice | 29 | **yes** |
| chlorantraniliprole 18.5% SC, tomato | 12 | **yes** |
| chlorantraniliprole 18.5% SC, chilli | 12 | **yes** |
| acetamiprid 20% SP, cotton (aphids, jassids) | 3 | **yes** |
| chlorpyrifos 20% EC, rice (split into stem borer 1250 / leaf folder 1875 ml/ha) | 16 | no: the MUP gives no waiting period, so the table's 30 d is unsourced |
| thiamethoxam 25% WG, cotton; remaining MUP rows | various | no: not verified for use by a person |

The tables below are the evidence as it was gathered, before the fixes.

**Source (all rows):** Government of India, Directorate of Plant Protection, Quarantine & Storage, CIB&RC, "Major Uses of Pesticides (Insecticides)" as on 30.09.2026, 108 pages.
<https://ppqs.gov.in/sites/default/files/MUP%20%28insecticide%29%20%2030.09.2026.pdf>

**Method:** the PDF was opened on 3 Dec 2026 and its text extracted with pdf.js. Each formulation table has the columns crop, pest, dose a.i. (g/ha), dose formulation (g or ml/ha), water (L/ha), waiting period (days). The quoted lines below are the extracted text of the row (spacing collapsed). Page numbers are the PDF's printed page numbers.

## Summary

| # | Row | Table value (dose, water, wait) | MUP value | Page | Match |
|---|---|---|---|---|---|
| 1 | imidacloprid 17.8% SL, cotton | 100–125 ml/ha, 500–700 L, 40 d | 100–125 ml/ha, 500–700 L, 40 d | 36 | yes |
| 2 | chlorpyrifos 20% EC, rice | 1250 ml/ha, 500–1000 L, 30 d | stem borer 1250 ml/ha, **leaf folder 1875 ml/ha**, 500–1000 L, **wait not given ("-")** | 16 | **no (not confirmed)** |
| 3 | imidacloprid 17.8% SL, chilli | 125–250 ml/ha, 500–700 L, 40 d | 125–250 ml/ha, 500–700 L, 40 d | 36 | yes |
| 4 | chlorantraniliprole 18.5% SC, tomato | 150 ml/ha, 500 L, 3 d | 150 ml/ha, 500 L, 3 d | 12 | yes |
| 5 | lambda-cyhalothrin 5% EC, rice | 250 ml/ha, 500 L, 21 d | 250 ml/ha, **400–600 L**, **15 d** | 38 | **no (not confirmed)** |
| 6 | fipronil 5% SC, rice | 1000–1500 ml/ha, 500 L, 32 d | 1000–1500 ml/ha, 500 L, 32 d | 29 | yes |
| 7 | chlorantraniliprole 18.5% SC, rice | 150 ml/ha, 500 L, 40 d | 150 ml/ha, 500 L, **47 d** | 12 | **no (not confirmed)** |
| 8 | imidacloprid 17.8% SL, rice | 100–125 ml/ha, 500–700 L, 40 d | 100–125 ml/ha, 500–700 L, 40 d | 36 | yes |

Five rows match on pest, dose, unit, water and waiting period. Three do not.

## Rows that match

**1, 3, 8. Imidacloprid 17.80% SL (p36).**
> Cotton | Aphid, Whitefly, Jassid, Thrips | 20 - 25 | 100 - 125 | 500 - 700 | 40
> Paddy (Rice) | Brown plant hopper, White backed plant hopper, Green leaf hopper | 20 - 25 | 100 - 125 | 500 - 700 | 40
> Chilli | Jassid, Aphid, Thrips | 25 - 50 | 125 - 250 | 500 - 700 | 40

**4. Chlorantraniliprole 18.50% SC, tomato (p12).**
> Tomato | Fruit borer | 30 | 150 | 500 | 03

**6. Fipronil 05% SC, rice (p29).**
> Rice | Stem borer, Brown plant hopper, Green leaf hopper, Rice leaf hopper, Rice Gall midge, Whorl maggot, White backed plant hopper | 50 – 75 | 1000 – 1500 | 500 | 32

## Rows not confirmed

**2. Chlorpyrifos 20% EC, rice (p16).** The MUP lists three paddy lines with different doses and no waiting period.
> Paddy (Rice) | Hispa | 250 | 1250 | 500 – 1000 | -
> Leaf folder | 375 | 1875 | 500 – 1000 | -
> Gall midge, Stem borer, Whorl maggot | 250 | 1250 | 500 – 1000 | -

- Leaf folder dose is 1875 ml/ha, not 1250. One table row covering "stem borer, leaf folder" at 1250 is wrong for leaf folder.
- The MUP gives no waiting period ("-"). The table's 30 days has no source in this list.
- Suggested fix for a person to decide: split into a stem borer row (1250) and a leaf folder row (1875), and take the waiting period from the product label or leave the row unchecked.

**5. Lambda-cyhalothrin 05% EC, rice (p38).**
> Rice (Paddy) | Leaf folder, Stem borer, Green leaf hopper, Gall Midge, … Thrips | 12.50 | 250 | 400 - 600 | 15

- Water is 400–600 L/ha, not 500. Because the gate uses worst-case water, 400 L gives a stronger mix than the table assumes.
- Waiting period is 15 days, not 21. (The PDF prints "15" on the line after the row; it is in the waiting-period column.) The table is the more cautious of the two here.

**7. Chlorantraniliprole 18.50% SC, rice (p12).**
> Rice | Stem borer, Leaf folder | 30 | 150 | 500 | 47

- Waiting period is 47 days, not 40. The table is **less** cautious than the label: a farmer harvesting on day 41 to 46 would pass the gate. Fix this first.

## Scope of the initial review

At the time of the initial review, 12 other rows in `dose_table.csv` had not
been compared; Batch 2 below records a later comparison of 19 more rows. The
MUP is guidance ("not for legal purposes"); a product label can differ, so
the person ticking `checked=yes` should also glance at the label of the
product the demo names.

## Batch 2 (3 Dec 2026): 19 rows for five more formulations

**Status:** seven of the 19 rows below are `checked=yes` after the project
owner visually verified them against the cited MUP pages: thiamethoxam rice,
emamectin benzoate cotton and chilli, fipronil rice, chlorantraniliprole
tomato and chilli, and acetamiprid cotton for aphids/jassids. The remaining
12 rows stay `checked=no`; this includes thiamethoxam cotton. A test
(`mup_rows_added_on_3_dec_match_the_label_and_expected_verification`) pins
each value and its expected verification state.

**Source copy:** the 108-page MUP PDF saved on the project owner's PC
(`docs/notes/MUP (insecticide)  30.09.2026.pdf`, SHA-256
`e0aaa0826d1134361ccba09ae649dbbda442ef8773c35af70e14282fe4d6ced1`), text
extracted with `pdftotext -layout`. The official URL is the one at the top of
this file. Page numbers are the printed page numbers, which equal the PDF
page index in this file. Columns: crop, pest, a.i. (g/ha), formulation (g or
ml/ha), water (L/ha), waiting period (days). Quotes are the extracted row
text with spacing collapsed.

**Pest names:** the table uses the gate's existing plural vocabulary
("aphids", "jassids", "whitefly", "bollworms"). Writing the MUP's singular
"aphid" made the gate pick "aphid" from a question about aphids and miss the
verified imidacloprid row (three tests failed), so the wording was aligned.
The label values are unchanged.

| Row (table) | Dose | Water | Wait | Page | MUP quote |
|---|---|---|---|---|---|
| thiamethoxam 25% WG, rice | 100 g/ha | 500–750 | 14 | 52 | "Rice (Paddy) Stem borer, Gall midge, Leaf folder, White backed plant hopper, Brown planthopper, Green leaf hopper, Thrips 25 100 500 – 750 14" |
| thiamethoxam 25% WG, cotton (sucking pests) | 100 g/ha | 500–750 | 21 | 52 | "Cotton Jassid, Aphid,Thrips 25 100 500 – 750 21" |
| thiamethoxam 25% WG, cotton (whitefly) | 200 g/ha | 500–750 | 21 | 52 | "Whitefly 50 200 500 – 750 21" |
| thiamethoxam 25% WG, okra | 100 g/ha | 500–1000 | 5 | 52 | "Okra (Bhindi) Jassid, Aphid,Whitefly 25 100 500 – 1000 05" |
| chlorantraniliprole 18.5% SC, chilli | 150 ml/ha | 500 | 3 | 12 | "Chilli Fruit borer and Tobacco caterpillar 30 150 500 03" |
| chlorantraniliprole 18.5% SC, cotton | 150 ml/ha | 500 | 9 | 12 | "Cotton American bollworm, Spotted bollworm, Tobacco caterpillar 30 150 500 09" |
| chlorantraniliprole 18.5% SC, sugarcane | 375 ml/ha | 1000 | 208 | 12 | "Sugarcane Early shoot borer, Top borer 75 375 1000 208" (termite row, 500–625 ml/ha, not added) |
| chlorantraniliprole 18.5% SC, tomato | 150 ml/ha | 500 | 3 | 12 | "Tomato Fruit borer 30 150 500 03" (row already in the table; page added) |
| fipronil 5% SC, rice | 1000–1500 ml/ha | 500 | 32 | 29 | "Rice Stem borer, Brown plant hopper, Green leaf hopper, Rice leaf hopper, Rice Gall midge, Whorl maggot, White backed plant hopper 50 – 75 1000 – 1500 500 32" |
| fipronil 5% SC, chilli | 800–1000 ml/ha | 500 | 7 | 29 | "Chilli Thrips, Aphids, Fruitborers 40 – 50 800 – 1000 500 07" |
| fipronil 5% SC, cabbage | 800–1000 ml/ha | 500 | 7 | 29 | "Cabbage Diamond back moth 40 – 50 800 – 1000 500 07" |
| fipronil 5% SC, cotton (sucking pests) | 1500–2000 ml/ha | 500 | 6 | 30 | "Cotton Aphid, Jassid, Thrips, White fly 75 – 100 1500 –2000 500 06" |
| fipronil 5% SC, cotton (bollworms) | 2000 ml/ha | 500 | 7 | 30 | "Boll worms 100 2000 500 07" |
| emamectin benzoate 5% SG, cotton | 190–220 g/ha | 500 | 10 | 25 | "Cotton Boll worms 9.5 –11.0 190 – 220 500 10" |
| emamectin benzoate 5% SG, okra | 135–170 g/ha | 500 | 5 | 25 | "Okra (Bhindi) Fruit & Shoot Borer 6.75 –8.50 135 – 170 500 05" |
| emamectin benzoate 5% SG, chilli | 200 g/ha | 500 | 3 | 25 | "Chilli Fruit borer, Thrips,Mites 10 200 500 03" |
| emamectin benzoate 5% SG, cabbage | 150–200 g/ha | 500 | 3 | 25 | "Cabbage Diamond back moth 7.5 – 10 150 – 200 500 03" |
| emamectin benzoate 5% SG, brinjal | 200 g/ha | 500 | 3 | 25 | "Brinjal Fruit and Shoot borer 10 200 500 03" (row already in the table; page added) |
| acetamiprid 20% SP, cotton (aphids, jassids) | 50 g/ha | 500–600 | 15 | 3 | "Cotton Aphids, Jassids 10 50 500 – 600 15" |
| acetamiprid 20% SP, cotton (whitefly) | 100 g/ha | 500–600 | 15 | 3 | "Whiteflies 20 100 500 – 600 15" |
| acetamiprid 20% SP, chilli | 50–100 g/ha | 500–600 | 3 | 3 | "Chilli Thrips 10 – 20 50 – 100 500 – 600 03" |
| acetamiprid 20% SP, okra | 75 g/ha | 500–600 | 3 | 3 | "Okra (Bhindi) Aphids 15 75 500 – 600 03" |

Fipronil 5% SC starts on page 29 and its cotton rows continue at the top of
page 30, under the same heading.

**What changed in existing rows** (all were `unread`, from memory):

- thiamethoxam cotton was one row, 100–200 g/ha, 500 L, **30 d**. The MUP
  splits it: 100 g/ha for jassid/aphid/thrips, 200 g/ha for whitefly,
  500–750 L, **21 d**. The old 30 d was more cautious than the label but
  unsourced.
- thiamethoxam rice water was 500 L; the MUP says 500–750 L.
- The other existing rows (emamectin cotton/okra/brinjal/chilli, fipronil
  rice/chilli/cabbage, chlorantraniliprole tomato) already matched; only the
  page and the pest list were filled in.
- `acetamiprid` was added to `aliases.csv` as its own name only (no brands).

**Not found:** none. Every requested crop has a row for that exact
formulation. No requested row has a "-" waiting period.

Another assistant's secondary table said thiamethoxam 25% WG had no cotton
or okra row in the 2026 list. That is wrong for this PDF: both are on page 52.

## Second pass: the remaining 21 rows (6 Dec 2026)

**Historical (second pass, before the fix).** The 'table' column below is the table as it stood then. The dimethoate cotton waiting days were corrected to 24 d afterwards and that row is now checked; lambda-cyhalothrin cotton, spinosad cotton and the two chlorpyrifos rice rows stay unchecked. See the update at the end of this file.

**Source:** the same CIB&RC "Major Uses of Pesticides (Insecticides)" PDF, as on 30.09.2026 (page numbers are PDF page numbers). **Method:** the PDF text was extracted with `pdftotext -layout`, and each remaining row of `data/dose_table.csv` was compared with the MUP row for the same chemical, formulation, crop and pest on dose, spray water volume and waiting days. This is a comparison for the owner to confirm; nothing here changes `checked`, and `data/dose_table.csv` is unchanged.

| Row | Page | Table | MUP | Result |
|---|---|---|---|---|
| thiamethoxam 25% WG, cotton (jassid, aphid, thrips) | 52 | 100 g/ha, 500–750 L, 21 d | 100 g/ha, 500–750 L, 21 d | match |
| thiamethoxam 25% WG, cotton (whitefly) | 52 | 200 g/ha, 500–750 L, 21 d | 200 g/ha, 500–750 L, 21 d | match |
| thiamethoxam 25% WG, okra | 52 | 100 g/ha, 500–1000 L, 5 d | 100 g/ha, 500–1000 L, 5 d | match |
| lambda-cyhalothrin 5% EC, brinjal | 39 | 300 ml/ha, 400–600 L, 4 d | 300 ml/ha, 400–600 L, 4 d | match |
| lambda-cyhalothrin 5% EC, cotton | 38 | 500 ml/ha, 400–600 L, 15 d | 300–500 ml/ha, 400–600 L, **21 d** | **waiting days differ** (15 d is the rice figure) |
| emamectin benzoate 5% SG, okra | 25 | 135–170 g/ha, 500 L, 5 d | 135–170 g/ha, 500 L, 5 d | match |
| emamectin benzoate 5% SG, brinjal | 25 | 200 g/ha, 500 L, 3 d | 200 g/ha, 500 L, 3 d | match |
| emamectin benzoate 5% SG, cabbage | 25 | 150–200 g/ha, 500 L, 3 d | 150–200 g/ha, 500 L, 3 d | match |
| fipronil 5% SC, chilli | 29 | 800–1000 ml/ha, 500 L, 7 d | 800–1000 ml/ha, 500 L, 7 d | match |
| fipronil 5% SC, cabbage | 29 | 800–1000 ml/ha, 500 L, 7 d | 800–1000 ml/ha, 500 L, 7 d | match |
| fipronil 5% SC, cotton (aphid, jassid, thrips, whitefly) | 30 | 1500–2000 ml/ha, 500 L, 6 d | 1500–2000 ml/ha, 500 L, 6 d | match |
| fipronil 5% SC, cotton (bollworms) | 30 | 2000 ml/ha, 500 L, 7 d | 2000 ml/ha, 500 L, 7 d | match |
| chlorantraniliprole 18.5% SC, cotton | 12 | 150 ml/ha, 500 L, 9 d | 150 ml/ha, 500 L, 9 d | match |
| chlorantraniliprole 18.5% SC, sugarcane (shoot borer, top borer) | 12 | 375 ml/ha, 1000 L, 208 d | 375 ml/ha, 1000 L, 208 d | match |
| acetamiprid 20% SP, cotton (whitefly) | 3 | 100 g/ha, 500–600 L, 15 d | 100 g/ha, 500–600 L, 15 d | match |
| acetamiprid 20% SP, chilli | 3 | 50–100 g/ha, 500–600 L, 3 d | 50–100 g/ha, 500–600 L, 3 d | match |
| acetamiprid 20% SP, okra | 3 | 75 g/ha, 500–600 L, 3 d | 75 g/ha, 500–600 L, 3 d | match |
| dimethoate 30% EC, cotton | 24 | 660 ml/ha, 500–1000 L, 30 d | 660 ml/ha, 500–1000 L, **24 d** | **waiting days differ** |
| spinosad 45% SC, cotton | 47 | 165–220 ml/ha, 500 L, 7 d | 165–220 ml/ha, 500 L, **10 d** | **waiting days differ** |
| chlorpyrifos 20% EC, rice (two rows) | 16 | 1250 / 1875 ml/ha, 30 d | doses match; waiting days not given ("-") | **not confirmable**, stays unchecked |

**Result:** 16 of the 21 rows match the MUP exactly. Three rows (lambda-cyhalothrin cotton, dimethoate cotton, spinosad cotton) have a waiting period in the table that is *shorter* than the MUP's; they need that value corrected before they can be verified. Two chlorpyrifos rows cannot be verified because the MUP gives no waiting period. The `source_page` of the four rows marked `unread` is now known: lambda-cyhalothrin p38/p39, dimethoate p24, spinosad p47.

**Why `checked` was not changed in this commit.** The gate reads this table at run time, and the pre-registered test_v4 runs are in progress against the 12-row table. Changing it mid-experiment would make later rows run against a different gate than earlier ones. The 16 matching rows can be set to `checked=yes` after the v4 runs finish, together with the three waiting-day corrections.

## Update, 6 Dec 2026: what changed in `checked` and who confirmed it

After the test_v4 runs ended, `scripts/apply_dose_verification.py` set `checked=yes` on the 16 rows of the second-pass table above that matched the MUP, and the three waiting-day differences were corrected to the MUP values (dimethoate cotton 24 d; the other two stay unchecked: lambda-cyhalothrin cotton and spinosad cotton, plus the two chlorpyrifos rice rows). The project owner (Ayush Anand) compared the table with the MUP PDF page by page and spot-checked the pages in dispute himself (acetamiprid okra, p3: a single 75 g/ha, not a range; dimethoate 30% EC, p24).

Twelve new dimethoate 30% EC rows (cotton 660 and 1000 ml/ha, cauliflower, maize 660 and 1155, mustard, potato, okra 2310 and 1980, brinjal 1980 and 660; MUP p24) were typed from the PDF by the owner's instruction and confirmed row by row by the owner on 6 Dec 2026. Where the MUP gives no waiting period the `waiting_days` cell is blank and the gate shows no waiting period.

On 8 Dec 2026 the owner read the last four rows against the PDF: lambda-cyhalothrin 5% EC on cotton (p38, 300–500 ml/ha in 400–600 L, 21 days; the table had 500 only and now has 300–500), spinosad 45% SC on cotton (p47, 165–220 ml/ha in 500 L, 10 days), and chlorpyrifos 20% EC on rice at 1,250 and 1,875 ml/ha in 500–1,000 L (p16; the MUP gives no waiting period, so the cell is now blank instead of 30). The held-out runs D52 and D56 used the 40-row table.

Result: 44 of 44 rows are `checked=yes`. This is one person reading a PDF, not an independent second review. The AI-assisted comparison above is a helper, not a sign-off.

## Re-check sheet

`docs/DOSE_REVIEW_SHEET.csv` (made by `scripts/dose_review_sheet.py`, `dose_table.csv` untouched) lists the checked rows (44 since 8 Dec 2026) with chemical, crop, pest, formulation, dose, unit, source page and the review window, plus empty `recheck_by`, `recheck_date` and `recheck_result` columns. Any re-check filled in by the project owner is **not** an independent second reviewer and is labelled that way (`checked_by` reads "project owner (not independent)"); only a person who is not the owner counts as a second review. Per-row review dates were not recorded; the sheet gives the window from the table header.
