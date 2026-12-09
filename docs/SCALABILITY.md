# Scalability and long-term cost

What is measured today, and what is only a goal. Numbers come from [NUMBERS.md](NUMBERS.md).

## Measured today

- The shipped design costs ₹0.0720 a question against ₹0.1157 for verifying every question (dev set, n = 90): **38% cheaper**, with 76% lower p95 latency.
- The baseline is "run the full pipeline on every question". It is not a comparison with one fixed large model.
- Per-question (₹4) and daily (₹150) caps keep spend bounded as volume grows.
- Savings come from routing: easy questions take the short path, and the second-model check runs only on High risk.

Under the tested conditions, a similar per-request saving would carry over to higher volume. That has not been load-tested for cost; see [LOAD_TEST.md](LOAD_TEST.md) and [LIMITATIONS.md](LIMITATIONS.md).

## Goals (not built, not claimed)

- Grow the verified agricultural dataset beyond the current 44 label rows.
- Tune routing from accumulated evaluation data.
- Fine-tune open-weight models for agricultural questions.
- Support on-premise inference where data privacy or infrastructure require it.
- Keep measuring cost, latency, accuracy and safety against fixed-model baselines.
