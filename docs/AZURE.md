# Azure Container Apps (optional)

The jury demo should run on `localhost`. The submitted deployment runs in
**open mode** (no `KISANROUTE_API_TOKEN`) because judges review a recorded
video and the owner monitors spend. Open mode means anyone who finds the URL
can spend the Groq/DeepSeek keys; the limits are the per-question rupee
budget (₹0.50), a service-wide daily cap (`[budget] max_inr_per_day`, ₹50;
asks return 503 "service limit reached" once it is spent), 4 asks in flight
and per-IP rate limits (12 asks a minute, burst 8; 120 requests a minute for
everything else). The live app runs in Southeast Asia, so a browser in India
adds roughly 100 to 200 ms on top of the server-side `ms` in each trace. It is
not a secured deployment. To gate it again: `az containerapp update -n kisanroute -g
snh26-kisanroute --set-env-vars "KISANROUTE_API_TOKEN=secretref:api-token"`.

## What the container runs

- `serve --host 0.0.0.0 --port 8080` (the `Dockerfile` CMD), with the
  shipped plan: Easy T1, Moderate T1 + evidence check (escalates up the
  ladder if the evidence is weak), HighRisk answered by T2 with a T1 verifier
  and escalation to T3 (kimi) if it fails, then the dose gate. The image
  contains `config.live.toml` as `/app/config.toml`.
- It needs `VELONA_API_KEY` (all three tiers go through Velona: T1 deepseek-v4.1-flash, T2 gemini-3.8-flash, T3 kimi-k3.1-pro) and `GROQ_API_KEY` (photos only). Label lookup (Tier 0) is on in `config.live.toml`. The policy is `[policy] default` in
  that file (`shipped`). A request can ask for `"policy":"calibrated"`;
  that needs `DEEPSEEK_API_KEY` and the cells file
  `data/calibrated_cells_dev_v2.json` (copied into the image), and returns
  503 without the key. Photos use the Groq `qwen/qwen3.8-27b` vision model and need `GROQ_API_KEY`; without it they fail
  closed to the KCC helpline. `GET /api/capabilities` shows what is live.
- The bakeoff's 68.9% calibrated figure is an offline MCQ replay; the live
  container is not measured against it.
- `data/raw/` is not in the image, so retrieval uses the dose-table rows
  only. Only `checked=yes` dose rows can return SAFE.
- `GET /` and `GET /health` stay open; every POST needs
  `Authorization: Bearer <token>` when `KISANROUTE_API_TOKEN` is set. The
  dashboard asks for the token once on a 401.

## Checklist (PowerShell)

1. Sign in and pick the student subscription:

   ```powershell
   az login
   az account set --subscription "<Azure for Students>"
   az provider register -n Microsoft.App --wait
   az provider register -n Microsoft.OperationalInsights --wait
   az group create -n snh26-kisanroute -l southeastasia
   ```

2. Put the secrets in the session without typing them on a command line
   (`Read-Host -AsSecureString` keeps them out of history):

   ```powershell
   $groq  = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'GROQ_API_KEY')).Password
   $velona = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'VELONA_API_KEY')).Password
   $token = [Convert]::ToBase64String((1..32 | ForEach-Object { Get-Random -Maximum 256 }))
   ```

   Keep `$token` somewhere safe; you type it into the dashboard.

3. Build in Azure from the repo root and create the app (first build is
   roughly 15 minutes):

   ```powershell
   az containerapp up --name kisanroute --resource-group snh26-kisanroute --location southeastasia --environment snh26-env --source . --ingress external --target-port 8080
   ```

4. Add the secrets and map them with `secretref` (never as literal
   `--env-vars` values):

   ```powershell
   az containerapp secret set -n kisanroute -g snh26-kisanroute --secrets "groq-api-key=$groq" "velona-api-key=$velona" "api-token=$token"
   az containerapp update -n kisanroute -g snh26-kisanroute --set-env-vars "GROQ_API_KEY=secretref:groq-api-key" "VELONA_API_KEY=secretref:velona-api-key" "KISANROUTE_API_TOKEN=secretref:api-token" --cpu 0.5 --memory 1.0Gi --min-replicas 1 --max-replicas 1
   Remove-Variable groq, velona
   ```

   Add `deepseek-api-key` the same way only if you need DeepSeek.

5. Check:

   ```powershell
   $fqdn = az containerapp show -n kisanroute -g snh26-kisanroute --query properties.configuration.ingress.fqdn -o tsv
   curl.exe "https://$fqdn/health"
   curl.exe -s -o NUL -w "%{http_code}\n" -X POST -H "Content-Type: application/json" -d '{\"question\":\"When should I sow wheat?\"}' "https://$fqdn/api/ask"
   az containerapp show -n kisanroute -g snh26-kisanroute --query "properties.template.containers[0].env"
   ```

   Expect `ok`, then `401` (no token), then env entries that show
   `secretRef` and no `value`. The container log must not show the
   "WARNING: listening on 0.0.0.0 with no KISANROUTE_API_TOKEN" line.

6. When the demo period ends, stop spending:
   `az group delete -n snh26-kisanroute` (deletes everything in the group).

Do not run the load test against this URL; see `docs/LOAD_TEST.md`.

## Updating the running app (image `v3`)

Behind Azure ingress the image must be built with `TRUST_PROXY=true`;
otherwise every visitor shares one rate-limit bucket (the ingress address).

```powershell
az acr build -r cab7ed0e4d1cacr -t kisanroute:v3 --build-arg TRUST_PROXY=true .
az containerapp update -n kisanroute -g snh26-kisanroute --image cab7ed0e4d1cacr.azurecr.io/kisanroute:v3 --min-replicas 1 --max-replicas 1
```

Add the Velona key (the tiers need it) the same way, then redeploy:

```powershell
$v = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'VELONA_API_KEY')).Password
az containerapp secret set -n kisanroute -g snh26-kisanroute --secrets "velona-api-key=$v"
az containerapp update -n kisanroute -g snh26-kisanroute --set-env-vars "VELONA_API_KEY=secretref:velona-api-key"
Remove-Variable v
```

Rotate a provider key (example: DeepSeek via the Velona gateway) without
putting it on a command line:

```powershell
$k = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'DEEPSEEK_API_KEY')).Password
az containerapp secret set -n kisanroute -g snh26-kisanroute --secrets "deepseek-api-key=$k"
az containerapp update -n kisanroute -g snh26-kisanroute --set-env-vars "DEEPSEEK_API_KEY=secretref:deepseek-api-key"
Remove-Variable k
```

A new secret value takes effect on a new revision; the `update` above creates one.
