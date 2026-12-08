# D52: partial held-out run (Easy and Moderate), two arms, paired, cap INR 25.
# Run after: python scripts/make_test_v6_partial.py   (refuses if the fresh pool is too small)
# Needs VELONA_API_KEY in .env. Resumable.
param([double]$BudgetInr = 25)
$ErrorActionPreference = "Stop"
if (-not (Test-Path data/splits/test_v6_partial.jsonl)) { throw "No test_v6_partial split: run python scripts/make_test_v6_partial.py first." }
cargo build --release -p kisanroute
$env:KISANROUTE_REQUEST_TIMEOUT_SECS = "30"
Write-Host "Modelled cost about INR 20.5 for 200 rows x 2 arms; hard cap INR $BudgetInr. Arms: (a) shipped config.live.toml, (b) fixed Gemini + gate, no retrieval."
.\target\release\kisanroute.exe --config config.live.toml dev-shipped `
  --split data/splits/test_v6_partial.jsonl --out results/test_v6_partial --budget-inr $BudgetInr --run
Write-Host "Report: results/test_v6_partial/report.md. Then: python scripts/apply_test_v6_partial.py"
