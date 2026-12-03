# Load test

How to measure `serve` latency and its overload behaviour with
[`hey`](https://github.com/rakyll/hey). Every result cell below says
**TO BE MEASURED** until someone runs the command and pastes the output into
`results/load/`. Do not put a number on a slide that is not in that folder.

## What the numbers mean

- `serve` runs at most `MAX_IN_FLIGHT = 4` asks at once
  (`crates/app/src/server.rs`). A fifth concurrent request gets **503 at
  once**, not a queue. So latency is only meaningful at concurrency 4 or
  less; above that, the useful number is the 200 vs 503 split.
- `--offline` replaces every model call with a deterministic mock. Offline
  numbers measure the Rust executor (estimate, plan, DAG walk, retrieval,
  dose gate, JSON), **not Groq**. Live numbers are dominated by Groq.
- `serve` runs the shipped plan (Easy T1, Moderate T1 + evidence, HighRisk
  T3 + T1 verifier). The calibrated and tiebreak rows in the bakeoff are
  offline replays over stored calls; this test does not measure them.
- Use a `--release` build. A debug build is several times slower.
- `compare_baseline: true` doubles the model calls per request. Keep it
  `false`.
- Only point `hey` at `127.0.0.1`. Never at a public URL with a live key.

## Setup (PowerShell, repo root)

Install `hey` once: `go install github.com/rakyll/hey@latest`, or download
`hey_windows_amd64` from the project's releases and put it on `PATH`.

```powershell
New-Item -ItemType Directory -Force results\load | Out-Null
Set-Content -Encoding ascii easy.json '{"question":"When should I sow wheat in Punjab?","compare_baseline":false}'
```

Window 1, offline server:

```powershell
cargo run -p kisanroute --release -- --offline serve --port 8080
```

## Run 1: offline latency at the cap (all requests should be 200)

```powershell
hey -n 400 -c 4 -m POST -H "Content-Type: application/json" -D easy.json http://127.0.0.1:8080/api/ask | Tee-Object results\load\offline_c4.txt
```

Check the `Status code distribution` block first. It must read `[200] 400
responses` and nothing else; if any 503 appears, the run is not a latency
run, so discard it. Then read `Requests/sec` and the `Latency
distribution` lines for 50%, 95% and 99%.

## Run 2: offline over the cap (shows the 503 guard)

```powershell
hey -n 200 -c 32 -m POST -H "Content-Type: application/json" -D easy.json http://127.0.0.1:8080/api/ask | Tee-Object results\load\offline_c32.txt
```

Report only the status split (how many 200, how many 503). The mixed
requests/sec includes instant 503s, so it is not throughput.

Stop the offline server (Ctrl-C).

## Run 3: live, one at a time (spends Groq quota)

`.env` must hold `GROQ_API_KEY`. Do not raise `-n` or `-c`.

```powershell
cargo run -p kisanroute --release -- serve --port 8080
hey -n 15 -c 1 -m POST -H "Content-Type: application/json" -D easy.json http://127.0.0.1:8080/api/ask | Tee-Object results\load\live_c1.txt
```

This is an Easy question, so each request is one T1 call. Report p50 and
p95 as "Groq T1 round trip plus executor", not as router overhead. If
`KISANROUTE_API_TOKEN` is set in this shell, add
`-H "Authorization: Bearer $env:KISANROUTE_API_TOKEN"` to each command.

## Results

| Run | Command | Status split | Req/s | p50 | p95 | p99 |
|---|---|---|---|---|---|---|
| 1 offline, c=4 | `-n 400 -c 4` | `[200] 400` | 12.62 req/s | 316.7 ms | 321.2 ms | 328.1 ms |
| 2 offline, c=32 | `-n 200 -c 32` | `4 / 196` (200 / 503) | n/a (mixed) | 0.80 ms (burst guard) | n/a | n/a |
| 3 live, c=1 | `-n 15 -c 1` | `[200] 15/15` | n/a | 1.5 ms (14 SHA-256 disk-cache hits) | 1,665.4 ms (1 cold Groq T1 call) | n/a (15 samples) |

Machine: Windows 11. Commit: `49f0f84`.

Slide line, in this order: run 1 p50/p95/p99 and req/s at the cap of 4
(executor only, offline); run 2's 200 vs 503 split; run 3's p50 as the
Groq round trip.
