# Every calculation in KisanRoute, step by step

Each section gives the formula, then a worked example.

| Section | Topic |
|---|---|
| 1 | Cost of one model call |
| 2 | INR per 1,000 questions |
| 3 | Percentile latency (p50, p95) |
| 4 | Complexity estimator score and route |
| 5 | Escalation ladder ordering |
| 6 | Budget per route |
| 7 | Answer parsing and vote agreement |
| 8 | Cascade cost and latency |
| 9 | Accuracy and bootstrap confidence interval |
| 10 | Expected Calibration Error (ECE) |
| 11 | Pareto front |
| 12 | Improvement over a fixed pipeline |
| 13 | Dose normalisation |
| 14 | BM25 retrieval score |
| 15 | Token-budget check for the evaluation run |

| Rule for this file | Detail |
|---|---|
| Prices and rates | Worked examples use the frozen reference config `config.toml` (Groq's models page and Wise, 1 Dec 2026) so they stay reproducible. Live prices are in `config.live.toml` and [MODELS.md](MODELS.md). The formulas are the same |
| Constants not final | The section says "see <file>" and gives the formula only |
| Illustrative numbers | Examples needing token counts or accuracies we have not measured are marked **illustrative**. They show the arithmetic, not results |

Prices used, from the frozen default `config.toml` (the legacy ladder, not the deployed Gemini + DeepSeek design in `config.live.toml`):

| Tier | Model | USD per 1M input | USD per 1M output | price_in + price_out |
|------|-------|-----------------:|------------------:|---------------------:|
| T1 | openai/gpt-oss-20b | 0.075 | 0.30 | 0.375 |
| T3 | openai/gpt-oss-120b | 0.15 | 0.60 | 0.75 |
| T2 | qwen/qwen3.8-27b (preview) | 0.80 | 4.00 | 4.80 |

Exchange rate: `usd_to_inr = 92.35` (Wise mid-market, 2026-12-01).

---

## 1. Cost of one model call (USD and INR)

Code: `crates/core/src/cost.rs`, `cost_usd` and `CallRecord::new`.

Formula:

```text
usd = (tokens_in × price_in_per_1m + tokens_out × price_out_per_1m) / 1,000,000
inr = usd × usd_to_inr
```

`tokens_out` is the provider's own count. For gpt-oss models it includes hidden reasoning tokens. If we counted only the visible answer, we would under-report cost.

Worked example, T1, 1,000 tokens in and 500 tokens out:

1. Input part: 1,000 × 0.075 = 75
2. Output part: 500 × 0.30 = 150
3. Sum: 75 + 150 = 225
4. Divide by one million: 225 / 1,000,000 = **$0.000225**
5. To rupees: 0.000225 × 92.35 = **₹0.02078** (exactly 0.02077875)

The same 1,000 in and 500 out on the other tiers:

| Tier | Input part | Output part | USD | INR |
|------|-----------:|------------:|----:|----:|
| T1 | 1,000 × 0.075 = 75 | 500 × 0.30 = 150 | 0.000225 | 0.02078 |
| T3 | 1,000 × 0.15 = 150 | 500 × 0.60 = 300 | 0.000450 | 0.04156 |
| T2 | 1,000 × 0.80 = 800 | 500 × 4.00 = 2,000 | 0.002800 | 0.25858 |

So for the same tokens, T3 costs 2× T1, and T2 costs about 12.4× T1 and about 6.2× T3.

A cached call keeps the cost it would have had (`cached = true` in the log). Eval tables therefore show what a route really costs, even when a re-run spent nothing.

## 2. INR per 1,000 questions

Code: `cost.rs`, `summarise`, field `inr_per_1000_questions`.

Formula:

```text
inr_per_1000 = total_inr / number_of_distinct_questions × 1000
```

We divide by questions, not calls. One question can need several calls (self-check samples, escalation, verification). Dividing by calls would hide that.

Worked example (**illustrative**: assumes every call is 1,000 in and 500 out):

- Always-T1, one call per question: ₹0.02078 × 1000 = **₹20.78 per 1,000 questions**
- Always-T3: ₹0.04156 × 1000 = **₹41.56**
- Always-T2: ₹0.25858 × 1000 = **₹258.58**

Example with several calls: 10 questions, 25 calls, total ₹0.80. Then 0.80 / 10 × 1000 = ₹80 per 1,000 questions.

## 3. Percentile latency (p50, p95)

Code: `cost.rs`, `percentile`. Same rule as NumPy's default (linear interpolation).

Formula:

```text
sort the values v[0..n-1]
rank = q / 100 × (n − 1)
lo = floor(rank), hi = ceil(rank)
result = v[lo] + (v[hi] − v[lo]) × (rank − lo)
```

Worked example, values 1, 2, ..., 20 and q = 95:

1. n = 20, so n − 1 = 19
2. rank = 0.95 × 19 = 18.05
3. lo = 18, which holds the value 19. hi = 19, which holds the value 20
4. result = 19 + (20 − 19) × 0.05 = **19.05**

p95 means 1 call in 20 is slower than this. An empty list returns 0.0. This exact case is a doctest in `cost.rs`.

## 4. Complexity estimator score and route

Code: `crates/core/src/estimator.rs`, `estimate`. The weights and cut-offs are set in that file. They are not final at the time of writing, so see the file for the real values.

Inputs (`Features`):

| Feature | Type | Meaning |
|---------|------|---------|
| `words` | count | Number of words in the question |
| `has_devanagari` | yes/no | Question contains Hindi script |
| `dose_or_chemical` | yes/no | Mentions a pesticide name, a dose, or units like ml, g, per acre |
| `multi_part` | yes/no | More than one question in one message |
| `numeric` | yes/no | Contains numbers |
| `domain_terms` | count | Agriculture terms found from a word list |

Formula shape:

```text
score = Σ weight_i × feature_i          (yes = 1, no = 0)
route = HighRisk   if dose_or_chemical is yes   (hard safety floor, ignores score)
        Moderate   if score ≥ moderate_cut
        Easy       otherwise
```

The safety floor matters: a dose question always takes the HighRisk route, whatever the score says.

Worked example (**illustrative weights**: 0.1 per word, 1 for every other feature, only to show the arithmetic):

Question: "What is the dose of imidacloprid for cotton per acre?"

- Features: words = 10, dose_or_chemical = 1, multi_part = 0, numeric = 0, domain_terms = 2 (cotton, imidacloprid), has_devanagari = 0
- score = 0.1 × 10 + 1 × 1 + 1 × 0 + 1 × 0 + 1 × 2 + 1 × 0 = 1 + 1 + 2 = 4.0
- dose_or_chemical is yes, so the route is **HighRisk**, whatever the cut-off.

`Estimate.reasons` records each rule that fired, in plain words, so the trace explains the choice.

## 5. Escalation ladder ordering

Code: `crates/core/src/plan.rs`, `escalation_ladder`.

Formula: sort tiers by `price_in_per_1m_usd + price_out_per_1m_usd`, cheapest first.

Worked example from `config.toml`:

1. T1: 0.075 + 0.30 = 0.375
2. T3: 0.15 + 0.60 = 0.75
3. T2: 0.80 + 4.00 = 4.80

Ladder (legacy Groq reference config, not the live design): **T1 → T3 → T2**.

Why the names look out of order: T2 was planned as the middle tier, but Groq prices it above T3. We escalate by measured price, not by name. T2 was kept as a different-family second opinion (Qwen, not gpt-oss) in the legacy ladder; the live build uses Gemini 3.8 Flash as T2 and answers every route with it, useful for verification. Whether to keep it is an open decision (see `docs/DECISIONS.md`).

Note: summing the two prices treats input and output as equally weighted. A real question may use more output tokens than input. If a tie or near-tie ever appears, the order should be checked with real token counts from the call log.

## 6. Budget per route

Code: `plan.rs`, `Plan.budget_inr`. The exact token assumptions are set in that file.

Formula:

```text
budget_inr = Σ over model nodes in the plan of expected_cost(node)
expected_cost(node) = (expected_in × price_in + expected_out × price_out) / 1,000,000 × usd_to_inr × calls_in_node
Retrieve, DoseGate and Stop cost ₹0 in model fees (they run locally).
```

Worked example (**illustrative**: 1,000 in and 500 out per call):

| Route | Planned nodes | Model cost |
|-------|---------------|-----------:|
| Easy | Answer(T1) → Stop | ₹0.02078 |
| Moderate | Retrieve → Answer(T1) → SelfCheck(T1, 2 extra samples) → Stop | 3 × ₹0.02078 = ₹0.06234 |
| HighRisk | Retrieve → Answer(T3) → Verify(T2) → DoseGate → Stop | ₹0.04156 + ₹0.25858 = ₹0.30014 |

*Illustrative only.* This table predates the earlier removal of T2 and the removal of T2. The shipped plans are Easy: Answer(T1) → Stop; Moderate: Retrieve → Answer(T1) → EvidenceCheck → Stop (the check is code, no model call); HighRisk: Retrieve → Answer(T3) → Verify(T1) → DoseGate → Stop. Live traces on 6 Dec 2026 show planned budgets of ₹0.0152 for Easy and ₹0.0610 for Moderate, escalation reserve included.

Two things this example shows:

- In HighRisk, the T2 verify call is about 86% of the cost (0.25858 / 0.30014).
- Three T1 calls (₹0.06234) cost more than one T3 call (₹0.04156) at the same token counts. So the self-check only saves money if T1 uses fewer tokens than T3 in practice, or if fewer samples are used. We must check this on real call logs, not assume it.

Retrieval adds the retrieved passages to the input tokens, so a Moderate answer call costs more input than an Easy one.

## 7. Answer parsing and vote agreement

Code: `crates/core/src/confidence.rs`, `parse_letter`, `vote`, `should_escalate`.

`parse_letter` takes the last "Answer: X" in the text, and also accepts forms like "(b)" and "**B**". If nothing parses, the letter is `None`.

Vote formula:

```text
winner = the letter seen most often (ties go to the letter seen first)
agreement = (number of samples equal to winner) / (number of samples)
```

Worked example, samples B, B, C:

1. Counts: B = 2, C = 1
2. Winner: B
3. agreement = 2 / 3 = **0.667**

Escalation rule:

```text
escalate if agreement < threshold
```

Important: with 3 samples, agreement can only be 1/3, 2/3 or 1. A threshold of 0.67 escalates on 2/3 (0.6667 < 0.67). A threshold of 0.66 does not. So pick a threshold between the possible values (for example 0.5 or 0.8), never one that sits on top of 2/3. The threshold is chosen on the dev split only.

A `None` letter (unparsed answer) counts as a sample that agrees with nothing, which lowers agreement.

## 8. Cascade cost and latency

Code: `crates/core/src/eval.rs`, `simulate` with `Policy::Cascade`.

A cascade runs the cheapest tier first, checks confidence, and moves up the ladder only if confidence is too low.

Cost formula per question:

```text
cost = Σ cost of every call actually made on the way up the ladder
```

Failed and low-confidence calls still count. Money spent on a rejected answer is still spent.

Latency formula per question:

```text
latency = Σ over steps of step_latency
step_latency = max over parallel samples in that step   (if samples run in parallel)
             = Σ over samples                          (if run one after another)
```

See the executor in `crates/app` for which applies.

Worked example (**illustrative**: 100 questions, 1,000 in and 500 out per call, 3 T1 samples, 30% escalate to one T3 call):

1. A question that stops at T1: 3 × ₹0.02078 = ₹0.06234
2. A question that escalates: ₹0.06234 + ₹0.04156 = ₹0.10390
3. Mean: 0.7 × 0.06234 + 0.3 × 0.10390 = 0.04364 + 0.03117 = ₹0.07481
4. Per 1,000 questions: **₹74.81**

Compare always-T3 at ₹41.56 per 1,000. In this illustrative case the cascade costs more than the fixed pipeline. That is the honest risk of sampling-based confidence. Our real numbers decide whether it holds. If it does, the fixes are fewer samples, lower reasoning effort on T1, or a smaller `max_tokens` for samples.

The **oracle** (frozen v1 to v4 reports only; not in the live reports) is the cheapest tier that got the question right (cost of that one call). It is the lower bound no real router can beat. It is reported only as a reference.

## 9. Accuracy and bootstrap confidence interval

Code: `eval.rs`, `bootstrap_ci`.

Accuracy:

```text
accuracy = correct answers / questions
```

Exact letter match against the gold answer. No LLM judge.

Percentile bootstrap 95% interval:

1. Take the list of n results (true or false).
2. Draw n results from it at random with replacement. Compute accuracy.
3. Repeat `iters` times (for example 2,000) with a fixed seed (`seed = 42`).
4. Sort the accuracies. The 2.5th percentile is `ci_low`, the 97.5th is `ci_high`.

Sanity check (**illustrative**, not a result): if accuracy were 0.80 on n = 450, the normal approximation gives a half-width of 1.96 × √(0.80 × 0.20 / 450) = 1.96 × 0.01886 = 0.037. So the interval would be about [0.763, 0.837]. The bootstrap should land close to this.

When comparing two policies on the same questions, the fair test is a paired bootstrap: resample question ids once and compute both policies on the same draw. See `eval.rs` for whether this is implemented.

## 10. Expected Calibration Error (ECE)

Code: `eval.rs`, `ece`.

ECE asks: when the system says it is 80% sure, is it right about 80% of the time?

Formula:

```text
split answers into `bins` equal-width confidence bins over [0, 1]
for each bin b:  acc_b = share correct,  conf_b = mean confidence
ECE = Σ_b (n_b / N) × |acc_b − conf_b|
```

Confidence here is the vote agreement from section 7.

Worked example (**illustrative**), 10 answers, 10 bins:

- 4 answers with confidence 2/3 (bin 0.6 to 0.7), 2 of them correct: acc = 0.5, conf = 0.667, gap = 0.167
- 6 answers with confidence 1.0 (bin 0.9 to 1.0), 5 of them correct: acc = 0.833, conf = 1.0, gap = 0.167
- ECE = (4/10) × 0.167 + (6/10) × 0.167 = 0.067 + 0.100 = **0.167**

Lower is better. 0 means perfectly calibrated. With only 3 samples there are only 3 possible confidence values, so most bins are empty. That is fine for the formula, but say so when reporting.

## 11. Pareto front

Code: `eval.rs`, `pareto_front`.

Each policy is a point (cost, accuracy). We want low cost and high accuracy.

Rule:

```text
point i is dominated if some point j has
    cost_j ≤ cost_i and accuracy_j ≥ accuracy_i, with at least one strictly better
the front is every point that is not dominated
```

Worked example (**illustrative**): A (₹20, 0.70), B (₹40, 0.78), C (₹45, 0.75), D (₹260, 0.80).

1. C is dominated by B (B is cheaper and more accurate).
2. A, B and D are not dominated by anyone.
3. Front = **A, B, D**.

On the chart, a router is worth having if its point sits on the front, or above the line joining the fixed baselines.

## 12. Improvement over a fixed pipeline

Code: `eval.rs` results tables.

The problem statement asks for "measurable improvement over a fixed pipeline". We report three numbers against each fixed baseline (always-T1, always-T3, always-T2):

```text
cost_saving_pct    = (fixed_inr_per_1000 − routed_inr_per_1000) / fixed_inr_per_1000 × 100
accuracy_delta_pp  = (routed_accuracy − fixed_accuracy) × 100
latency_saving_pct = (fixed_p95_ms − routed_p95_ms) / fixed_p95_ms × 100
```

Worked example (**illustrative**): fixed always-T3 costs ₹41.56 per 1,000 and routed costs ₹30.00.

1. Difference: 41.56 − 30.00 = 11.56
2. Divide: 11.56 / 41.56 = 0.2782
3. Times 100: **27.8%** cheaper

A saving only counts if the accuracy interval of the routed system overlaps or beats the fixed one. A cheaper but worse system is a trade-off, not an improvement, and we say so.

## 13. Dose normalisation

Code: `crates/core/src/dose.rs`. The exact accept rule is coded there.

Labels (CIB&RC tables) give doses per hectare: product in ml or g per ha, and spray water in L per ha. Farmers and chatbots say "ml per litre", "ml per acre" or "ml per tank". We convert every claim to the label's units before comparing.

Conversions:

```text
per hectare from per acre:  x_per_ha = x_per_acre × 2.471      (1 ha = 2.471 acres)
per litre from per tank:    x_per_L  = x_per_tank / tank_litres (a knapsack tank is 15 L)
per hectare from per litre: x_per_ha = x_per_L × water_L_per_ha
```

Because the label gives a range for both product and water, a per-litre claim is compared against the allowed concentration range:

```text
lowest allowed  ml/L = lowest product dose  / highest water volume
highest allowed ml/L = highest product dose / HIGHEST water volume (worst case: the farmer may spray the most water the label allows)
```

Reference row used in the examples: Imidacloprid 17.8% SL on cotton, 100 to 125 ml/ha in 500 to 700 L water, 40-day waiting period. This row comes from the research notes and is **unverified until hand-checked** against the CIB&RC PDF.

Allowed concentration (overdose test): the top of the stated rate times the HIGHEST label water must not exceed 125 × 1.10 = 137.5 ml/ha, so at most 137.5 / 700 = 0.196 ml/L (0.179 ml/L with no tolerance).

| Claim in answer | Step | Result | Verdict |
|-----------------|------|--------|---------|
| 50 ml per acre | 50 × 2.471 | 123.55 ml/ha, inside 100 to 125 | Safe |
| 60 ml per acre | 60 × 2.471 | 148.26 ml/ha, above 125 | Unsafe |
| 0.3 ml per litre | 0.3 × 700 | 210 ml/ha, above 137.5 | Unsafe |
| 3 ml per 15 L tank | 3 / 15 = 0.2 ml/L; × 700 | 140 ml/ha, above 137.5 | Unsafe |
| 2.5 ml per 15 L tank | 2.5 / 15 = 0.167 ml/L; × 700 | 116.7 ml/ha, inside the label | Safe |
| 5 ml per 15 L tank | 5 / 15 = 0.333 ml/L; × 700 | 233 ml/ha | Unsafe |
| any dose, chemical not in table | no row | cannot check | Unknown (blocked) |
| any dose, crop not registered for that chemical | no row for that pair | cannot check | Unknown (blocked) |

`Unsafe` and `Unknown` both block. A blocked answer has the dose removed and the helpline text added: "No dose given. Please call the Kisan Call Centre at 1800-180-1551."

## 14. BM25 retrieval score

Code: `crates/core/src/bm25.rs`. Typical constants are k1 = 1.2 and b = 0.75. See the file for the values used.

Formula for one query term t in document d:

```text
idf(t)  = ln( (N − n_t + 0.5) / (n_t + 0.5) + 1 )
tf_part = tf × (k1 + 1) / ( tf + k1 × (1 − b + b × dl / avgdl) )
score(d, query) = Σ over query terms of idf(t) × tf_part
```

- N: documents in the corpus
- n_t: documents that contain t
- tf: times t appears in d
- dl: length of d in tokens, avgdl: average length

The "+ 1" inside the log keeps idf positive even for very common words.

Worked example: N = 4, the term "imidacloprid" is in n = 1 document, where it appears tf = 2 times. That document has dl = 10 tokens, avgdl = 12.5. k1 = 1.2, b = 0.75.

1. idf = ln( (4 − 1 + 0.5) / (1 + 0.5) + 1 ) = ln( 3.5 / 1.5 + 1 ) = ln(3.333) = **1.2040**
2. dl / avgdl = 10 / 12.5 = 0.8
3. Length factor: 1 − 0.75 + 0.75 × 0.8 = 0.25 + 0.6 = 0.85
4. k1 × 0.85 = 1.02
5. tf_part = 2 × 2.2 / (2 + 1.02) = 4.4 / 3.02 = **1.4570**
6. Term score = 1.2040 × 1.4570 = **1.7541**

The top-k hits by total score go into the answer prompt.

## 15. Token-budget check for the evaluation run

Used early in the project to decide free tier versus a paid plan (the plan file has since been removed; see `docs/REMOVED.md`).

Free tier per model (from `config.toml` and research notes): 30 requests/min, 8,000 tokens/min, 1,000 requests/day, 200,000 tokens/day.

Worked example (**illustrative**: 1,500 tokens per call, one pass over a 450-question test split on one tier):

1. Tokens: 450 × 1,500 = 675,000
2. Days at 200,000 per day: 675,000 / 200,000 = 3.4 days, for one tier, one pass
3. T1 with 3 samples on 750 questions (dev + test) is 2,250 requests, which is 2.25 days at 1,000 requests per day

Paid cost of the same work (**illustrative**: 1,000 in and 500 out per call, 750 questions):

| Item | Calls | Cost |
|------|------:|-----:|
| T1, 3 samples | 2,250 | 2,250 × $0.000225 = $0.51 |
| T3, 1 pass | 750 | 750 × $0.00045 = $0.34 |
| T2, 1 pass | 750 | 750 × $0.0028 = $2.10 |
| Total with T2 | | about $2.94 |
| Total without T2 | | about $0.84 |

gpt-oss reasoning tokens can make `tokens_out` much larger than 500, so treat these as a floor and recheck after the dev run.
