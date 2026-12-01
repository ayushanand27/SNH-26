# scripts

`download.py` is the only Python in this repo. It downloads the raw datasets once. Everything else is Rust.

## What it downloads

| Dataset | Hugging Face id | Output | Notes |
|---------|-----------------|--------|-------|
| BhashaBench-Krishi | `bharatgenai/BhashaBench-Krishi` | `data/raw/bbk_raw.jsonl` | Gated. Keeps English rows if a language column exists, otherwise all rows. CC BY 4.0 |
| Kisan Call Centre Q&A | `mr-oogway/kccdata` | `data/raw/kcc_raw.jsonl` | All rows |

`data/raw/` is in `.gitignore`. Raw files are never committed.

## Before the first run

1. Make a Hugging Face account and an access token (read access is enough).
2. Open https://huggingface.co/datasets/bharatgenai/BhashaBench-Krishi while logged in and accept the terms. Without this the download fails with a 401 or 403.
3. Put the token in `.env` at the repo root:

```bash
cp .env.example .env
# then edit .env and set HF_TOKEN=hf_...
```

A real `HF_TOKEN` environment variable wins over `.env`.

## Run

From the repo root:

```bash
python -m venv .venv
source .venv/bin/activate          # Windows: .venv\Scripts\activate
pip install datasets python-dotenv
python scripts/download.py
```

It prints, for each dataset, the configs and splits it found, the column names, the row count and 2 sample rows. Use the printed column names to check `McqFields::default()` in `crates/core/src/data.rs`.

Next step:

```bash
cargo run -p kisanroute -- prep
```

## If it fails

- "HF_TOKEN not set": add it to `.env` or export it.
- "Access denied ... gated": accept the terms on the dataset page with the same account that made the token.
- "Missing package": run `pip install datasets python-dotenv`.
