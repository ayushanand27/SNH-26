# Using another provider

KisanRoute is not tied to Velona. Each tier talks to any OpenAI-compatible `/v1/chat/completions` endpoint (OpenRouter, Together, a vendor API, a self-hosted gateway).

```mermaid
flowchart LR
    A[Copy config.custom.example.toml] --> B[Set base_url, key env, model, prices per tier]
    B --> C[Set the key]
    C --> D[doctor]
    D --> E[ask]
```

## Steps

| # | Step | Detail |
|---|---|---|
| 1 | Copy the example | `cp config.custom.example.toml config.mine.toml` |
| 2 | Edit each tier | In `[tiers.T1]`, `[tiers.T2]`, `[tiers.T3]` set the four fields below |
| 3 | Set the key and run | Commands below (Linux/macOS: `export LLM_API_KEY=...`) |

Fields per tier:

| Field | Meaning |
|---|---|
| `base_url` | Your gateway's `/v1` URL |
| `api_key_env` | Name of the env var holding your key (default `LLM_API_KEY`) |
| `model` | The id exactly as your gateway spells it (ids differ per gateway) |
| `price_in_per_1m_usd`, `price_out_per_1m_usd` | Your gateway's prices |

```text
set LLM_API_KEY=your-key
cargo run --release -p kisanroute -- --config config.mine.toml doctor
cargo run --release -p kisanroute -- --config config.mine.toml ask "..."
```

## Rules that stay fixed

| Rule | Why |
|---|---|
| Tier names are `T1` (cheapest), `T2` (checker), `T3` (strongest answerer) | The router and ledger address tiers by name |
| Keep the checker (T2) from a different model family than the answerer (T3) | An independent check |
| Prices drive the rupee ledger and per-question cap | Wrong prices mean a wrong cap |
| Keys come from the environment only | Never from the config file |
| A failed call or exceeded cap withholds the answer and shows the Kisan Call Centre number (1800-180-1551) | A bad key never produces an unchecked answer |

## Optional parts

| Part | Behaviour |
|---|---|
| `[vision]` (photo) | Separate key. In `config.live.toml`, photos use `google/gemini-3.8-flash` through Velona (`VELONA_API_KEY`). Point at any vision model, or leave the key unset |
| `[media]` (voice) | Separate key. In `config.live.toml`, voice uses Groq Whisper (`GROQ_API_KEY`). Point at any Whisper endpoint, or leave unset |
| Unset keys | The app falls back to the Kisan Call Centre message |
| `[second_opinion.DS]` | Own env var. Unset means that tier is skipped, fail-closed |

## Docker and caveat

| Topic | Detail |
|---|---|
| Docker | The image copies `config.live.toml`. To ship another gateway, change the `COPY` line in the `Dockerfile` to your file and set the key as a secret |
| Caveat | Published results (test_v1 to v5) used the Groq and Velona model ids named in their configs. A different model set is a different system: re-run before quoting numbers |
