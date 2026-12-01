"""Download the raw datasets for KisanRoute. This is the only Python in the repo.

What it does, and nothing more:
1. Reads HF_TOKEN from the environment or from .env in the repo root.
2. Downloads bharatgenai/BhashaBench-Krishi (gated) and mr-oogway/kccdata from
   Hugging Face, every config and every split.
3. For BhashaBench-Krishi, keeps English rows if a language column exists,
   otherwise keeps every row.
4. Writes raw rows as JSON Lines to data/raw/bbk_raw.jsonl and data/raw/kcc_raw.jsonl.
5. Prints column names, row counts and 2 sample rows for each.

All cleaning, splitting and checks happen in Rust (`kisanroute prep`).

Run from the repo root:
    pip install datasets python-dotenv
    python scripts/download.py
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
RAW_DIR = REPO_ROOT / "data" / "raw"

BBK_ID = "bharatgenai/BhashaBench-Krishi"
BBK_URL = "https://huggingface.co/datasets/bharatgenai/BhashaBench-Krishi"
KCC_ID = "mr-oogway/kccdata"

LANGUAGE_COLUMNS = ("language", "lang", "Language", "Lang")


def load_token() -> str | None:
    """Return HF_TOKEN from the environment, falling back to .env."""
    try:
        from dotenv import load_dotenv

        # A real environment variable wins over the file.
        load_dotenv(REPO_ROOT / ".env", override=False)
    except ImportError:
        print("python-dotenv not installed; reading HF_TOKEN from the environment only.")
    token = os.environ.get("HF_TOKEN", "").strip()
    return token or None


def is_access_error(err: Exception) -> bool:
    """True if the error looks like a missing login or unaccepted terms."""
    text = f"{type(err).__name__} {err}".lower()
    signs = ("401", "403", "gated", "authenticat", "unauthorized", "forbidden")
    return any(s in text for s in signs)


def load_all_rows(dataset_id: str, token: str | None) -> list[dict]:
    """Load every config and every split of a dataset as a list of dicts."""
    from datasets import get_dataset_config_names, load_dataset

    try:
        configs = get_dataset_config_names(dataset_id, token=token)
    except Exception:
        configs = [None]
    if not configs:
        configs = [None]

    rows: list[dict] = []
    for config in configs:
        ds_dict = load_dataset(dataset_id, config, token=token)
        for split_name, split in ds_dict.items():
            print(f"  {dataset_id} config={config} split={split_name}: {len(split)} rows")
            rows.extend(split)
    return rows


def keep_english(rows: list[dict]) -> list[dict]:
    """Keep English rows if a language column exists, otherwise keep all rows."""
    if not rows:
        return rows
    column = next((c for c in LANGUAGE_COLUMNS if c in rows[0]), None)
    if column is None:
        print("  No language column found; keeping all rows.")
        return rows
    kept = [r for r in rows if str(r.get(column, "")).strip().lower() in ("english", "en", "eng")]
    print(f"  Language column '{column}': kept {len(kept)} English rows of {len(rows)}.")
    return kept


def write_jsonl(path: Path, rows: list[dict]) -> None:
    """Write one JSON object per line, UTF-8, Hindi kept as is."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as f:
        for row in rows:
            f.write(json.dumps(row, ensure_ascii=False, default=str) + "\n")


def report(name: str, path: Path, rows: list[dict]) -> None:
    """Print columns, row count and 2 sample rows."""
    print(f"\n== {name} -> {path.relative_to(REPO_ROOT)}")
    print(f"Rows: {len(rows)}")
    print(f"Columns: {list(rows[0].keys()) if rows else []}")
    for i, row in enumerate(rows[:2], start=1):
        print(f"Sample {i}: {json.dumps(row, ensure_ascii=False, default=str)[:800]}")


def main() -> int:
    try:
        import datasets  # noqa: F401
    except ImportError:
        print("Missing package. Run: pip install datasets python-dotenv")
        return 1

    token = load_token()
    if token is None:
        print("HF_TOKEN not set. Put it in .env (see .env.example) or export it.")
        print(f"BhashaBench-Krishi is gated: accept its terms first at {BBK_URL}")
        return 1

    print(f"Downloading {BBK_ID} ...")
    try:
        bbk_rows = keep_english(load_all_rows(BBK_ID, token))
    except Exception as err:
        if is_access_error(err):
            print(f"\nAccess denied for {BBK_ID}: {err}")
            print("This dataset is gated. Log in to Hugging Face with the account that owns")
            print(f"HF_TOKEN, open {BBK_URL} and accept the terms, then run this again.")
        else:
            print(f"\nCould not download {BBK_ID}: {err}")
        return 1
    bbk_path = RAW_DIR / "bbk_raw.jsonl"
    write_jsonl(bbk_path, bbk_rows)

    print(f"\nDownloading {KCC_ID} ...")
    try:
        kcc_rows = load_all_rows(KCC_ID, token)
    except Exception as err:
        print(f"\nCould not download {KCC_ID}: {err}")
        return 1
    kcc_path = RAW_DIR / "kcc_raw.jsonl"
    write_jsonl(kcc_path, kcc_rows)

    report("BhashaBench-Krishi", bbk_path, bbk_rows)
    report("KCC", kcc_path, kcc_rows)
    print("\nDone. Next: cargo run -p kisanroute -- prep")
    return 0


if __name__ == "__main__":
    sys.exit(main())
