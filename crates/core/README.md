# kisanroute-core

Pure, synchronous logic: no network, no async, so every rule is unit-tested offline.

- `config`: TOML config with `deny_unknown_fields`; validates tiers and thresholds.
- `cost`: tokens to USD and INR per call (see docs/CALCULATIONS.md).
- `data`: loads the dose table, aliases and corpus CSVs.
- `bm25`: keyword retrieval (k1 1.5, b 0.75).
- `estimator`: rule-based complexity class (easy / moderate / high-risk).
- `plan`: fixed DAG templates and the price-sorted escalation ladder.
- `dose`: dose parsing, unit normalisation and the Safe / Unsafe / Unknown verdict.
- `confidence`: vote agreement and calibration helpers.
- `evidence`: checks answer terms against retrieved passages.
- `guard`: input/output guardrails and abstention templates.
- `eval`: policy replay, bootstrap CI, ECE, Pareto, comparison to a fixed pipeline.

Why each choice was made: docs/DECISIONS.md.
