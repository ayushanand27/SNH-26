# Pre-registration: held-out test_v4 replication

Registered 4 December 2026, before any test_v4 split or model outputs were
created.

Harness note (4 December 2026): Amendment 1 to the test_v3 protocol adds
explicit provider-failure handling, bounded retries honoring `Retry-After`,
and `--resume` retries. It does not change this protocol's arms, split,
metrics, thresholds, tests, or ₹150 cap; the router is not tuned on test
splits.

## Amendment 1 — 6 December 2026 (written before any v4 router output exists)

Written after the test_v3 result and before any v4 router row was produced. At the time of writing about 130 of 201 fixed-arm (T1, T3, verify) replay rows had been recorded; fixed arms do not depend on the router, so they are unaffected.

**What changes.** test_v3 showed the shipped router at 35.3% accuracy and 44.3% abstention, with 0.0% leakage coming from the dose gate (see `results/experiment_v3_clean/derived.md`). A second router policy, **RouteLite**, was frozen in commit `4ab0644` (`routing.lite = true`, shipped as `config.lite.toml`) before any v4 router output. It keeps T1 to T3 escalation on Moderate, drops the HighRisk verify call and the post-escalation recheck, and removes refusal on confidence or evidence alone. The dose gate and output guard are unchanged.

**Arms on test_v4 after this amendment.**

1. Router as shipped (`config.toml`), exactly as registered above. Run second, reusing the recorded fixed-arm rows (copy `replay.jsonl` and `calls.jsonl` into a new `--out` directory and pass `--resume`).
2. **RouteLite** (`config.lite.toml`), added by this amendment. Run first, in `results/experiment_v4_lite`.
3. Fixed T1, fixed T3, fixed T3+verify, as registered.
4. Derived rows (fixed arm + dose gate) computed by `scripts/derived_analysis.py` from stored answers; labelled derived, never presented as live arms.
5. Offline policies scored from a replay with a second-family answer (`replay --extra DS`, then `bakeoff` with cells fitted on dev_v2 only): fixed tiebreak and calibrated, as in test_v2. These are counterfactual replay scores, not live arms.

**Hypotheses.** The primary hypothesis above is unchanged and applies to the shipped router. The same statement is applied separately to RouteLite and reported whatever the outcome. Because there are now two router arms, a result on either is read as one of two comparisons, not as a single pre-declared test.

**Not changed.** Split, seed, metrics, statistical analysis, ₹150 cap per run and the stopping rule. No router, threshold or prompt changes after this amendment; a further change needs a new split. Cost figures in the run use `config.toml` prices as recorded at run time (an older table than Groq's current one); `scripts/recost.py` converts to published prices afterwards and is reported separately.

## Amendment 2 — 6 December 2026 (execution disclosures; no change to arms, split, metrics or thresholds)

Written after the v4 runs were underway, to say exactly what happened during execution. Nothing here changes a registered arm, the split, a metric, a threshold or the ₹150 cap.

1. **Two hosts for the same models.** The first 133 router rows were produced through Groq; the rest through Velona, an OpenAI-compatible host, with the same model names and the same prompts (`config.lite.velona.toml` differs from `config.lite.toml` only in host and key; a test checks this). Prices in the run follow the table recorded at run time.
2. **Concurrent runs.** Two runs wrote to the same output files for a while. Duplicate and torn rows were removed afterwards; the originals are kept as `results/calls_v4_lite.bak` and `results/router_v4_lite.bak`.
3. **The shipped-router arm is unfinished.** It stopped after repeated Velona network errors (about 05:11 UTC, 6 December) and was not resumed. Its partial rows are in `results/experiment_v4_shipped/` and are not used for any claim. It is reported as unfinished, not as a result.
4. **What replaces it.** A new, separately registered experiment (`docs/EXPERIMENT_V5.md`) on a new frozen split (`test_v5`) tests one router shape against fixed baselines. v4 numbers are not mixed into v5.

## Question

Does the shipped KisanRoute router show a measurable improvement over fixed
pipelines on a fresh, held-out set of labelled BhashaBench-Krishi MCQs, in
replication of the test_v3 experiment?

## Frozen sample

Use only clean, labelled `bbk` MCQs from `data/raw/bbk_raw.jsonl`. Exclude
every row in `dev_v1`, `dev_v2`, `test_v1`, `test_v2` and `test_v3` by both id
and normalized question text; verify each split hash before sampling. Use the
existing deterministic order, `sha256(seed|route|source|id)` ascending, then
id, with seed `20261205`. Target 67 questions per route (Easy, Moderate and
HighRisk); if any route has fewer than 67 eligible questions, use the largest
equal count available across all three routes. Record the selected count per
route, seed and all five source split hashes in `data/splits/test_v4.json`.
The JSONL and its SHA-256 sidecar are immutable.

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
- Report test_v3 and test_v4 results separately first. Then report a pooled
  analysis over both splits (`n` = test_v3 plus test_v4), using the same paired
  tests, bootstrap procedure, confidence intervals and comparisons above. This
  pooled analysis is pre-decided and will be reported regardless of either
  split's results.

## Spend limit and execution

The proposed cap for the entire v4 run is **₹150**. Before fixed replay calls,
the harness reserves the per-question router budget for every remaining
router question. Before each replay call, it admits the configured worst-case
call cost; before each router question, it reserves the configured
per-question cap. It stops before an unaffordable call/question and retains
its journals for `--resume`.

The router, configuration and prompts used for v4 must be byte-identical to
those at the commit used for test_v3. The test_v3 baseline commit captured for
this registration is `678108d551e5c3ea67caef7707ae50e950bf4f66` (recorded with
`git rev-parse HEAD`). On the day of the v4 live run, record the run commit
with `git rev-parse HEAD` and verify the router, configuration and prompt
files against that test_v3 baseline before starting.

Live run (run by Ayush, not during implementation):

```powershell
$env:GROQ_API_KEY = "<set locally>"
$env:GEMINI_API_KEY = "<set locally>"
cargo run --release -p kisanroute -- experiment --split data/splits/test_v4.jsonl --out results/experiment_v4 --budget-inr 150
```

After an interruption or provider rate limit, repeat the same command with
`--resume`. The command does not permit the offline mock; the mock backend is
used only by harness tests. Every successful model call is appended to
`results/experiment_v4/calls.jsonl`; completed fixed-replay and router
questions are skipped on resume. Provider failures with no usage information
cannot be independently reconciled against an invoice, so the spend figure is
the app's configured modeled cost.

## Prior

Prior (test_v2, unedited): router -5.0 pts accuracy vs fixed T3, cost ratio
0.999.

Source: `results/bakeoff_test_v2.md`, 180 graded MCQs; this is context, not a
test_v4 outcome.

## Stopping rule

No changes to router, thresholds or prompts after seeing test_v4 results; any
later change is evaluated on a new split. No changes to the router after either
result; a change needs a new split.

## What this does not show

Two splits and one seed do not establish population-wide performance or
replication across all datasets. Offline mock behavior is not a substitute for
live provider answers, billing or latency. Provider/model drift, cache state,
outages and network conditions can change the live result. MCQ accuracy is
not a pesticide-safety study, and this result does not establish performance
on real farmer conversations.
