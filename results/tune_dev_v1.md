## tune on dev_v1: 100 questions, 51 graded

Constraints: accuracy ≥ 75.5% (fixed T3 76.5% − 1 pt), wrong ≤ 9.8% (fixed T3+verify).

Result: no config of 27783 reached accuracy >= fixed T3 - 1 pt (75.5%) with wrong rate <= fixed T3+verify (9.8%); picked the most accurate config within the wrong-rate cap.

Pick: easy_below = 0 pts, high_risk_at = 20 pts, escalate_below = 0.60, abstain_below = 0.45

Dev: accuracy 60.8%, wrong 9.8%, abstain 29.4%, INR/correct 0.0398, INR/1,000 27.59, mean 1349 ms

### Calibration (Platt, fitted on dev_v1)

**agree** (a = 1.453, b = 0.384): ECE before 0.294, after 0.014 (10 bins, 51 MCQs, label = T3 right)

| raw | calibrated p | answers | T3 right |
|---|---|---|---|
| 0.00 | 0.595 | 19 | 57.9% |
| 1.00 | 0.863 | 32 | 87.5% |

**full** (a = 2.558, b = -0.305): ECE before 0.186, after 0.017 (10 bins, 51 MCQs, label = T3 right)

| raw | calibrated p | answers | T3 right |
|---|---|---|---|
| 0.00 | 0.424 | 8 | 37.5% |
| 0.50 | 0.726 | 19 | 73.7% |
| 1.00 | 0.905 | 24 | 91.7% |

