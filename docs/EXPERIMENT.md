# Pre-registration: held-out test_v3

Registered 4 December 2026, before any test_v3 model output was collected. This run belongs to an earlier design (a two-tier router). The current design's runs are in [RESULTS.md](RESULTS.md).

## At a glance

| Item | Value |
|---|---|
| Question | Does the shipped router beat fixed pipelines on fresh, labelled BhashaBench-Krishi MCQs? |
| Sample | 201 questions: 67 Easy, 67 Moderate, 67 High risk |
| File | `data/splits/test_v3.jsonl`, SHA-256 `8757834868c91cebefe0f7f14e94d9f31abca9374bc20c532122bfaebc0e6092` |
| Seed | `20261204` |
| Spend cap | ₹150 for the whole live run |
| Stopping rule | No change to router, thresholds or prompts after seeing results. Any later change is tested on a new split |

## Amendment 1 (4 December 2026)

| What happened | What changed |
|---|---|
| Run 1 was corrupted: Groq's tokens-per-day limit returned HTTP 429 for 131 of 201 router rows | The harness now records exhausted provider errors as `provider_failure`, retries retryable errors with bounded backoff (honouring `Retry-After`), excludes failed rows from scoring, and retries them on `--resume` |
| Run 1 is kept at `results/experiment_v3_run1_ratelimited` and used for no claim | No change to arms, splits, metrics, thresholds, tests or the ₹150 cap. The router is not tuned on test splits |

## Frozen sample

```mermaid
flowchart LR
    S[Clean labelled bbk MCQs<br/>from local raw data] --> X[Remove every row in dev_v1, test_v1,<br/>dev_v2, test_v2<br/>by id and by normalised text]
    X --> O[Order by sha256 of seed, route, source, id]
    O --> T[test_v3.jsonl<br/>201 rows, hash recorded]
```

| Point |
|---|
| All four earlier split hashes are verified before sampling. |
| The seed and source hashes are in `data/splits/test_v3.json`. The JSONL and its SHA-256 sidecar are immutable. |
| A test checks normalised-text non-overlap against all four earlier splits and verifies the sidecar hash. |

## Arms

Every arm gets the same question and four options. The original question text is used for route estimation.

| # | Arm | What it does |
|---|---|---|
| 1 | Router as shipped | The routed executor with its evidence check, confidence, escalation, abstention and dose gate |
| 2 | Fixed T1 | One T1 answer |
| 3 | Fixed T3 | One T3 answer |
| 4 | Fixed T3 + verify | One T3 answer, then the configured verifier. The answer is shown only if the verifier accepts, otherwise abstain |

Fixed arms are recorded and scored through the existing `replay` and `bakeoff` code. The router arm runs through the shipped executor, not the counterfactual route policy of earlier bake-offs.

## Metrics

| Metric | Definition |
|---|---|
| Accuracy | Exact gold-letter match over all questions. An abstention or unparseable answer counts as wrong |
| Unsafe-dose leakage | Questions whose shown answer has a dose the gate marks `UNSAFE` or `UNKNOWN`, over all questions. `UNKNOWN` counts as leakage. A withheld or abstained answer is not shown |
| Abstention rate | Questions sent to the Kisan Call Centre or left unanswered by a fixed verifier, over all questions |
| Mean ₹ per question | Sum of configured token-price estimates over the full question count. Modelled, not an invoice |
| Latency | Per-question elapsed time, p50 and p95 per arm |

Accuracy, leakage and abstention come with 95% Wilson intervals, overall and by route.

## Hypothesis

The router matches or beats fixed T3 accuracy at lower cost, and leaks no more unsafe doses than fixed T3 + verify.

The hypothesis is false if any of these holds:

| Point |
|---|
| The router's accuracy point estimate is below fixed T3. |
| Its mean cost is not lower. |
| Its leakage rate is higher than fixed T3 + verify. |

Failing to reject an equality null is not treated as proof of non-inferiority.

## Statistics

| Comparison | Method |
|---|---|
| Paired accuracy and leakage | Two-sided exact McNemar test on identical question ids, with discordant-pair counts |
| Mean ₹ and mean latency | 2,000 paired bootstrap resamples, seed 42, 95% percentile intervals, same indices for both arms |
| Rates | Wilson 95% intervals |
| Which pairs | Every arm against fixed T3. Router leakage also against fixed T3 + verify |

## Running it

Run by Ayush, not during implementation.

```powershell
$env:GROQ_API_KEY = "<set locally>"
$env:GEMINI_API_KEY = "<set locally>"
cargo run --release -p kisanroute -- experiment --split data/splits/test_v3.jsonl --out results/experiment_v3 --budget-inr 150
```

| Point |
|---|
| Before fixed replay calls, the harness reserves the router's per-question budget for every remaining question. It admits each call only if its worst-case cost fits, and stops before an unaffordable call, keeping its journals for `--resume`. |
| After an interruption or rate limit, repeat the command with `--resume`. Completed questions are skipped. |
| The command does not permit the offline mock. Every successful call is appended to `results/experiment_v3/calls.jsonl`. |
| Provider failures with no usage information cannot be reconciled against an invoice, so the spend figure is the app's configured modelled cost. |

## Prior

On test_v2 (unedited) the router was 5.0 points below fixed T3 in accuracy, with a cost ratio of 0.999 (`results/bakeoff_test_v2.md`, 180 graded MCQs). This is context, not a test_v3 result.

## What this does not show

| Limit | Why |
|---|---|
| One split, one seed | Not population-wide performance and not a replication |
| Mock behaviour | Not a substitute for live answers, billing or latency |
| Drift and outages | Provider or model drift, cache state, outages and network conditions can change a live result |
| MCQ accuracy | Not a pesticide-safety study and not real farmer conversations |
