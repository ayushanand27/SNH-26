## How often each stop happens

### Dev set, n = 90, live policy replayed on stored answers

Not a live run: a gate block is `dose_gate_blocked` on any route; otherwise Easy and Moderate are `plan_complete` and High risk is `verifier_agreed` or `verifier_flagged` by the stored verdict. MCQ rows never hit label lookup, the budget or a failed step, so those columns are 0 by construction here; the live end-to-end run (D51) measures them.

| route | plan_complete | verifier_agreed | verifier_flagged | dose_gate_blocked | label_lookup | budget | step_failed | other | total |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| easy | 29 | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 30 |
| moderate | 30 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 30 |
| high_risk | 0 | 16 | 8 | 6 | 0 | 0 | 0 | 0 | 30 |
| all | 59 | 16 | 8 | 7 | 0 | 0 | 0 | 0 | 90 |

### Recorded live traces: 12 voice notes and 12 photos (24 traces), `results/media_eval`

Real runs of 7 Dec 2026 through the live build. The earlier Groq photo run (`photo_*.json`, mostly HTTP 429) is left out.

| route | plan_complete | verifier_agreed | verifier_flagged | dose_gate_blocked | label_lookup | budget | step_failed | other | total |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| easy | 4 | 0 | 0 | 2 | 0 | 0 | 0 | 0 | 6 |
| moderate | 4 | 0 | 0 | 10 | 0 | 0 | 0 | 0 | 14 |
| high_risk | 0 | 1 | 0 | 3 | 0 | 0 | 0 | 0 | 4 |
| all | 8 | 1 | 0 | 15 | 0 | 0 | 0 | 0 | 24 |

### No model reachable: 43 edge cases with no key (`results/edge_nokey`)

| stop kind | cases |
|---|--:|
| input_refused | 9 |
| label_lookup | 7 |
| no_model_reachable | 27 |

`no_model_reachable` is the typed stop for a missing or unreachable provider; `step_failed` is the same hand-off after a model call failed mid-run. Neither is counted in the dev table because no dev row had a provider failure in the stored replays.
