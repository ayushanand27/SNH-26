# CLI reference

Run commands with `cargo run -p kisanroute -- <command>`. Global options may
appear before the command:

| Global option | Meaning |
|---|---|
| `--config <PATH>` | Config file (default `config.toml`). |
| `--env <PATH>` | Optional key file (default `.env`). |
| `--offline` | Use mock answers for model-backed commands; no provider calls. The live `experiment` command refuses mock mode (its mock path is test-only). |
| `--ollama` | Use the local Ollama server only. |
| `--help`, `--version` | Print help or version. |

## Exit codes

| Code | Meaning |
|---:|---|
| 0 | Success. For `check-dose`, the dose is SAFE. |
| 1 | Unexpected/internal error, including any failed `smoke` check. |
| 2 | `check-dose` verdict is UNSAFE. |
| 3 | `check-dose` verdict is UNKNOWN or withheld because the gate cannot verify it. |
| 4 | Invalid command input/configuration, including invalid config, refused `init` overwrite, or an audit-chain verification failure. |
| 5 | Upstream provider/network unavailable; `healthcheck` also returns this when the local server is unavailable. |

All commands return 0 on success. Other runtime failures return 1 unless
classified as invalid input/configuration (4) or upstream unavailable (5).
Argument parsing errors return 4; help and version return 0.

## Commands

| Command | Flags | Command-specific exit codes |
|---|---|---|
| `ask <QUESTION>` | `--json`; `--input <text\|image\|voice>`; `--audio <PATH>`; `--image <PATH>`; `--policy <shipped\|calibrated>` | 0, 4 for invalid input/config, 5 for provider/network unavailable |
| `demo` | `--baseline <TIER>`; `--out <PATH>` | 0, 4 for invalid config, 5 for provider/network unavailable |
| `eval` | `--mcq`; `--split <NAME>`; `--cases <PATH>`; `--baseline <TIER>`; `--out <PATH>` | 0, 4 for invalid input/config, 5 for provider/network unavailable |
| `smoke` | none; global `--offline` runs the deterministic smoke checks | 0, 1 for any failed smoke check |
| `serve` | `--host <IP>`; `--port <PORT>` | 0, 4 for invalid config, 5 for provider/network unavailable |
| `healthcheck` | `--port <PORT>` | 0, 5 if the local server is unavailable |
| `audit verify` | `--path <PATH>` | 0, 4 for missing, invalid or tampered audit data |
| `prep` | `--dev <N>`; `--test <N>` | 0, 4 for invalid input/config |
| `make-split` | `--test <N>`; `--dev <N>`; `--seed <N>`; `--force` | 0, 4 for invalid input/config |
| `make-split-v2` | `--test-per-route <N>`; `--dev-per-route <N>`; `--seed <N>`; `--force` | 0, 4 for invalid input/config |
| `make-split-v3` | no flags; uses the pre-registered seed and excludes all v1/v2 split ids and texts | 0, 4 for invalid input/config |
| `make-split-v4` | no flags; uses the pre-registered seed and excludes all v1/v2/v3 split ids and texts | 0, 4 for invalid input/config |
| `replay` | required `--split <PATH>`, `--out <PATH>`; repeatable `--extra <TIER>` | 0, 4 for invalid input/config, 5 for provider/network unavailable |
| `bakeoff` | required `--split <PATH>`, `--replay <PATH>`; `--search <N>`; `--fit-split <PATH>` and `--fit-replay <PATH>` together | 0, 4 for invalid input/config |
| `experiment` | `--split <PATH>`; `--out <PATH>`; `--budget-inr <N>`; `--resume` | 0, 4 for invalid input/config, 5 for provider/network unavailable |
| `kcc-eval` | `--cases <PATH>`; `--out <PATH>` | 0, 4 for invalid input/config |
| `fit-calibrated` | `--split <PATH>`; `--replay <PATH>`; `--out <PATH>` | 0, 4 for invalid input/config |
| `tune` | `--split <PATH>`; `--replay <PATH>`; `--out <PATH>` | 0, 4 for invalid input/config |
| `tune-eval` | `--tuned <PATH>`; `--split <PATH>`; `--replay <PATH>`; `--report <PATH>` | 0, 4 for invalid input/config |
| `run-tiers` | `--split <dev\|test>`; `--limit <N>` | 0, 4 for invalid input/config, 5 for provider/network unavailable |
| `check-dose` | required `--chemical <NAME>`, `--crop <NAME>`, `--dose <N>`, `--unit <UNIT>`; optional `--pest <NAME>`, `--json` | 0 SAFE; 2 UNSAFE; 3 UNKNOWN/withheld; 4 invalid input/config |
| `doctor` | `--json` | 0 when there are no failed checks; 4 when any check fails |
| `init` | `--dir <PATH>` (default current directory) | 0 when both files are created; 4 if either target exists or input/config is invalid |

### Examples

```sh
cargo run -p kisanroute -- --offline ask "When should I sow wheat in Bihar?" --json
cargo run -p kisanroute -- --offline demo --baseline T3
cargo run -p kisanroute -- eval --mcq --split dev
cargo run -p kisanroute -- --offline smoke
cargo run -p kisanroute -- --offline serve --host 127.0.0.1 --port 8080
cargo run -p kisanroute -- healthcheck --port 8080
cargo run -p kisanroute -- audit verify --path results/audit.jsonl
cargo run -p kisanroute -- prep --dev 10 --test 20
cargo run -p kisanroute -- make-split --test 200 --dev 100 --seed 42
cargo run -p kisanroute -- make-split-v2 --test-per-route 60 --dev-per-route 30
cargo run -p kisanroute -- --offline make-split-v3
cargo run -p kisanroute -- --offline make-split-v4
cargo run -p kisanroute -- replay --split data/splits/dev_v1.jsonl --out results/replay_dev_v1.jsonl
cargo run -p kisanroute -- bakeoff --split data/splits/dev_v1.jsonl --replay results/replay_dev_v1.jsonl
cargo run --release -p kisanroute -- experiment --split data/splits/test_v3.jsonl --out results/experiment_v3 --budget-inr 150
cargo run --release -p kisanroute -- experiment --split data/splits/test_v3.jsonl --out results/experiment_v3 --budget-inr 150 --resume
cargo run --release -p kisanroute -- experiment --split data/splits/test_v4.jsonl --out results/experiment_v4 --budget-inr 150
cargo run -p kisanroute -- kcc-eval --cases data/eval/kcc_safety_eval.jsonl --out results/kcc_safety_eval.json
cargo run -p kisanroute -- fit-calibrated --split data/splits/dev_v2.jsonl --replay results/replay_dev_v2.jsonl
cargo run -p kisanroute -- tune --split data/splits/dev_v1.jsonl --replay results/replay_dev_v1.jsonl
cargo run -p kisanroute -- tune-eval --tuned config.tuned.toml --split data/splits/test_v1.jsonl --replay results/replay_test_v1.jsonl
cargo run -p kisanroute -- run-tiers --split dev --limit 10
cargo run -p kisanroute -- check-dose --chemical imidacloprid --crop cotton --dose 110 --unit ml/ha --pest aphids
cargo run -p kisanroute -- doctor --json
cargo run -p kisanroute -- init --dir ./kisanroute-starter
```

`check-dose` and `doctor` are local-only: they do not initialize a model
provider or make network requests. `check-dose` uses the configured dose
table and gate. If no single label formulation can be verified, it returns
UNKNOWN rather than treating an incomplete claim as safe. UNSAFE and UNKNOWN
results include the Kisan Call Centre number, 1800-180-1551.

`doctor` prints one `ok`, `warn` or `fail` entry per check. It reports API-key
environment-variable names and SET/UNSET only; it never prints key values. An
enabled audit path that has not yet been created is a warning; an existing
audit chain must verify.

`init` copies the repository's starter `config.toml` and creates a
`.env.example` containing key names with empty values. It never overwrites
either target.
