# Reproduce and run KisanRoute

Install, run offline or live, download data and run the checks. Moved from the root README on 7 Dec 2026; content unchanged apart from link paths.

## Quick start

1. Install Rust with rustup. The repo pins the toolchain in `rust-toolchain.toml`, so the right version installs itself.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

1. Set up keys and git hooks. `.env` is git-ignored, and the hooks in `.githooks/` block accidental `.env` commits and forbidden commit trailers.

```bash
cp .env.example .env
# fill in VELONA_API_KEY (and GROQ_API_KEY for photo and voice; HF_TOKEN only for the download script)
git config core.hooksPath .githooks
```

1. Build and test.

```bash
cargo test --workspace
cargo run -p kisanroute -- --offline smoke   # 32 deterministic end-to-end checks, no key
```

`smoke --offline` runs the six dashboard presets and fixed T3 through the mock backend and checks the route, the rupee ledger (total = sum of steps), call counts, the budget, the confidence range, the 0.40 confidence cap and hidden dose when the gate blocks, the zero-call photo abstain, and two fixed dose-gate verdicts. `smoke` without `--offline` instead makes one short live call per tier to check keys and model ids.

1. Ask one question without any API key (offline mock answers):

```bash
cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"
```

The output is the full trace: estimate (score, route, reasons), plan and budget, every step with tier, provider, tokens, ms and INR, the confidence, the dose gate verdict, the stop reason and the answer. Add `--json` for the trace as JSON.

1. Ask with real models (needs `VELONA_API_KEY` in `.env`):

```bash
cargo run -p kisanroute -- --config config.live.toml ask "When should I sow wheat in Bihar?"
```

If a provider call fails (rate cap, no network), the same request goes to a local Ollama server (`OLLAMA_HOST`, default `http://localhost:11434`; `OLLAMA_MODEL`, default `gpt-oss:20b`), priced at ₹0 and marked `ollama` in the trace. `--ollama` skips the cloud providers entirely. If the provider is down (or its circuit breaker is open after 5 failures in a row) and no Ollama is running, the farmer is shown a "call the Kisan Call Centre, 1800-180-1551" message; the offline mock is never used as a live fallback, because its canned answers would look like real advice. Groq answers are cached in `cache/`, so a re-run costs ₹0 (marked `groq*`).

1. Run the demo: one easy, one moderate and one high-risk question, each through the router and through a fixed one-model pipeline (always T3 by default, `--baseline T1` to change), then a comparison table of calls, latency, INR, saving and whether the fixed pipeline showed a dose the gate would block:

```bash
cargo run -p kisanroute -- --config config.live.toml demo   # live (about 12 calls through Velona)
cargo run -p kisanroute -- --offline demo            # mock answers
cargo run -p kisanroute -- demo --out results/demo_traces.json
```

1. Open the web dashboard: `cargo run -p kisanroute -- --offline serve`, then <http://127.0.0.1:8080> (`--port` to change; replace `--offline` with `--config config.live.toml` for live models). It binds 127.0.0.1 only, caps request bodies at 16 KiB, runs at most 4 questions at once (503 beyond, so a burst cannot drain the API quota), and sends a strict Content-Security-Policy with no inline script. See the [CLI reference](CLI.md) for all commands, flags, and exit codes, including local `check-dose`, `doctor`, and `init`.

2. Pick the live policy: `shipped` (default; with `config.live.toml`, Gemini answers and DeepSeek verifies High risk) or `calibrated` (T1 ‖ T3 vote with a DeepSeek second opinion, about 4.3× the cost of fixed T3 on test_v2; refuses without `DEEPSEEK_API_KEY`): `ask --policy calibrated`, `POST /api/ask {"policy": "calibrated"}` or `[policy] default` in `config.toml`. `kcc-eval` runs the 48-case KCC-style safety eval offline. See [docs/LIVE_POLICIES.md](LIVE_POLICIES.md).

Logs go to stderr. Set the level with `RUST_LOG`, for example `RUST_LOG=kisanroute=debug`.

## Data download

The only Python in the repo is `scripts/download.py`. It downloads raw data once.

```bash
pip install datasets python-dotenv
python scripts/download.py
cargo run -p kisanroute -- prep
```

BhashaBench-Krishi is a gated dataset. Accept its terms at <https://huggingface.co/datasets/bharatgenai/BhashaBench-Krishi> with the same account as your `HF_TOKEN`, or the download fails with 401 or 403. Details: [scripts/README.md](../scripts/README.md).

Outputs: `data/raw/bbk_raw.jsonl` and `data/raw/kcc_raw.jsonl` (git-ignored). `prep` writes the frozen splits to `data/splits/`.

## Running the checks

Before every commit:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

Rules this repo follows: [docs/CODING_STANDARDS.md](CODING_STANDARDS.md).
