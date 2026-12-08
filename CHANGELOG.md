# Changelog

Notable project changes are recorded here. Entries describe capabilities
present in the repository; benchmark figures and other measured claims remain
in their committed result files.

## [1.0.0-snh26] - 2026-12-08

SNH'26 submission build (tag `v1.0.0-snh26`). The public demo runs on Azure Container Apps; the image deployed is recorded in [docs/DEPLOY.md](docs/DEPLOY.md).

### Added

- Web page redesign: one headline, ask box and preset chips first; answer card with one badge row (route, confidence, dose check, ₹, ms); "How this was decided" panel (auto-open on High risk presets); Settings drawer; footer links; favicon and meta/OG tags; no sideways scroll at 375 px.
- Answer-first rendering: the Unguarded comparison loads afterwards in its own request; live "Working… N s" counter, 90 s client timeout with Retry, friendly error text with the Kisan Call Centre number.
- BANNED badge (read from the label-lookup trace), "withheld (not verified)" dose badge, verifier row "skipped (dose gate already withholding)", plain-text stop reasons, safe Markdown rendering of answers.
- Repo checks: `_typos.toml`, `.markdownlint.json`, `.gitleaksignore` (one test-only fake key).
- Partial held-out run on fresh Easy and Moderate questions (D52, `results/test_v6_partial/`), shown first in the dashboard Benchmarks tab.
- `kcc-heldout`: real KCC farmer pesticide questions, shipped design against the answering model alone with no gate (D56); questions frozen with a SHA-256 before the run.
- Typed `budget` stop kind (D55); emergency and crisis input handling with no model call (D53); Latin-script dose cues and fuzzy pesticide names in the estimator (D54).
- Live edge-case suite (`edge-eval`, 49 cases), live load test that rejects cached or model-free answers, `-Question high_risk` for a live High-risk load run.
- CI: `ruff`, `codespell` and `shellcheck` job; `just lint-scripts`.
- Removed two unused dependencies of the app crate (`futures`, `tower-http`), found by `cargo machete`; `pin-project-lite` updated past a yanked release (`cargo audit`).

### Changed

- Off-topic guard refuses phrases, not bare words such as "investment" or "program" (D57).
- High risk: the advisory verifier call is skipped when the dose gate will remove the answer's dose (D57).
- The CLI runs on a 16 MiB thread, so debug builds no longer overflow the 1 MiB Windows main-thread stack.
- Workspace version 1.0.0 to match the release tag; the MSRV probe now also builds the declared `rust-version` (1.85).

### Fixed

- Docker build: the reports compiled into the binary are now in the build context.

## [1.0.0-rc.1] - 2026-12-07 (untagged pre-release state)

### Added

- Advisory verifier on High risk (`[verifier] mode = "advisory" | "withhold" | "off"`, DECISIONS D50): a second-model disagreement keeps the answer, adds a KVK/KCC caution and the stop kind `verifier_flagged`; no withholding and no re-answer call. Absent `mode` keeps the old withholding router, so frozen configs reproduce.
- `routing.retrieval` switch (on live: Moderate and High risk retrieve with BM25).
- Dev-check report row "Gemini + gate + advisory verifier" and a flag-vs-wrong-answer table (`results/dev_v6/report.md`), parsed into the dashboard Benchmarks tab.
- Dashboard: Pathway decisions panel, role labels, three recorded samples, capabilities line, English and Hindi strings.
- Input robustness (D49): Whisper vocabulary prompt, vision prompt that names the crop first, fuzzy Devanagari matching in the estimator (live config only).
- `docs/NUMBERS.md` (every headline number with its source, checked by `scripts/numbers.py`), `docs/IMPACT.md`, `scripts/presubmit.sh` and `just presubmit`.

### Changed

- README rewritten as a one-screen front page; demo script and submission form rewritten for the live design.

## Before 1.0.0-rc.1

### Added

- HighRisk answers on the tier with the best dev accuracy (`routing.answer_by_dev_accuracy`, `dev_accuracy` / `dev_rows` per tier, DECISIONS D47): T2 answers, T1 verifies, T3 is the escalation. Judge-signal table on dev in `docs/EVIDENCE_SIGNAL.md`.
- `/api/capabilities` says when the calibrated second opinion is the same model as a ladder tier (it is T1 on the live ladder).
- `routing.evidence_escalates_only` (on in `config.live.toml`): evidence support triggers escalation but can no longer withhold an answer on its own. Dev measurement in `docs/EVIDENCE_SIGNAL.md` (`scripts/evidence_signal.py`). Frozen v1 to v5b configs keep the old rule.
- v5b router run at the ₹4 cap (`results/experiment_v5b/`, post-hoc) with stop reasons and refusal causes.
- `just reproduce` and a CI job that re-derive the v5 and v5b tables from committed journals and run the offline smoke test. `just demo`, `just test`.
- `.env.example` lists `VELONA_API_KEY`, `DEEPSEEK_API_KEY` and `LLM_API_KEY`.
- Root README rewritten as a short front page. The long sections moved unchanged to `docs/REPRODUCE.md`, `docs/RESULTS.md`, `docs/MODELS.md`, `docs/LIMITATIONS.md` and `docs/THIRD_PARTY.md`. Added `llms.txt`.
- Live voice and photo traces: `results/live_voice.json`, `results/live_photo.json` (7 Dec 2026).
- Three-model Velona ladder for the deployed build (`config.live.toml`): T1 deepseek-v4.1-flash, T2 gemini-3.8-flash, T3 kimi-k3.1-pro. HighRisk is answered by T3 and checked by T2, then the dose gate. `config.toml` stays the frozen Groq reference for tests and v1 to v4 replays.
- Graph composer (`crates/core/src/graph.rs`): picks a legal node graph per question and rupee cap from a closed node set. Hard rules are enforced in code: one Stop, last; DoseGate on every HighRisk or dose question; the verifier is never the answering tier; the graph is a DAG. If no graph fits the cap, the cheapest is kept and the call-level budget check hands off to the Kisan Call Centre. The trace stores a reason for every node kept or pruned. No LLM planner. At the deployed cap of Rs 4 it reproduces the route templates (test-enforced); it differs only under tighter caps (`graph_fallback`, on in `config.live.toml`).
- Any OpenAI-compatible gateway can replace Velona: `config.custom.example.toml` and `docs/PROVIDERS.md`.
- Experiment rows record which rule caused each refusal (`abstain_reason`); `scripts/derived_analysis.py` prints a refusal-cause table (for run 1, derived from the call pattern).
- Tier 0 label lookup: single-chemical dose questions are answered from verified rows with no model call (off by default, on in `config.live.toml`, off inside `experiment`).
- test_v5 experiment (n = 183) with a derived fixed-arm + dose-gate comparison; the router did not beat fixed T3 on accuracy (cap artifact in run 1, rerun reported as post-hoc).
- Dose gate now blocks more Hinglish spelled amounts and household measures (dhai, sava, saade, glass, katori, drops).

- A Rust workspace with core routing logic, model-provider clients, a CLI, and
  a local web interface.
- Offline commands and mock responses for trying the CLI, demo, and server
  without API keys.
- A fail-closed pesticide dose gate backed by the CIB&RC-shaped dose table.
  The table records 40 human-checked rows (of 44); unchecked rows are not treated as
  verified.
- Offline evaluation and committed benchmark results, with limitations
  documented in the README and result reports.
- Server readiness and Prometheus metrics, request IDs and tracing, per-client
  rate limits, API request deadlines, and graceful SIGTERM shutdown.
- Tamper-evident JSONL audit records for successful live answers, with a
  verification CLI and audit health in `/ready`.
- A `healthcheck` subcommand used by the container health check.
- Local `check-dose`, `doctor`, and `init` commands; unified process exit
  codes; deterministic dose-gate property tests; and nightly fuzz targets.
- A fresh, hash-checked test_v3 split and a pre-registered, resumable
  router-versus-fixed-pipeline experiment harness.
- A pre-registered test_v4 replication protocol with a pre-decided pooled
  analysis and a v4 split builder that excludes test_v3 by id and text.

### Changed

- The web interface includes a workbench, benchmark view, and technical
  execution trace.
- Project documentation distinguishes live behavior from offline evaluation
  and records the router's measured limits.
- Workspace version was 0.2.0 before 1.0.0.
