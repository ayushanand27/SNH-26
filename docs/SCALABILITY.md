# Scalability and real-world use

How KisanRoute could grow, who it helps, and what it costs at volume. Each section says whether it is **measured**, **sourced** (from outside this repo), **arithmetic** (our numbers multiplied out) or a **plan** (not built). Repo numbers come from [NUMBERS.md](NUMBERS.md). Nothing in the Plan sections is a claim of something already achieved.

## 1. The problem it is aimed at (sourced)

- **Advice does not reach farmers.** A Down To Earth report puts the extension-worker to farmer ratio at 1:1,156; a blog by extension researchers says current discussions cite below 1:5,000, against recommended norms of 1:400 (hills), 1:750 (rainfed) and 1:1,100 (irrigated) ([AESA blog 279](https://aesanetwork.org/?p=30184), [Down To Earth](https://www.downtoearth.org.in/science-technology/50-000-dedicated-scientists-still-agriculture-is-an-orphan-of-science-59570)). India has about 138 million holdings, roughly 85% small and marginal ([CIFE review](https://www.cife.edu.in/CASH-Training-Portal/public/training-programmes/brochures/01-05-2025-1746100983-Agriculture-Extension-System-in-India-A-Meta-analysis%20(1).pdf)).
- **Pesticide advice often comes from the seller.** In a survey of 387 farmers near Lucknow, 32.6% got pesticide information from retailers, 55.0% did not read and follow the label, and 65.0% did not know pesticides need protective equipment ([Sachan et al., PMC9810978](https://pmc.ncbi.nlm.nih.gov/articles/PMC9810978/)). A West Bengal study links misuse to seller influence, credit dependence and limited label comprehension ([Springer, 2026](https://link.springer.com/article/10.1007/s10460-026-10852-2)).
- **The helpline is the main public channel, and it is stretched.** The Kisan Call Centre (1800-180-1551) has run since 2004; 17 central centres were working in July 2022 ([Lok Sabha Q.253](https://eparlib.nic.in/bitstream/123456789/1059213/1/AU253.pdf)). A 2015 report put volume near 14,000 calls a day across 14 centres ([Business Standard](https://www.business-standard.com/article/current-affairs/how-kisan-call-centres-work-115062000022_1.html)). In one Telangana district in 2016-17, plant protection was 25.9% of queries ([Indian Farming, 2021](https://epubs.icar.org.in/index.php/IndFarm/article/download/116588/45275/304505)). A Cornell policy brief studies how to raise the impact of these calls ([TCI brief 13](https://tci.cornell.edu/wp-content/uploads/2026/03/TCI-Policy-Brief-13-Maximizing-Impact-Kisan-Call-Centers.pdf)).
- **Our own evidence is small:** three Bihar farmers (plus one recorded call) each said they had once harmed a crop with too much or the wrong medicine ([FARMER_NOTES.md](FARMER_NOTES.md)). n = 3, not a study.

The gap KisanRoute targets: a fast first answer that **never shows a pesticide dose the label does not allow**, and hands over to a human when it is unsure.

## 2. What is measured today

| Property | Result | Source |
|---|---|---|
| Unsafe doses shown (dev, n = 90) | 0.0% with the gate, 5.6% for a model alone | `results/dev_v6/report.md` |
| KCC held-out, model alone shows an unsafe dose | 7.3% (11 of 150); 6 of those 11 were real over-label doses after hand check | `results/kcc_heldout_v1/` |
| Cost per question, shipped design (dev) | ₹0.0720, against ₹0.1157 for verifying everything: 38% less | `results/dev_v7/report.md` |
| p95 latency, shipped design (dev) | 11.7 s, against 49.5 s for the full pipeline | `results/dev_v7/report.md` |
| Held-out accuracy, Easy + Moderate (n = 200) | 79.0%, tied with fixed Gemini + gate | `results/test_v6_partial/report.md` |
| Live load, Easy, 4 at once, 40 questions | 40 of 40 answered, 0.37 req/s, p50 6.1 s | `results/load/live_20261208_0913/` |

What the 38% is, exactly: the saving against **running the full pipeline on every question**. It is not a saving against one fixed large model, and it comes with accuracy that is level with, not better than, the simple baseline. High-risk live runs had 2 of 40 requests time out at 60 s. See [LIMITATIONS.md](LIMITATIONS.md).

## 3. Who would use it, in order of how safe the first step is (plan)

1. **Helper for people who already advise farmers** (KCC agents, KVK and extension staff, FPO or input-dealer advisers). A human reads the draft, the label dose and the trace before anything reaches a farmer. Lowest risk, and it directly eases the ratio problem above. This is the step we would try first.
2. **Direct to the farmer by voice and photo** (what the live demo does today). Voice works; photo diagnosis is weak (4 of 12 correct), so photos stay a hint.
3. **Inside other services** (a state agriculture app, a WhatsApp number) using the same `/ask` API. The refusal and hand-off behaviour must be kept intact when wrapped.

None of these has been piloted. No farmer has used KisanRoute.

## 4. What breaks first as volume grows (from the code)

| Limit today | Where | What it means | Fix path (plan) |
|---|---|---|---|
| 4 questions at once, then instant 503 | `server::MAX_IN_FLIGHT` | About 4 farmers at a time per replica; live Easy gave 0.37 req/s | Raise per replica after load-testing providers; add replicas |
| One replica | [DEPLOY.md](DEPLOY.md) (`--max-replicas 1`) | No failover, no horizontal scale | Allow several replicas behind the same URL |
| Daily ₹150 cap and per-IP rate limit are held in the server process | `server.rs` | With several replicas each would count on its own, so the cap would be wrong | Move both counters to a shared store (Redis or a database) |
| Answer cache and call log are local files | `crates/llm` cache, `results/` | Not shared between replicas, lost with the container | Shared cache and a log sink |
| Provider rate limits and latency | Gemini, DeepSeek (via Velona) | Live p95 is set by providers, not our code | Queue with back-pressure, second provider per tier, retries already in place |
| 44-row dose table, one reviewer | `data/dose_table.csv` | Coverage is the real ceiling; any other crop-chemical pair is handed off | See section 5 |
| Retrieval corpus on the live image is the 44 label rows | `data/raw` is dockerignored | Retrieval is small live | Ship a licensed or government-sourced corpus (the KCC mirror has no licence) |
| Languages: English and Hindi/Hinglish understood, answers in English | LIMITATIONS | Reach is narrower than India | Per-language prompts and evaluation before any claim |

The design choice that helps: the router, tiers, prices, caps and policies are in `config.live.toml`, not in code, so changing a model or a budget is a config edit plus a re-run of the evaluation, not a rewrite.

## 5. Scaling the safety layer, which is the hard part (plan)

- The gate is rules plus a table, never a model (D6). Adding a crop-chemical pair means one verified row, so **coverage grows with human checking, not with compute**. This is the real cost at scale.
- Today the owner checked all 44 rows against the CIB&RC list. On 8 Dec 2026 a friend re-checked them sitting together with the owner and the results matched, but that is a joint check, not an independent one; an independent second reviewer does not exist yet. Before wider use: a second reviewer per row, and the re-check sheet ([DOSE_REVIEW_SHEET.csv](DOSE_REVIEW_SHEET.csv)) signed by someone other than the author.
- Unknown pair, unparseable dose, banned chemical: the answer stays **withheld and handed to the helpline**. More coverage should lower the hand-off rate without ever lowering that rule.
- Keep the table dated against the CIB&RC list and re-check on each revision; labels change.

## 6. Cost at volume (arithmetic, not a forecast)

Using the dev means (₹0.0720 shipped, ₹0.1157 verify-everything) and nothing else:

| Questions | Shipped design | Verify everything | Difference |
|---:|---:|---:|---:|
| 10,000 | ₹720 | ₹1,157 | ₹437 |
| 1,000,000 | ₹72,000 | ₹1,15,700 | ₹43,700 |

Caveats: prices are list prices in the config (₹92.35 per $, read 1 Dec 2026), not a bill; the dev set is 30 questions per route, not a real farmer mix; no volume discount, caching hit-rate or retry cost is assumed; the cost of hosting, review staff and support is not included. The takeaway is only that per-question model cost is small compared with the cost of the human verification in section 5.

## 7. Roadmap and the gate for each step (plan)

| Step | What | Done when (measured, not asserted) |
|---|---|---|
| 1. Make it correct to depend on | Second reviewer on all rows; run the pre-registered Easy cost run (D59); a held-out High-risk accuracy run | Reviewer sign-off recorded; both runs reported, pass or fail |
| 2. Make it multi-replica | Shared rate-limit, daily cap and cache; 2+ replicas | Load test at higher concurrency shows no cap overshoot and no 5xx spike |
| 3. Pilot with advisers | 3 to 5 KVK or helpline staff use it as a draft tool for a fixed period | Staff-rated usefulness, wrong-dose count (target 0), hand-off rate, time saved, all logged |
| 4. Widen coverage | More crops, chemicals and states; more languages | Each new row verified; each language evaluated before it is advertised |
| 5. Learn from use | Log (with consent) questions, routes, escalations and outcomes; refit the estimator thresholds on that data | A pre-registered comparison on held-out data beats the current router on cost at equal accuracy and 0 unsafe doses |
| 6. Open-weight and on-premise option | Run one tier on an open-weight model, including fine-tuning on verified agricultural Q and A, for places that cannot send data to a provider | Same evaluation as step 5, same safety gate, no regression |

Why step 5 is not automatic: our own history shows the router can lose. The earlier router answered 41.5% against 82.0% for fixed T3 on test_v5, and the current one did not beat Gemini + gate on dev (G2 FAIL). More data helps only if it is tested the same strict way. Why step 6 is last: the gate is model-independent, but accuracy of a smaller model is unproven.

## 8. What we are not claiming

- No farmer has used it; usefulness, adoption and impact are unmeasured.
- The 38% saving is against verify-everything, on dev, at list prices.
- No accuracy gain over a plain Gemini + gate pipeline is shown.
- The verifier is weak (3 of 11 High-risk flags were wrong answers) and advisory only.
- The system is not a substitute for the label, a KVK or the Kisan Call Centre.
