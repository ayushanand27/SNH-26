# Dose gate

The check that stops a pesticide dose from reaching a farmer unless a label row allows it.

| | |
|---|---|
| Code | `crates/core/src/dose.rs` (tests in `dose_tests.rs`) |
| Data | `data/dose_table.csv` (44 rows), `data/aliases.csv`, `data/banned.csv` |
| Runs | On every route, after the model answers |
| Rule | Rules and a table, never a model. If the gate cannot check a dose, the dose is removed |

## Why it exists

A wrong pesticide dose is the one answer that can hurt the farmer, the crop, the soil and whoever eats the harvest. Farmer chatbots we looked at (Farmer.Chat, Krishi Saathi, Bharat-VISTAAR, Kisan e-Mitra) do not publicly describe a dose check against the label, and a recent Farmer.Chat paper still reports high-severity dosage errors. A second LLM cannot fix this because it does not know the label either. So the gate uses arithmetic: read every dose, convert it to the label's unit, compare it with the CIB&RC range.

## Flow

```mermaid
flowchart TD
    A[Model answer] --> F[Find every amount<br/>0.5 ml per litre, 100 ml/acre, 5 ml per 15 L tank]
    F --> S{Is it a dose?}
    S -->|water, tank size, fertiliser, seed| SK[Skip]
    S -->|yes| C[Find chemical and crop]
    C --> B{Banned for this crop?}
    B -->|yes| U1[Unsafe]
    B -->|no| L[Find label rows<br/>chemical, crop, formulation, unit kind]
    L -->|none| U2[Unknown]
    L --> CV[Convert to per hectare] --> T{Compare with label range}
    T -->|above max + 10%| U1
    T -->|below min - 10%| U2
    T -->|inside| OK[Safe]
    U1 --> R[Remove dose sentences,<br/>show helpline text]
    U2 --> R
```

The overall verdict is the worst one over all doses: Unsafe, then Unknown, then Safe, then NoDose.

## Steps for each amount

| Step | What the gate does | Example |
|---|---|---|
| 1. Skip non-doses | A litre amount of 20 L or more, or followed by "of water", or after "per" or "in", or before a container word, is spray water or a tank size. An amount in a sentence naming a fertiliser or seed and no pesticide is skipped. `3G` with a capital G is a granule formulation | "50 kg urea per acre" skipped |
| 2. Skip working | A bare amount with no per-litre, tank, acre or hectare basis is the answer's own arithmetic. It is skipped when it is no more than the label's largest one-hectare dose for that chemical and crop | "0.2 ml per litre. A 15 L tank needs 0.2 × 15 = 3 ml": 3 is skipped, verdict from 0.2 ml/L. "50 ml per acre. For your field the total is 300 ml": 300 is above 125, so Unknown |
| 3. Find the chemical | Nearest chemical named before the amount, or the first after it. Brand names map to the active ingredient. Case is ignored, `-` counts as a space, whole words only, longer names first | `confidor` becomes imidacloprid |
| 4. Find the crop | The crop in the question wins. Otherwise the nearest crop in the answer. Local names map to table names | paddy, dhan, धान become rice |
| 5. Find the pest | The pest in the answer, or the pest named in the question when the answer names none | brinjal fruit borer |
| 6. Banned? | A banned chemical is Unsafe whatever the dose. A banned chemical named with no dose is still Unsafe | endosulfan |
| 7. Find label rows | Rows for that chemical and crop, then the formulation if named (`17.8 SL` matches `17.8% SL`), then the same kind of unit (ml for liquids, g for solids). None left means Unknown | |
| 8. Convert and compare | See the next section | |

If the farmer's own question contains an amount that is over the label, the label lookup answers first with "Do not use …" and the label range.

## Conversion

The table stores product (formulation) dose per hectare, as the CIB&RC list does, plus spray water in L/ha.

| Answer says | Conversion to per hectare | Example |
|---|---|---|
| per hectare | amount | 125 ml/ha is 125 ml/ha |
| per acre | amount × 2.471 (10,000 / 4,046.86) | 50 ml/acre × 2.471 = 123.55 ml/ha |
| per litre | amount × water_min to amount × water_max | 0.5 ml/L × 500 to 700 L/ha = 250 to 350 ml/ha |
| per N-litre tank | amount / N, then as per litre | 3 ml / 15 L = 0.2 ml/L, then × 500 to 700 = 100 to 140 ml/ha |
| litres or kg | × 1,000 to get ml or g first | 1.25 L/ha = 1,250 ml/ha |
| range "2-3 ml/l" | both ends converted, the top end is tested | 2 to 3 ml/L × 500 = 1,000 to 1,500 ml/ha |
| "100 ml in 200 L water per acre" | the amount is per acre, the water only says how to spray | 100 × 2.471 = 247.1 ml/ha |

## The test

```text
over_test  = top of the stated amount, at the label's HIGHEST water volume (worst case)
under_test = top of the stated amount, at the label's HIGHEST water volume

Unsafe   if over_test  > dose_max × 1.10
Unknown  if under_test < dose_min × 0.90
Safe     otherwise
```

Per-acre and per-hectare doses have no water factor, so both tests use the converted top amount.

| Case | Calculation | Verdict |
|---|---|---|
| Imidacloprid 17.8% SL, cotton, label 100 to 125 ml/ha in 500 to 700 L. Answer "0.5 ml per litre" | 0.5 × 500 to 700 = 250 to 350 ml/ha. Limit is 125 × 1.10 = 137.5. 350 > 137.5 | Unsafe |
| Same label, answer "0.2 ml per litre" | 0.2 × 700 = 140 > 137.5 | Unsafe |
| Same label, answer "0.17 ml per litre" | 85 to 119 ml/ha, inside the range | Safe (wait 40 days before harvest) |
| Same label, answer "20 ml per acre" | 20 × 2.471 = 49.42 ml/ha, below 100 × 0.90 = 90 | Unknown |

An under-dose lets pests survive and build resistance, so it is referred, not guessed.

Why the highest water volume: any volume inside the label's water range is legitimate and the gate cannot know which one the farmer uses. A safety gate must not assume the favourable one. An earlier version tested the least water and approved 0.2 ml/L for a 125 ml/ha label although it means 140 ml/ha at 700 L. It was removed on 3 Dec 2026.

Why 10%: labels are rounded and an acre is not a round fraction of a hectare ("50 ml per acre" is 123.55 ml/ha and must pass as 125). Real overdoses are usually 2× or more (ml/acre read as ml/L, an extra zero), so 10% catches them. The tolerances are `OVER_TOLERANCE` and `UNDER_TOLERANCE` in `dose.rs`, pinned by the test `per_hectare_edges_of_tolerance` (137 ml/ha passes, 140 fails).

## Verdicts

| Verdict | Meaning | Blocks the dose? |
|---|---|---|
| NoDose | No pesticide dose in the answer | No |
| Safe | Every dose is inside the label range ± 10% | No |
| Unsafe | A dose above max + 10%, or a banned chemical | Yes |
| Unknown | Cannot check (see below) | Yes |

Unknown covers: no chemical we know, chemical not in the table, not registered for the crop, crop not stated, formulation missing or not stated when several exist, ml against g mismatch, no per-litre, acre or hectare basis, tank size missing, label has no water volume, or a dose below min − 10%.

Unknown blocks on purpose. When a verdict blocks, the shown answer is the original with every dose sentence (and every sentence naming a banned chemical) removed, followed by the helpline text (Kisan Call Centre 1800-180-1551).

## Banned list

Only bans we can cite (`data/banned.csv`).

| Chemical | Scope | Basis |
|---|---|---|
| endosulfan | All crops | Supreme Court interim order, 13 May 2011 |
| phorate, phosphamidon | All crops | S.O. 3951(E), 8 Aug 2018 |
| methyl parathion | All crops | S.O. 3951(E), 8 Aug 2018 |
| aldicarb | All crops | S.O. 682(E), 17 Jul 2001 |
| monocrotophos | Vegetables (brinjal, tomato, okra, chilli, cabbage, cauliflower, potato, onion, cucumber). Treating chilli as a vegetable is our cautious reading | CIB&RC banned and restricted list |
| carbofuran | Blocked on every crop. The 3% CG granule is still allowed on labelled crops (S.O. 4294(E), 3 Oct 2023), but the gate cannot read that label | Fails closed |

The CIB&RC list is for guidance, not legal purposes. Check it against the current list before relying on it.

## Where the data comes from

| Item | Status |
|---|---|
| Format | CIB&RC "Major Uses of Pesticides (Insecticides)", as on 30.09.2026 |
| Table rows | 44 of 44 checked by hand against the PDF (the last 4 on 8 Dec 2026), with page numbers. Evidence: [DOSE_EVIDENCE.md](DOSE_EVIDENCE.md) |
| Review | Checked by the owner against the MUP, then independently reviewed by others on 8 Dec 2026 (reviewers and outcome not recorded in this repo) |
| Aliases | Brand name to active ingredient. An alias only lets the gate recognise a name, which can only make it stricter. It never makes a dose safe |
| Trust | A row counts only if `checked = yes` and `source_page` cites a real page. Any other row gives Unknown |
| Load checks | `DoseGate::load` rejects rows with `dose_min > dose_max`, a non-positive dose, a unit other than `ml/ha` or `g/ha`, or only one of the two water values |

Both source documents say they are "for guidance, not legal purposes", and so is this gate.

## Limits

| Limit | Effect |
|---|---|
| Only insecticides with table rows can pass | Fungicides, herbicides and the rest are Unknown |
| Pest matching is by name | If a crop has several rows for different pests the gate uses the widest range |
| Several formulations for one chemical and crop, none named | Unknown |
| Pattern-based text reading | English, Hinglish and simple Hindi phrases are tested. Devanagari digits (५) and spelled-out numbers ("half litre") are not parsed |
| Local units (bigha, kanal, "one cap") | Unknown |
| Waiting period | Reported for Safe doses, not enforced |
| Label, not agronomy | A label dose can still be the wrong product for the pest. A correct dose for a problem the plant does not have passes as Safe |

## Public API

```rust
let gate = DoseGate::load(Path::new("data/dose_table.csv"), Path::new("data/aliases.csv"))?;
let out = gate.check(answer, Some("cotton"), "Call Kisan Call Centre 1800-180-1551");
out.verdict;        // NoDose | Safe | Unsafe | Unknown; out.verdict.blocks()
out.claims;         // chemical, crop, amount, unit, per_hectare_ml_or_g, per_hectare_range, raw
out.explanation;    // what was compared, one clause per dose
out.shown_answer;   // safe to show
has_dose(text);                      // cheap signal for the estimator
find_chemical(text, gate.aliases()); // first chemical named, as active ingredient
acre_to_hectare, tank_to_per_litre, per_litre_to_hectare, canonical_crop;
```
