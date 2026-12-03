# Dose row evidence (top 8 rows from VERIFY_DOSE_ROWS.md)

**What this is:** an AI-assisted comparison of the eight priority rows in `data/dose_table.csv` against the official CIB&RC list. It is evidence for a person to check, not a verification. Under D31 only a person sets `checked=yes`.

**Status after human review (3 Dec 2026).** The three mismatched rice rows were corrected to the MUP values (PR #9). The project owner then reviewed this evidence and set `checked=yes` on exactly **5 rows**, which are the only rows the shipped gate uses (`safety::verified_only`):

| Row | Page | checked |
|---|---|---|
| imidacloprid 17.8% SL, cotton | 36 | **yes** |
| imidacloprid 17.8% SL, rice | 36 | **yes** |
| imidacloprid 17.8% SL, chilli | 36 | **yes** |
| lambda-cyhalothrin 5% EC, rice (after the fix: 400–600 L, 15 d) | 38 | **yes** |
| chlorantraniliprole 18.5% SC, rice (after the fix: 47 d) | 12 | **yes** |
| chlorpyrifos 20% EC, rice (split into stem borer 1250 / leaf folder 1875 ml/ha) | 16 | no: the MUP gives no waiting period, so the table's 30 d is unsourced |
| chlorantraniliprole 18.5% SC, tomato; fipronil 5% SC, rice | 12, 29 | no: they match the MUP but have not been ticked by a person |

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

## Not covered

The other 12 rows in `dose_table.csv` were not compared. The MUP is guidance ("not for legal purposes"); a product label can differ, so the person ticking `checked=yes` should also glance at the label of the product the demo names.
