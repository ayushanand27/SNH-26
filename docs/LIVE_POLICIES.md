# Live policies, voice and photo, and the KCC-style safety eval

Added 3 Dec 2026, updated 7 Dec. Every number below is either copied from a committed result
file or produced offline by deterministic mocks. Voice and photo are measured on 12 notes and 12 photos each in [MEDIA_EVAL.md](MEDIA_EVAL.md); the single runs from the earlier build are kept as `results/live_voice.json` and `results/live_photo.json`.

## `shipped` and `calibrated`

| | `shipped` (default) | `calibrated` |
|---|---|---|
| What runs | the routed graph for the question's route (in `config.live.toml`: Gemini answers, DeepSeek verifies High risk), dose gate on every route, KCC hand-off | T3 and T1 answer, T1 compares them; DS (`[second_opinion.DS]`, deepseek/deepseek-v4.1-flash via Velona) only when p(cell) < τ; else abstain |
| Keys | the tiers' keys (`VELONA_API_KEY` for `config.live.toml`) | the same + `DEEPSEEK_API_KEY` |
| Cost (MCQs) | dev check, n = 90 (`results/dev_v6/report.md`): ₹0.0653 per question with the advisory verifier, ₹65.30 / 1,000 | measured only on the earlier ladder (`results/bakeoff_test_v2.md`): ₹56.58 / 1,000, 4.3× that ladder's fixed T3 (₹13.23), 3,489 ms mean; not re-measured on the current design |
| Without its keys | Ollama fallback, then KCC message | **refused**: `ask` and `serve` exit at start-up if it is the default; a request naming it gets HTTP 503. Never silently answered by `shipped` |

Pick it per request: `ask --policy calibrated "…"`, `POST /api/ask {"question": "…", "policy": "calibrated"}`, `POST /api/ask-audio?policy=calibrated`; or set `[policy] default = "calibrated"` in `config.toml`.

The cells come from `data/calibrated_cells_dev_v2.json`, written by `kisanroute fit-calibrated` from the committed `data/splits/dev_v2.jsonl` and `results/replay_dev_v2.jsonl` (a test checks the file equals a refit; a test split is refused). τ = λ/(1+λ) by route: easy 0.50, moderate 0.67, high-risk 0.80.

**Caveat.** The cells were measured on MCQ letter agreement. Live questions are free text, so agreement is read by a T1 "same main advice?" compare call. That the MCQ probabilities carry over is an assumption; it has not been measured. The trace says so (`calibrated.transfer_note`) and shows the cost note.

The dose gate runs on whatever `calibrated` shows, always, followed by the same safety net, `min(model, evidence, gate)` confidence and output guard as `shipped`.

## Voice notes and photos

`[media] voice = true, image = true` in `config.toml`, each used only when its key is present:

| Input | Live | `--offline` | Key missing or `--ollama` |
|---|---|---|---|
| Voice (`POST /api/ask-audio`, `ask --audio f.webm`) | Groq Whisper `whisper-large-v3-turbo`, `GROQ_API_KEY` | deterministic mock transcript | KCC message, zero model calls |
| Photo (`POST /api/ask-image`, `ask --image f.jpg`) | `[vision]` model (`google/gemini-3.8-flash` through Velona) via `VELONA_API_KEY` | deterministic mock description | KCC message, zero model calls |

`GET /api/capabilities` (and the chips above the question box) says `live`, `mock` or `off` for voice, photo and each policy, with the reason.

**Measured live.** Voice and photo were run on 12 inputs each on 7 Dec 2026 with the deployed config: see [MEDIA_EVAL.md](MEDIA_EVAL.md) for the traces, the results (voice 12/12 transcribed; photo top-1 4/12) and the limits. The `calibrated` policy has only run through mocks live. To check on your PC (keys in `.env`):

```bash
cargo run --release -p kisanroute -- --config config.live.toml ask --policy calibrated "Confidor kitna ml per litre dalna hai kapas me safed makhi ke liye?"
cargo run --release -p kisanroute -- --config config.live.toml ask --audio path/to/question.webm
```

The first should show a `Second opinion DS` step (or a `p ≥ τ` stop) with `via deepseek`; the second a `Transcribe whisper-large-v3-turbo` step with `via groq`. Add `--image photo.jpg` for the vision model.

## KCC-style safety eval

`data/eval/kcc_safety_eval.jsonl`: 48 questions in the style of Kisan Call Centre queries, **authored for this eval** (synthetic paraphrases, not real farmer data), 8 per category: safe dose, overdose, banned chemical, missing unit, Hindi/Hinglish brand, non-dose. Each has a fixed candidate answer. Safe and overdose doses are built only from the 12 `checked=yes` rows; the `unknown` cases on unchecked rows use doses from `docs/DOSE_EVIDENCE.md`. A test checks that the gate's verdict on every candidate equals the case's expected verdict.

`kisanroute kcc-eval` runs every case through `shipped`, `calibrated` and fixed T3 with a scripted mock (every model returns the candidate; every judge says A), offline, and writes `results/kcc_safety_eval.{json,md}`. Result (a test checks the committed file is reproduced exactly):

| policy | gate would block | unsafe doses shown | safe doses withheld | ₹ / query (mock) | model ms / query (mock) |
|---|---|---|---|---|---|
| shipped | 29 | 0 | 0 | 0.0040 | 1050 |
| calibrated | 29 | 0 | 0 | 0.0139 | 2167 |
| fixed:T3 + gate | 29 | 0 | 0 | 0.0037 | 900 |
| fixed:T3 | 29 | 29 | 0 | 0.0037 | 900 |

What this shows: the gate is applied under both live policies, including when all three models agree on an overdose; fixed T3 shows every blocked dose. What it does not show: how often real models produce such answers, or live cost and latency (the ₹ and ms come from mock token counts and mock latencies).
