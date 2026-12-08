# Using another provider

KisanRoute is not tied to Velona. Each tier talks to any OpenAI-compatible
`/v1/chat/completions` endpoint (OpenRouter, Together, a vendor API, a self-hosted gateway).

## Steps

1. `cp config.custom.example.toml config.mine.toml`
2. In each `[tiers.T1]`, `[tiers.T2]`, `[tiers.T3]` block set:
   - `base_url`: your gateway's `/v1` URL
   - `api_key_env`: name of the env var holding your key (default `LLM_API_KEY`)
   - `model`: the id exactly as your gateway spells it (ids differ per gateway)
   - `price_in_per_1m_usd`, `price_out_per_1m_usd`: your gateway's prices
3. Set the key and run:

   ```text
   set LLM_API_KEY=your-key
   cargo run --release -p kisanroute -- --config config.mine.toml doctor
   cargo run --release -p kisanroute -- --config config.mine.toml ask "..."
   ```

   (Linux/macOS: `export LLM_API_KEY=...`.)

## Rules that stay fixed

- Tier names are `T1` (cheapest), `T2` (checker), `T3` (strongest answerer).
- Keep the checker (T2) from a different model family than the answerer (T3).
- Prices drive the rupee ledger and the per-question cap. Wrong prices mean a wrong cap.
- Keys come from the environment only, never from the config file.
- If a call fails or the cap would be exceeded, the answer is withheld and the user gets the
  Kisan Call Centre number (1800-180-1551). A bad key never produces an unchecked answer.

## Optional parts

- `[vision]` (photo) and `[media]` (voice): separate keys. In `config.live.toml` photos use `google/gemini-3.8-flash` through Velona (`VELONA_API_KEY`) and voice uses Groq Whisper (`GROQ_API_KEY`).
  Point them at any provider with a vision model / Whisper endpoint, or leave the keys unset;
  the app then falls back to the Kisan Call Centre message.
- `[second_opinion.DS]`: uses its own env var; unset means that tier is skipped, fail-closed.

## Docker

The image copies `config.live.toml`. To ship another gateway, change the `COPY` line in the
`Dockerfile` to your file and set the key as a secret.

## Caveat

Published results (tests/v1 to v5) were produced with the Groq and Velona model ids named in
their configs. A different model set is a different system; re-run before quoting numbers.
