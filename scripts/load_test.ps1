# Load test for `kisanroute serve` (docs/LOAD_TEST.md). Run from the repo root, only against 127.0.0.1.
#   powershell -File scripts\load_test.ps1 -Mode offline          # free: mock model, concurrency 1, 4, 8, 32, 200
#   powershell -File scripts\load_test.ps1 -Mode live -Confirm    # spends INR: 40 real questions at concurrency 4
#   powershell -File scripts\load_test.ps1 -Mode live -Question high_risk -Confirm   # same, High risk (gate + verifier), about INR 4 to 10
# Uses `hey` when it is on PATH (go install github.com/rakyll/hey@latest); otherwise scripts/load_driver.py (Python).
# The server runs with the per-IP rate limits raised in a TEMPORARY copy of config.live.toml, because one machine
# is one IP and the shipped limit (12 asks a minute, burst 8) would turn the test into a 429 test. The shipped
# config is not changed. Results go to results\load\<mode>_<stamp>\.
param([ValidateSet("offline", "live")][string]$Mode = "offline", [ValidateSet("easy", "high_risk")][string]$Question = "easy", [switch]$Confirm, [int]$Port = 18080)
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
  Write-Host "LIVE RUN: $q real questions at concurrency 4 ($Question), each with a different note so the answer cache cannot serve it."
  if ($Question -eq "easy") { Write-Host "  Expected cost: about INR 1.5 to 5 (dev mean INR 0.0486 to 0.12 per question)." }
  else { Write-Host "  Expected cost: about INR 4 to 10 (High risk runs the answer, the dose gate and the verifier)." }
  Write-Host "  Worst case per question INR 4.00 (the shipped cap); the daily cap INR 150 also applies. Hard stop for this script: INR 10 expected spend; abort with Ctrl-C if the Velona balance drops faster."
  if (-not $Confirm) { Write-Host "Add -Confirm to run."; exit 0 }
  # The server process must see the keys. Stop here, before any spend, if they are not set in this shell.
  if (-not $env:VELONA_API_KEY) { throw "VELONA_API_KEY is not set in this shell: the server would hand every question off instantly. Set it, then run again." }
  if (-not $env:DEEPSEEK_API_KEY) { throw "DEEPSEEK_API_KEY is not set in this shell." }
  $serverArgs = @("--config", $tmp, "serve", "--port", $Port)
  $levels = @(@{c=4; n=$q; k=$Question})
} else {
  $serverArgs = @("--config", $tmp, "--offline", "serve", "--port", $Port)
  $levels = foreach ($k in "easy","high_risk") { foreach ($c in 1,4,8,32,200) { @{c=$c; n=$(if ($c -lt 4) {40} else {400}); k=$k} } }
}
$srvlog = Join-Path $out "server.log"; $srverr = Join-Path $out "server.err.log"
$srv = Start-Process -FilePath $bin -ArgumentList $serverArgs -PassThru -WindowStyle Hidden -RedirectStandardOutput $srvlog -RedirectStandardError $srverr
Start-Sleep -Seconds 4
if ($Mode -eq "live") {
  $log = (Get-Content $srvlog, $srverr -ErrorAction SilentlyContinue) -join "`n"
  if ($log -match "no cloud provider key|key is not set") { Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue; throw "The server started without the keys (see $srverr): not a live run. Nothing was spent." }
}
$reqmodel = @(if ($Mode -eq "live") { "--require-model"; "--unique" })
# Live mode always uses the Python driver: only it makes each question unique and checks every answer came from a model.
$hey = if ($Mode -eq "live") { $null } else { Get-Command hey -ErrorAction SilentlyContinue }
try {
  foreach ($l in $levels) {
    $name = "$($l.k)_c$($l.c)"
    if ($hey) {
      $f = Join-Path $out "$name.body.json"; Set-Content -Encoding ascii $f $bodies[$l.k]
      & hey -n $l.n -c $l.c -m POST -H "Content-Type: application/json" -D $f "http://127.0.0.1:$Port/api/ask" | Tee-Object (Join-Path $out "$name.hey.txt")
    } else {
      python scripts\load_driver.py --url "http://127.0.0.1:$Port/api/ask" --question $l.k --n $l.n --c $l.c --out (Join-Path $out "$name.json") @reqmodel
      if ($LASTEXITCODE -eq 2) { Write-Host "INVALID live run: not every request was answered by a model. Do not record these numbers; fix the cause (see $srverr) and run again."; break }
    }
  }
} finally { Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue }
Write-Host "CHECK: in live mode the run is valid only if no INVALID line was printed: every request needs a 200, at least one model call and INR above 0 (checked by --require-model)."
Write-Host "Raw outputs in $out. Copy the numbers into docs/LOAD_TEST.md; a cell with no output stays 'not measured'."
