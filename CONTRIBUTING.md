# Contributing

Thanks for helping improve KisanRoute. Keep changes focused, document
user-visible behavior, and report checks that were actually run.

## Set up

- Install Rust with `rustup`; the repository pins its toolchain in
  `rust-toolchain.toml`.
- Install `just`, `cargo-nextest`, `cargo-audit`, and `cargo-deny` to run the
  full `just check` recipe. CI installs these tools as well.
- To use the local Git hooks, run `git config core.hooksPath .githooks`.
- `.env.example` documents optional local settings. Keep `.env`, API keys, and
  other credentials out of commits, issues, and logs.

## Run and check

The offline mock is the no-keys path:

```sh
cargo run -p kisanroute -- --offline demo
cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"
```

Keep offline mode usable without keys. Do not make it silently call a live
provider or substitute canned mock answers into live requests.

Before submitting a change, run:

```sh
just check
```

This runs the checks defined in `justfile`: formatting, Clippy, tests,
`cargo audit`, and `cargo deny`. Include the real command result in the pull
request; do not report checks that were not run.

## Fuzzing

Fuzz targets are outside the normal workspace. Install the nightly toolchain
and `cargo-fuzz`, then run each target from the repository root:

```sh
cargo +nightly fuzz run dose_gate_text
cargo +nightly fuzz run csv_loader
cargo +nightly fuzz run request_id_header
```

Use `-- -max_total_time=60` after a target name to bound a local run.
The [CLI reference](docs/CLI.md) documents commands and process exit codes.

## Code and safety rules

- Do not add `.unwrap()` or `.expect()`; workspace Clippy lints deny both.
- Preserve the dose gate's fail-closed behavior: an unknown or unverified dose
  must remain unknown and must never be treated as safe.
- Changes to the dose gate or its supporting data need focused tests. Keep
  frozen splits and replay files read-only, and do not tune against `test_v1`.
- Preserve the estimator → plan → executor → confidence →
  escalation/termination architecture.

## Proposing a dose-table row

Only a person who has checked the source may mark a row `checked=yes`.

1. Compare the exact chemical, formulation, crop, pest, rate and units in the
   proposed row with the corresponding page of the CIB&RC *Major Uses of
   Pesticides (Insecticides)* PDF.
2. Check the dose, water volume, and waiting period against that page. Do not
   infer missing values or use an AI-generated comparison as human
   verification.
3. Record the printed MUP page in the row's `source_page` field, using the
   existing style (for example, `MUP 30.09.2026 p36`).
4. Only after that human comparison and page citation are complete may the
   reviewer set `checked=yes`. If a value is missing or does not match, leave
   the row unchecked and explain the issue.

The MUP is for guidance, not legal purposes. See
[`docs/DOSE_EVIDENCE.md`](docs/DOSE_EVIDENCE.md) for the repository's existing
evidence notes.
