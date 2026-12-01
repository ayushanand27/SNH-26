# KisanRoute task runner.
set windows-shell := ["cmd.exe", "/c"]

# Run formatting, lints, tests, security audit and license/ban checks.
check:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo nextest run
    cargo audit
    cargo deny check

# Run mutation testing on the dose gate modules only.
mutants:
    cargo mutants --file "crates/core/src/dose*.rs"
