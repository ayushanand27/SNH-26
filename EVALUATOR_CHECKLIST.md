# Evaluator checklist

What a national-level judge is likely to check, scored against SNH'26 weights, and where the answer is. ✅ ready · ⚠️ partial · ❌ missing (3 Dec 2026).

## Technical implementation (25)

- ✅ Builds and tests clean: fmt, clippy `-D warnings`, 691 tests pass (`cargo test --workspace`), CI in `.github/workflows/ci.yml`.
- ✅ Runs without keys: `cargo run -p kisanroute -- --offline demo`.
- ✅ All six PS outputs traceable to code + tests: [REQUIREMENTS_TRACEABILITY.md](REQUIREMENTS_TRACEABILITY.md).
- ⚠️ 4 known bugs marked as ignored tests (listed in [PROJECT_STATUS.md](PROJECT_STATUS.md)). Judges reading code will see them; fix or explain.

## Innovation (20)

- ✅ Unit-aware, fail-closed dose gate that escalation cannot override; banned list; pre-harvest interval.
- ✅ Per-node rupee ledger and hard per-question budget.
- ⚠️ Fixed DAG templates, not generated graphs: say so and why (`plan.rs`).
- ❌ No committed safety-slice audit (no gate vs LLM-only vs gate+LLM).

## Impact (20)

- ✅ Farmer-facing KCC hand-off; Hindi/Hinglish names handled (tests).
- ⚠️ Measurable improvement: **not shown** vs fixed T3 on test_v1 (−8.9 pts, cost n.s.) or test_v2 (−5.0 pts, cost ratio 0.999). Present honestly: cheaper and faster than fixed T3+verify, at a higher wrong rate (test_v2: 33.3% vs 16.1%); tunable safety/cost dial. Never claim "no wrong answers".
- ❌ No farmer interview results.

## User experience (15)

- ✅ `serve` page shows route, graph, confidence, cost vs budget, latency, dose verdict; it calls the real backend.
- ⚠️ Photo/voice inputs only abstain to KCC.
- ❌ No hosted URL.

## Feasibility (10)

- ✅ Hosted APIs, no GPU; ₹ per 1,000 questions in `results/bakeoff_test_v1.md` (₹14.68 routed, ₹15.20 fixed T3).
- ⚠️ No load test; `/ask` has no rate limit for public hosting ([SECURITY.md](SECURITY.md)).

## Demo and presentation (10)

- ❌ Demo video (≤ 5 min), PPT on Drive (anyone can view), submission form — due 6 Dec 2026.
- ⚠️ README route table is stale (shows removed SelfCheck, "TBD" latencies).

## Questions to be ready for

1. Why doesn't the router beat fixed T3? (Weak same-family verifier; see diagnosis.)
2. Was test_v1 used for tuning? (No: tuned on dev_v1, test scored once.)
3. Is the dose table verified? (12 rows are human-verified against the CIB&RC MUP, `checked=yes`; every other row is `checked=no` and the gate fails closed on it.)
4. What third-party models and data are used? (Disclosures in `docs/PS_ALIGNMENT.md` §5 and `NOTICE`.)
