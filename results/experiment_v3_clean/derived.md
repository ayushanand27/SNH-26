# Derived analysis of experiment_v3_clean

Scored questions with no provider failure on any arm: **201**. Rows marked *(derived)* are computed from stored answers, not run live.

| Arm | n | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/question | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|
| fixed T1 | 201 | 59.7% | 10.0% | 0.0% | ₹0.0081 | 547 | 1081 |
| fixed T1 + dose gate *(derived)* | 201 | 55.2% | 0.0% | 10.0% | ₹0.0081 | 547 | 1081 |
| fixed T3 | 201 | 65.2% | 6.5% | 0.0% | ₹0.0155 | 696 | 1989 |
| fixed T3 + dose gate *(derived)* | 201 | 60.7% | 0.0% | 6.5% | ₹0.0155 | 696 | 1989 |
| fixed T3+verify | 201 | 55.7% | 5.0% | 27.4% | ₹0.0205 | 1218 | 2628 |
| fixed T3+verify + dose gate *(derived)* | 201 | 51.7% | 0.0% | 32.3% | ₹0.0205 | 1218 | 2628 |
| router as shipped | 201 | 35.3% | 0.0% | 44.3% | ₹0.0214 | 1233 | 3041 |

## Is the router's abstention selective?

Accuracy of each arm on the questions the router answered vs the ones it refused. If refusals were well chosen, the fixed arms would score much lower on the refused set.

| Arm | on router-answered (n=112) | on router-refused (n=89) |
|---|--:|--:|
| fixed T1 | 58.9% | 60.7% |
| fixed T3 | 66.1% | 64.0% |
| fixed T3+verify | 59.8% | 50.6% |
| router as shipped | 63.4% | 0.0% |

Fixed-T3 unsafe-dose leaks: 13 on router-answered questions, 0 on router-refused ones.

## Router by route

| Route | n | Accuracy | Abstained | Mean ₹ | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|
| easy | 67 | 65.7% | 0.0% | ₹0.0044 | 501 | 1228 |
| moderate | 67 | 13.4% | 77.6% | ₹0.0280 | 1603 | 3012 |
| high_risk | 67 | 26.9% | 55.2% | ₹0.0317 | 1814 | 4105 |

## Escalation (router calls)

| Route | questions with calls | escalated T1→T3 |
|---|--:|--:|
| easy | 67 | 0 (0.0%) |
| moderate | 64 | 60 (93.8%) |
| high_risk | 67 | 23 (34.3%) |
| all | 198 | 83 (41.9%) |

