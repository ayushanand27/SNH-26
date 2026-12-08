# D51: run the shipped design end to end on the 90 dev rows (live, cap INR 15).
# Run from the repo root on the laptop (D:\SNH-26). Needs VELONA_API_KEY in .env
# (answers: Gemini 3.8 Flash; verifier: DeepSeek v4.1 Flash). Resumable: run it
# again after a stop and cached questions are not paid for twice.
param([double]$BudgetInr = 15)
$ErrorActionPreference = "Stop"
cargo build --release -p kisanroute
$env:KISANROUTE_REQUEST_TIMEOUT_SECS = "30"   # D5: 30 s per call
Write-Host "Cap: INR $BudgetInr in total; per-question cap INR 4.00 (no question starts if spent + 4 > cap)."
.\target\release\kisanroute.exe --config config.live.toml dev-shipped `
  --split data/splits/dev_sweep.jsonl --out results/dev_v7 --budget-inr $BudgetInr --run
Write-Host "Report: results/dev_v7/report.md. Then: python scripts/apply_dev_v7.py"
