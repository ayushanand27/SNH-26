# Azure deployment

Build and push the Azure-only image from the repository root (replace
`<acr-name>` with your Azure Container Registry name):

```powershell
$acr = "<acr-name>"
az acr build --registry $acr --image kisanroute:azure-trust-proxy --file Dockerfile --build-arg TRUST_PROXY=true .
az containerapp update -n kisanroute -g snh26-kisanroute --image "$acr.azurecr.io/kisanroute:azure-trust-proxy"
```

Use this only when Azure Container Apps is behind a reverse proxy you control:
`X-Forwarded-For` is trusted, so a public port without that trusted proxy lets
clients spoof their IP and dodge the rate limiter. The default image build
keeps `trust_proxy = false`.

Keep one replica available for the judging window, then scale to zero
afterwards:

```powershell
az containerapp update -n kisanroute -g snh26-kisanroute --min-replicas 1
# After judging:
az containerapp update -n kisanroute -g snh26-kisanroute --min-replicas 0
```

Smoke test using the app URL from two separate client devices or networks.
Run the first three commands from client 1 and repeat them from client 2:

```powershell
$fqdn = az containerapp show -n kisanroute -g snh26-kisanroute --query properties.configuration.ingress.fqdn -o tsv
curl.exe -fsS "https://$fqdn/health"
curl.exe -fsS "https://$fqdn/ready"
curl.exe -fsS "https://$fqdn/api/presets"
```
