## test_v1: 200 questions (101 graded MCQ, 99 KCC free text)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 58.4% (48.5–67.3) | 41.6% | 0.0% | 7.70 | 626 | 932 |
| fixed T3 | 61.4% (51.5–70.3) | 38.6% | 0.0% | 15.20 | 743 | 1110 |
| fixed T3+verify | 43.6% (33.7–53.5) | 19.8% | 36.6% | 19.98 | 1290 | 1893 |
| fixed agree | 48.5% (38.6–58.4) | 18.8% | 32.7% | 22.90 | 796 | 1158 |
| routed T1 / T3 / T3+verify | 52.5% (43.6–62.4) | 35.6% | 11.9% | 14.68 | 931 | 1809 |
| routed T3+verify / T3 / agree | 49.5% (39.6–58.4) | 31.7% | 18.8% | 19.46 | 927 | 1443 |

- routed T1 / T3 / T3+verify vs fixed T3+verify: cost -26.5%, mean latency -27.9%, p95 -4.5%, accuracy +8.9 pts, wrong answers +15.8 pts, abstentions -24.8 pts.
- routed T3+verify / T3 / agree vs fixed T3+verify: cost -2.6%, mean latency -28.1%, p95 -23.8%, accuracy +5.9 pts, wrong answers +11.9 pts, abstentions -17.8 pts.

### Paired bootstrap vs fixed T3 (2000 resamples, seed 42)

| policy | cost ratio (95% CI) | cost verdict | accuracy delta, pts (95% CI) | accuracy verdict |
|---|---|---|---|---|
| fixed T1 | 0.506 (0.487–0.527) | significantly cheaper | -3.0 (-12.5 to +6.2) | no significant accuracy difference |
| fixed T3+verify | 1.314 (1.299–1.333) | significantly dearer | -17.8 (-25.3 to -10.4) | significantly less accurate |
| fixed agree | 1.506 (1.487–1.527) | significantly dearer | -12.9 (-19.6 to -6.7) | significantly less accurate |
| routed T1 / T3 / T3+verify | 0.966 (0.915–1.016) | no significant cost gain | -8.9 (-16.8 to -1.0) | significantly less accurate |
| routed T3+verify / T3 / agree | 1.280 (1.244–1.313) | significantly dearer | -11.9 (-18.5 to -6.0) | significantly less accurate |

### By route

**easy** (67 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 58.8% (41.2–76.5) | 41.2% | 0.0% | 6.70 | 666 | 1045 |
| routed T3+verify / T3 / agree | 44.1% (26.5–61.8) | 26.5% | 29.4% | 17.78 | 1222 | 1787 |
| fixed T3+verify | 44.1% (26.5–61.8) | 26.5% | 29.4% | 17.78 | 1222 | 1787 |

**moderate** (67 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 55.9% (38.2–73.5) | 44.1% | 0.0% | 15.32 | 745 | 1107 |
| routed T3+verify / T3 / agree | 55.9% (38.2–73.5) | 44.1% | 0.0% | 15.32 | 745 | 1107 |
| fixed T3+verify | 44.1% (29.4–61.8) | 11.8% | 44.1% | 20.07 | 1262 | 1724 |

**high_risk** (66 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 42.4% (27.3–60.6) | 21.2% | 36.4% | 22.13 | 1388 | 1981 |
| routed T3+verify / T3 / agree | 48.5% (30.3–66.7) | 24.2% | 27.3% | 25.36 | 812 | 1148 |
| fixed T3+verify | 42.4% (27.3–60.6) | 21.2% | 36.4% | 22.13 | 1388 | 1981 |


