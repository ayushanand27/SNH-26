# scripts

`download.py` downloads the raw datasets once. The other scripts rebuild tables, run offline checks and drive load tests. The application itself is Rust.

| Script group | Purpose |
|---|---|
| `download.py` | Downloads the two raw datasets (this page) |
| `numbers.py` | Regenerates and checks [docs/NUMBERS.md](../docs/NUMBERS.md) |
| `presubmit.sh` | Secrets, links, numbers, form limits, README length and git state |
| `media_eval.py`, `media_after.py` | Voice and photo tables ([docs/MEDIA_EVAL.md](../docs/MEDIA_EVAL.md)) |
| `load_test.ps1`, `load_driver.py` | Load tests ([docs/LOAD_TEST.md](../docs/LOAD_TEST.md)) |
| Other `*.py` | Derived analyses and offline replays named in the docs that cite them |

## What it downloads

| Dataset | Hugging Face id | Output | Notes |
|---------|-----------------|--------|-------|
| BhashaBench-Krishi | `bharatgenai/BhashaBench-Krishi` | `data/raw/bbk_raw.jsonl` | Gated. Keeps English rows if a language column exists, otherwise all rows. CC BY 4.0 |
| Kisan Call Centre Q&A | `mr-oogway/kccdata` | `data/raw/kcc_raw.jsonl` | All rows |

`data/raw/` is in `.gitignore`. Raw files are never committed.

## Before the first run

| # | Step |
|---|---|
| 1 | Make a Hugging Face account and an access token (read access is enough) |
| 2 | Open <https://huggingface.co/datasets/bharatgenai/BhashaBench-Krishi> while logged in and accept the terms. Without this the download fails with a 401 or 403 |
| 3 | Put the token in `.env` at the repo root (below) |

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

| Message | Fix |
|---|---|
| "HF_TOKEN not set" | Add it to `.env` or export it |
| "Access denied ... gated" | Accept the terms on the dataset page with the same account that made the token |
| "Missing package" | Run `pip install datasets python-dotenv` |
