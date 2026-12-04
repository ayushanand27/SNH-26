# Answer audit log

The live server can append one JSON object per line to the configured path.
`[audit] enabled` controls recording; `path` defaults to
`results/audit.jsonl`, and `store_question_text` defaults to `false`. With
question text storage disabled, only the SHA-256 digest of the question is
written. API keys, tokens and request bodies are never written to this log.
Offline CLI commands and the offline server do not create audit records.

Each record contains `seq`, UTC RFC3339 `ts`, `request_id`, route (`Easy`,
`Moderate` or `HighRisk`), `question_sha256`, optional `question_text`,
`gate_verdict`, optional extracted `chemical` and `crop`, `confidence`, `inr`,
`latency_ms`, `prev_hash` and `hash`. Hashes are lowercase hexadecimal
SHA-256. The first `prev_hash` is 64 zeroes. The record's canonical JSON uses
the field order above, excludes `hash`, and is hashed as:

```text
SHA256(prev_hash + "\n" + canonical_json_without_hash)
```

The writer verifies the existing chain before appending, recovers its
sequence and hash on restart, and refuses to append after corruption. Each
record is flushed. A write failure does not discard the farmer's answer, but
it increments `kisanroute_audit_write_failures_total` and makes `/ready`
return 503 with `"audit":"failed"` until the server restarts and the log can
be verified.

Verify a log with:

```sh
cargo run -p kisanroute -- audit verify
cargo run -p kisanroute -- audit verify --path path/to/audit.jsonl
```

Success prints `OK <n> records` and exits 0. A corrupt or unreadable file
prints the first failing sequence and reason and exits 4.

## Limits

The hash chain detects edits to records and truncation of records from the
middle of the file. It **does not** detect deletion of the last records or a
full rewrite by someone who holds the file; the chain is not signed or stored
in a separate trusted system. Azure Container Apps filesystems are ephemeral:
records are lost on restart unless a persistent volume is mounted.
