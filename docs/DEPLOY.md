# Deploy (Docker, Azure Container Apps)

## The running deployment

| Item | Value |
|---|---|
| Live URL | <https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io> |
| Build | version 1.0.0, commit `4e22e30`, image tag `v16` (check `GET /health`, it prints `ok 1.0.0 4e22e30`) |
| Config | `config.live.toml`, copied into the image as `/app/config.toml` |
| Answers | Gemini 3.8 Flash on every route |
| Verifier | DeepSeek v4.1 Flash on High risk, advisory (a disagreement adds a KVK / Kisan Call Centre caution and keeps the answer) |
| Dose gate | On every route |
| Caps | ₹4.00 per question, ₹150 per day for the whole service |
| Retrieval | `data/raw/` is not in the image, so retrieval searches the 44 label-table rows, not the Kisan Call Centre corpus |
| Region | Azure Southeast Asia. A browser in India adds roughly 100 to 200 ms of round trip on top of the `ms` in each trace |

`GET /api/capabilities` reports the cap, the corpus and the models that are live.

## Keys and secrets

The Velona key used during development was pasted into chats and logs. Create a new key in the Velona dashboard, revoke the old one, and use only the new one. Never type a key on a command line or into a file. `Read-Host -AsSecureString` keeps it out of shell history.

| Secret name | Environment variable in the app | Needed for |
|---|---|---|
| `velona-api-key` | `VELONA_API_KEY` | Every answer (Gemini 3.8 Flash), the High-risk verifier (DeepSeek v4.1 Flash) and photos. Required |
| `groq-api-key` | `GROQ_API_KEY` | Voice notes (Groq Whisper) only |
| `deepseek-api-key` | `DEEPSEEK_API_KEY` | Nothing in `config.live.toml`: DeepSeek is reached through Velona. Leave it unset |

| If this key is missing | What happens |
|---|---|
| `GROQ_API_KEY` | App still starts. Text and photo work. `/api/capabilities` shows `voice` off. A voice note makes no model call and hands off to the Kisan Call Centre (1800-180-1551) with the reason in the trace |
| `VELONA_API_KEY` | No answer can be made. Every question hands off to the Kisan Call Centre and photo shows off |

## Redeploy (PowerShell)

```mermaid
flowchart LR
    B[Build image<br/>new tag] --> P[Push to ACR] --> S[Set secrets] --> U[Update app<br/>new revision] --> C[Check /health<br/>and smoke test]
```

1. Build and push the image with a new tag each time. Build with `--provenance=false --sbom=false`, otherwise Azure fails with "image not found" because of a multi-arch manifest. `TRUST_PROXY=true` is required behind Azure ingress, otherwise every visitor shares one rate-limit bucket. `GIT_SHA` is what `/health` prints.

   ```powershell
   $sha = git rev-parse --short HEAD
   docker build --provenance=false --sbom=false --build-arg TRUST_PROXY=true --build-arg GIT_SHA=$sha -t cab7ed0e4d1cacr.azurecr.io/kisanroute:v17 .
   az acr login -n cab7ed0e4d1cacr
   docker push cab7ed0e4d1cacr.azurecr.io/kisanroute:v17
   ```

2. Put the keys in this PowerShell window only, store them as Container Apps secrets, then clear them:

   ```powershell
   $env:VELONA_API_KEY = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'NEW VELONA_API_KEY')).Password
   $env:GROQ_API_KEY   = [Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'GROQ_API_KEY (voice only; Enter to skip)')).Password
   az containerapp secret set -n kisanroute -g snh26-kisanroute --secrets "velona-api-key=$env:VELONA_API_KEY" "groq-api-key=$env:GROQ_API_KEY"
   Remove-Item Env:VELONA_API_KEY, Env:GROQ_API_KEY
   ```

3. Point the app at the new image. This creates a new revision, so the secrets take effect:

   ```powershell
   az containerapp update -n kisanroute -g snh26-kisanroute --image cab7ed0e4d1cacr.azurecr.io/kisanroute:v17 --set-env-vars "VELONA_API_KEY=secretref:velona-api-key" "GROQ_API_KEY=secretref:groq-api-key" --min-replicas 1 --max-replicas 1
   ```

4. Check:

   ```powershell
   $fqdn = az containerapp show -n kisanroute -g snh26-kisanroute --query properties.configuration.ingress.fqdn -o tsv
   curl.exe "https://$fqdn/health"
   curl.exe "https://$fqdn/api/capabilities"
   powershell -File scripts\smoke_live.ps1 "https://$fqdn"
   ```

   | Expect | Value |
   |---|---|
   | `/health` | `ok <version> <commit>` |
   | `/api/capabilities` | `"budget_inr_per_question": 4.0`, `"answer_model": "google/gemini-3.8-flash"`, `"corpus"` naming the label table |
   | Environment entries | `secretRef`, no `value` |
   | Smoke test | PASS or FAIL per check, no key printed. Makes 3 real questions, about ₹0.3 in all |

## Access and limits

The deployment runs in open mode (no `KISANROUTE_API_TOKEN`) so judges can try it. Anyone with the URL can spend the key.

| Limit | Value |
|---|---|
| Per question | ₹4.00 |
| Per day, whole service | ₹150, then 503 "service limit reached" until the next UTC day |
| Questions at once | 4 (a fifth gets 503) |
| Per-IP rate limit | 12 asks a minute |
| Replicas | 1 (`--max-replicas 1`) |

To require a token, set a secret and the environment variable. `GET /` and `GET /health` stay open. Every POST then needs `Authorization: Bearer <token>`.

```powershell
$token = [Convert]::ToBase64String((1..32 | ForEach-Object { Get-Random -Maximum 256 }))
az containerapp secret set -n kisanroute -g snh26-kisanroute --secrets "api-token=$token"
az containerapp update -n kisanroute -g snh26-kisanroute --set-env-vars "KISANROUTE_API_TOKEN=secretref:api-token"
```

Do not run the load test against this URL ([LOAD_TEST.md](LOAD_TEST.md)).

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
