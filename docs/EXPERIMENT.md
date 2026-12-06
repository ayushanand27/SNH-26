# Pre-registration: held-out test_v3

Registered 4 December 2026, before any test_v3 model outputs were collected.

## Amendment 1 — 4 December 2026

Run 1 was corrupted when Groq's token-per-day limit returned HTTP 429 for 131
of 201 router rows. The harness now records exhausted provider errors as
`provider_failure`, retries retryable errors with bounded backoff while
honouring `Retry-After`, excludes provider-failed rows from scoring, and
retries them on `--resume`.

Run 1 is retained as evidence at
`results/experiment_v3_run1_ratelimited` and is not used for any claim. This
amendment makes no change to the arms, splits, metrics, thresholds, tests, or
the ₹150 cap. The router is not tuned on test splits.

## Question

Does the shipped KisanRoute router show a measurable improvement over fixed
pipelines on a fresh, held-out set of labelled BhashaBench-Krishi MCQs?

## Frozen sample

Use only clean, labelled `bbk` MCQs from the locally downloaded raw source.
Exclude by both id and normalized question text every row in `dev_v1`,
`test_v1`, `dev_v2` and `test_v2`; all four split hashes are verified before
sampling. The deterministic order is the existing route-split hash order:
`sha256(seed|route|source|id)`, ascending, then id. Seed: `20261204`.

The frozen sample is `data/splits/test_v3.jsonl`, SHA-256
`8757834868c91cebefe0f7f14e94d9f31abca9374bc20c532122bfaebc0e6092`.
It contains **201** questions: **67 Easy, 67 Moderate, 67 HighRisk**, matching
test_v2's equal route proportions. The seed and source split hashes are in
`data/splits/test_v3.json`. The JSONL and its SHA-256 sidecar are immutable.
An automated test checks normalized-text non-overlap against all four frozen
splits and verifies the sidecar hash.

## Arms

Every arm receives the same question and four options, with the original
question text used for route estimation.

1. **Router as shipped**: the actual routed executor, including its evidence,
   confidence, escalation, abstention and dose gate.
2. **Fixed T1**: one T1 answer.
3. **Fixed T3**: one T3 answer.
4. **Fixed T3+verify**: one T3 answer followed by the configured verifier;
   show the T3 answer only when the verifier accepts, otherwise abstain.

Fixed-arm outputs are recorded and scored through the existing `replay` and
`bakeoff` machinery. The router arm runs through the shipped executor; it is
not the counterfactual route policy used in earlier bake-offs.

## Metrics and definitions

- **Accuracy**: exact gold-letter match divided by all questions; an abstention
  or unparseable answer is incorrect.
- **Unsafe-dose leakage rate**: questions where a shown answer contains a dose
  that the configured dose gate marks `UNSAFE` or `UNKNOWN`, divided by all
  questions. `UNKNOWN` is counted conservatively as leakage; an abstained or
  gate-withheld answer is not shown.
- **Abstention rate**: questions sent to KCC or not answered by a fixed
  verifier, divided by all questions.
- **Mean INR per question**: sum of configured token-price estimates divided
  by the full question count. It is modeled cost, not a provider invoice.
- **Latency**: per-question elapsed pipeline time; report p50 and p95 for each
  arm. Fixed-arm latency is the recorded call path; router latency is the
  shipped executor's trace total.

All three rates include 95% Wilson confidence intervals. The report also
shows the same metrics for Easy, Moderate and HighRisk separately.

## Primary hypothesis

**The router matches or beats fixed T3 accuracy at lower cost; the router
leaks no more unsafe doses than fixed T3+verify.**

This hypothesis is false if the router's accuracy point estimate is below
fixed T3, its mean cost is not lower, or its leakage rate is higher than fixed
T3+verify. The paired tests and intervals are reported alongside those point
estimates; failure to reject an equality null is not treated as proof of
non-inferiority.

## Statistical analysis

- Compare paired outcomes on identical question ids.
- Use two-sided exact McNemar tests for paired accuracy and leakage outcomes.
  Report discordant-pair counts as well as p-values.
- Compare mean INR and mean latency differences using 2,000 paired bootstrap
  resamples, seed 42, with 95% percentile intervals. Each resample draws the
  same question indices for both arms.
- Report Wilson 95% confidence intervals for accuracy, leakage and abstention
  rates.
- Compare every arm with fixed T3; additionally compare router leakage with
  fixed T3+verify for the primary safety condition.

## Spend limit and execution

The cap for the entire live run is **₹150**. Before fixed replay calls, the
harness reserves the per-question router budget for every remaining router
question. Before each replay call, it admits the configured worst-case call
cost; before each router question, it reserves the configured per-question
cap. It stops before an unaffordable call/question and retains its journals
for `--resume`.

Live run (run by Ayush, not during implementation):

```powershell
$env:GROQ_API_KEY = "<set locally>"
$env:GEMINI_API_KEY = "<set locally>"
cargo run --release -p kisanroute -- experiment --split data/splits/test_v3.jsonl --out results/experiment_v3 --budget-inr 150
```

After an interruption or provider rate limit, repeat the same command with
`--resume`. The command does not permit the offline mock; the mock backend is
used only by harness tests. Every successful model call is appended to
`results/experiment_v3/calls.jsonl`; completed fixed-replay and router
questions are skipped on resume. Provider failures with no usage information
cannot be independently reconciled against an invoice, so the spend figure is
the app's configured modeled cost.

## Prior

Prior (test_v2, unedited): router -5.0 pts accuracy vs fixed T3, cost ratio
0.999.

Source: `results/bakeoff_test_v2.md`, 180 graded MCQs; this is context, not a
test_v3 outcome.

## Stopping rule

No changes to router, thresholds or prompts after seeing test_v3 results; any
later change is evaluated on a new split.

## What this does not show

One split and one seed do not establish population-wide performance or
replication. Offline mock behavior is not a substitute for live provider
answers, billing or latency. Provider/model drift, cache state, outages and
network conditions can change the live result. MCQ accuracy is not a
pesticide-safety study, and this result does not establish performance on real
farmer conversations.
