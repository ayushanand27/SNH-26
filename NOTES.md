# Notes: gap check against the NeuroRoute requirements (1 Dec 2026)

| Requirement (docs/PROBLEM.md) | Status | Where |
|---|---|---|
| 3+ components/models | Done: estimator, BM25 retriever, dose gate, evidence check, guardrails, T1, T3 | `crates/core`, `crates/llm` |
| Dynamic routing | Done: rule-based estimator picks easy / moderate / high-risk template | `core/estimator.rs`, `core/plan.rs` |
| Confidence estimation | Done: vote agreement + evidence support | `core/confidence.rs`, `core/evidence.rs` |
| Cost and latency tracking | Done: per-call tokens, USD and INR, ms | `core/cost.rs`, app trace |
| Automatic escalation | Done: price-sorted ladder, escalate on disagreement / low confidence | `core/plan.rs`, `app/executor.rs` |
| Measurable improvement over a fixed pipeline | Partly: eval code done; live numbers so far show routed is dearer (28.7% live on the PC run), driven by high-risk verification | `core/eval.rs` |

## Not done / known issues

- Confidence stays 1.00 when the dose gate says UNKNOWN; it should drop or abstain.
- Hindi imidacloprid question routes "easy" in the estimator.
- Dose parser misses "1e9 ml" and Devanagari digits (ignored tests).
- Config validation accepts NaN and infinity (ignored test).
- Percentile breaks at extreme values; CachedClient has no single-flight; Groq response body has no size limit.
- 19 of 20 dose-table rows are unverified (source PDFs blocked here); only imidacloprid on cotton is checked.
- Gemini free-tier limits not verified.
- Adaptive voting (2nd vote only in a borderline band) not built.
- Punjab wheat regression test not written.
- Duet's fuller app (HTTP server, web UI, guard and abstention wiring in the executor, demo table, run-tiers/eval commands) lives on branch `duet-app`, not merged because it conflicts with the PC's app crate.
- Guardrails, evidence check, circuit breaker and Gemini router are built and tested in `core`/`llm` but not yet wired into `app/executor.rs`.
- README mentions `prep` and `eval` subcommands; on main the CLI only has `ask` and `demo` (the others are on `duet-app`).
- `executor.rs` appends the call log with blocking I/O under a std Mutex inside async code; small, but should move to `spawn_blocking` or a channel.
- CI's cargo-audit job could not be run locally (cargo-audit not installed here).
