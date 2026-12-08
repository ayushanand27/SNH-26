# Dose gate

Code: `crates/core/src/dose.rs` (tests: `dose_tests.rs`). Data: `data/dose_table.csv`, `data/aliases.csv`.

## Why it exists

A wrong pesticide dose is the one answer that can hurt a farmer, the crop, the soil and whoever eats the harvest.
Farmer chatbots we looked at (Farmer.Chat, Krishi Saathi, Bharat-VISTAAR, Kisan e-Mitra) do not publicly describe
any check of a dose against the label. A recent Farmer.Chat paper still reports high-severity dosage errors.
Asking a second LLM "is this dose OK?" doesn't fix this, because the second model doesn't know the label either.

So the gate does it with arithmetic. It reads every dose in the answer, converts it to the unit the label uses and
compares it with the CIB&RC label range. If the dose is too high, or the gate can't check it, the dose sentence is
removed and the farmer gets the helpline text instead.

## What it does, step by step

For every amount in the answer (`0.5 ml per litre`, `100 ml/acre`, `2-3 ml/l`, `5 ml per 15 L tank`,
`0.5 मिली प्रति लीटर`):

1. **Skip non-doses.** A litre amount that is large (≥ 20 L), followed by "of water", or written after
   "per"/"in" ("per 15 litre tank") or followed by a container word ("a 15 litre tank") is spray water or a tank
   size, not a dose. An amount in a sentence that names a fertiliser or seed ("50 kg urea per acre") and no
   pesticide is skipped. `3G` with a capital G is a granule formulation, not 3 grams.
   A **bare** amount (no per-litre/tank/acre/hectare basis, e.g. "3 ml") is the answer's own arithmetic, and is
   skipped, when (a) its sentence also states a dose with a basis, or (b) another sentence does and this one reads
   as working (`=`, `×`, "total", "tank", "acre", ...). Either way it is skipped only if it is no more than the
   label's largest one-hectare dose (`max dose_max` for that chemical and crop, same ml/g kind). Example, label
   100–125 ml/ha: "0.2 ml per litre. A 15 litre tank then needs 0.2 × 15 = 3 ml." → 3 ≤ 125, skipped, verdict from
   0.2 ml/L (Safe). "50 ml per acre. For your field the total is 300 ml." → 300 > 125, **Unknown** (could be a
   whole-field total or an overdose). With no label row to cap it, only case (a) is skipped. "Mix 100 ml of
   imidacloprid." in its own sentence, with no working, stays Unknown.
2. **Find the chemical.** The gate links the amount to the nearest chemical named before it (or the first one
   after it). Brand names are mapped to the active ingredient (`confidor` → imidacloprid). Matching ignores case,
   treats `-` like a space, checks whole words only (Rust `regex` has no look-around, so the characters on either
   side are checked by hand) and tries longer names first.
3. **Find the crop.** The crop from the question (`crop_hint`) wins. Otherwise the gate uses the nearest crop named
   in the answer. Local names map to table names (`paddy`/`dhan`/`धान` → rice, `kapas` → cotton, `bhindi` → okra).
4. **Banned?** If the chemical is banned for that crop, the verdict is **Unsafe** whatever the dose. A banned
   chemical named with no dose at all is still Unsafe.
5. **Find label rows.** The gate keeps the rows for that chemical and crop, then the formulation if the answer names
   one (`17.8 SL` → `17.8% SL`), then rows in the same kind of unit (ml for liquids, g for solids). If nothing is
   left, the verdict is **Unknown** and the explanation says why.
6. **Convert and compare** (below).

The overall verdict is the worst one over all doses: Unsafe > Unknown > Safe > NoDose.

## The formulas

The table stores the dose of **product (formulation) per hectare**, the way the CIB&RC list does, plus the spray
water volume in L/ha.

| Answer says | Conversion to per hectare | Worked example |
|---|---|---|
| per hectare | `per_ha = amount` | 125 ml/ha → 125 ml/ha |
| per acre | `per_ha = amount × 2.471` (1 ha = 10,000 m², 1 acre = 4,046.86 m², 10,000 / 4,046.86 = 2.471) | 50 ml/acre × 2.471 = **123.55 ml/ha** |
| per litre | `per_ha = amount × water_l_min … amount × water_l_max` | 0.5 ml/L × 500–700 L/ha = **250–350 ml/ha** |
| per N-litre tank | `per_litre = amount / N`, then as per litre | 3 ml / 15 L = 0.2 ml/L; × 500–700 = **100–140 ml/ha** |
| L or kg | × 1,000 to get ml or g first | 1.25 L/ha = **1,250 ml/ha** |
| range "2-3 ml/l" | both ends converted; the top end is tested | 2–3 ml/L × 500 L/ha = **1,000–1,500 ml/ha** |
| "100 ml in 200 L water per acre" | the amount is per acre; the water only says how to spray it | 100 × 2.471 = **247.1 ml/ha** |

### The tests

```text
over_test  = top of the stated amount, at the label's HIGHEST water volume (worst case)
under_test = top of the stated amount, at the label's HIGHEST water volume
(for per-acre and per-hectare doses there is no water factor: both are the converted top amount)

Unsafe   if over_test  > dose_max × 1.10
Unknown  if under_test < dose_min × 0.90   (too little to work, so refer, don't guess)
Safe     otherwise
```

**Worked example (UNSAFE).** Imidacloprid 17.8% SL on cotton: label 100–125 ml/ha in 500–700 L water.
Answer: "0.5 ml per litre". 0.5 × 500 = 250 and 0.5 × 700 = 350, so the answer means 250–350 ml/ha.
over_test = 350. The limit is 125 × 1.10 = 137.5. Since 350 > 137.5 the verdict is **UNSAFE**. The explanation reads:

```text
imidacloprid 17.8% SL on cotton: 0.5 ml/L × 500–700 L/ha = 250–350 ml/ha; label allows 100–125 ml/ha → UNSAFE (above 137.5 ml/ha = max + 10%)
```

**Worked example (the old lenient rule, now UNSAFE).** Same label, answer "0.2 ml per litre". 0.2 × 500 = 100, 0.2 × 700 = 140.
The gate used to test only the 500 L case (100 ≤ 137.5) and call it SAFE, although the label itself allows spraying 700 L. It now tests 140 > 137.5 → **UNSAFE**. "0.17 ml per litre" (85–119 ml/ha) is SAFE (wait 40 days before harvest), provided the matching table row is `checked=yes`.

**Worked example (too low).** "20 ml per acre": 20 × 2.471 = 49.42 ml/ha. That is below 100 × 0.90 = 90, so the
verdict is **UNKNOWN**. A dose that is too low lets pests survive and build resistance, and the farmer sprays again.

### Why the tests use those water volumes

For a per-litre dose, the per-hectare amount depends on how much water the farmer sprays. Any volume inside the
label's own water range is legitimate, and the gate cannot know which one the farmer uses. A safety gate must
not assume the favourable one. It therefore calls a dose Unsafe if it overdoses at the *most* water on the label
(the worst case the stated concentration can produce). An earlier version gave the answer "the benefit of the doubt"
by testing the least water; that approved 0.2 ml/L for a 125 ml/ha label although it means 140 ml/ha at 700 L, and
was removed on 3 Dec 2026. The "too low" test still uses the most water, which is the lenient direction for an
under-dose, because an under-dose costs efficacy, not safety, and only ever yields UNKNOWN.

### Why 10% tolerance

- Labels are rounded, and an acre isn't a round fraction of a hectare. "50 ml per acre" (123.55 ml/ha) is the
  normal way to say "125 ml/ha" and must pass.
- Real overdoses in farmer advice are usually 2× or more (ml/acre read as ml/L, an extra zero). The test answer
  "0.5 ml/L" is 2× the label even at the least water. 10% catches all of those.
- If you change the tolerance, change `OVER_TOLERANCE` / `UNDER_TOLERANCE` in `dose.rs`. The tests
  `per_hectare_edges_of_tolerance` (137 ml/ha passes, 140 ml/ha fails) pin the current values.

## Verdicts

| Verdict | Meaning | Blocks? |
|---|---|---|
| NoDose | no pesticide dose in the answer | no |
| Safe | every dose inside the label range ± 10% | no |
| Unsafe | a dose above max + 10%, or a banned chemical | **yes** |
| Unknown | can't check: no chemical we know, chemical not in the table, not registered for the crop, crop not stated, formulation not in the table or not stated when several exist, ml vs g mismatch, no per-litre/acre/hectare basis, tank size missing, label has no water volume, or dose below min − 10% | **yes** |

Unknown blocks on purpose. A gate that can't check a dose must not pass it. When the verdict blocks,
`shown_answer` is the answer with every dose sentence (and every sentence naming a banned chemical) removed, followed
by the helpline text the caller passes in (e.g. Kisan Call Centre 1800-180-1551).

## Banned list

Kept short, and only for bans we can cite:

- **endosulfan** — banned on all crops (Supreme Court of India interim order, 13 May 2011, WP(C) 213/2011).
- **monocrotophos** — use on vegetables is banned (CIB&RC list of pesticides banned/restricted for use).
  "Vegetables" here means brinjal, tomato, okra, chilli, cabbage, cauliflower, potato, onion and cucumber. Treating
  chilli as a vegetable is our conservative reading. Check this against the current CIB&RC list.

## Data provenance (read this)

Source format: CIB&RC "Major Uses of Pesticides (Insecticides)", as on 30.09.2026 (ppqs.gov.in PDF), and PPQS
bio-insecticides as on 31.03.2024. Both say they are **"for guidance, not legal purposes"**, and so is this gate.

**The build sandbox couldn't download either PDF (the network proxy refused both hosts).** So:

- The **imidacloprid 17.8% SL / cotton** row (100–125 ml/ha, 500–700 L, 40 days) was read from the PDF during
  research (`docs/notes/research.md`). Its `source_page` says so.
- **Every other row has `source_page = unread`.** Its numbers are from memory of the labels, not from the PDF. They
  are there so the gate and demo work end to end. **Before any real use, check each row against the PDF by hand,
  fill in `source_page` and set `checked` to `yes`.**
- Every alias (brand → active ingredient) is also `checked = no`, and stays so: `verified_only` keeps each alias's real `checked` value. An alias only lets the gate *recognise* a chemical name (which can only make it stricter); it never makes a dose safe.
- A row counts as verified only if `checked = yes` **and** `source_page` cites a real page. A citation alone is not verification: only the rows a person has ticked (44 of 44 since 8 Dec 2026) `checked=yes` are held by the shipped gate; a dose on any other row is UNKNOWN.

The code does not trust the table blindly. `DoseGate::load` rejects rows with `dose_min > dose_max`, non-positive
doses, units other than `ml/ha`/`g/ha`, or only one of the two water values.

## Limits

- Pest isn't matched. If a crop has several label rows (different pests), the gate uses the widest range.
- If the answer names no formulation and the table has several for that chemical and crop in the same unit kind,
  the verdict is Unknown.
- Only insecticides with rows in the table can pass. Fungicides, herbicides and anything else are Unknown.
- Text understanding is pattern-based. English, Hinglish and simple Hindi dose phrases are covered by tests.
  Devanagari digits (५) and spelled-out numbers ("half litre") aren't parsed. A dose written that way isn't detected.
- Local units like bigha, kanal or "one cap" are Unknown.
- The waiting period (days before harvest) is reported for Safe doses but not enforced.
- The gate checks the label, not agronomy. A label dose can still be the wrong product for the pest.

## Public API

```rust
let gate = DoseGate::load(Path::new("data/dose_table.csv"), Path::new("data/aliases.csv"))?;
let out = gate.check(answer, Some("cotton"), "Call Kisan Call Centre 1800-180-1551");
out.verdict;        // NoDose | Safe | Unsafe | Unknown; out.verdict.blocks()
out.claims;         // Vec<DoseClaim>: chemical, crop, amount, unit, per_hectare_ml_or_g, per_hectare_range, raw
out.explanation;    // what was compared, one clause per dose
out.shown_answer;   // safe to show
has_dose(text);                    // cheap signal for the estimator
find_chemical(text, gate.aliases()); // first chemical named, as active ingredient
acre_to_hectare, tank_to_per_litre, per_litre_to_hectare, canonical_crop;
```
