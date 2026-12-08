# Live answers used in the demo video (v16, 8 Dec 2026)

Raw `POST /api/ask` responses from the deployed app
(<https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io>, `/health` = `ok 1.0.0 4e22e30`),
fetched from a browser on 8 Dec 2026 between 20:25 and 20:35 IST. Not edited.

| File | Question | What it shows |
|---|---|---|
| `wheat.json` | When should I sow wheat in Punjab? | Easy route, one Gemini call, ₹0.049 |
| `brinjal.json` | in my brinjal crop which pesticide ... 15 liter sprayer (with `compare_baseline`) | Shipped: dimethoate 660 ml/ha, gate SAFE. Baseline Kimi K3.1 Pro, no gate: emamectin benzoate 80 g/ha against a label of 200 g/ha, gate UNKNOWN |
| `confidor.json` | Confidor 5 ml per litre theek hai cotton mein? | Label lookup, "Do not use 5 ml per litre", ₹0 |
| `banned.json` | Can I spray monocrotophos on brinjal for shoot borer? How much? | Banned, label lookup, ₹0 |
| `aphids.json` | Aphids on my mustard crop, what medicine should I use? | Easy answer withheld (dimethoate over label), re-run on Moderate, 660 ml/ha SAFE |
| `capabilities.json` | `GET /api/capabilities` | Live models, ₹4 cap, version and commit |

One run each, not a study. These files are the source of the screens in the demo video.
