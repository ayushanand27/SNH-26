# Experiment v5: three-tier ladder test

Protocol written 6 Dec 2026, **after** the first run finished. Anything added after seeing run 1 is marked **[post-hoc]**.

## At a glance

| Item | Value |
|---|---|
| Question | With a three-tier ladder from different model families, does the router match a fixed strong model on accuracy at lower cost, with no unsafe dose shown? |
| Split | `data/splits/test_v5.jsonl`, n = 183 (61 easy, 61 moderate, 61 high_risk) |
| Split SHA-256 | `21d61b71d74d1e263bf40c7e77a73b55d836e327f72b8cfd9862593bc780e233` |
| Fresh vs reused | 33 fresh questions. 150 come from `dev_v2` rows that are not in `dev_sweep` (earlier dev work saw them; the tier choice did not) |
| Tier choice made on | `dev_sweep` (90 rows of `dev_v2`), disjoint from test_v5 |
| Result | Router loses to fixed T3 on accuracy in both runs. Dose leakage is 0.0% |

## What was fixed when

```mermaid
flowchart LR
    A[Split, arms, tier ladder, metrics fixed] --> B[Run 1, cap Rs 0.50]
    B --> C[Hypotheses written down]
    C --> D[Run 2, cap Rs 4.00, post-hoc]
    D --> E[Both runs reported, none dropped]
```

| Fixed before run 1 | Written after run 1 |
|---|---|
| Split and its SHA-256 | Hypotheses H1 to H3 |
| Arms and tier ladder (`config.v5.velona.toml`) | Run 2 (`config.v5b.velona.toml`) |
| Metrics | Reading of why run 1 lost |

## Ladder (`config.v5.velona.toml`)

| Tier | Model | Why |
|---|---|---|
| T1 | `deepseek/deepseek-v4.1-flash` | Cheapest, 77.8% on dev_sweep (n = 90) |
| T2 | `google/gemini-3.8-flash` | Best measured, 85.6% on dev_sweep (n = 90) |
| T3 | `moonshotai/kimi-k3.1-pro` | Highest priced, different family. **Validated on only 15 easy rows (93.3%).** Chosen by the owner for diversity |

The ledger uses config prices (some are placeholders). Real spend is on the Velona dashboard. Rupee figures below are modelled, not billed.

## Arms

| Arm | Notes |
|---|---|
| Fixed T1 | Single call to T1 |
| Fixed T3 | Single call to T3 |
| Fixed T3 + verify | T3 answer plus a verifier call |
| Router as shipped | Estimator, DAG, ledger, confidence, escalate/stop, KCC hand-off |

Tier 0 label lookup is forced off in `experiment`, so it never contributes to these numbers.

## Hypotheses (written after run 1, before run 2)

| # | Statement | Outcome |
|---|---|---|
| H1 | Router accuracy ≥ fixed T3 accuracy − 3 pp | Fails |
| H2 | Router mean rupees per question ≥ 20% lower than fixed T3 | Holds only because the router abstained |
| H3 | Router shows no unsafe dose (leak = 0) | Holds |

## Run 1 (cap ₹0.50 per question)

| Arm | Accuracy | Leakage | Abstention | Mean ₹/q |
|---|--:|--:|--:|--:|
| Fixed T1 | 76.0% | 9.8% | 0% | 0.0577 |
| Fixed T3 | 82.0% | 7.7% | 0% | 0.3023 |
| Fixed T3 + verify | 77.6% | 7.7% | 6.6% | 0.4880 |
| Router as shipped | 31.7% | 0.0% | 64.5% | 0.0708 |

### Why run 1 lost

| Step | Detail |
|---|---|
| Ledger rule | A call is refused when billed-so-far plus the worst case of the next call exceeds the cap |
| T3 worst case | (3,423 × 2 + 1,200 × 10) / 1e6 = $0.0188 = ₹1.74 at $2 in / $10 out per 1M tokens |
| Consequence | ₹1.74 is above ₹0.50, so every escalation to T3 was refused |
| Effect | Router abstained on 88.5% of moderate and 100% of high_risk questions |
| Cause | The ₹0.50 cap was set on 1 Dec 2026 for the cheap Groq ladder and does not fit this ladder |

Run 1 measures "this ladder under a ₹0.50 cap", not routing quality. On easy questions the router did work: 85.2% at ₹0.036 per question, against 83.6% at ₹0.25 for fixed T3.

## Run 2 (v5b) [post-hoc]

| Item | Detail |
|---|---|
| Change | `max_inr_per_question = 4.00` (`config.v5b.velona.toml`). Everything else identical |
| Fixed arms | Copied from run 1 (same questions, same models). Only the router arm re-ran |
| Corpus | Same as run 1: `mr-oogway/kccdata`, first 20,000 cleaned rows (`replay::corpus_without`). Any other corpus is for the deployed app and future runs only |
| Executed | 7 Dec 2026, 359 calls, modelled ₹33.58 |
| Independence | Second look at the same 183 questions after seeing run 1, so **not** an independent confirmation. Both runs are reported |
| Files | [`results/experiment_v5b/results.md`](../results/experiment_v5b/results.md), [`derived.md`](../results/experiment_v5b/derived.md) |

| Arm (n = 183) | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/q | p95 ms |
|---|--:|--:|--:|--:|--:|
| Fixed T3 | 82.0% | 7.7% | 0.0% | 0.3023 | 6241 |
| Fixed T3 + dose gate *(derived)* | 76.0% | 0.0% | 7.7% | 0.3023 | 6276 |
| Router, run 1 (₹0.50 cap) | 31.7% | 0.0% | 64.5% | 0.0708 | 13268 |
| Router, run 2 (₹4.00 cap) | 41.5% | 0.0% | 52.5% | 0.1835 | 18224 |

Run 2 still loses to fixed T3 on accuracy (−40.4 pp, McNemar 1 / 75, p < 0.0001) and to fixed T3 + gate. The higher cap let HighRisk reach T3 and the T2 verifier on all 61 questions, but 39 of them were then withheld for low final confidence.

| Route (router, run 2) | Result |
|---|---|
| Easy | 85.2% at ₹0.036 (same as run 1) |
| Moderate | 9.8% accuracy, 88.5% abstention, 57 of 61 escalated to T2 |
| HighRisk | 29.5% accuracy, 63.9% abstention, 0% leakage (fixed T3: 23.0%) |

### Stop reasons (router, run 2)

| Reason | Count |
|---|--:|
| Abstained on low confidence | 93 (Moderate 54, HighRisk 39) |
| Plan complete | 57 |
| Dose gate blocked | 14 (10 HighRisk, 4 Moderate safety net) |
| Verifier agreed | 12 |
| Empty output | 3 |
| Evidence supported | 2 |
| Recheck agreed | 1 |
| Input guard | 1 |

### Reading

| Point | Detail |
|---|---|
| Cap was not the main cause | The final-confidence rule withholds answers the verifier accepted |
| Why | The BM25 evidence score over KCC answers is low for exam-style questions |
| Left as found | Changing that rule now would be tuning on the test split |

## Fair comparison with the dose gate (derived, run 1)

`results/experiment_v5/derived.md` applies the dose gate to the stored fixed-arm answers (no new calls).

| Arm with gate | Accuracy | Leakage | Mean ₹/q |
|---|--:|--:|--:|
| Fixed T1 + gate | 67.2% | 0% | 0.0577 |
| Fixed T3 + gate | 76.0% | 0% | 0.3023 |
| Router (run 1, cap artifact) | 31.7% | 0% | 0.0708 |

The leakage gap in the headline table is the gate, not the router. Easy-route accuracy (85.2% vs 83.6%, n = 61) is not a significant gain.

## Limits

| Limit | Why |
|---|---|
| One split, one seed, n = 183 | Not population-wide |
| MCQ leakage is a proxy | The dose gate is tested separately (`results/kcc_safety_eval.md`, 48/48) |
| Thin T3 validation | Kimi was checked on 15 rows |
| Modelled rupees | Computed from config prices, not billed |
