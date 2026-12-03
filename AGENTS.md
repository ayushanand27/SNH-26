# AGENTS.md

KisanRoute: a Rust inference router for Indian farmer questions. Read `README.md` for the problem and `docs/DECISIONS.md` for why the design is the way it is. Submission deadline is 6 Dec 2026; results and docs are judged artifacts.

## Commands

- CI's exact check is `just check`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo audit`, `cargo deny check`. Run it before pushing.
- If the extra tools are unavailable, run the local equivalent:
  `cargo fmt --all -- --check`
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  `cargo test --workspace`
- One crate: `cargo test -p kisanroute-core` (also `kisanroute-llm`, `kisanroute`).
- One unit test: `cargo test -p kisanroute-core --lib confidence::tests::unanimous_vote_is_full_agreement`. Unit tests live in sibling `*_tests.rs` files; integration tests are separate binaries under `crates/*/tests/`.
- Mutation testing for the dose gate: `just mutants` (runs `cargo mutants --file "crates/core/src/dose*.rs"`).
- Offline mode needs no keys or network: `cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"` and `... --offline demo`.
- Live commands need `GROQ_API_KEY` in `.env`. `replay`, `run-tiers` and live `eval` consume the free-tier quota; `replay` resumes from its output file after a failure.
- `cargo run -p kisanroute -- --help` is the current CLI source of truth. It has `ask`, `demo`, `eval`, `smoke`, `serve`, `prep`, `make-split`, `replay`, `bakeoff`, `run-tiers`.
- Two split pipelines: `make-split` writes `data/splits/dev_v1|test_v1.jsonl`, used by `replay`/`bakeoff`; `prep` writes the older `dev.jsonl|test.jsonl`, used by `run-tiers` and `eval --mcq`. Do not mix them.

## Architecture

- `crates/core` is pure, synchronous logic with no network and no async. Keep routing, dose, confidence, guard, retrieval and eval logic here.
- `crates/llm` holds async providers behind `LlmClient`. The client stack is `CachedClient<CircuitBreaker<RateLimited<ProviderRouter>>>`; cache and breaker semantics are documented in its crate docs.
- `crates/app` is the binary: CLI, executor and axum server. Axum handlers only parse/serialise; logic belongs in the libraries.
- Routed execution's model calls go through `Ctx::call` in `executor.rs`; it enforces the hard per-question rupee budget and appends `results/calls.jsonl`. `smoke`, `mcq` and `replay` call `backend.chat` directly for checks/eval, so pricing or logging changes may need both paths.
- Route graphs (current):
  - Easy: `Answer(T1) -> Stop`.
  - Moderate: `Retrieve -> Answer(T1) -> EvidenceCheck -> Stop`; on failed evidence check escalate to `Answer(T3) -> Verify(T1) -> Stop`.
  - HighRisk: `Retrieve -> Answer(T3) -> Verify(T1) -> DoseGate -> Stop`; on judge rejection T3 retries once with the objection, then a final T1 recheck, then KCC abstain.
  One escalation is allowed, ending at a Kisan Call Centre abstain.
- The app must run with only `GROQ_API_KEY`. Gemini, DeepSeek, Ollama and the offline mock are optional paths.

## Safety invariants: do not weaken

- The dose gate is default-deny. `main.rs` loads only `safety::verified_only` rows. A row passes as `Safe` only when chemical + formulation + crop + pest all match a `checked=yes` row; missing formulation/pest, unknown chemical/crop, unparseable units, banned chemicals and harvest-before-waiting-period all block. `checked=yes` is required, not just a `source_page` citation.
- The gate runs on any answer naming a chemical, even on Easy, and escalation can never override it.
- Final confidence is `min(model, evidence, gate)`. Gate `Unknown` caps at 0.40 (below the 0.50 abstain line); `Unsafe` gives 0.0. Preserve this invariant.
- Input guard, output guard and abstention are deterministic code in `core/guard.rs`. They must never add a model call.
- Hard per-question rupee budget: before every model call the executor checks `billed so far + worst-case cost of next call <= max_inr_per_question` (`config.toml` `[budget]`, currently ₹0.50). If not, it abstains to KCC and records a `BudgetStop`. Cached calls are charged at their billed price so replays make the same decisions as live runs.
- Known ignored tests document unresolved bugs, not passing behavior: config NaN/infinity validation and percentile overflow in `crates/core/tests/edge_cases.rs`.

## Evaluation and data rules

- `data/splits/test_v1.jsonl` is frozen for a reason. Do not edit, reorder, regenerate, or line-ending-convert `data/splits/*.jsonl` or `.sha256`; `.gitattributes` marks them `-text`. `replay` refuses a hash mismatch.
- Tune on `dev_v1` only. Test is scored once.
- Never hand-write results numbers. Every number in `README.md`, docs or `results/*` must come from a command/run; `results/calls.jsonl` is generated and git-ignored.
- Raw datasets and `cache/` are git-ignored. `data/raw/` must be downloaded with `python scripts/download.py`; BhashaBench-Krishi is gated, so the HF account must accept its terms. Without KCC raw data, the app falls back to the much smaller label-table corpus.
- Python exists only for `scripts/download.py`. Do not add Python for other functionality.

## Conventions

- Rust 2024; toolchain is pinned by `rust-toolchain.toml` to `1.97.0`. Dependency versions live once in the root `Cargo.toml`; crates use `{ workspace = true }` and `[lints] workspace = true`.
- `unsafe_code` is forbidden. Clippy denies `unwrap_used`, `expect_used`, `float_cmp`, `missing_panics_doc`, etc. Tests may `unwrap`; elsewhere use `?` and silence a lint with `#[expect(lint, reason = "...")]`, not `#[allow]`.
- Libraries use `thiserror`; only the binary uses `anyhow`. Public items need `///` docs; `core` has `#![warn(missing_docs)]`.
- Tests use `pretty_assertions`, `approx`, `wiremock` and `MockClient`. They must not touch the real environment or network; `config::load` takes an env function so tests can inject one.
- Logs use `tracing` and go to stderr. Stdout is reserved for reports/JSON.
- Read `docs/CODING_STANDARDS.md` for style rules, `docs/CALCULATIONS.md` for formulas, `docs/DOSE_GATE.md` before changing dosage logic, and `docs/GUARDRAILS.md` before changing executor safety. Prefer the `justfile` and code over `docs/CODING_STANDARDS.md` where they conflict (for example, `just check` uses `nextest` and `cargo deny`, which that doc lists as "not used").

## Git and environment gotchas

- Enable hooks once per clone: `git config core.hooksPath .githooks` (already set in this checkout). `pre-commit` rejects a staged `.env`; `commit-msg` rejects `Co-authored-by` and `Generated with` lines.
- `.env` is ignored and must stay uncommitted. Keys are `secrecy::SecretString` and must never be logged. `config.toml` holds no secrets and rejects unknown fields.
- `README.md` and `docs/ARCHITECTURE.md` are partly stale: README says `serve`/`smoke`/`prep`/`run-tiers`/`eval` are not built and describes an old Easy route; ARCHITECTURE mentions a dropped T2 verifier. Trust `--help`, the code, and `docs/DECISIONS.md` over those older passages.
