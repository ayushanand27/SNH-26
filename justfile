# KisanRoute task runner.
set windows-shell := ["cmd.exe", "/c"]

# Run formatting, lints, tests, security audit and license/ban checks.
check:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo nextest run
    cargo audit
    cargo deny check

# Offline demo: three questions through the router and a fixed pipeline (mock answers).
demo:
    cargo run -p kisanroute -- --offline demo

# Tests only.
test:
    cargo test --workspace

# Re-derive the committed v5 / v5b result tables from their journals (no network,
# no keys, no raw data), then run the offline smoke test. Fails if a table drifts.
reproduce:
    python scripts/derived_analysis.py results/experiment_v5 --out results/experiment_v5/derived.md
    python scripts/derived_analysis.py results/experiment_v5b --out results/experiment_v5b/derived.md
    git diff --exit-code -- results/experiment_v5/derived.md results/experiment_v5b/derived.md
    python scripts/stop_reasons.py results/experiment_v5b
    cargo run -p kisanroute -- --offline smoke
    python scripts/media_eval.py --check
    python scripts/check_links.py
    python scripts/numbers.py --check

# Lint the helper scripts and spelling (needs: pip install ruff codespell shellcheck-py).
lint-scripts:
    ruff check scripts
    codespell README.md docs crates scripts
    shellcheck -S warning scripts/*.sh

# Pre-submission checks: secrets, media files, links, numbers, form counts, README length, clean tree.
presubmit:
    bash scripts/presubmit.sh

# Run mutation testing on the dose gate modules only.
mutants:
    cargo mutants --file "crates/core/src/dose*.rs"
