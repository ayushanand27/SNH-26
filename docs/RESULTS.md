# Evaluation protocol and results

Every committed result with its source file. Moved from the root README on 7 Dec 2026; content unchanged apart from link paths.

## Evaluation protocol

The goal is a fair, repeatable comparison against fixed pipelines.

1. **Benchmark.** BhashaBench-Krishi English multiple-choice questions, labelled easy, medium and hard. Our design notes record 15,405 questions (6,754 easy, 6,941 medium, 1,710 hard), to be confirmed from the downloaded file. Scoring is exact letter match. No LLM judge.
2. **Frozen split.** `prep` makes a stratified dev and test split by difficulty, ordered by sha256(seed | level | id) with `seed = 42`. The test file's sha256 is recorded in the results before any tuning. Thresholds and estimator settings are tuned on dev only.
3. **Run every tier once.** `run-tiers` runs T1 (with samples) and T3 on every question and stores the outputs (the RouterBench approach). Every policy is then replayed from the same stored answers, so comparisons are fair and cost nothing extra.
4. **Policies compared.**
   - always-T1, always-T3 (the fixed pipelines)
   - cascade: T1 → T3 on low agreement
   - oracle: cheapest tier that got the question right (an upper bound, not a real system)
   - routed: KisanRoute (estimator + plan + confidence + escalation)
5. **Metrics.** Accuracy with bootstrap 95% confidence intervals; INR per 1,000 questions (all calls counted, including samples, verification, failed calls and reasoning tokens); p50 and p95 latency; escalation rate; expected calibration error (ECE); cost versus accuracy Pareto front. All per difficulty level too.
6. **Improvement over a fixed pipeline.** `cost_saving_pct = (fixed − routed) / fixed × 100`, plus accuracy change in percentage points and p95 latency change. A saving only counts as an improvement if the accuracy interval is not worse.
7. **Safety slice.** Kisan Call Centre rows that contain a pesticide dose, hand-labelled safe or unsafe by us before looking at gate output. We report wrong doses passed by: no check, LLM-only check, and table plus LLM.

All formulas with worked examples: [docs/CALCULATIONS.md](CALCULATIONS.md).

The fresh held-out router-versus-fixed-pipeline experiment is pre-registered
in [docs/EXPERIMENT.md](EXPERIMENT.md); its test_v4 replication is
pre-registered in [docs/EXPERIMENT_V4.md](EXPERIMENT_V4.md).

## Results

All values below are copied from committed files in `results/`; none is typed by hand.

### Table 0 — Live held-out routing, deployed ladder (test_v5, n = 183)

From `results/experiment_v5/results.md` and `results/experiment_v5/derived.md` (derived rows apply the dose gate to stored answers; not live arms). Run 1 used a ₹0.50 cap that starved every escalation; the v5b rerun with the ₹4.00 cap is post-hoc and described in `docs/EXPERIMENT_V5.md`.

| Arm | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/question |
|---|--:|--:|--:|--:|
| fixed T1 | 76.0% | 9.8% | 0.0% | ₹0.0577 |
| fixed T1 + dose gate *(derived)* | 67.2% | 0.0% | 9.8% | ₹0.0577 |
| fixed T3 | 82.0% | 7.7% | 0.0% | ₹0.3023 |
| fixed T3 + dose gate *(derived)* | 76.0% | 0.0% | 7.7% | ₹0.3023 |
| fixed T3 + verify | 77.6% | 7.7% | 6.6% | ₹0.4880 |
| router as shipped (run 1, cap ₹0.50) | 31.7% | 0.0% | 64.5% | ₹0.0708 |
| router as shipped (run 2, cap ₹4.00, post-hoc) | 41.5% | 0.0% | 52.5% | ₹0.1835 |

### Table 1 — Live held-out routing (test_v3)

The pre-registered split has 201 questions, with 67 in each route class. The split hash and full report are in [`results/experiment_v3_clean/results.md`](../results/experiment_v3_clean/results.md). Accuracy intervals are Wilson 95% CIs. Cost and mean-latency differences are arm minus fixed T3, with paired-bootstrap 95% CIs (2,000 resamples).

| Arm | Accuracy (Wilson 95% CI; Δ vs fixed T3) | Unsafe-dose leakage (Wilson 95% CI) | Mean INR/q (Δ vs fixed T3; paired-bootstrap 95% CI) | Latency p50/p95 ms (Δ mean vs fixed T3; paired-bootstrap 95% CI) |
|---|---|---|---|---|
| Fixed T1 | 59.7% (52.8–66.2); −5.5 pp | 10.0% (6.5–14.9) | ₹0.0081; −₹0.0074 (−₹0.0081 to −₹0.0067) | 547/1,081; −282.3 ms (−369.6 to −194.3) |
| Fixed T3 | 65.2% (58.4–71.4); baseline | 6.5% (3.8–10.7) | ₹0.0155; baseline | 696/1,989; baseline |
| Fixed T3+verify | 55.7% (48.8–62.4); −9.5 pp | 5.0% (2.7–8.9) | ₹0.0205; +₹0.0051 (+₹0.0047 to +₹0.0055) | 1,218/2,628; +531.8 ms (+504.7 to +559.3) |
| Shipped Routed | 35.3% (29.0–42.1); −29.9 pp | 0.0% (0.0–1.9) | ₹0.0214; +₹0.0059 (+₹0.0038 to +₹0.0080) | 1,233/3,041; +496.4 ms (+370.7 to +620.6) |

The router had zero observed unsafe-dose leaks, but it did not beat fixed T3 on raw accuracy, mean cost, or mean latency. It was cheaper/faster for Easy questions (₹0.0044 vs ₹0.0127 per question; p50/p95 501/1,182 vs 604/1,605 ms). For Moderate questions it was costlier/slower (₹0.0280 vs ₹0.0162; 1,603/2,923 vs 717/1,785 ms). This is a safety trade-off, not an all-metrics win.

### Table 2 — Offline pesticide dose safety (kcc-eval, 48 cases)

The gate verdict matched the expected verdict on 48/48 authored KCC-style cases. This is an offline scripted evaluation: INR and model latency are mock figures, not a live bill or latency measurement. Source: [`results/kcc_safety_eval.md`](../results/kcc_safety_eval.md).

| Policy | Cases | Gate would block | Unsafe doses shown | INR/query (mock) | Model ms/query (mock) |
|---|---:|---:|---:|---:|---:|
| Shipped | 48 | 31 | 0 | ₹0.0042 | 1,075 |
| Calibrated | 48 | 31 | 0 | ₹0.0139 | 2,167 |
| Ungated Fixed T3 | 48 | 31 | 31 | ₹0.0037 | 900 |

### Example traces

- **Cheap tier:** “What is the sowing time for rabi maize in Bihar?” took the Easy route on the live deployment (6 Dec 2026): one T1 call, no check, 586 ms server time, stop reason `plan_complete`. The confidence field reads 1.00 only because no check ran; the page prints “not checked”.
- **Escalation and gate:** “Leaves of my tomato are curling and yellow, what disease is it and how to manage?” took the Moderate route. T1 answered, the evidence check scored support 0.14 and confidence 0.36, below the 0.8 threshold, so it escalated to T3 and a T1 recheck agreed. The answer quoted imidacloprid doses for tomato; the dose table lists imidacloprid for chilli, cotton and rice only, so the gate returned UNKNOWN, withheld the dose and handed off to KCC. 3 calls, ₹0.034, 2,141 ms (step times are the recorded call times; the live replies came from the response cache).

The tomato trace is committed as [`results/sample_trace.json`](../results/sample_trace.json) and is the example the dashboard shows before the first question. These are examples, not additional benchmark rows. The older [`results/demo_traces.json`](../results/demo_traces.json) (1 Dec 2026) was recorded with an earlier graph that ran a T1 self-check on Easy and Moderate, so do not quote it.

### test_v2: live 2-tier router vs fixed pipelines and offline cross-family policies

Splits (SHA-256 in `data/splits/*.sha256`): `dev_v2.jsonl` (240 questions) `611aba7140af976c582d71569bbc30c96a6a165ebafbb023b6d3f073ea6bf19d`; `test_v2.jsonl` (180 graded MCQs) `e1054e6f37c58fe38b69666211e2f8574c6da8057258b43d297e143a461e4ac5`. Replays: [replay_dev_v2.jsonl](../results/replay_dev_v2.jsonl), [replay_test_v2.jsonl](../results/replay_test_v2.jsonl); scores: [replay_test_v2.scores.json](../results/replay_test_v2.scores.json); report: [bakeoff_test_v2.md](../results/bakeoff_test_v2.md). T1 = gpt-oss-20b, T3 = gpt-oss-120b (Groq); second opinion `DS` = `deepseek/deepseek-v4.1-flash` via the velona.in gateway ($0.30 in / $1.20 out per 1M tokens). The calibrated cells were fitted on dev_v2 only; test_v2 was scored once.

| policy (test_v2) | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 61.1% (53.9–67.2) | 38.9% | 0.0% | 7.06 | 567 | 1049 |
| fixed T3 | 63.3% (56.1–70.0) | 36.7% | 0.0% | 13.23 | 644 | 1177 |
| fixed T3+verify | 48.9% (41.1–55.6) | 16.1% | 35.0% | 18.10 | 1145 | 1763 |
| routed T1 / T3 / T3+verify (live 2-tier router, counterfactual leg mix) | 58.3% (51.1–64.4) | 33.3% | 8.3% | 13.21 | 779 | 1592 |
| fixed tiebreak (offline; T1 ‖ T3, DS breaks a split, T3 if DS matches neither) | 71.1% (63.9–77.2) | 28.9% | 0.0% | 42.73 | 2602 | 8089 |
| calibrated (offline, abstains below a per-route threshold) | 68.9% (62.2–75.0) | 13.9% | 17.2% | 56.58 | 3489 | 9233 |

Paired bootstrap against fixed T3 (2,000 resamples, seed 42):

| policy | cost ratio (95% CI) | accuracy delta, pts (95% CI) |
|---|---|---|
| routed T1 / T3 / T3+verify | 0.999 (0.939–1.052), no significant cost gain | −5.0 (−10.0 to +0.0), no significant difference |
| fixed tiebreak | 3.230 (2.800–3.692), significantly dearer | +7.8 (+3.9 to +12.2), significantly more accurate |
| calibrated | 4.276 (3.834–4.788), significantly dearer | +5.6 (+0.6 to +10.6), significantly more accurate |

- **Calibrated** answers 82.8% of questions and is right on 83.2% of those; ECE 0.036 over its 149 shown answers (10 bins). On high-risk questions it is wrong 5.0% of the time vs 40.0% for fixed T3, at ₹83.59 vs ₹14.76 per 1,000 q.
- **Pareto front (INR vs accuracy):** fixed T1, fixed T3 and fixed tiebreak are on it; the live router and calibrated are not. Calibrated buys fewer wrong answers with abstentions and cost, which is a safety–cost trade, not a cost win.
- **Plainly:** the live router does not beat fixed T3 on cost or accuracy on test_v2. The cross-family policies are offline results on stored replies and are not wired into `serve` or `ask`.
- The row named `routed T1 / T3 / T3+verify` is a counterfactual: the live `plan_for` runs Moderate as T1 plus an evidence check, not T3 (the replay has no evidence-check leg).

### Earlier results (v1 splits)

The free-form numbers below are from `cargo run -p kisanroute -- eval` output only.

**Free-form eval, live Groq, 1 Dec 2026** (`cargo run -p kisanroute -- eval`, 12 questions in `data/eval/freeform_cases.jsonl`, keyword-scored, full traces in `results/freeform_eval.json`). Latency is the sum of step times. Twelve questions give wide error bars; treat this as a smoke-level comparison, not the headline result.

| Policy | Accuracy | ₹ total | p50 ms | p95 ms | Calls | Doses shown that the gate blocks |
|--------|---------:|--------:|-------:|-------:|------:|---------------------------------:|
| routed (KisanRoute) | 83.3% | 0.188789 | 1112 | 2481 | 26 | 0 |
| fixed: one T3 call, no checks | 75.0% | 0.151186 | 692 | 1529 | 12 | 5 |
| fixed safe: HighRisk graph for every question | 91.7% | 0.241401 | 1149 | 2254 | 26 | 0 |

Routed vs fixed safe: **21.8% cheaper**, 8.3 pp less accurate, p95 +10.1%. Routed vs one T3 call: 24.9% dearer and slower, 8.3 pp more accurate, and it shows none of the 5 doses that pipeline let through. Routed got two easy questions wrong (paddy transplanting month, khaira) where the T1 self-vote agreed with a wrong T1 answer: one cheap model judging itself is a weak check.

### Router vs fixed pipelines on the frozen splits (`bakeoff`, no API calls)

`replay` recorded, for every question of a frozen split, one T1 answer, one T3 answer and one verifier call on T3's answer, all on the same retrieved passages (live Groq, gpt-oss-20b and gpt-oss-120b). `bakeoff` then scores every policy on exactly those stored outputs, so fixed and routed pipelines are compared on identical model replies:

```sh
cargo run -p kisanroute -- --offline bakeoff --split data/splits/dev_v1.jsonl  --replay results/replay_dev_v1.jsonl --search 8
cargo run -p kisanroute -- --offline bakeoff --split data/splits/test_v1.jsonl --replay results/replay_test_v1.jsonl
```

Legs: `T1` or `T3` answers alone; `T3+verify` shows T3's answer only if the verifier accepts it, else refers the farmer to the Kisan Call Centre; `agree` runs T1 and T3 in parallel and answers only when they pick the same option. A routed policy picks a leg per route (easy / moderate / high-risk). Accuracy is over BhashaBench-Krishi MCQs only (KCC rows are free text and count for cost and latency only). "Wrong" means a wrong answer reached the farmer; "abstain" means a referral to KCC.

**Dev split (dev_v1, 100 questions, used for tuning)**

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 62.7% (49.0–76.5) | 37.3% | 0.0% | 7.72 | 627 | 922 |
| fixed T3 | 76.5% (64.7–88.2) | 23.5% | 0.0% | 15.67 | 785 | 1156 |
| fixed T3+verify | 58.8% (45.1–72.5) | 9.8% | 31.4% | 20.17 | 1345 | 1884 |
| fixed agree | 54.9% (43.1–68.6) | 7.8% | 37.3% | 23.38 | 833 | 1156 |
| routed T1 / T3 / T3+verify | 68.6% (56.8–82.4) | 19.6% | 11.8% | 14.87 | 965 | 1772 |
| routed T3+verify / T3 / agree | 64.7% (51.0–78.4) | 9.8% | 25.5% | 19.88 | 959 | 1567 |

- routed T1 / T3 / T3+verify vs fixed T3+verify: cost -26.3%, mean latency -28.3%, p95 -6.0%, accuracy +9.8 pts, wrong answers +9.8 pts, abstentions -19.6 pts.
- routed T3+verify / T3 / agree vs fixed T3+verify: cost -1.4%, mean latency -28.7%, p95 -16.9%, accuracy +5.9 pts, wrong answers +0.0 pts, abstentions -5.9 pts.

On dev, the selection rule (stated in `bakeoff::pick` before test was scored: best `accuracy − 3 × wrong rate` among the 64 routed policies at or below the fixed safe pipeline's cost) picked **routed T3+verify / T3 / agree**. On dev it matched the safe pipeline's wrong rate (9.8%). On test it did not (below).

**Test split (test_v1, 200 questions, 101 graded MCQ; scored once, policies fixed beforehand)** — from [results/bakeoff_test_v1.md](../results/bakeoff_test_v1.md):

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 58.4% (48.5–67.3) | 41.6% | 0.0% | 7.70 | 626 | 932 |
| fixed T3 | 61.4% (51.5–70.3) | 38.6% | 0.0% | 15.20 | 743 | 1110 |
| fixed T3+verify (fixed safe) | 43.6% (33.7–53.5) | 19.8% | 36.6% | 19.98 | 1290 | 1893 |
| fixed agree | 48.5% (38.6–58.4) | 18.8% | 32.7% | 22.90 | 796 | 1158 |
| routed T1 / T3 / T3+verify (counterfactual) | 52.5% (43.6–62.4) | 35.6% | 11.9% | 14.68 | 931 | 1809 |
| routed T3+verify / T3 / agree (dev pick) | 49.5% (39.6–58.4) | 31.7% | 18.8% | 19.46 | 927 | 1443 |

Paired bootstrap against fixed T3 (2,000 resamples, seed 42; same questions drawn for both policies):

| policy | cost ratio (95% CI) | verdict | accuracy delta, pts (95% CI) | verdict |
|---|---|---|---|---|
| routed T1 / T3 / T3+verify (counterfactual) | 0.966 (0.915–1.016) | no significant cost gain | −8.9 (−16.8 to −1.0) | significantly less accurate |
| routed T3+verify / T3 / agree (dev pick) | 1.280 (1.244–1.313) | significantly dearer | −11.9 (−18.5 to −6.0) | significantly less accurate |
| fixed T3+verify | 1.314 (1.299–1.333) | significantly dearer | −17.8 (−25.3 to −10.4) | significantly less accurate |

**Threshold tuner (`tune` on dev, `tune-eval` once on test).** The dev pick above has a flaw: its Moderate leg never abstains, and on test it let through 11.9 pts more wrong answers than the safe pipeline. `kisanroute tune` replaces the leg search with tunable knobs (estimator cutoffs, an escalation threshold and an abstain threshold on Platt-calibrated confidence from T1/T3 agreement and the verifier), searched on dev_v1 only under two constraints: accuracy ≥ fixed T3 − 1 pt and wrong rate ≤ fixed T3+verify. **No config of 27,783 met both on dev**, so the file says `feasible = false` and keeps the most accurate config inside the wrong-rate cap ([results/tune_dev_v1.md](../results/tune_dev_v1.md), [config.tuned.toml](../config.tuned.toml)). Scored once on test ([results/tuned_test_v1.md](../results/tuned_test_v1.md)):

| policy (test_v1) | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms |
|---|---|---|---|---|---|
| fixed T3+verify (fixed safe) | 43.6% (33.7–53.5) | 19.8% | 36.6% | 19.98 | 1290 |
| tuned | 45.5% (35.6–55.4) | 19.8% | 34.7% | 27.32 | 1297 |

The tuned router matches the safe pipeline's wrong rate with 1.9 pts more right answers, but costs 37% more per 1,000 questions; against fixed T3 its cost ratio is 1.797 (1.768–1.828) and accuracy −15.8 pts (−23.4 to −9.0). Platt scaling fitted on dev lowered calibration error on test (ECE 0.317 → 0.161 for the agreement signal, 0.198 → 0.144 after the verifier) but did not remove it: T3 was right less often on test than on dev at every raw confidence.

**What this means, plainly.**
- No routed policy beats the best fixed pipeline on cost and accuracy together. One T3 call with no checks is the most accurate (61.4%) and nearly the cheapest, but 38.6% of its answers are wrong and nothing stops them.
- Every way we found to cut wrong answers (verifier, T1/T3 agreement, thresholds) also cuts right answers, because the verifier and the agreement signal reject many correct T3 answers.
- The counterfactual router's cost difference from fixed T3 is not significant (interval crosses 1).
- What the router does deliver is outside these MCQ numbers: the dose gate (0 of the 5 unverifiable doses shown on the 12-question live check above), Hindi and brand-name routing to HighRisk, a hard rupee budget per question, and a fail-closed path for photo and voice input.
- 101 graded questions give intervals of about ±10 pts on accuracy; the paired intervals above are the ones to read.
