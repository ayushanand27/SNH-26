# Evidence, judge signals, tier choice and estimator, measured on dev (7 Dec 2026)

| Item | Detail |
|---|---|
| Data | Dev only: `data/splits/dev_sweep.jsonl`, `data/splits/dev_v2.jsonl`, and stored answers in `results/replay_dev_sweep.jsonl`, `results/replay_dev_v2.jsonl` |
| Model calls | None. No test split was read |
| Reproduce | `python scripts/evidence_signal.py` (needs `data/raw/kcc_raw.jsonl` to rebuild passage text; a line-by-line port of `crates/core/src/evidence.rs` and `bm25::tokenize`) |

```mermaid
flowchart LR
    A[test_v5 run 2: 93 answers withheld] --> B[Check evidence signal on dev]
    B --> C[Weak signal: AUC 0.46 to 0.67]
    C --> D[Evidence only escalates, never withholds]
```

## Why this was checked

| Point | Detail |
|---|---|
| Trigger | In test_v5 run 2 ([EXPERIMENT_V5.md](EXPERIMENT_V5.md)) the router withheld 93 answers for low final confidence |
| Old rule | Final confidence = `min(model, evidence, gate)` |
| Cause | On HighRisk the verifier agreed on 60 of 61 questions, so the evidence term made the call |
| Method | The change was decided on the dev numbers here, not tuned on test |

## 1. Does evidence support separate right from wrong answers?

AUC of the evidence support score against "the model's MCQ letter is correct". 0.50 is chance.

| Split | Model (role in the live ladder) | n | Accuracy | AUC | Support < 0.20: n, still correct | Support ≥ 0.20: n, correct |
|---|---|--:|--:|--:|--:|--:|
| dev_sweep | Gemini 3.8 Flash (T2) | 90 | 86% | 0.46 | 72, 86% | 18, 83% |
| dev_sweep | DeepSeek v4.1 Flash (T1) | 90 | 78% | 0.64 | 66, 77% | 24, 79% |
| dev_v2 | DeepSeek v4.1 Flash (T1) | 240 | 76% | 0.67 | 172, 74% | 68, 81% |

Kimi K3.1 Pro (T3) has only 15 dev rows, all easy, so it is not in the table.

Reading: evidence support is weak for T1 and no better than chance for T2. Three in four answers it would withhold (support < 0.20, the abstain line) are correct. The reason is structural: BhashaBench questions are exam MCQs, while the retrieval corpus is farmer phone questions, so word overlap says little about correctness. In the demo container there is no KCC corpus at all (`docs/LIMITATIONS.md`), so evidence would be near zero on every answer.

## 2. The rule that ships

`routing.evidence_escalates_only = true` in `config.live.toml`:

| Aspect | Rule |
|---|---|
| Escalation | Evidence support still decides whether a Moderate T1 answer is escalated to T2 and rechecked by T1. Kept in every trace |
| Final confidence | No longer lowered by evidence, so it cannot cause an abstention on its own |
| What can withhold an answer | A second model (HighRisk verifier, Moderate recheck), the dose gate, the output guard, or the budget |
| Older runs | v1 to v5b used the old rule. Their configs leave the flag off, so they still reproduce |
| Test | `evidence_only_escalates_when_the_live_rule_is_on` in `crates/app/src/executor_tests.rs` |
| Measured effect | Not yet measured on a held-out split |

## 3. Judge signals on dev (verifier, recheck, agreement)

Decision rule, fixed before looking: a signal with dev AUC below 0.65 may only escalate or be logged; it may not withhold an answer.

| Signal | Live-ladder dev data? | n | AUC | Correct among the answers it would withhold | Rule |
|---|---|--:|--:|--:|---|
| (a) HighRisk verifier verdict (T2 judging the HighRisk answer) | No. Dev replays only hold the Groq `verify` role (gpt-oss-20b), not this pair | – | – | – | Unchanged |
| (b) Moderate recheck verdict (T1 judging an escalated answer) | No | – | – | – | Unchanged |
| (c) T1/T3 agreement (DeepSeek vs Kimi) | Only 15 easy rows | 15 | 0.96 | 1 of 2 | Unchanged; too few rows |
| (c2) T1/T2 agreement (DeepSeek vs Gemini), Gemini answer shown | Yes | 90 | 0.68 | 8 of 14 (57%) | Informational |
| (c2) T1/T2 agreement, DeepSeek answer shown | Yes | 90 | 0.82 | 1 of 14 (7%) | Informational |

No live-ladder dev data exists for (a) and (b), so their rules stay as they were. Cross-family agreement (c2) is the strongest signal measured here, which supports keeping a second model in the loop for HighRisk. Measuring (a) and (b) needs paid calls: about 90 Gemini verifier calls plus 90 DeepSeek rechecks on dev_sweep, roughly ₹10 modeled.

## 4. Which tier answers HighRisk

Dev accuracy per tier (`dev_accuracy`, `dev_rows` in `config.live.toml`):

| Tier | Model | dev_sweep accuracy | Rows | Ranked? |
|---|---|--:|--:|---|
| T1 | DeepSeek v4.1 Flash | 78% | 90 | Yes |
| T2 | Gemini 3.8 Flash | 86% | 90 | Yes |
| T3 | Kimi K3.1 Pro | 93% | 15 (easy only) | No: fewer than 60 rows (`MIN_DEV_ROWS_TO_RANK`) |

On HighRisk rows alone (30 each): Gemini 87%, DeepSeek 73%. With `routing.answer_by_dev_accuracy = true`, HighRisk is answered by T2 and verified by T1 (a different family); a rejected answer still escalates to T3. Under the old price rule Kimi answered at a worst case of ₹1.85 per call; Gemini's worst case is ₹0.52, so the HighRisk floor drops from ₹2.20 to ₹0.69. Not yet measured on a held-out split.

## 5. What the estimator's routes mean

Accuracy of each model by estimator route on dev (MCQ letter correct):

| Split | Model | Easy | Moderate | HighRisk |
|---|---|--:|--:|--:|
| dev_v2 (80 per route) | DeepSeek v4.1 Flash | 85% | 65% | 79% |
| dev_sweep (30 per route) | DeepSeek v4.1 Flash | 87% | 73% | 73% |
| dev_sweep (30 per route) | Gemini 3.8 Flash | 93% | 77% | 87% |

Easy questions are the easiest for every model, so sending them to the cheapest tier is supported. Moderate is the hardest route. HighRisk is not "hard": it means a pesticide, chemical or dose is named, and it is routed for **risk** (the dose gate and a second model), not for difficulty. The estimator is a rule-based scorer with stated reasons, not a trained classifier, and it has no ground-truth difficulty label to be scored against.

## 6. The live rules replayed on dev (offline, ₹0)

`python scripts/dev_router_sim.py` replays the live rules (evidence only escalates; HighRisk answered by T2 and verified by T1) on the 90 dev_sweep rows, from stored answers only. Dev has no stored verifier or recheck verdicts for the live ladder, so the check is bounded two ways: **agree-proxy** (the check passes only when DeepSeek and Gemini gave the same letter) and **always-agree**. Judge calls are priced from the stored verify call's tokens. No dose gate is applied (MCQ rows), so leakage is not shown. Kimi (T3) has no answers on most dev rows, so there is no fixed T3 column.

| Arm | n | Accuracy | Abstained | Mean ₹/q | Easy | Moderate | HighRisk |
|---|--:|--:|--:|--:|--:|--:|--:|
| fixed T1 (DeepSeek) | 90 | 77.8% | 0.0% | 0.0545 | 87% | 73% | 73% |
| fixed T2 (Gemini) | 90 | 85.6% | 0.0% | 0.0670 | 93% | 77% | 87% |
| live rules (agree-proxy) | 90 | 77.8% | 8.9% | 0.0952 | 87% | 73% | 73% |
| live rules (always-agree) | 90 | 83.3% | 0.0% | 0.0952 | 87% | 77% | 87% |

Reading, plainly: on dev, one call to Gemini (T2) for every question is both more accurate and cheaper than the live router, even if every check passes. The router loses on Easy, where it uses DeepSeek (87%) instead of Gemini (93%), and pays for extra judge calls. On this ladder the price gap between T1 and T2 is small (₹0.055 vs ₹0.067 per question), so routing easy questions down saves little. What the router adds over fixed T2 is the dose gate and a second model on HighRisk; fixed T2 plus the same gate would keep most of that. This is a dev result on 90 rows, not a held-out claim.

## 7. Fresh questions left for a new held-out split

Counted with the estimator over `data/raw/bbk_raw.jsonl` (10,812 clean MCQs), excluding every id and question text in any `data/splits/*.jsonl`:

| Route | All BBK MCQs | Fresh |
|---|--:|--:|
| Easy | 9,299 | 8,922 |
| Moderate | 1,177 | 839 |
| HighRisk | 336 | **0** |

A balanced test_v6 with 61 fresh questions per route is not possible: every BhashaBench question the estimator routes HighRisk has already been used. A fresh split could cover Easy and Moderate only, or HighRisk would have to come from another labelled source.
