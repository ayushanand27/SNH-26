# Load test

What `kisanroute serve` does under concurrent load, for the **current design**: Gemini 3.8 Flash answers every route; High risk adds a DeepSeek v4.1 Flash verifier (advisory); the dose gate runs on every route. Raw outputs are in `results/load/`; a cell that was not run says **not measured**. Do not put a number on a slide that is not in that folder.

```mermaid
flowchart LR
    R[Request] --> IP{Per-IP limit?}
    IP -- over 12 per min --> E429[429]
    IP -- ok --> C{4 asks in flight?}
    C -- yes --> E503[503 at once, no queue]
    C -- no --> A[Answer]
```

## What the numbers mean

| Point | Detail |
|---|---|
| In-flight cap | `serve` runs at most `MAX_IN_FLIGHT = 4` asks (`crates/app/src/server.rs`). A fifth gets **503 at once** (`busy: too many questions at once`), not a queue. Above concurrency 4 read the 200 / 503 split, not latency |
| Per-IP limit | `ask_rate_limit_per_minute = 12`, burst 8 in `config.live.toml`. Beyond that: **429**. One test machine is one IP, so runs use a temporary config copy with the limits at 100,000 (the shipped config is untouched; `scripts/load_test.ps1` does the same). The default-limit run is `results/load/v7_offline_default_limits/`: 40 sequential asks gave 9 x 200 and 31 x 429 |
| Offline mode | `--offline` replaces every model call with a canned mock that **waits its recorded mock latency** (about 0.7 s Easy, 1.2 s High risk). Offline latency is that wait plus the Rust executor (estimate, plan, DAG walk, retrieval, dose gate, JSON). It is **not** Gemini or DeepSeek. Live latency is dominated by the providers |
| Setup | Release build, one machine, client and server on 127.0.0.1, driver `scripts/load_driver.py` (Python threads, `hey` was not installed there). Windows runs with `hey` use `scripts/load_test.ps1` |
| Never | Point this at the public URL with a live key ([DEPLOY.md](DEPLOY.md)) |
| Not measured | A cell that was not run says **not measured**. No number goes on a slide unless it is in `results/load/` |

## Offline results (mock model, current plans, 8 Dec 2026)

| question | concurrency | requests | 200 | 503 | req/s (all) | p50 ms (200s) | p95 ms (200s) |
|---|--:|--:|--:|--:|--:|--:|--:|
| easy | 1 | 40 | 40 | 0 | 1.42 | 703 | 703 |
| easy | 4 | 400 | 400 | 0 | 5.68 | 704 | 705 |
| easy | 8 | 400 | 4 | 396 | 554.37 | 719 | 720 |
| easy | 32 | 400 | 4 | 396 | 554.86 | 719 | 720 |
| easy | 200 | 400 | 4 | 396 | 549.4 | 722 | 723 |
| high_risk | 1 | 40 | 40 | 0 | 0.85 | 1171 | 1172 |
| high_risk | 4 | 400 | 400 | 0 | 3.42 | 1171 | 1173 |
| high_risk | 8 | 400 | 4 | 396 | 335.3 | 1190 | 1192 |
| high_risk | 32 | 400 | 4 | 396 | 334.59 | 1192 | 1193 |
| high_risk | 200 | 400 | 4 | 396 | 335.17 | 1187 | 1188 |

Reading it:

| Concurrency | What happened |
|---|---|
| 1 and 4 | Every request succeeded (400 of 400 at c = 4). Latency stays at the mock wait: no queueing at the cap |
| 8, 32, 200 | The server accepted 4 and refused 396 of 400 with 503 in a few milliseconds. This is the designed behaviour (fail fast, never queue). It is why one replica handles about 4 farmers at a time, and why req/s there (about 330 to 555) counts instant refusals and is **not** throughput |
| Real throughput | The c = 4 row: 5.7 Easy and 3.4 High-risk requests per second **with a mock that waits 0.7 s or 1.2 s**. With real models it is 4 divided by the model's latency |

## Live results (real models)

One valid live run, small scale (below). The live script spends money, so it needs `-Confirm`:

```powershell
powershell -File scripts\load_test.ps1 -Mode live          # prints the INR cap and expected cost, then stops
powershell -File scripts\load_test.ps1 -Mode live -Confirm  # 40 Easy questions at concurrency 4
```

It prints first: expected cost about ₹1.5 to ₹5 (dev mean ₹0.0486 to ₹0.12 a question), worst case ₹4.00 a question (the shipped cap), and the ₹150 daily cap. Paste the output into `results/load/` and the table below.

**Two other live attempts on 8 Dec 2026 are also invalid and are not used.** `live_20261208_0911` ran the same question 40 times, so the on-disk answer cache served it (0.12 s wall, p50 4 ms, cached answers carry the original cost). The script now adds a different note to every question and rejects any request under 300 ms. `live_20261208_0907` and `_0908` stopped on a script bug before any request. **The first live attempt (`live_20261208_0740`) was invalid and is not recorded.** Every request came back 200 within milliseconds, far too fast for a model call. The server had no provider key, so it handed every question off at once (`no_model_reachable`, no model call, ₹0). I reproduced that signature locally with the key unset. The script now (a) stops before any spend if `VELONA_API_KEY` or `DEEPSEEK_API_KEY` is not set in the shell, (b) reads the server's startup log and stops if it started without keys, (c) records per request the status, stop kind, model calls, INR and milliseconds, and (d) refuses to report a live result unless every request was a 200 with at least one model call and INR above 0 (`--require-model`; it prints INVALID and exits). The cause of the key not reaching the server in that run is not proven; the checks above would have stopped it.

| Run | Status split | Req/s | p50 | p95 |
|---|---|---|---|---|
| live, Easy, c = 4, n = 40 (`results/load/live_20261208_0913/easy_c4.json`) | 40 of 40 are 200, all `plan_complete`, 1 model call each | 0.37 | 6.1 s | 22.6 s (p99 23.6 s) |
| live, High risk, c = 4, n = 40 (`results/load/live_20261208_1304/high_risk_c4.json`) | **INVALID**: 38 of 40 are 200 (all `dose_gate_blocked`), 2 are 504 at the 60 s server timeout | 0.27 | 6.1 s | 43.5 s (of the 38 that answered) |

**High-risk live runs, 8 Dec 2026: not a valid measurement, reported as it came.** Two runs (`live_20261208_1259`, `live_20261208_1304`), each 40 distinct questions at 4 in flight, each ended with exactly 2 requests answered 504 after the 60 s server timeout (a model call plus its retry ran past 60 s). The 38 that answered cost ₹2.28 in total (mean ₹0.057 a question, both runs ₹2.27 to ₹2.28) with p50 about 6 s and p95 43 to 49 s. The script marks both INVALID because a request was not a 200, so these are not a throughput claim and not a "pass". What they do show: 5% of High-risk requests exceeded 60 s under provider slowness, on both runs.

The valid run: 40 distinct Easy questions, 4 at a time, 107 s wall, spend ₹2.15 reported (mean ₹0.0538 a question), min 3.2 s and max 23.9 s per request. Throughput is set by model latency, not by the server: 4 requests in flight and a 6 s median give about 0.4 req/s. It says nothing about High risk, higher concurrency or the public deployment.

## Earlier measurement (old design, kept for the record)

`results/load/offline_c4.txt`, `offline_c32.txt` and `live_c1.txt` come from commit `49f0f84`, before the 7 Dec redesign: the old two-tier Groq plan (Easy T1, High risk T3 + T1 verifier). They are not numbers for the current design. They showed the same 503 guard (4 of 200 accepted at c = 32).

## What this does not cover

| Gap | Detail |
|---|---|
| Live concurrency | Tested validly once: 40 Easy questions at 4 in flight. High risk ran twice and both runs were invalid (2 of 40 hit the 60 s server timeout). Higher concurrency, provider rate limits under heavier load and retries are untested |
| Scaling | One replica only. No test of scaling out, of the ₹150 daily cap being reached under load, or of the circuit breaker |
| Client overhead | Python threads on the same machine as the server, so client overhead is in the offline numbers |
