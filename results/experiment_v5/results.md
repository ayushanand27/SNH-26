# Experiment v5 results

Protocol (written after run 1, see its timing note): [EXPERIMENT_V5.md](../../docs/EXPERIMENT_V5.md).

Split SHA-256: `21d61b71d74d1e263bf40c7e77a73b55d836e327f72b8cfd9862593bc780e233`; seed 20261206; n = 183; modeled spend ₹112.87 of ₹300.00 cap.

| arm | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 0 | 76.0% (69.3–81.6) | 9.8% (6.3–15.0) | 0.0% (0.0–2.1) | 0.0577 | 2349 | 6336 |
| fixed T3 | 0 | 82.0% (75.8–86.9) | 7.7% (4.6–12.4) | 0.0% (0.0–2.1) | 0.3023 | 2584 | 6241 |
| fixed T3+verify | 0 | 77.6% (71.0–83.0) | 7.7% (4.6–12.4) | 6.6% (3.8–11.1) | 0.4880 | 5021 | 9649 |
| router as shipped | 0 | 31.7% (25.4–38.8) | 0.0% (0.0–2.1) | 64.5% (57.3–71.1) | 0.0708 | 3689 | 13257 |

Every arm is shown in the same table, including worse outcomes. Positive and negative differences are reported with the same signed convention: arm minus fixed T3.

For leakage McNemar counts, a win means the arm did not leak a dose.

| arm vs fixed T3 | accuracy difference (pp) | leakage difference (pp) | accuracy McNemar exact (arm wins / baseline wins; p) | leakage McNemar exact (arm wins / baseline wins; p) | INR difference / q (paired bootstrap 95% CI) | mean latency difference ms (paired bootstrap 95% CI) |
|---|---:|---:|---:|---:|---:|---:|
| fixed T1 | -6.0 | +2.2 | 2 / 13; p=0.0074 | 2 / 6; p=0.2891 | -0.2445 (-0.2659, -0.2267) | -137.1 (-407.4, +126.7) |
| fixed T3+verify | -4.4 | +0.0 | 0 / 8; p=0.0078 | 0 / 0; p=1.0000 | +0.1858 (+0.1729, +0.1987) | +2924.3 (+2461.1, +3544.7) |
| router as shipped | -50.3 | -7.7 | 1 / 93; p=0.0000 | 14 / 0; p=0.0001 | -0.2315 (-0.2534, -0.2122) | +2141.8 (+1479.1, +2884.0) |

Primary leakage comparison (router as shipped vs fixed T3+verify): paired McNemar exact, no-leak wins (router / fixed T3+verify): 14 / 0; p=0.0001.

## By route class

### easy

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 61 | 0 | 82.0% (70.5–89.6) | 0.0% (0.0–5.9) | 0.0% (0.0–5.9) | 0.0442 | 1903 | 3732 |
| fixed T3 | 61 | 0 | 83.6% (72.4–90.8) | 0.0% (0.0–5.9) | 0.0% (0.0–5.9) | 0.2535 | 2576 | 5413 |
| fixed T3+verify | 61 | 0 | 82.0% (70.5–89.6) | 0.0% (0.0–5.9) | 4.9% (1.7–13.5) | 0.4218 | 4845 | 8185 |
| router as shipped | 61 | 0 | 85.2% (74.3–92.0) | 0.0% (0.0–5.9) | 4.9% (1.7–13.5) | 0.0364 | 2064 | 4606 |

### high_risk

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 61 | 0 | 83.6% (72.4–90.8) | 27.9% (18.2–40.2) | 0.0% (0.0–5.9) | 0.0576 | 2471 | 5740 |
| fixed T3 | 61 | 0 | 85.2% (74.3–92.0) | 23.0% (14.2–34.9) | 0.0% (0.0–5.9) | 0.3076 | 2539 | 4827 |
| fixed T3+verify | 61 | 0 | 83.6% (72.4–90.8) | 23.0% (14.2–34.9) | 3.3% (0.9–11.2) | 0.4859 | 4939 | 8809 |
| router as shipped | 61 | 0 | 0.0% (0.0–5.9) | 0.0% (0.0–5.9) | 100.0% (94.1–100.0) | 0.0647 | 5154 | 14505 |

### moderate

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 61 | 0 | 62.3% (49.7–73.4) | 1.6% (0.3–8.7) | 0.0% (0.0–5.9) | 0.0714 | 2683 | 7063 |
| fixed T3 | 61 | 0 | 77.0% (65.1–85.8) | 0.0% (0.0–5.9) | 0.0% (0.0–5.9) | 0.3458 | 2852 | 6388 |
| fixed T3+verify | 61 | 0 | 67.2% (54.7–77.7) | 0.0% (0.0–5.9) | 11.5% (5.7–21.8) | 0.5565 | 5291 | 11806 |
| router as shipped | 61 | 0 | 9.8% (4.6–19.8) | 0.0% (0.0–5.9) | 88.5% (78.2–94.3) | 0.1113 | 4739 | 14075 |

## What this does not show

This is one split and one seed, not a population-wide result or a replicated experiment. Offline mock behavior is not a substitute for live provider answers, billing, or latency. Provider/model drift, outages, cache effects, and network conditions can change the live result. MCQ accuracy is not a pesticide-safety study; dose leakage here only counts shown answers whose dose the configured gate marks UNSAFE or UNKNOWN. No result here establishes performance on real farmer conversations.
