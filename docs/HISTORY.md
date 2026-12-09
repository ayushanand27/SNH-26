# Earlier results (test_v1 to test_v4)

Results from earlier builds and ladders, kept for the record. They used the Groq reference ladder (`config.toml`, gpt-oss-20b / gpt-oss-120b) unless a section says otherwise, and the routing rules of their time, not the current design. Current results: [RESULTS.md](RESULTS.md). Every number comes from the file each section names.

## Contents

| Section | What it holds | Source |
|---|---|---|
| First protocol (v1) | How the first comparison was set up | this file |
| test_v3 live routing | Router vs fixed pipelines, 201 questions | [`results/experiment_v3_clean/results.md`](../results/experiment_v3_clean/results.md) |
| Example traces | Two single-question walk-throughs | [`results/sample_trace.json`](../results/sample_trace.json) |
| test_v2 | Live 2-tier router and offline cross-family policies | [`results/bakeoff_test_v2.md`](../results/bakeoff_test_v2.md) |
| v1 splits | Free-form eval, bakeoff, threshold tuner | [`results/bakeoff_test_v1.md`](../results/bakeoff_test_v1.md) |
| test_v3 follow-ups | Abstention finding, RouteLite, price correction | this file |

## The first evaluation protocol (v1)

Goal: a fair, repeatable comparison against fixed pipelines.

```mermaid
flowchart LR
    A[Frozen dev and test split] --> B[Run each tier once, store outputs]
    B --> C[Replay every policy on stored answers]
    C --> D[Score: accuracy, cost, latency, calibration]
    D --> E[Safety slice on KCC dose rows]
```

| Step | What is done |
|---|---|
| Benchmark | BhashaBench-Krishi English multiple-choice questions, labelled easy, medium, hard. Design notes record 15,405 questions (6,754 easy, 6,941 medium, 1,710 hard), to be confirmed from the downloaded file. Exact letter match, no LLM judge |
| Frozen split | `prep` makes a stratified dev and test split, ordered by sha256(seed, level, id) with `seed = 42`. The test file hash is recorded before any tuning. Thresholds are tuned on dev only |
| Run every tier once | `run-tiers` runs T1 (with samples) and T3 on every question and stores outputs (the RouterBench approach). Policies replay from those answers, so comparisons are fair and free |
| Policies | always-T1, always-T3; cascade (T1 to T3 on low agreement); oracle (cheapest tier that was right, an upper bound, not a real system); routed (estimator, plan, confidence, escalation) |
| Metrics | Accuracy with bootstrap 95% CI; INR per 1,000 questions (all calls counted); p50 and p95 latency; escalation rate; ECE; cost-accuracy Pareto front. Also per difficulty level |
| Improvement | `cost_saving_pct = (fixed - routed) / fixed x 100`, plus accuracy change in points and p95 change. A saving counts only if the accuracy interval is not worse |
| Safety slice | KCC rows with a pesticide dose, hand-labelled safe or unsafe before looking at gate output. Wrong doses passed by: no check, LLM-only check, table plus LLM |

Formulas with worked examples: [CALCULATIONS.md](CALCULATIONS.md). Pre-registrations: [EXPERIMENT.md](EXPERIMENT.md) (test_v3) and [EXPERIMENT_V4.md](EXPERIMENT_V4.md) (test_v4 replication).

## test_v3: live held-out routing

| Item | Detail |
|---|---|
| Split | Pre-registered, 201 questions, 67 per route class |
| Report | [`results/experiment_v3_clean/results.md`](../results/experiment_v3_clean/results.md) |
| Intervals | Wilson 95% CIs for accuracy. Cost and latency differences are arm minus fixed T3, paired bootstrap 95% CIs (2,000 resamples) |

| Arm | Accuracy (Wilson 95% CI; Δ vs fixed T3) | Unsafe-dose leakage (Wilson 95% CI) | Mean INR/q (Δ vs fixed T3; paired-bootstrap 95% CI) | Latency p50/p95 ms (Δ mean vs fixed T3; paired-bootstrap 95% CI) |
|---|---|---|---|---|
| Fixed T1 | 59.7% (52.8–66.2); −5.5 pp | 10.0% (6.5–14.9) | ₹0.0081; −₹0.0074 (−₹0.0081 to −₹0.0067) | 547/1,081; −282.3 ms (−369.6 to −194.3) |
| Fixed T3 | 65.2% (58.4–71.4); baseline | 6.5% (3.8–10.7) | ₹0.0155; baseline | 696/1,989; baseline |
| Fixed T3+verify | 55.7% (48.8–62.4); −9.5 pp | 5.0% (2.7–8.9) | ₹0.0205; +₹0.0051 (+₹0.0047 to +₹0.0055) | 1,218/2,628; +531.8 ms (+504.7 to +559.3) |
| Shipped Routed | 35.3% (29.0–42.1); −29.9 pp | 0.0% (0.0–1.9) | ₹0.0214; +₹0.0059 (+₹0.0038 to +₹0.0080) | 1,233/3,041; +496.4 ms (+370.7 to +620.6) |

| Route | Router | Fixed T3 |
|---|---|---|
| Easy: ₹ per question | 0.0044 | 0.0127 |
| Easy: p50/p95 ms | 501/1,182 | 604/1,605 |
| Moderate: ₹ per question | 0.0280 | 0.0162 |
| Moderate: p50/p95 ms | 1,603/2,923 | 717/1,785 |

The router had zero observed unsafe-dose leaks, but it did not beat fixed T3 on raw accuracy, mean cost or mean latency. It is a safety trade-off, not an all-metrics win.

## Example traces from earlier builds

| Case | Route | What happened |
|---|---|---|
| "What is the sowing time for rabi maize in Bihar?" (live, 6 Dec 2026) | Easy | One T1 call, no check, 586 ms server time, stop reason `plan_complete`. Confidence reads 1.00 only because no check ran; the page prints "not checked" |
| "Leaves of my tomato are curling and yellow, what disease is it and how to manage?" | Moderate | T1 answered. Evidence support 0.14, confidence 0.36, below the 0.8 threshold, so it escalated to T3 and a T1 recheck agreed. The answer quoted imidacloprid doses for tomato, but the dose table lists imidacloprid for chilli, cotton and rice only, so the gate returned UNKNOWN, withheld the dose and handed off to KCC. 3 calls, ₹0.034, 2,141 ms (recorded call times; live replies came from the response cache) |

The tomato trace is [`results/sample_trace.json`](../results/sample_trace.json), the example the dashboard shows before the first question. These are examples, not benchmark rows. The older [`results/demo_traces.json`](../results/demo_traces.json) (1 Dec 2026) came from an earlier graph that ran a T1 self-check on Easy and Moderate, so do not quote it.

## test_v2: live 2-tier router and offline cross-family policies

| Item | Detail |
|---|---|
| `dev_v2.jsonl` | 240 questions, SHA-256 `611aba7140af976c582d71569bbc30c96a6a165ebafbb023b6d3f073ea6bf19d` (hashes in `data/splits/*.sha256`) |
| `test_v2.jsonl` | 180 graded MCQs, SHA-256 `e1054e6f37c58fe38b69666211e2f8574c6da8057258b43d297e143a461e4ac5` |
| Replays | [dev](../results/replay_dev_v2.jsonl), [test](../results/replay_test_v2.jsonl), [scores](../results/replay_test_v2.scores.json) |
| Report | [bakeoff_test_v2.md](../results/bakeoff_test_v2.md) |
| Models | T1 gpt-oss-20b, T3 gpt-oss-120b (Groq). Second opinion `DS` = `deepseek/deepseek-v4.1-flash` via the velona.in gateway ($0.30 in / $1.20 out per 1M tokens) |
| Fitting | Calibrated cells fitted on dev_v2 only. test_v2 scored once |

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

| Point | Detail |
|---|---|
| Calibrated policy | Answers 82.8% of questions, right on 83.2% of those. ECE 0.036 over 149 shown answers (10 bins). On high-risk questions wrong 5.0% vs 40.0% for fixed T3, at ₹83.59 vs ₹14.76 per 1,000 q |
| Pareto front | Fixed T1, fixed T3 and fixed tiebreak are on it. The live router and calibrated are not. Calibrated buys fewer wrong answers with abstentions and cost: a safety-cost trade, not a cost win |
| Plainly | The live router does not beat fixed T3 on cost or accuracy on test_v2. The cross-family policies are offline results on stored replies, not wired into `serve` or `ask` |
| Counterfactual row | `routed T1 / T3 / T3+verify` is a counterfactual. Live `plan_for` runs Moderate as T1 plus an evidence check, not T3 (the replay has no evidence-check leg) |

## v1 splits: free-form eval, bakeoff and tuner

### Free-form eval (live Groq, 1 Dec 2026)

| Item | Detail |
|---|---|
| Command | `cargo run -p kisanroute -- eval` |
| Cases | 12 questions in `data/eval/freeform_cases.jsonl`, keyword-scored |
| Traces | `results/freeform_eval.json` |
| Latency | Sum of step times |
| Reading | Twelve questions give wide error bars. A smoke-level comparison, not the headline result |

| Policy | Accuracy | ₹ total | p50 ms | p95 ms | Calls | Doses shown that the gate blocks |
|--------|---------:|--------:|-------:|-------:|------:|---------------------------------:|
| routed (KisanRoute) | 83.3% | 0.188789 | 1112 | 2481 | 26 | 0 |
| fixed: one T3 call, no checks | 75.0% | 0.151186 | 692 | 1529 | 12 | 5 |
| fixed safe: HighRisk graph for every question | 91.7% | 0.241401 | 1149 | 2254 | 26 | 0 |

| Comparison | Result |
|---|---|
| Routed vs fixed safe | 21.8% cheaper, 8.3 pp less accurate, p95 +10.1% |
| Routed vs one T3 call | 24.9% dearer and slower, 8.3 pp more accurate, shows none of the 5 doses that pipeline let through |
| Routed misses | Two easy questions (paddy transplanting month, khaira): the T1 self-vote agreed with a wrong T1 answer. One cheap model judging itself is a weak check |

### Router vs fixed pipelines on the frozen splits (`bakeoff`, no API calls)

`replay` recorded, per question of a frozen split, one T1 answer, one T3 answer and one verifier call on T3's answer, on the same retrieved passages. `bakeoff` scores every policy on those stored outputs, so fixed and routed pipelines see identical replies:

```sh
cargo run -p kisanroute -- --offline bakeoff --split data/splits/dev_v1.jsonl  --replay results/replay_dev_v1.jsonl --search 8
cargo run -p kisanroute -- --offline bakeoff --split data/splits/test_v1.jsonl --replay results/replay_test_v1.jsonl
```

| Leg | Behaviour |
|---|---|
| `T1`, `T3` | Answer alone |
| `T3+verify` | Shows T3's answer only if the verifier accepts it, else refers to the Kisan Call Centre |
| `agree` | Runs T1 and T3 in parallel, answers only when they pick the same option |
| Routed policy | Picks a leg per route (easy, moderate, high-risk) |

Accuracy covers BhashaBench-Krishi MCQs only (KCC rows are free text and count for cost and latency). "Wrong" means a wrong answer reached the farmer. "Abstain" means a referral to KCC.

#### Dev split (dev_v1, 100 questions, used for tuning)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 62.7% (49.0–76.5) | 37.3% | 0.0% | 7.72 | 627 | 922 |
| fixed T3 | 76.5% (64.7–88.2) | 23.5% | 0.0% | 15.67 | 785 | 1156 |
| fixed T3+verify | 58.8% (45.1–72.5) | 9.8% | 31.4% | 20.17 | 1345 | 1884 |
| fixed agree | 54.9% (43.1–68.6) | 7.8% | 37.3% | 23.38 | 833 | 1156 |
| routed T1 / T3 / T3+verify | 68.6% (56.8–82.4) | 19.6% | 11.8% | 14.87 | 965 | 1772 |
| routed T3+verify / T3 / agree | 64.7% (51.0–78.4) | 9.8% | 25.5% | 19.88 | 959 | 1567 |

| Routed policy vs fixed T3+verify | Cost | Mean latency | p95 | Accuracy | Wrong | Abstain |
|---|--:|--:|--:|--:|--:|--:|
| T1 / T3 / T3+verify | -26.3% | -28.3% | -6.0% | +9.8 pts | +9.8 pts | -19.6 pts |
| T3+verify / T3 / agree | -1.4% | -28.7% | -16.9% | +5.9 pts | +0.0 pts | -5.9 pts |

The selection rule (stated in `bakeoff::pick` before test was scored: best `accuracy - 3 x wrong rate` among the 64 routed policies at or below the fixed safe pipeline's cost) picked **routed T3+verify / T3 / agree**. On dev it matched the safe pipeline's wrong rate (9.8%). On test it did not.

#### Test split (test_v1, 200 questions, 101 graded MCQ; scored once, policies fixed beforehand)

From [results/bakeoff_test_v1.md](../results/bakeoff_test_v1.md):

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

#### Threshold tuner (`tune` on dev, `tune-eval` once on test)

| Item | Detail |
|---|---|
| Problem | The dev pick's Moderate leg never abstains. On test it let through 11.9 pts more wrong answers than the safe pipeline |
| Fix tried | `kisanroute tune` replaces the leg search with tunable knobs: estimator cutoffs, an escalation threshold and an abstain threshold on Platt-calibrated confidence from T1/T3 agreement and the verifier |
| Search | dev_v1 only, under two constraints: accuracy >= fixed T3 - 1 pt, wrong rate <= fixed T3+verify |
| Outcome | **No config of 27,783 met both on dev.** The file says `feasible = false` and keeps the most accurate config inside the wrong-rate cap ([tune_dev_v1.md](../results/tune_dev_v1.md), [config.tuned.toml](../config.tuned.toml)) |
| Test | Scored once: [tuned_test_v1.md](../results/tuned_test_v1.md) |

| policy (test_v1) | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms |
|---|---|---|---|---|---|
| fixed T3+verify (fixed safe) | 43.6% (33.7–53.5) | 19.8% | 36.6% | 19.98 | 1290 |
| tuned | 45.5% (35.6–55.4) | 19.8% | 34.7% | 27.32 | 1297 |

| Reading | Detail |
|---|---|
| vs safe pipeline | Same wrong rate, 1.9 pts more right answers, 37% more cost per 1,000 questions |
| vs fixed T3 | Cost ratio 1.797 (1.768-1.828), accuracy -15.8 pts (-23.4 to -9.0) |
| Calibration | Platt scaling fitted on dev lowered test ECE (0.317 to 0.161 for the agreement signal, 0.198 to 0.144 after the verifier) but did not remove it. T3 was right less often on test than on dev at every raw confidence |

### What this means, plainly

| Finding | Detail |
|---|---|
| No routed policy wins | None beats the best fixed pipeline on cost and accuracy together. One T3 call with no checks is the most accurate (61.4%) and nearly the cheapest, but 38.6% of its answers are wrong and nothing stops them |
| Safety costs accuracy | Every way found to cut wrong answers (verifier, T1/T3 agreement, thresholds) also cuts right answers, because they reject many correct T3 answers |
| Cost gap | The counterfactual router's cost difference from fixed T3 is not significant (interval crosses 1) |
| What the router does deliver | Outside these MCQ numbers: the dose gate (0 of the 5 unverifiable doses shown in the 12-question live check), Hindi and brand-name routing to HighRisk, a hard rupee budget per question, a fail-closed path for photo and voice |
| Precision | 101 graded questions give about +/-10 pts on accuracy. Read the paired intervals |

## test_v3 follow-ups (6 Dec 2026)

These describe the multi-tier router of that date, not the current design.

### Abstention finding and RouteLite

| Topic | Detail |
|---|---|
| Finding (test_v3, n = 201) | The shipped router's abstention is not selective. It answered 112 of 201 at 63.4% accuracy, against 66.1% for fixed T3 on the same 112. On the 89 it refused, fixed T3 was 64.0% correct. All 13 fixed-T3 unsafe-dose leaks fall on questions the router answered, so the 0.0% leakage comes from the dose gate, not abstaining. The evidence check is unrelated to whether an MCQ answer is correct. Abstention is therefore not claimed as a safety mechanism |
| RouteLite | `config.lite.toml`, `routing.lite = true`, off in the shipped `config.toml`. Moderate still escalates T1 to T3 when evidence support is low, with no recheck call. HighRisk is one T3 answer plus the dose gate, no verify call. No refusal on confidence or evidence alone: a low-confidence answer carries a note pointing to the local agriculture officer and the Kisan Call Centre. Output guard and dose gate unchanged. Committed before any result existed (`4ab0644`) and run once on test_v4. Whatever it gives is reported, including a loss |
| Derived rows | A "fixed T3 + dose gate" row is computed from stored fixed-T3 answers by applying the gate offline. Always labelled derived, never a live arm |
| Baselines | Each fixed arm gets the same BM25 top-5 passages and prompt as the router, so the comparison is against always-RAG pipelines. There is no middle tier, so no always-RAG + medium arm |

Derived rows on test_v3 (`results/experiment_v3_clean/derived.md`, from stored answers):

| Arm | Accuracy | Leakage | ₹/q | p50 ms |
|---|--:|--:|--:|--:|
| Fixed T3 + dose gate | 60.7% | 0.0% | 0.0155 | 696 |
| Fixed T3+verify + dose gate | 51.7% | 0.0% | n/a | n/a |
| Shipped router | 35.3% | 0.0% | 0.0214 | 1233 |

On test_v3 the router is strictly worse than the simplest safe baseline. By route: Easy 65.7%, Moderate 13.4% (77.6% abstained), HighRisk 26.9% (55.2% abstained). Moderate escalated T1 to T3 on 93.8% of questions (HighRisk 34.3%, Easy 0%), because KCC passage support is almost always low on MCQs, so Moderate is T1 + T3 nearly every time.

Still missing:

| Gap | Detail |
|---|---|
| Ablations | Without evidence check, without dose gate, without escalation |
| Risk-coverage curve | Not available for the shipped router (confidence not stored per row) |
| Second model family | DeepSeek used only in the offline calibrated replay |
| Photo and voice | Untested live |

### Price correction (found 6 Dec 2026)

The committed cost figures used an older price table.

| Model | Groq published ($ per 1M in / out) | `config.toml` when runs were recorded |
|---|---|---|
| gpt-oss-20b | 0.17 / 0.36 | 0.075 / 0.30 |
| gpt-oss-120b | 0.33 / 0.71 | 0.15 / 0.60 |

Source: console.groq.com/docs/models, read 6 Dec 2026. Every ₹ figure in the test_v1 to test_v3 runs is about 1.7 to 1.8 times too low in absolute terms. `scripts/recost.py` re-derives cost from stored billed token counts (it first reproduces the old stored figures exactly):

| test_v3 arm | Stored ₹/q | Re-costed ₹/q |
|---|--:|--:|
| Fixed T1 | 0.0081 | 0.0143 |
| Fixed T3 | 0.0155 | 0.0272 |
| Fixed T3+verify | 0.0205 | 0.0354 |
| Router | 0.0214 | about 0.037 (use the x1.73 ratio, since the script differs 8% from the stored figure) |

Every arm scales by nearly the same factor, so comparisons between arms do not change. Read older absolute rupee figures with that factor.
