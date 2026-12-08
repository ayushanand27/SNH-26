# Impact

What KisanRoute is for, and what is and is not measured. Numbers are sourced in [NUMBERS.md](NUMBERS.md).

## The problem

A farmer asking about sowing, pests or sprays gets either a generic answer or a confident one. For most questions a wrong answer is minor. For a pesticide dose it is not: too much can damage a crop or harm a person. Running the strongest model on every question also costs money that a small service cannot spend.

## What the system does about it

- Decides per question how much checking to spend: easy questions get one answer, risky ones get a second-model check.
- Shows no pesticide dose unless a human-checked CIB&RC label row allows it (design decision D6: the gate is rules and a table, never a model). Otherwise it removes the dose and hands the farmer to the Kisan Call Centre, 1800-180-1551.
- Tells the farmer to confirm with the local KVK when a second model disagrees (advisory verifier, D50).
- Keeps a per-question rupee cap and logs tokens, milliseconds and rupees for every step.

## What is measured (dev split, n = 90)

- Unsafe doses shown: 0.0% with the gate against 5.6% without it.
- Cost: the lean pathway (one Gemini call plus the gate) costs 38% less than always running the full pipeline (shipped design, dev n = 90) (not less than one model plus the gate, which is the same pathway), with accuracy within noise; measured end to end with the advisory verifier, the saving is 38%.
- Mean cost of the live design, measured end to end on dev, is ₹0.0720 a question.

## What is not measured

- No held-out run of the live design.
- No farmer has used it; usefulness to farmers is not measured.
- Photo diagnosis was right on 4 of 12 photos, so photos are a hint only.
- The advisory verifier is weak (3 of 11 High-risk flags were wrong answers).
- Languages beyond English and Hindi/Hinglish are not tested.

## Farmer conversations

Summary notes from three farmers in Bihar are in [FARMER_NOTES.md](FARMER_NOTES.md), plus one earlier recorded call ([notes/farmer_interviews.md](notes/farmer_interviews.md)). What they said that shaped the design:

- All three had once harmed a crop with too much or the wrong medicine, so a wrong dose is the failure the gate is built to stop.
- They want "ask first" or a refusal when the app is unsure, which is the hand-off to the Kisan Call Centre and the advisory KVK caution.
- Voice and photo were named as easy, so both exist; typing was not asked for.
- Two of three had never called the Kisan Call Centre and one found it slow, so the hand-off is not shown to be enough.

Summary notes, not recordings; n=3, not a study. No farmer has used KisanRoute.
