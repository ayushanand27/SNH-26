# Open gaps (single list; repo, deck and video all draw from this)

Last updated 6 Dec 2026. Judging weights from the SNH'26 site: technical 25, innovation 20, problem solving and impact 20, user experience 15, scalability 10, presentation 10. A row is closed only when its evidence file exists in the repo.

| # | Gap | Weight | Evidence needed | Status |
|---|-----|--------|-----------------|--------|
| 1 | Router does not beat a fixed T3 + dose gate (test_v4: 59.7% vs 59.2%, about 9% cheaper, about 2x slower). Cause: T1 and T3 are the same model family, and Moderate escalates 93.8% of the time. | Tech, impact | test_v5 on a fresh pre-registered split: RouteDirect (one call per route) with a wide-gap tier pair chosen on dev only | code written (`routing.direct`); tier choice waits for `dev_sweep` |
| 2 | Dose table: 12 of 33 rows verified. Second pass confirmed 16 more (`docs/DOSE_EVIDENCE.md`); 3 waiting-day values corrected; chlorpyrifos/rice not confirmable. | Innovation, impact | `scripts/apply_dose_verification.py --write` after the running jobs finish, then tests and `kcc_safety_eval` regenerated. Result: 28 of 33. | ready, held until runs end |
| 3 | Real-life testing is thin: 12 free-form cases, MCQs otherwise. | Impact | Larger Hinglish/Hindi farmer-style set (dose, banned chemical, wrong unit, local unit "bigha", photo, voice) run through the deployed demo; leak, abstain and latency reported | to build |
| 4 | No farmer or KVK feedback committed. `FARMER_INTERVIEW.md` is only a guide. | Impact, UX | 3 to 5 real conversations, notes only (no names). Cannot be written by us. | owner task |
| 5 | Photo and voice never tested live end to end. | UX | Owner supplies `test_media/leaf.jpg` and `q.wav`; result file committed | owner task |
| 6 | Scalability: `MAX_IN_FLIGHT = 4`, one replica. | Scalability | `docs/LOAD_TEST.md` live numbers at concurrency 4 and 32 on the Azure URL; raise the limit only with a measured reason | partial (`results/load/`) |
| 7 | Cost table in `config.toml` is stale (0.075/0.30 and 0.15/0.60). | Tech | Update to the prices actually billed, then `scripts/recost.py`, after all v4 runs end | held until runs end |
| 8 | v4 amendment: first 133 router rows served by Groq, rest by Velona (same model ids); concurrent-run cleanup; duplicate rows removed. | Tech (honesty) | Amendment 2 in `docs/EXPERIMENT_V4.md` | to write |
| 9 | Deployed demo is on the v3 build. | UX, presentation | Redeploy with the final config, `TRUST_PROXY=true`, min replicas 1, Velona key as a secret | owner task |
| 10 | Video (5 min max), deck, submission form. | Presentation | Recorded after items 1 to 3 and 9 are done | pending |
| 11 | Keys pasted into chats and logs. | Hygiene | Rotate every key after submission | owner task |

Rule for the deck and video: every number shown comes from a file under `results/`, and a negative result (item 1) is stated as a negative result.
