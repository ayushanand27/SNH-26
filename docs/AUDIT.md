# Answer audit log

The live server can append one JSON line per answer to a log that detects tampering.

## Settings

| Setting | Default | Meaning |
|---|---|---|
| `[audit] enabled` | | Turns recording on or off |
| `path` | `results/audit.jsonl` | Where records are written |
| `store_question_text` | `false` | Off means only the SHA-256 of the question is written |

API keys, tokens and request bodies are never written. Offline CLI commands and the offline server create no records.

## Record fields

| Field | Meaning |
|---|---|
| `seq` | Record number |
| `ts` | UTC time, RFC 3339 |
| `request_id` | Request identifier |
| `route` | `Easy`, `Moderate` or `HighRisk` |
| `question_sha256` | Hash of the question |
| `question_text` | Optional, only if stored |
| `gate_verdict` | Dose gate verdict |
| `chemical`, `crop` | Optional, as extracted |
| `confidence`, `inr`, `latency_ms` | Confidence, cost, time |
| `prev_hash`, `hash` | Chain links, lowercase hex SHA-256 |

## How the chain works

```mermaid
flowchart LR
    G["prev_hash = 64 zeroes"] --> R1[Record 1<br/>hash 1]
    R1 -->|"prev_hash = hash 1"| R2[Record 2<br/>hash 2]
    R2 -->|"prev_hash = hash 2"| R3[Record 3 ...]
```

```text
hash = SHA256(prev_hash + "\n" + canonical_json_without_hash)
```

The canonical JSON uses the field order above and leaves out `hash`.

| Point |
|---|
| The writer verifies the existing chain before appending and recovers its sequence and hash on restart. |
| It refuses to append after corruption. Each record is flushed. |
| A write failure does not discard the farmer's answer. It increments `kisanroute_audit_write_failures_total` and makes `/ready` return 503 with `"audit":"failed"` until the server restarts and the log verifies. |

## Verify a log

```sh
cargo run -p kisanroute -- audit verify
cargo run -p kisanroute -- audit verify --path path/to/audit.jsonl
```

| Result | Output | Exit code |
|---|---|---|
| Good | `OK <n> records` | 0 |
| Corrupt or unreadable | First failing sequence and reason | 4 |

## Limits

| Limit | Effect |
|---|---|
| Chain is not signed and not stored in a separate trusted system | Edits to records and removal from the middle are detected. Deleting the last records, or a full rewrite by someone who holds the file, is not |
| Azure Container Apps filesystems are ephemeral | Records are lost on restart unless a persistent volume is mounted |
