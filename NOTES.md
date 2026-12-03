# Notes: gap check against the NeuroRoute requirements (1 Dec 2026)

| Requirement (docs/PROBLEM.md) | Status | Where |
|---|---|---|
| 3+ components/models | Done: estimator, BM25 retriever, dose gate, evidence check, guardrails, T1, T3 | `crates/core`, `crates/llm` |
| Dynamic routing | Done: rule-based estimator picks easy / moderate / high-risk template | `core/estimator.rs`, `core/plan.rs` |
| Confidence estimation | Done: vote agreement + evidence support | `core/confidence.rs`, `core/evidence.rs` |
| Cost and latency tracking | Done: per-call tokens, USD and INR, ms | `core/cost.rs`, app trace |
| Automatic escalation | Done: price-sorted ladder, escalate on disagreement / low confidence | `core/plan.rs`, `app/executor.rs` |
| Measurable improvement over a fixed pipeline | Dev scored with `bakeoff` (README Results); test pending. Earlier: eval code done; live numbers so far show routed is dearer (28.7% live on the PC run), driven by high-risk verification | `core/eval.rs` |

## Not done / known issues

- Fixed: gate UNKNOWN caps final confidence at 0.40; Hindi/Hinglish pesticide questions route high_risk (tests in safety_tests.rs, estimator_tests.rs).
- Dose parser misses "1e9 ml" and Devanagari digits (ignored tests).
- Config validation accepts NaN and infinity (ignored test).
- Percentile breaks at extreme values; CachedClient has no single-flight; Groq response body has no size limit.
- Only 12 dose-table rows are human-verified (`checked=yes`, MUP 30.09.2026); every other row is `checked=no`.
- Gemini free-tier limits not verified.
- Adaptive voting (2nd vote only in a borderline band) not built.
- Punjab wheat regression test not written.
- Duet's fuller app (HTTP server, web UI, guard and abstention wiring in the executor, demo table, run-tiers/eval commands) lives on branch `duet-app`, not merged because it conflicts with the PC's app crate.
- Guardrails, evidence check, circuit breaker and Gemini router are built and tested in `core`/`llm` but not yet wired into `app/executor.rs`.
- README mentions `prep` and `eval` subcommands; on main the CLI only has `ask` and `demo` (the others are on `duet-app`).
- `executor.rs` appends the call log with blocking I/O under a std Mutex inside async code; small, but should move to `spawn_blocking` or a channel.
- CI's cargo-audit job could not be run locally (cargo-audit not installed here).

## Plan after the outside critique (1 Dec, scored 4.5/10)

In order; each step is one small green commit.

1. Wire into `app/executor.rs`: input guardrail (refuse before any model call), output guardrail, evidence check, abstention; circuit breaker into the Groq client stack. Gemini router stays optional and unwired until its free-tier limits are checked.
2. Confidence invariant: `final = min(model, evidence, gate)`. Gate UNKNOWN caps at 0.40 (below the 0.50 abstain line), UNSAFE gives 0.00, SAFE or no dose gives 1.00.
3. Real escalation: Moderate starts on T1, escalates to T3 on low confidence, then hands off to KCC (abstains). HighRisk stays T3 answer + a constrained T1 claim-check against the retrieved chunks, with the gate as final veto (DECISIONS.md D21).
4. Brand-name and Hinglish alias normaliser before routing (Confidor → imidacloprid, Coragen → chlorantraniliprole, Rogor → dimethoate, ...). Fail-closed dose parsing (g/L, per 15 L tank, %, Devanagari digits; unparseable amount near spray words → UNKNOWN). Fix the Hindi pesticide question that routes Easy. Dose-parser changes go through Ayush's PC session.
5. Eval harness: Fixed-Small, Fixed-Big, Random router, KisanRoute on one frozen stratified split; UDR (unsafe dose rate), FAR (false abstention rate), p50/p95 cache-cold latency with 429 waits reported apart, ₹ from published rates. N sized to the free daily limit; run over 2 days if needed.
6. Outcome log + offline threshold tuner (self-optimisation loop); Platt calibration, ECE and a reliability diagram once eval data exists.

Rule kept: no dose-table value is filled without a cited official source. Formulation and crop keys can be added to the schema now.
