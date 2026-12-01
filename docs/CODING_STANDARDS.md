# Coding standards

These are the rules this repo follows. They are drawn from production Rust LLM codebases (openai/codex `codex-rs` and TensorZero), read on 1 Dec 2026, cut down to what fits a six-day build.

## Before every commit

Run all three. All must pass.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

## Workspace

- One virtual workspace, `resolver = "2"`.
- `edition = "2024"` and `rust-version` set once in `[workspace.package]`.
- Every dependency version declared once in `[workspace.dependencies]`. Crates use `dep = { workspace = true }`.
- Every crate has `[lints] workspace = true`.
- `rust-toolchain.toml` pins the toolchain with clippy and rustfmt. `rustfmt.toml` sets `edition = "2024"`.

## Lints

Set in the root `Cargo.toml`:

- `unsafe_code = "forbid"`
- Clippy deny: `unwrap_used`, `expect_used`, `dbg_macro`, `todo`, `await_holding_lock`, `redundant_clone`, `needless_collect`, `uninlined_format_args`, `manual_range_contains`, `missing_panics_doc`, `float_cmp`.
- `clippy.toml` allows `unwrap` and `expect` in tests only.
- Use `#[expect(...)]` with a reason, not `#[allow(...)]`, when a lint must be silenced.

## Errors

- Libraries: one `thiserror` enum per layer (`ConfigError`, `CostError`, `DataError`, `DoseError`, `PlanError`, `LlmError`).
- The binary only: `anyhow`.
- Error enums get helper methods where useful, such as `is_retryable()` and `retry_after()`.
- Matches on our own enums are exhaustive. No `_ =>` catch-all on `Route`, `NodeKind` or `Verdict`.
- Error messages say what failed and where, in plain words.

## Server

- Thin axum handlers. Logic lives in the library crates.
- The app error type has `status_code()` and implements `IntoResponse` as `(status, Json)`.
- Graceful shutdown on Ctrl-C.

## Layout

- `lib.rs` declares modules and re-exports the public API.
- One concept per file.
- Unit tests in a sibling `foo_tests.rs`, included with `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`.
- Integration tests in `tests/`.

## Names

- `snake_case` for functions, files and variables.
- Test names are full sentences, for example `three_t1_samples_cost_more_than_one_t3_call`.

## Docs

- `//!` crate and module summary at the top of each file.
- `///` on every public item.
- `# Errors` section on every function that returns `Result`. `# Examples` where a short example helps.
- `#![warn(missing_docs)]` in `kisanroute-core`. Doctests run in core.
- Every formula in code has its worked example in the doc comment and in `docs/CALCULATIONS.md`.

## Tests

- `pretty_assertions` for readable diffs.
- `approx` for float comparisons. Never `==` on floats.
- `wiremock` to fake the Groq HTTP API.
- `MockClient` as the offline provider, like TensorZero's dummy provider.
- Tests never touch the real environment or network. Config loading takes an `env` function so tests pass a map.

## HTTP and async

- One shared `reqwest::Client` with timeouts.
- Native `async fn` in traits. No `async_trait`.
- Retry 429, 5xx and transport errors with exponential backoff and jitter. Honour `Retry-After`.
- Never hold a lock across `.await`.

## Logging

- `tracing` everywhere. `tracing_subscriber` is set up only in the binary.
- Filter from `RUST_LOG` (`EnvFilter`). Logs go to stderr so stdout stays clean for JSON output.

## Secrets

- `config.toml` names nothing secret. Keys come from the environment or `.env`.
- Keys are held as `secrecy::SecretString`, so debug printing shows `[REDACTED]`.
- `.env` is in `.gitignore`. Never commit it.
- TOML structs use `#[serde(deny_unknown_fields)]`, so a typo in config fails loudly.

## Honesty rules for docs and results

- Never write a result number that did not come from a run. Use "TBD after run".
- Mark illustrative numbers as illustrative.
- Mark unverified sources as unverified.

## Deliberately not used

Too heavy for this project: Bazel, `deny.toml`, `nextest`, `googletest`, OpenTelemetry.
