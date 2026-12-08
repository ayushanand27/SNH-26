# Deploy (Docker, Azure Container Apps)

The image serves the web page and API with `config.live.toml` (copied to `/app/config.toml`): Gemini 3.8 Flash answers every route, DeepSeek v4.1 Flash verifies High-risk answers, the dose gate runs on every route, ₹4.00 per-question cap, ₹150 daily cap. The High-risk verifier is advisory (a disagreement adds a KVK/KCC caution; the answer is not withheld) and `data/raw/` is not in the image, so retrieval searches the dose label table rows, not the KCC corpus. `GET /api/capabilities` reports the cap, the corpus and the models that are live.

**Not done yet:** the public URL still runs an earlier build. Steps below redeploy it. They are written down, not run.

## Before you redeploy: use a new key

The Velona key used during development was pasted into chats and logs. Create a new key in the Velona dashboard, revoke the old one, and use only the new one below. Never type a key on a command line or into a file; `Read-Host -AsSecureString` keeps it out of shell history.

## Redeploy the running app (PowerShell)

1. Build the image in Azure. `TRUST_PROXY=true` is required behind Azure ingress, otherwise every visitor shares one rate-limit bucket.

   ```powershell
   az acr build -r cab7ed0e4d1cacr -t kisanroute:v6 --build-arg TRUST_PROXY=true .
   ```

2. Put the keys in environment variables of this PowerShell window only (typed hidden, never on a command line or in a file), store them as Container Apps secrets, then clear them:

   ```powershell
   $env:VELONA_API_KEY = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'NEW VELONA_API_KEY')).Password
   $env:GROQ_API_KEY   = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'GROQ_API_KEY (voice only; Enter to skip)')).Password
   az containerapp secret set -n kisanroute -g snh26-kisanroute --secrets "velona-api-key=$env:VELONA_API_KEY" "groq-api-key=$env:GROQ_API_KEY"
   Remove-Item Env:VELONA_API_KEY, Env:GROQ_API_KEY
   ```

   | Secret name | Environment variable in the app | Needed for |
   |---|---|---|
   | `velona-api-key` | `VELONA_API_KEY` | every answer (Gemini 3.8 Flash), the High-risk verifier (DeepSeek v4.1 Flash) and photos (Gemini through Velona). Required |
   | `groq-api-key` | `GROQ_API_KEY` | voice notes (Groq Whisper) only |
   | `deepseek-api-key` | `DEEPSEEK_API_KEY` | nothing in `config.live.toml`: DeepSeek is reached through Velona. Only for the optional direct-DeepSeek tier that is commented out in that file; leave it unset |

   **If `GROQ_API_KEY` is absent** the app still starts and text and photo questions work; `GET /api/capabilities` reports `voice` as off, and a voice note makes zero model calls and returns the Kisan Call Centre hand-off (1800-180-1551) with the reason in the trace. If `VELONA_API_KEY` is absent no answer can be made: every question hands off to KCC and capabilities shows photo off. Photos are read by Gemini 3.8 Flash through Velona (the Groq free tier rate-limited photos, see [MEDIA_EVAL.md](MEDIA_EVAL.md)).

3. Point the app at the new image and the secrets (creates a new revision, so the new secret takes effect):

   ```powershell
   az containerapp update -n kisanroute -g snh26-kisanroute --image cab7ed0e4d1cacr.azurecr.io/kisanroute:v6 --set-env-vars "VELONA_API_KEY=secretref:velona-api-key" "GROQ_API_KEY=secretref:groq-api-key" --min-replicas 1 --max-replicas 1
   ```

4. Check:

   ```powershell
   $fqdn = az containerapp show -n kisanroute -g snh26-kisanroute --query properties.configuration.ingress.fqdn -o tsv
   curl.exe "https://$fqdn/health"
   curl.exe "https://$fqdn/api/capabilities"
   az containerapp show -n kisanroute -g snh26-kisanroute --query "properties.template.containers[0].env"
   ```

   Then run the smoke test, which prints PASS or FAIL per check and no key (it makes 3 real questions, about ₹0.3 in all):

   ```powershell
   powershell -File scripts\smoke_live.ps1 "https://$fqdn"
   ```

   **Known smoke result on 8 Dec 2026 (v7, `kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io`):** health, capabilities, easy and high-risk PASS; the moderate check FAILS because the estimator routes that question ("How can I store harvested onions for three months?", hand label moderate) to Easy. That is the documented Moderate recall gap (0 of 14, LIMITATIONS.md), not a deployment fault; the answer was produced and the gate ran. The check was left as written, not loosened.

Expect `ok`; capabilities with `"budget_inr_per_question": 4.0`, `"answer_model": "google/gemini-3.8-flash"` and `"corpus"` naming the label table; env entries with `secretRef` and no `value`.

## Access and limits

The deployment runs in open mode (no `KISANROUTE_API_TOKEN`) so judges can try it; anyone with the URL can spend the key. Limits: ₹4.00 per question, ₹150 per day for the whole service (then 503 "service limit reached" until the next UTC day), 4 asks in flight, per-IP rate limits (12 asks a minute, burst 8). To require a token:

```powershell
$token = [Convert]::ToBase64String((1..32 | ForEach-Object { Get-Random -Maximum 256 }))
az containerapp secret set -n kisanroute -g snh26-kisanroute --secrets "api-token=$token"
az containerapp update -n kisanroute -g snh26-kisanroute --set-env-vars "KISANROUTE_API_TOKEN=secretref:api-token"
```

`GET /` and `GET /health` stay open; every POST then needs `Authorization: Bearer <token>`. The page asks for it once on a 401.

The app runs in Azure Southeast Asia, so a browser in India adds roughly 100 to 200 ms of network round trip on top of the server-side `ms` in each trace. Do not run the load test against this URL ([LOAD_TEST.md](LOAD_TEST.md)).

## First-time setup

```powershell
az login
az account set --subscription "<Azure for Students>"
az provider register -n Microsoft.App --wait
az provider register -n Microsoft.OperationalInsights --wait
az group create -n snh26-kisanroute -l southeastasia
az containerapp up --name kisanroute --resource-group snh26-kisanroute --location southeastasia --environment snh26-env --source . --ingress external --target-port 8080
```

Then steps 2 to 4 above. When the demo period ends: `az group delete -n snh26-kisanroute`.

## Run the image locally

```bash
docker build -t kisanroute .
docker run --rm -p 8080:8080 kisanroute --offline serve --host 0.0.0.0 --port 8080
```

`--offline` uses canned answers and needs no key.
