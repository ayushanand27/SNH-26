# Demo video script (under 5 minutes)

Record on the PC with the live keys loaded (`cargo run -p kisanroute -- serve --port 8080`, open http://127.0.0.1:8080). Screen at 1080p, browser zoom 110%. Never show the `.env` file or a terminal that prints keys.

| Time | Screen | Say (short) |
|---|---|---|
| 0:00–0:25 | Title slide | "KisanRoute answers farmers' questions and decides, per question, how much AI to spend and how much checking it needs. Built for NeuroRoute, SNH-AI-02." |
| 0:25–0:55 | Slide: problem | "A fixed pipeline either wastes a big model on easy questions or under-checks risky ones. For farmers a wrong pesticide dose is the costly error." |
| 0:55–1:30 | Demo page, click **Easy** | Point at: green *easy* badge, reasons, graph is one node, ~₹0.002, a few hundred ms, confidence shows *not checked*. "One small-model call. No retrieval, no verifier, so we don't claim a confidence we never measured." |
| 1:30–2:05 | Click **Moderate** | Point at: retrieval node, evidence support, cost and latency higher. "It pulls Kisan Call Centre answers and checks the answer is supported; if not, it escalates." |
| 2:05–3:05 | Click **High-risk dose** | Point at: red badge with the dose words that triggered it; graph with T3, T1 verifier, dashed *escalated* node; highlighted retry rows; dose gate verdict; final confidence = min(model, evidence, gate); the answer is the KCC referral. "Escalation can never override the gate. A dose it cannot verify is never shown." |
| 3:05–3:30 | Click **Hindi**, then **Hinglish brand**; then set Input to **photo** and Ask | "Hindi and brand names like Confidor, even written in Devanagari, are normalised to the active ingredient and route high-risk. A photo needs a vision model we don't have, so it goes straight to the call centre with zero model calls; the Needs line says why." |
| 3:30–4:20 | `results/bakeoff_test_v1.md` and `results/tuned_test_v1.md` | "Every policy is scored on the same recorded model replies, and the 200-question test split was scored once. Honest result: no router beats the best fixed pipeline on both cost and accuracy. One big-model call is the most accurate at 61%, but 39% of its answers are wrong. Our threshold-tuned router matches the safe pipeline's 19.8% wrong rate with 1.9 points more right answers, but costs 37% more. The shipped router's cost gain over one big-model call is not significant. What the router adds is safety: the dose gate, Hindi and brand routing, a rupee cap, and refusing what it cannot see." |
| 4:20–4:50 | README credits / NOTICE | "Groq gpt-oss models, BhashaBench-Krishi and KCC data; cascade and routing ideas from RouteLLM, FrugalGPT and AutoMix, and Platt scaling, are credited. The dose gate, rupee budget, alias normaliser and Hindi routing are ours." |
| 4:50–5:00 | Repo URL | "Code, tests and results are on GitHub." |

Checks before recording: `cargo test` green; one live `ask` works (Groq key valid, daily cap not spent); demo page loads; the numbers you say match `results/bakeoff_test_v1.md` and `results/tuned_test_v1.md`. Never say the router has "no more wrong answers" or is "cheaper" than a fixed pipeline: on test it is not.
