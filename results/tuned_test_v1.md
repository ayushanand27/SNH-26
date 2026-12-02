## Tuned config (from dev_v1) scored once on test_v1: 200 questions, 101 graded

Knobs: easy_below = 0 pts, high_risk_at = 20 pts, escalate_below = 0.60, abstain_below = 0.45 (feasible on dev: false)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms |
|---|---|---|---|---|---|
| fixed T3 | 61.4% (51.5–70.3) | 38.6% | 0.0% | 15.20 | 743 |
| fixed T3+verify | 43.6% (33.7–53.5) | 19.8% | 36.6% | 19.98 | 1290 |
| routed T1 / T3 / T3+verify | 52.5% (43.6–62.4) | 35.6% | 11.9% | 14.68 | 931 |
| tuned | 45.5% (35.6–55.4) | 19.8% | 34.7% | 27.32 | 1297 |

### Paired bootstrap vs fixed T3 (2000 resamples, seed 42)

| policy | cost ratio (95% CI) | cost verdict | accuracy delta, pts (95% CI) | accuracy verdict |
|---|---|---|---|---|
| tuned | 1.797 (1.768–1.828) | significantly dearer | -15.8 (-23.4 to -9.0) | significantly less accurate |

### Calibration on test_v1 (Platt fitted on dev_v1)

**agree** (a = 1.453, b = 0.384): ECE before 0.317, after 0.161 (10 bins, 101 MCQs, label = T3 right)

| raw | calibrated p | answers | T3 right |
|---|---|---|---|
| 0.00 | 0.595 | 33 | 39.4% |
| 1.00 | 0.863 | 68 | 72.1% |

**full** (a = 2.558, b = -0.305): ECE before 0.198, after 0.144 (10 bins, 101 MCQs, label = T3 right)

| raw | calibrated p | answers | T3 right |
|---|---|---|---|
| 0.00 | 0.424 | 19 | 36.8% |
| 0.50 | 0.726 | 32 | 53.1% |
| 1.00 | 0.905 | 50 | 76.0% |

