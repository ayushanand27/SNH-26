# Open gaps (single list; repo, deck and video all draw from this)

Last updated 6 Dec 2026. Judging weights from the SNH'26 site: technical 25, innovation 20, problem solving and impact 20, user experience 15, scalability 10, presentation 10. A row is closed only when its evidence file exists in the repo.

| # | Gap | Weight | Evidence needed | Status |
|---|-----|--------|-----------------|--------|
| 1 | Router did not beat fixed T3 on test_v5 run 1 (31.7%, 64.5% abstention vs 82.0%). Cause: the Rs 0.50 cap is below one kimi call's worst case (Rs 1.74), so every escalation was refused. Run 2 (cap Rs 4.00, router arm only, post-hoc) is the planned second look. | Tech, impact | `docs/EXPERIMENT_V5.md`, `results/experiment_v5/results.md`; run 2 in `results/experiment_v5b/` | run 1 done and reported; run 2 pending |
| 2 | Dose table: 40 of 44 rows checked against the MUP by one person (the owner). No independent second reviewer. 4 rows stay unchecked and fail closed. | Innovation, impact | `docs/DOSE_EVIDENCE.md` (6 Dec update); `results/kcc_safety_eval.md` (48 scripted cases) | done, single reviewer |
| 3 | Real-life testing is thin: 12 free-form cases, MCQs otherwise. | Impact | Larger Hinglish/Hindi farmer-style set (dose, banned chemical, wrong unit, local unit "bigha", photo, voice) run through the deployed demo; leak, abstain and latency reported | to build |
| 4 | Farmer evidence is one recorded phone call (n = 1, consent given), anonymized in `docs/notes/farmer_interviews.md`. No KVK feedback. | Impact, UX | 2 to 4 more conversations if time allows | partial |
| 5 | Photo and voice never tested live end to end. | UX | Owner supplies `test_media/leaf.jpg` and `q.wav`; result file committed | owner task |
| 6 | Scalability: `MAX_IN_FLIGHT = 4`, one replica. | Scalability | `docs/LOAD_TEST.md` live numbers at concurrency 4 and 32 on the Azure URL; raise the limit only with a measured reason | partial (`results/load/`) |
| 7 | `config.toml` keeps the frozen Groq prices on purpose (offline tests and v1 to v4 replays). The deployed ladder prices are in `config.live.toml` (some are Velona list prices, not billed amounts). | Tech | Real spend is the Velona dashboard; ledger values are modelled | accepted, documented |
| 8 | v4 amendment: first 133 router rows served by Groq, rest by Velona (same model ids). | Tech (honesty) | Amendment 2 in `docs/EXPERIMENT_V4.md` | done |
| 9 | Deployed demo is on the v3 build. | UX, presentation | Redeploy `config.live.toml` image (`docs/AZURE.md`): Velona and Groq keys as secrets, `TRUST_PROXY=true`, one replica minimum; then re-test voice and photo | owner task |
| 10 | Video (5 min max), deck, submission form. | Presentation | Recorded after items 1 to 3 and 9 are done | pending |
| 11 | Keys pasted into chats and logs. | Hygiene | Rotate every key after submission | owner task |

Rule for the deck and video: every number shown comes from a file under `results/`, and a negative result (item 1) is stated as a negative result.
