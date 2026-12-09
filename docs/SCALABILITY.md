# Scalability and real-world use

This is how I think KisanRoute could grow and who it could help. I have kept what is measured apart from what is only a plan. Repo numbers come from [NUMBERS.md](NUMBERS.md). Facts from outside the repo have a link.

## Why it is needed

Farmers do not have enough people to ask. The recommended extension-worker to farmer ratio is 1:400 in hills, 1:750 in rainfed areas and 1:1,100 in irrigated areas. Actual figures are far worse: Down To Earth reports 1:1,156, and extension researchers say current discussions cite below 1:5,000 ([AESA](https://aesanetwork.org/?p=30184), [Down To Earth](https://www.downtoearth.org.in/science-technology/50-000-dedicated-scientists-still-agriculture-is-an-orphan-of-science-59570)). India has about 138 million holdings and roughly 85% of them are small or marginal ([CIFE review](https://www.cife.edu.in/CASH-Training-Portal/public/training-programmes/brochures/01-05-2025-1746100983-Agriculture-Extension-System-in-India-A-Meta-analysis%20(1).pdf)).

So pesticide advice often comes from the shop. In a survey of 387 farmers near Lucknow, 32.6% got their information from retailers, 55.0% did not read and follow the label, and 65.0% did not know they needed protective equipment ([Sachan et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC9810978/)). A West Bengal study ties misuse to seller influence, dependence on credit and trouble understanding labels ([Springer, 2026](https://link.springer.com/article/10.1007/s10460-026-10852-2)).

The main public helpline is the Kisan Call Centre (1800-180-1551). It has run since 2004 and 17 central centres were working in July 2022 ([Lok Sabha Q.253](https://eparlib.nic.in/bitstream/123456789/1059213/1/AU253.pdf)). A 2015 report put it near 14,000 calls a day ([Business Standard](https://www.business-standard.com/article/current-affairs/how-kisan-call-centres-work-115062000022_1.html)). In one Telangana district, plant protection was 25.9% of queries in 2016-17 ([Indian Farming](https://epubs.icar.org.in/index.php/IndFarm/article/download/116588/45275/304505)).

My own evidence is small. Three farmers in Bihar told me they had each once harmed a crop with too much or the wrong medicine ([FARMER_NOTES.md](FARMER_NOTES.md)). That is three people, not a study.

KisanRoute is aimed at that gap: a quick first answer that never shows a dose the label does not allow, and a hand-off to a human when it is unsure.

## What is measured today

| Point |
|---|
| Unsafe doses shown on dev (n = 90): 0.0% with the gate, 5.6% for a model alone. |
| On 150 real Kisan Call Centre pesticide questions, a model alone showed an unsafe dose in 11 (7.3%). After a hand check, 6 of those 11 were real over-label doses. The shipped design showed none (`results/kcc_heldout_v1/`). |
| Cost per question on dev: ₹0.0720 for the shipped design against ₹0.1157 for verifying everything. That is 38% less. The p95 latency is 11.7 s against 49.5 s. |
| Held-out accuracy on Easy and Moderate (n = 200): 79.0%, the same as fixed Gemini + gate. |
| Live load, Easy questions, 4 at once, 40 questions: all answered, 0.37 requests a second, median 6.1 s. |

The 38% needs reading carefully. It is the saving against running the full pipeline on every question. It is not a saving against one big model, and accuracy is level with the simple baseline, not better. In the High-risk live runs, 2 of 40 requests timed out at 60 s. More in [LIMITATIONS.md](LIMITATIONS.md).

## Who could use it

The safest first use is as a draft tool for people who already advise farmers: Kisan Call Centre agents, KVK and extension staff, FPO or input-dealer advisers. A person reads the draft, the label dose and the trace before anything reaches a farmer. It also eases the ratio problem above directly. This is where I would start.

The second use is direct to the farmer by voice and photo, which is what the live demo does. Voice works. Photo diagnosis is weak (4 of 12 right), so photos stay a hint.

The third is inside someone else's service, such as a state agriculture app or a WhatsApp number, through the same `/ask` API. The refusal and hand-off behaviour would have to survive the wrapping.

None of this has been piloted and no farmer has used KisanRoute.

## What breaks first as volume grows

These come from reading the code.

| Limit | What it means |
|---|---|
| Only 4 questions run at once per replica | (`MAX_IN_FLIGHT` in `server.rs`). A fifth gets an instant 503. Raise it only after load-testing the providers, then add replicas. |
| There is one replica | ([DEPLOY.md](DEPLOY.md), `--max-replicas 1`), so no failover. Running several is easy to configure. |
| The ₹150 daily cap and the per-IP rate limit live inside the server process | With several replicas each would count separately and the cap would be wrong. Both need a shared store such as Redis. |
| The answer cache and call log are local files | They are lost with the container and not shared between replicas. |
| Live latency is set by Gemini and DeepSeek, not by our code | A second provider per tier and a queue with back-pressure would help. |
| The dose table has 44 rows | Any other crop and chemical pair is handed off. This is the real ceiling, and the next section covers it. |
| Retrieval on the live image only searches the 44 label rows | , because the Kisan Call Centre mirror has no licence and is not shipped. A licensed or government corpus would fix that. |
| Answers are in English | even when the question is Hindi or Hinglish. Each new language needs its own evaluation before I would advertise it. |

One thing that helps: routing, tiers, prices, caps and policies are in `config.live.toml`, not in code. Changing a model or a budget is a config edit plus a re-run of the evaluation.

## Growing the safety layer

The gate is rules and a table, never a model. Adding a crop and chemical pair means adding one verified row, so coverage grows with human checking, not with compute. That checking is the real cost of scaling.

Today I checked all 44 rows against the CIB&RC list. On 8 Dec 2026 a friend re-checked them sitting together with me and the results matched, but that is a joint check and not an independent review. Before wider use a second reviewer should check each row alone, using the sheet in [DOSE_REVIEW_SHEET.csv](DOSE_REVIEW_SHEET.csv).

An unknown pair, an unreadable dose or a banned chemical stays withheld and handed to the helpline. More coverage should lower the hand-off rate. It should never loosen that rule. The table also needs re-checking whenever CIB&RC revises its list.

## Cost at volume

This is arithmetic on the dev means, not a forecast.

| Questions | Shipped design | Verify everything | Difference |
|---:|---:|---:|---:|
| 10,000 | ₹720 | ₹1,157 | ₹437 |
| 1,000,000 | ₹72,000 | ₹1,15,700 | ₹43,700 |

The prices are list prices from the config (₹92.35 per $, read 1 Dec 2026), not a bill. The dev set has 30 questions per route, not a real mix of farmer questions. I assumed no volume discount, cache hits or retries, and nothing for hosting, reviewers or support. The only point is that model cost per question is small next to the cost of the human checking above.

## Roadmap

Each step has a test it must pass before I would call it done.

1. **Make it safe to depend on.** Get an independent second review of all rows, run the Easy cost run I pre-registered and a held-out High-risk accuracy run. Done when the sign-off is recorded and both runs are reported, pass or fail.
2. **Run more than one replica.** Share the rate limit, daily cap and cache. Done when a higher-concurrency load test shows no cap overshoot and no spike of 5xx errors.
3. **Pilot with advisers.** Three to five KVK or helpline staff use it as a draft tool for a fixed period. Log how useful they find it, the wrong-dose count (target 0), the hand-off rate and the time saved.
4. **Cover more.** Add crops, chemicals, states and languages. Every new row is verified and every language is evaluated before I mention it.
5. **Learn from use.** With consent, log questions, routes, escalations and outcomes, and refit the estimator on them. Done when a pre-registered held-out comparison beats the current router on cost at equal accuracy and zero unsafe doses.
6. **Offer open-weight and on-premise.** Run one tier on an open-weight model, possibly fine-tuned on verified agricultural Q&A, for places that cannot send data to a provider. Same evaluation, same gate, no regression.

Step 5 is not automatic. The earlier router answered 41.5% against 82.0% for fixed T3 on test_v5, and the current one did not beat Gemini + gate on dev (it failed the pre-set cost and accuracy check). More data only helps if it is tested just as strictly. Step 6 is last because the gate does not depend on the model, but a smaller model's accuracy is unproven.

## What I am not claiming

| Point |
|---|
| No farmer has used it, so usefulness and adoption are unmeasured. |
| The 38% is against verify-everything, on dev, at list prices. |
| I have not shown any accuracy gain over a plain Gemini + gate setup. |
| The verifier is weak (3 of 11 High-risk flags were wrong answers) and advisory only. |
| It does not replace the label, a KVK or the Kisan Call Centre. |
