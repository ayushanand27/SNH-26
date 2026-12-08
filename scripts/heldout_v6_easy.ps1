# D59: Easy cost run, 300 fresh Easy rows, two arms, paired, cap INR 40.
# Run after: .\target\release\kisanroute.exe --config config.live.toml make-split-v6-easy   (refuses if fewer than 300 fresh Easy rows; needs data/raw and the local test_v6_partial.jsonl)
# Needs VELONA_API_KEY in .env. Resumable.
param([double]$BudgetInr = 40)
$ErrorActionPreference = "Stop"
if (-not (Test-Path data/splits/test_v6_easy.jsonl)) { throw "No test_v6_easy split: run: .\target\release\kisanroute.exe --config config.live.toml make-split-v6-easy" }
cargo build --release -p kisanroute
$env:KISANROUTE_REQUEST_TIMEOUT_SECS = "30"
Write-Host "Modelled cost about INR 25 for 300 rows x 2 arms; hard cap INR $BudgetInr. Arms: (a) shipped config.live.toml, (b) fixed Gemini + gate, no retrieval."
.\target\release\kisanroute.exe --config config.live.toml dev-shipped `
  --split data/splits/test_v6_easy.jsonl --out results/test_v6_easy --budget-inr $BudgetInr --run
Write-Host "Report: results/test_v6_easy/report.md. Then: python scripts/analyze_v6_easy.py"
