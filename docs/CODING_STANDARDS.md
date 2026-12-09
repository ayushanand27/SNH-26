# Coding standards

The rules this repo follows, drawn from production Rust LLM codebases (openai/codex `codex-rs` and TensorZero, read 1 Dec 2026) and cut down to what fits a six-day build.

## Before every commit

All three must pass.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

## Rules at a glance

```mermaid
flowchart LR
    A[Workspace] --> B[Lints]
    B --> C[Errors]
    C --> D[Tests]
    D --> E[Docs]
    E --> F[Secrets and honesty]
```

| Area | Rule |
|---|---|
| Workspace | One virtual workspace, `resolver = "2"`. `edition = "2024"` and `rust-version` set once in `[workspace.package]`. Every dependency version declared once in `[workspace.dependencies]` and used as `dep = { workspace = true }`. Every crate has `[lints] workspace = true`. `rust-toolchain.toml` pins the toolchain with clippy and rustfmt. `rustfmt.toml` sets `edition = "2024"` |
| Lints (root `Cargo.toml`) | `unsafe_code = "forbid"`. Clippy deny: `unwrap_used`, `expect_used`, `dbg_macro`, `todo`, `await_holding_lock`, `redundant_clone`, `needless_collect`, `uninlined_format_args`, `manual_range_contains`, `missing_panics_doc`, `float_cmp`. `clippy.toml` allows `unwrap` and `expect` in tests only. Use `#[expect(...)]` with a reason, not `#[allow(...)]` |
| Errors | Libraries: one `thiserror` enum per layer (`ConfigError`, `CostError`, `DataError`, `DoseError`, `PlanError`, `LlmError`). Binary only: `anyhow`. Helper methods where useful (`is_retryable()`, `retry_after()`). Matches on our own enums are exhaustive, with no `_ =>` on `Route`, `NodeKind` or `Verdict`. Messages say what failed and where, in plain words |
| Server | Thin axum handlers, logic in the library crates. The app error type has `status_code()` and implements `IntoResponse` as `(status, Json)`. Graceful shutdown on Ctrl-C |
| Layout | `lib.rs` declares modules and re-exports the public API. One concept per file. Unit tests in a sibling `foo_tests.rs` (`#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`). Integration tests in `tests/` |
| Names | `snake_case` for functions, files and variables. Test names are full sentences, e.g. `three_t1_samples_cost_more_than_one_t3_call` |
| Docs | `//!` summary at the top of each file. `///` on every public item. `# Errors` on every function returning `Result`. `# Examples` where useful. `#![warn(missing_docs)]` in `kisanroute-core`, doctests run in core. Every formula in code has its worked example in the doc comment and in [CALCULATIONS.md](CALCULATIONS.md) |
| Tests | `pretty_assertions` for diffs. `approx` for floats, never `==`. `wiremock` to fake the Groq HTTP API. `MockClient` as the offline provider. Tests never touch the real environment or network. Config loading takes an `env` function so tests pass a map |
| HTTP and async | One shared `reqwest::Client` with timeouts. Native `async fn` in traits, no `async_trait`. Retry 429, 5xx and transport errors with exponential backoff and jitter, honouring `Retry-After`. Never hold a lock across `.await` |
| Logging | `tracing` everywhere. `tracing_subscriber` is set up only in the binary. Filter from `RUST_LOG` (`EnvFilter`). Logs go to stderr so stdout stays clean for JSON output |
| Secrets | `config.toml` names nothing secret. Keys come from the environment or `.env`. Keys are `secrecy::SecretString`, so debug printing shows `[REDACTED]`. `.env` is in `.gitignore`. TOML structs use `#[serde(deny_unknown_fields)]`, so a typo in config fails loudly |

## Honesty rules for docs and results

| Rule |
|---|
| Never write a result number that did not come from a run. Use "TBD after run" |
| Mark illustrative numbers as illustrative |
| Mark unverified sources as unverified |

## Deliberately not used

| Tool | Why |
|---|---|
| Bazel, `deny.toml`, `nextest`, `googletest`, OpenTelemetry | Too heavy for this project |
