# AGENTS.md: rules for every development session (human or AI)

## Project

KisanRoute, SNH'26 problem statement SNH-AI-02 NeuroRoute. Rust workspace: `crates/core` (pure logic, no network, no async), `crates/llm` (provider clients, cache, limiter, breaker), `crates/app` (binary `kisanroute`: CLI, executor, server, bakeoff, tune). Read [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) and [docs/LIMITATIONS.md](docs/LIMITATIONS.md) first.

## Hard rules

1. **No fabricated results.** Every number in docs, README, PPT or form must come from a committed file in `results/` or a command you ran. Fabrication disqualifies the team.
2. **Frozen data is read-only.** Never edit `data/splits/*`, `results/replay_*.jsonl`, `results/*_test_v1.*`. test_v1 has been scored once; never tune on it. New experiments need a new split (dev_v2/test_v2).
3. **Secrets.** Never print, read aloud, commit or paste `.env` or any key. Only `.env.example` is tracked.
4. **Commits** only as `ayushanand27`, with no AI co-author or session trailers. Do not push unless the owner says "push" in that session.
5. **Dose gate is safety-critical.** Any change to `crates/core/src/dose.rs`, `data/dose_table.csv`, `data/aliases.csv`, `data/banned.csv` must keep it fail-closed (unknown → UNKNOWN, never SAFE) and add a test. Rows stay `checked=no` until a person verifies them against the CIB&RC PDF.
6. **Preserve the architecture.** Estimator → Plan → Executor → Confidence → Escalation/Termination. Extend modules; do not rewrite working ones. No new dependency without a stated reason.
7. **A feature is "done" only with a passing test** and, if it changes a measured claim, a committed result file.
8. **Disclose third-party tech** (Gemini and DeepSeek via Velona, Groq Whisper, BhashaBench-Krishi, KCC, Hugging Face, CIB&RC, RouteLLM/FrugalGPT/AutoMix ideas) in README/NOTICE/PPT.

## Before you finish any change

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace          # or: just check (adds nextest, audit, deny)
```

Report the real counts. A test that exposes a bug you will not fix now is `#[ignore = "BUG: ..."]`, never deleted.

## Running

- Offline (mock models, no keys): `cargo run -p kisanroute -- --offline ask "..." [--json]`, `--offline demo`, `--offline serve --port 8080`.
- Live calls (`--config config.live.toml`) need `VELONA_API_KEY`, and `GROQ_API_KEY` for voice and photo. The cloud container cannot reach Velona; live runs happen on the owner's PC.
- Offline scoring: `bakeoff --split data/splits/dev_v1.jsonl --replay results/replay_dev_v1.jsonl` (writes `*.scores.json` beside the replay; copy files to a temp dir first if you don't mean to overwrite).

## Style

Plain English docs, Indian rupees for cost, no marketing claims. Keep messages and commits short.
