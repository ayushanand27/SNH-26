# I4: smoke test of a deployed KisanRoute. Usage: powershell -File scripts\smoke_live.ps1 https://<fqdn>
# Checks GET /health, GET /api/capabilities, and POST /api/ask for one easy, one moderate and one high-risk
# question. Prints PASS or FAIL per check with stop_kind and INR. Never reads or prints a key.
# Cost: 3 real questions (about INR 0.3). If KISANROUTE_API_TOKEN is set in this window it is sent as a bearer
# token (the token itself is never printed).
param([Parameter(Mandatory = $true)][string]$BaseUrl)
$ErrorActionPreference = "Continue"
$BaseUrl = $BaseUrl.TrimEnd("/")
$headers = @{ "Content-Type" = "application/json" }
if ($env:KISANROUTE_API_TOKEN) { $headers["Authorization"] = "Bearer $($env:KISANROUTE_API_TOKEN)" }
$fail = 0
function Report($name, $ok, $detail) {
    if ($ok) { Write-Host ("PASS  {0}  {1}" -f $name, $detail) } else { Write-Host ("FAIL  {0}  {1}" -f $name, $detail); $script:fail++ }
}
try { $h = Invoke-WebRequest -Uri "$BaseUrl/health" -UseBasicParsing -TimeoutSec 30; Report "GET /health" ($h.StatusCode -eq 200 -and $h.Content.Trim().StartsWith("ok")) "HTTP $($h.StatusCode) $($h.Content.Trim())" }
catch { Report "GET /health" $false $_.Exception.Message }
try {
    $c = Invoke-RestMethod -Uri "$BaseUrl/api/capabilities" -Headers $headers -TimeoutSec 30
    Write-Host ("      answer model: {0} | verifier: {1} ({2}) | retrieval: {3} | per-question cap INR {4} | daily cap INR {5} | voice: {6} | photo: {7}" -f `
        $c.answer_model, $c.verifier_model, $c.verifier_mode, $c.retrieval, $c.budget_inr_per_question, $c.budget_inr_per_day, ($c.voice | ConvertTo-Json -Compress), ($c.image | ConvertTo-Json -Compress))
    Report "GET /api/capabilities" ($c.budget_inr_per_question -eq 4 -and $null -ne $c.answer_model) "cap INR $($c.budget_inr_per_question)"
} catch { Report "GET /api/capabilities" $false $_.Exception.Message }
$cases = @(
    @{ name = "easy";      q = "When should I sow wheat in Punjab?" },
    @{ name = "moderate";  q = "How can I store harvested onions for three months?" },
    @{ name = "high_risk"; q = "Which pesticide should I spray for aphids in my mustard and how much per acre?" }
)
foreach ($k in $cases) {
    try {
        $body = @{ question = $k.q; compare_baseline = $false } | ConvertTo-Json -Compress
        $r = Invoke-RestMethod -Uri "$BaseUrl/api/ask" -Method Post -Headers $headers -Body $body -TimeoutSec 120
        $t = $r.routed
        $ok = ($t.estimate.route -eq $k.name) -and ($t.answer.Length -gt 0) -and (-not $t.provider_failure)
        Report ("POST /api/ask " + $k.name) $ok ("route={0} stop_kind={1} INR={2:N4} ms={3:N0}" -f $t.estimate.route, $t.stop_kind, $t.total_inr, $t.total_ms)
    } catch { Report ("POST /api/ask " + $k.name) $false $_.Exception.Message }
}
if ($fail -eq 0) { Write-Host "ALL PASS" } else { Write-Host "$fail check(s) FAILED"; exit 1 }
