## test_v2: 180 questions (180 graded MCQ, 0 KCC free text)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 61.1% (53.9–67.2) | 38.9% | 0.0% | 7.06 | 567 | 1049 |
| fixed T3 | 63.3% (56.1–70.0) | 36.7% | 0.0% | 13.23 | 644 | 1177 |
| fixed T3+verify | 48.9% (41.1–55.6) | 16.1% | 35.0% | 18.10 | 1145 | 1763 |
| fixed agree | 50.0% (42.2–56.7) | 16.1% | 33.9% | 20.29 | 698 | 1239 |
| routed T1 / T3 / T3+verify | 58.3% (51.1–64.4) | 33.3% | 8.3% | 13.21 | 779 | 1592 |
| routed T3+verify / T3 / agree | 55.0% (47.2–61.7) | 24.4% | 20.6% | 17.26 | 819 | 1398 |

- routed T1 / T3 / T3+verify vs fixed T3+verify: cost -27.0%, mean latency -32.0%, p95 -9.7%, accuracy +9.4 pts, wrong answers +17.2 pts, abstentions -26.7 pts.
- routed T3+verify / T3 / agree vs fixed T3+verify: cost -4.6%, mean latency -28.4%, p95 -20.7%, accuracy +6.1 pts, wrong answers +8.3 pts, abstentions -14.4 pts.

### Paired bootstrap vs fixed T3 (2000 resamples, seed 42)

| policy | cost ratio (95% CI) | cost verdict | accuracy delta, pts (95% CI) | accuracy verdict |
|---|---|---|---|---|
| fixed T1 | 0.533 (0.508–0.562) | significantly cheaper | -2.2 (-9.4 to +5.0) | no significant accuracy difference |
| fixed T3+verify | 1.368 (1.344–1.392) | significantly dearer | -14.4 (-20.0 to -10.0) | significantly less accurate |
| fixed agree | 1.533 (1.508–1.562) | significantly dearer | -13.3 (-18.3 to -8.9) | significantly less accurate |
| routed T1 / T3 / T3+verify | 0.999 (0.939–1.052) | no significant cost gain | -5.0 (-10.0 to +0.0) | no significant accuracy difference |
| routed T3+verify / T3 / agree | 1.305 (1.258–1.353) | significantly dearer | -8.3 (-12.8 to -4.4) | significantly less accurate |

### By route

**easy** (60 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 61.7% (50.0–73.3) | 38.3% | 0.0% | 5.43 | 505 | 725 |
| routed T3+verify / T3 / agree | 53.3% (41.7–65.0) | 15.0% | 31.7% | 14.67 | 1089 | 1686 |
| fixed T3+verify | 53.3% (41.7–65.0) | 15.0% | 31.7% | 14.67 | 1089 | 1686 |

**moderate** (60 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 63.3% (51.7–75.0) | 36.7% | 0.0% | 14.04 | 647 | 1055 |
| routed T3+verify / T3 / agree | 63.3% (51.7–75.0) | 36.7% | 0.0% | 14.04 | 647 | 1055 |
| fixed T3+verify | 43.3% (31.7–56.7) | 8.3% | 48.3% | 19.44 | 1162 | 1649 |

**high_risk** (60 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 50.0% (38.3–61.7) | 25.0% | 25.0% | 20.17 | 1184 | 2029 |
| routed T3+verify / T3 / agree | 48.3% (35.0–61.7) | 21.7% | 30.0% | 23.07 | 722 | 1328 |
| fixed T3+verify | 50.0% (38.3–61.7) | 25.0% | 25.0% | 20.17 | 1184 | 2029 |



## Cross-family policies (second opinion `DS`)

Calibrated cells fitted on: data/splits/dev_v2.jsonl (held out)

| cell | dev graded | dev right | p (Laplace) |
|---|---|---|---|
| agree | 162 | 122 | 0.750 |
| split | 78 | 26 | 0.338 |
| agree+DS | 120 | 109 | 0.902 |
| agree−DS | 42 | 13 | 0.318 |
| split+DS | 50 | 41 | 0.808 |
| split−DS | 28 | 5 | 0.200 |

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 61.1% (53.9–67.2) | 38.9% | 0.0% | 7.06 | 567 | 1049 |
| fixed T3 | 63.3% (56.1–70.0) | 36.7% | 0.0% | 13.23 | 644 | 1177 |
| fixed T3+verify | 48.9% (41.1–55.6) | 16.1% | 35.0% | 18.10 | 1145 | 1763 |
| fixed agree | 50.0% (42.2–56.7) | 16.1% | 33.9% | 20.29 | 698 | 1239 |
| fixed vote3 | 70.0% (63.3–76.1) | 19.4% | 10.6% | 42.73 | 2602 | 8089 |
| fixed tiebreak | 71.1% (63.9–77.2) | 28.9% | 0.0% | 42.73 | 2602 | 8089 |
| fixed T3=DS | 57.2% (49.4–63.9) | 5.6% | 37.2% | 68.55 | 4092 | 8681 |
| routed T1 / T3 / T3+verify | 58.3% (51.1–64.4) | 33.3% | 8.3% | 13.21 | 779 | 1592 |
| calibrated | 68.9% (62.2–75.0) | 13.9% | 17.2% | 56.58 | 3489 | 9233 |

calibrated: ECE 0.036 over its 149 shown answers (10 bins).

### Selective accuracy and Pareto front (INR vs accuracy)

| policy | coverage | accuracy when answering | on Pareto front |
|---|---|---|---|
| fixed T1 | 100.0% | 61.1% | yes |
| fixed T3 | 100.0% | 63.3% | yes |
| fixed T3+verify | 65.0% | 75.2% | no |
| fixed agree | 66.1% | 75.6% | no |
| fixed vote3 | 89.4% | 78.3% | no |
| fixed tiebreak | 100.0% | 71.1% | yes |
| fixed T3=DS | 62.8% | 91.2% | no |
| routed T1 / T3 / T3+verify | 91.7% | 63.6% | no |
| calibrated | 82.8% | 83.2% | no |

### Paired bootstrap vs fixed T3 (2000 resamples, seed 42)

| policy | cost ratio (95% CI) | cost verdict | accuracy delta, pts (95% CI) | accuracy verdict |
|---|---|---|---|---|
| fixed vote3 | 3.230 (2.800–3.692) | significantly dearer | +6.7 (+2.2 to +11.7) | significantly more accurate |
| fixed tiebreak | 3.230 (2.800–3.692) | significantly dearer | +7.8 (+3.9 to +12.2) | significantly more accurate |
| fixed T3=DS | 5.181 (4.785–5.618) | significantly dearer | -6.1 (-10.0 to -2.8) | significantly less accurate |
| calibrated | 4.276 (3.834–4.788) | significantly dearer | +5.6 (+0.6 to +10.6) | significantly more accurate |

### By route

**easy** (60 questions, τ = 0.50)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T3 | 66.7% (55.0–78.3) | 33.3% | 0.0% | 10.89 | 609 | 1153 |
| fixed tiebreak | 71.7% (60.0–83.3) | 28.3% | 0.0% | 34.85 | 3536 | 6644 |
| calibrated | 71.7% (60.0–83.3) | 21.7% | 6.7% | 34.85 | 3536 | 6644 |

**moderate** (60 questions, τ = 0.67)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T3 | 63.3% (51.7–75.0) | 36.7% | 0.0% | 14.04 | 647 | 1055 |
| fixed tiebreak | 73.3% (61.7–83.3) | 26.7% | 0.0% | 51.30 | 2327 | 8504 |
| calibrated | 70.0% (58.3–81.7) | 15.0% | 15.0% | 51.30 | 2327 | 8504 |

**high_risk** (60 questions, τ = 0.80)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T3 | 60.0% (48.3–71.7) | 40.0% | 0.0% | 14.76 | 676 | 1316 |
| fixed tiebreak | 68.3% (56.7–80.0) | 31.7% | 0.0% | 42.05 | 1943 | 6026 |
| calibrated | 65.0% (53.3–76.7) | 5.0% | 30.0% | 83.59 | 4603 | 9869 |

### Risk-coverage dial (calibrated, one τ for every route)

| τ | coverage | accuracy when answering | wrong | INR / 1,000 q |
|---|---|---|---|---|
| 0.50 | 89.4% | 78.3% | 19.4% | 42.73 |
| 0.55 | 89.4% | 78.3% | 19.4% | 42.73 |
| 0.60 | 89.4% | 78.3% | 19.4% | 42.73 |
| 0.65 | 89.4% | 78.3% | 19.4% | 42.73 |
| 0.70 | 89.4% | 78.3% | 19.4% | 42.73 |
| 0.75 | 89.4% | 78.3% | 19.4% | 42.73 |
| 0.80 | 73.3% | 90.2% | 7.2% | 75.61 |
| 0.85 | 50.0% | 92.2% | 3.9% | 75.61 |
| 0.90 | 50.0% | 92.2% | 3.9% | 75.61 |
| 0.95 | 0.0% | 0.0% | 0.0% | 75.61 |

