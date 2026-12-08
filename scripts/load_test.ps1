# Load test for `kisanroute serve` (docs/LOAD_TEST.md). Run from the repo root, only against 127.0.0.1.
#   powershell -File scripts\load_test.ps1 -Mode offline          # free: mock model, concurrency 1, 4, 8, 32, 200
#   powershell -File scripts\load_test.ps1 -Mode live -Confirm    # spends INR: 40 real questions at concurrency 4
# Uses `hey` when it is on PATH (go install github.com/rakyll/hey@latest); otherwise scripts/load_driver.py (Python).
# The server runs with the per-IP rate limits raised in a TEMPORARY copy of config.live.toml, because one machine
# is one IP and the shipped limit (12 asks a minute, burst 8) would turn the test into a 429 test. The shipped
# config is not changed. Results go to results\load\<mode>_<stamp>\.
param([ValidateSet("offline", "live")][string]$Mode = "offline", [switch]$Confirm, [int]$Port = 18080)
$ErrorActionPreference = "Stop"
$stamp = Get-Date -Format "yyyyMMdd_HHmm"
$out = "results\load\${Mode}_$stamp"; New-Item -ItemType Directory -Force $out | Out-Null
$tmp = Join-Path $env:TEMP "kisanroute_load.toml"
(Get-Content config.live.toml) -replace '^(ask_)?rate_limit_(per_minute|burst) *=.*', '$1rate_limit_$2 = 100000' | Set-Content -Encoding utf8 $tmp
cargo build --release -p kisanroute
$bin = ".\target\release\kisanroute.exe"
$bodies = @{
  easy = '{"question":"When should I sow wheat in Punjab?","compare_baseline":false}'
  high_risk = '{"question":"Which pesticide should I spray for aphids in my mustard and how much per acre?","compare_baseline":false}'
}
if ($Mode -eq "live") {
  $q = 40
  Write-Host "LIVE RUN: $q real questions at concurrency 4 (Easy)."
  Write-Host "  Expected cost: about INR 1.5 to 5 (dev mean INR 0.0486 to 0.12 per question)."
  Write-Host "  Worst case per question INR 4.00 (the shipped cap); the daily cap INR 150 also applies. Hard stop for this script: INR 5 expected spend; abort with Ctrl-C if the Velona balance drops faster."
  if (-not $Confirm) { Write-Host "Add -Confirm to run."; exit 0 }
  $args = @("--config", $tmp, "serve", "--port", $Port)
  $levels = @(@{c=4; n=$q; k="easy"})
} else {
  $args = @("--config", $tmp, "--offline", "serve", "--port", $Port)
  $levels = foreach ($k in "easy","high_risk") { foreach ($c in 1,4,8,32,200) { @{c=$c; n=$(if ($c -lt 4) {40} else {400}); k=$k} } }
}
$srv = Start-Process -FilePath $bin -ArgumentList $args -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 4
$hey = Get-Command hey -ErrorAction SilentlyContinue
try {
  foreach ($l in $levels) {
    $name = "$($l.k)_c$($l.c)"
    if ($hey) {
      $f = Join-Path $out "$name.body.json"; Set-Content -Encoding ascii $f $bodies[$l.k]
      & hey -n $l.n -c $l.c -m POST -H "Content-Type: application/json" -D $f "http://127.0.0.1:$Port/api/ask" | Tee-Object (Join-Path $out "$name.hey.txt")
    } else {
      python scripts\load_driver.py --url "http://127.0.0.1:$Port/api/ask" --question $l.k --n $l.n --c $l.c --out (Join-Path $out "$name.json")
    }
  }
} finally { Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue }
Write-Host "CHECK: in live mode each JSON line must show spend_inr_reported above 0 and p50_ms_200 in the seconds. If it is near 0 the answers were not model calls (no key reached the server, or another server was on the port): do not record it."
Write-Host "Raw outputs in $out. Copy the numbers into docs/LOAD_TEST.md; a cell with no output stays 'not measured'."
