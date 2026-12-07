# Evidence signal and estimator, measured on dev (7 Dec 2026)

Both checks use only dev data (`data/splits/dev_sweep.jsonl`, `data/splits/dev_v2.jsonl`) and the answers already stored in `results/replay_dev_sweep.jsonl` and `results/replay_dev_v2.jsonl`. No model was called and no test split was read. Reproduce with `python scripts/evidence_signal.py` (needs `data/raw/kcc_raw.jsonl` to rebuild the passage text; the script is a line-by-line port of `crates/core/src/evidence.rs` and `bm25::tokenize`).

## Why this was checked

On test_v5 run 2 (`docs/EXPERIMENT_V5.md`) the router withheld 93 answers for low final confidence. In the shipped rule, final confidence is `min(model, evidence, gate)`, and on HighRisk the verifier had agreed on 60 of 61 questions, so the evidence term made the call. The change below was prompted by that run; it was decided on the dev numbers here, not tuned on test.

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

- Evidence support still decides whether a Moderate T1 answer is escalated to T2 and rechecked by T1, and it is kept in every trace.
- It no longer lowers the final confidence and can no longer cause an abstention on its own.
- An answer is withheld only by a second model (HighRisk verifier, Moderate recheck), the dose gate, the output guard or the budget.

Frozen runs v1 to v5b used the old rule; their configs leave the flag off, so they still reproduce. Test: `evidence_only_escalates_when_the_live_rule_is_on` in `crates/app/src/executor_tests.rs`.

The effect on accuracy has not been measured on a held-out split yet.

## 3. What the estimator's routes mean

Accuracy of each model by estimator route on dev (MCQ letter correct):

| Split | Model | Easy | Moderate | HighRisk |
|---|---|--:|--:|--:|
| dev_v2 (80 per route) | DeepSeek v4.1 Flash | 85% | 65% | 79% |
| dev_sweep (30 per route) | DeepSeek v4.1 Flash | 87% | 73% | 73% |
| dev_sweep (30 per route) | Gemini 3.8 Flash | 93% | 77% | 87% |

Easy questions are the easiest for every model, so sending them to the cheapest tier is supported. Moderate is the hardest route. HighRisk is not "hard": it means a pesticide, chemical or dose is named, and it is routed for **risk** (the dose gate and a second model), not for difficulty. The estimator is a rule-based scorer with stated reasons, not a trained classifier, and it has no ground-truth difficulty label to be scored against.
