# Demo video script (under 5 minutes)

Record on the PC with the live keys loaded (`cargo run -p kisanroute -- serve --port 8080`, open http://127.0.0.1:8080). Screen at 1080p, browser zoom 110%. Never show the `.env` file or a terminal that prints keys.

| Time | Screen | Say (short) |
|---|---|---|
| 0:00–0:25 | Title slide | "KisanRoute answers farmers' questions and decides, per question, how much AI to spend and how much checking it needs. Built for NeuroRoute, SNH-AI-02." |
| 0:25–0:55 | Slide: problem | "A fixed pipeline either wastes a big model on easy questions or under-checks risky ones. For farmers a wrong pesticide dose is the costly error." |
| 0:55–1:30 | Demo page, click **Easy** | Point at: green *easy* badge, reasons, graph is one node, ~₹0.002, a few hundred ms, confidence 1.00. "One small-model call. No retrieval, no verifier." |
| 1:30–2:05 | Click **Moderate** | Point at: retrieval node, evidence support, cost and latency higher. "It pulls Kisan Call Centre answers and checks the answer is supported; if not, it escalates." |
| 2:05–3:05 | Click **High-risk dose** | Point at: red badge with the dose words that triggered it; graph with T3, T1 verifier, dashed *escalated* node; highlighted retry rows; dose gate verdict; final confidence = min(model, evidence, gate); the answer is the KCC referral. "Escalation can never override the gate. A dose it cannot verify is never shown." |
| 3:05–3:30 | Click **Hindi**, then **Hinglish brand** | "Hindi and brand names like Confidor route high-risk too." |
| 3:30–4:20 | Terminal: `cargo run -p kisanroute -- --offline bakeoff --split data/splits/dev_v1.jsonl --replay results/replay_dev_v1.jsonl` | "Every policy is scored on the same recorded model replies. Against the fixed safe pipeline, the tuned router is 29% faster and slightly cheaper with no more wrong answers. Against one big-model call it costs more but shows far fewer wrong answers. Test-split numbers are in the README." (Update with test numbers once scored.) |
| 4:20–4:50 | README credits / NOTICE | "Groq gpt-oss models, BhashaBench-Krishi and KCC data; routing ideas from RouteLLM, FrugalGPT and AutoMix are credited. The dose gate, rupee budget and Hindi routing are ours." |
| 4:50–5:00 | Repo URL | "Code, tests and results are on GitHub." |

Checks before recording: `cargo test` green; one live `ask` works (Groq key valid, daily cap not spent); demo page loads; the numbers you say match `results/bakeoff_*.md`.
