# Derived analysis of experiment_v5b

Scored questions with no provider failure on any arm: **183**. Rows marked *(derived)* are computed from stored answers, not run live.

| Arm | n | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/question | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|
| fixed T1 | 183 | 76.0% | 9.8% | 0.0% | ₹0.0577 | 2349 | 6341 |
| fixed T1 + dose gate *(derived)* | 183 | 67.2% | 0.0% | 9.8% | ₹0.0577 | 2349 | 6341 |
| fixed T3 | 183 | 82.0% | 7.7% | 0.0% | ₹0.3023 | 2584 | 6276 |
| fixed T3 + dose gate *(derived)* | 183 | 76.0% | 0.0% | 7.7% | ₹0.3023 | 2584 | 6276 |
| fixed T3+verify | 183 | 77.6% | 7.7% | 6.6% | ₹0.4880 | 5021 | 9696 |
| fixed T3+verify + dose gate *(derived)* | 183 | 71.6% | 0.0% | 14.2% | ₹0.4880 | 5021 | 9696 |
| router as shipped | 183 | 41.5% | 0.0% | 52.5% | ₹0.1835 | 5920 | 18286 |

## Is the router's abstention selective?

Accuracy of each arm on the questions the router answered vs the ones it refused. If refusals were well chosen, the fixed arms would score much lower on the refused set.

| Arm | on router-answered (n=87) | on router-refused (n=96) |
|---|--:|--:|
| fixed T1 | 82.8% | 69.8% |
| fixed T3 | 86.2% | 78.1% |
| fixed T3+verify | 82.8% | 72.9% |
| router as shipped | 87.4% | 0.0% |

Fixed-T3 unsafe-dose leaks: 12 on router-answered questions, 2 on router-refused ones.

## Router by route

| Route | n | Accuracy | Abstained | Mean ₹ | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|
| easy | 61 | 85.2% | 4.9% | ₹0.0364 | 2064 | 4606 |
| moderate | 61 | 9.8% | 88.5% | ₹0.2017 | 12155 | 25424 |
| high_risk | 61 | 29.5% | 63.9% | ₹0.3125 | 5981 | 14272 |

## Escalation (router calls)

| Route | questions with calls | escalated one tier up (T1→T2) |
|---|--:|--:|
| easy | 60 | 0 (0.0%) |
| moderate | 61 | 57 (93.4%) |
| high_risk | 61 | 1 (1.6%) |
| all | 182 | 58 (31.9%) |

## Why the router refused (recorded rule)

| Route | Rule that fired | Refusals |
|---|---|--:|
| easy | output_check | 3 |
| high_risk | low_confidence | 39 |
| moderate | low_confidence | 54 |
| all | | 96 |

