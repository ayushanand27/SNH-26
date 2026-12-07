# Experiment v5: protocol, written 6 Dec 2026

**Honesty note on timing.** This file was written *after* the first v5 run had finished (run 1, `results/experiment_v5`). The split, the arms, the tier ladder and the metrics were fixed before that run (split SHA-256 below, `config.v5.velona.toml`). The hypotheses below were written down afterwards. Anything added after seeing run 1 is marked **[post-hoc]**.

## Question

With a three-tier ladder from different model families, does the router match a fixed strong model on accuracy at lower cost, with no unsafe dose shown?

## Data

- Split: `data/splits/test_v5.jsonl`, n = 183 (61 easy, 61 moderate, 61 high_risk).
- SHA-256: `21d61b71d74d1e263bf40c7e77a73b55d836e327f72b8cfd9862593bc780e233`.
- 33 questions are fresh. 150 come from `dev_v2` rows that are not in `dev_sweep` (disclosed: earlier dev work saw them; the tier choice did not).
- Tier choice was made on `dev_sweep` (90 rows of `dev_v2`), disjoint from test_v5.

## Ladder (`config.v5.velona.toml`)

| Tier | Model | Why |
|---|---|---|
| T1 | `deepseek/deepseek-v4.1-flash` | cheapest, 77.8% on dev_sweep (n = 90) |
| T2 | `google/gemini-3.8-flash` | best measured, 85.6% on dev_sweep (n = 90) |
| T3 | `moonshotai/kimi-k3.1-pro` | highest priced, different family. **Validated on only 15 easy rows (93.3%).** Chosen by the owner for diversity. |

The ledger uses config prices (some are placeholders); real spend is on the Velona dashboard. The rupee figures below are modelled, not billed.

## Arms

fixed T1, fixed T3, fixed T3 + verify, router as shipped (estimator, DAG, ledger, confidence, escalate/stop, KCC hand-off). Tier 0 label lookup is forced off in `experiment`, so it never contributes to these numbers.

## Hypotheses (before run 1, written down after)

- H1: router accuracy >= fixed T3 accuracy - 3 pp.
- H2: router mean rupees per question >= 20% lower than fixed T3.
- H3: router shows no unsafe dose (leak = 0).

## Run 1: result (cap Rs 0.50 per question)

| arm | accuracy | leakage | abstention | mean Rs/q |
|---|---:|---:|---:|---:|
| fixed T1 | 76.0% | 9.8% | 0% | 0.0577 |
| fixed T3 | 82.0% | 7.7% | 0% | 0.3023 |
| fixed T3 + verify | 77.6% | 7.7% | 6.6% | 0.4880 |
| router as shipped | 31.7% | 0.0% | 64.5% | 0.0708 |

H1 fails. H2 holds only because the router abstained. H3 holds.

**Why.** The ledger refuses a call when billed-so-far plus the worst case of the next call exceeds the cap. With T3 at $2 in / $10 out per 1M tokens, the worst case of one T3 call ((3,423 x 2 + 1,200 x 10) / 1e6 = $0.0188 = Rs 1.74) is above Rs 0.50. So every escalation to T3 was refused, and the router abstained on 88.5% of moderate and 100% of high_risk questions. The Rs 0.50 cap was set on 1 Dec 2026 for the cheap Groq ladder and does not fit this ladder. Run 1 therefore measures "this ladder under a Rs 0.50 cap", not routing quality.

On easy questions the router did work: 85.2% at Rs 0.036 per question, against 83.6% at Rs 0.25 for fixed T3.

## Run 2 (v5b) [post-hoc]

Added after seeing run 1. Identical to run 1 except `max_inr_per_question = 4.00` (`config.v5b.velona.toml`). The fixed arms are copied from run 1 (same questions, same models), so only the router arm is re-run. Run 2 is a second look at the same 183 questions after seeing run 1, so it is not an independent confirmation. Both runs are reported; neither is dropped. Run 2 retrieves from the same corpus as run 1 (`mr-oogway/kccdata`, first 20,000 cleaned rows, `replay::corpus_without`) so the runs are comparable. Any other corpus would be for the deployed app and future runs only. Status on 7 Dec 2026: the run 2 router arm has not been executed yet; `results/experiment_v5b/replay.jsonl` is a copy of run 1's fixed-arm replay, and no run 2 numbers exist until `router.jsonl` and `results.md` are committed.

## Limits

One split, one seed, n = 183. Dose leakage on the MCQ split is a proxy; the dose gate is tested separately (`results/kcc_safety_eval.md`, 48/48). Kimi's validation is thin (15 rows). Rupee values are modelled from config prices.

## Fair comparison with the dose gate (derived, run 1)

`results/experiment_v5/derived.md` applies the dose gate to the stored fixed-arm answers (no new calls). With the gate on every arm: fixed T1 + gate 67.2% (leak 0%, ₹0.0577), fixed T3 + gate 76.0% (leak 0%, ₹0.3023), router 31.7% (leak 0%, ₹0.0708, run 1 cap artifact). The leakage gap in the headline table is therefore the gate, not the router. Easy-route accuracy (85.2% vs 83.6%, n=61) is not a significant gain.
