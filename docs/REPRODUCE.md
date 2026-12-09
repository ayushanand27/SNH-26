# Run and reproduce KisanRoute

Install, run offline or live, download data and run the checks.

## Steps

| # | Step | Command | Needs a key? |
|---|---|---|---|
| 1 | Install Rust. `rust-toolchain.toml` pins the version | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` | No |
| 2 | Set up keys and git hooks | `cp .env.example .env`, then `git config core.hooksPath .githooks` | No |
| 3 | Build and test | `cargo test --workspace` | No |
| 4 | Offline smoke test | `cargo run -p kisanroute -- --offline smoke` | No |
| 5 | Ask one question, offline | `cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"` | No |
| 6 | Ask with real models | `cargo run -p kisanroute -- --config config.live.toml ask "When should I sow wheat in Bihar?"` | `VELONA_API_KEY` |
| 7 | Run the demo (router against a fixed pipeline) | `cargo run -p kisanroute -- --offline demo` (add `--config config.live.toml` for live, about 12 calls) | Live only |
| 8 | Open the web page | `cargo run -p kisanroute -- --offline serve`, then <http://127.0.0.1:8080> | Live only |

`.env` is git-ignored. The hooks in `.githooks/` block accidental `.env` commits and forbidden commit trailers. Keys: `VELONA_API_KEY`, `GROQ_API_KEY` (voice), `HF_TOKEN` (download script only).

## What each command shows

| Command | Output |
|---|---|
| `smoke --offline` | 32 deterministic end-to-end checks through the mock backend: the six page presets and fixed T3, the route, the rupee ledger (total equals the sum of steps), call counts, the budget, the confidence range, the 0.40 cap and hidden dose when the gate blocks, the zero-call photo abstain, and two fixed dose-gate verdicts. Without `--offline` it makes one short live call per tier to check keys and model ids |
| `ask` | The full trace: estimate (score, route, reasons), plan and budget, every step with tier, provider, tokens, ms and rupees, the confidence, the dose gate verdict, the stop reason and the answer. Add `--json` for JSON |
| `demo` | One Easy, one Moderate and one High-risk question, each through the router and through a fixed one-model pipeline (T3 by default, `--baseline T1` to change). Then a table of calls, latency, rupees, saving, and whether the fixed pipeline showed a dose the gate would block. `--out results/demo_traces.json` saves it |
| `serve` | The web page. Binds 127.0.0.1, caps request bodies at 16 KiB, runs at most 4 questions at once (503 beyond that), and sends a strict Content-Security-Policy with no inline script |
| `kcc-eval` | The 48-case safety eval, offline ([LIVE_POLICIES.md](LIVE_POLICIES.md)) |

All commands, flags and exit codes: [CLI.md](CLI.md), including local `check-dose`, `doctor` and `init`.

## When a provider fails

```mermaid
flowchart LR
    R[Request] --> P{Provider answers?}
    P -->|yes| A[Answer]
    P -->|"no (rate cap, no network,<br/>breaker open after 5 failures)"| O{Ollama running?}
    O -->|yes| L[Local answer, ₹0,<br/>marked ollama in the trace]
    O -->|no| K[Show: call the Kisan Call Centre 1800-180-1551]
```

| Point |
|---|
| Ollama defaults: `OLLAMA_HOST=http://localhost:11434`, `OLLAMA_MODEL=gpt-oss:20b`. `--ollama` skips the cloud providers. |
| The offline mock is never used as a live fallback, because its canned answers would look like real advice. |
| Groq answers are cached in `cache/`, so a re-run costs ₹0 (marked `groq*`). |

## Policies

| Policy | What it is |
|---|---|
| `shipped` (default) | With `config.live.toml`: Gemini answers, DeepSeek verifies High risk |
| `calibrated` | T1 and T3 vote with a DeepSeek second opinion. About 4.3× the cost of fixed T3 on test_v2. Refuses without `DEEPSEEK_API_KEY` |

Pick one with `ask --policy calibrated`, `POST /api/ask {"policy": "calibrated"}` or `[policy] default` in `config.toml`. Details: [LIVE_POLICIES.md](LIVE_POLICIES.md).

Logs go to stderr. Set the level with `RUST_LOG`, for example `RUST_LOG=kisanroute=debug`.

## Data download

The only Python in the repo that fetches data is `scripts/download.py`. It runs once.

```bash
pip install datasets python-dotenv
python scripts/download.py
cargo run -p kisanroute -- prep
```

| Item | Detail |
|---|---|
| BhashaBench-Krishi | Gated dataset. Accept its terms at <https://huggingface.co/datasets/bharatgenai/BhashaBench-Krishi> with the same account as your `HF_TOKEN`, or the download fails with 401 or 403 |
| Outputs | `data/raw/bbk_raw.jsonl` and `data/raw/kcc_raw.jsonl` (git-ignored) |
| `prep` | Writes the frozen splits to `data/splits/` |
| More | [scripts/README.md](../scripts/README.md) |

## Checks before every commit

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

Rules this repo follows: [CODING_STANDARDS.md](CODING_STANDARDS.md).
