# Files removed as stale (7 Dec 2026)

Removed after a file-by-file review before submission. Nothing here was used by code, tests or CI. Git history keeps every file.

| File | What it held | Why removed |
|---|---|---|
| `config.sweep.toml` | Config for the early dev model sweep (scripts/score_sweep.py, results/replay_dev_sweep.jsonl) | Referenced nowhere. The sweep results and `results/tune_dev_v1.md` stay. |
| `config.velona.toml` | First Velona attempt | Replaced by `config.live.toml` and `config.v5*.velona.toml`. Referenced nowhere. |
| `docs/DEPLOY.md` (old) | Short Azure build and update commands for a Groq-era image tag | Was a duplicate of `docs/AZURE.md`. On 7 Dec `docs/AZURE.md` was rewritten for the current build and renamed `docs/DEPLOY.md`. |
| `docs/PLAN.md` | Day-by-day build plan for 1 to 6 Dec, cut list, free versus paid tier maths | Plan for a finished week. Decisions live in `docs/DECISIONS.md`; open gaps in `docs/LIMITATIONS.md`. |
| `docs/SUBMISSION.md` | Submission checklist naming the Groq ladder (gpt-oss) and test_v3 numbers | Contradicts the deployed Velona ladder and the test_v5 results. `docs/SNH26_SUBMISSION_FORM.md` is the form text. |
| `docs/notes/standards.md` | Scratch notes copied from other open-source repos | Superseded by `docs/CODING_STANDARDS.md`. |
| `docs/GAPS.md`, `docs/FAILURES.md` | Open-gap table; failure modes of farmer products, routers and KisanRoute | Merged into `docs/LIMITATIONS.md`, rewritten for the current design. |
| `docs/PS_ALIGNMENT.md`, `docs/PS_NEUROROUTE.md`, `docs/JUDGES.md`, `REQUIREMENTS_TRACEABILITY.md` | Four overlapping requirement maps, written for the multi-tier router and the Groq ladder | Replaced by one current map, `docs/REQUIREMENTS.md`. The test_v3 abstention finding and the price correction from `JUDGES.md` moved to `docs/HISTORY.md`. Frozen configs still mention `docs/JUDGES.md` in a comment; they are not edited. |
| Older sections of `docs/RESULTS.md` | test_v1 to test_v4 tables, the v1 protocol, older example traces | Moved to `docs/HISTORY.md`. |
| `llms.txt` | Short index of the repo for LLM crawlers | Nothing reads it; the docs index is `docs/README.md`. |

Local only, never in git (ignored): `kr_sweep.exe`, `out.txt`, `velona_models.json` (model and price dump; ids and prices are in the configs), `leaf.png` (stock photo of a healthy leaf), `voice3.flac` (temporary conversion), `mutants.out`, `mutants.out.old`, `results/calls_v4_lite.bak`, `results/router_v4_lite.bak`.

Kept on purpose: everything under `results/` (tests and CLI defaults read the replays), the `config.lite*`, `config.tuned.toml` and `config.three_tier.toml` files (tests load them), `scripts/` (evidence tooling), `docs/EXPERIMENT*.md` (pre-registrations).
