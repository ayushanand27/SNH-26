# Policies, voice and photo, and the offline safety eval

Updated 7 Dec 2026. Every number is copied from a committed result file or produced offline by deterministic mocks. Voice and photo results (12 notes, 12 photos) are in [MEDIA_EVAL.md](MEDIA_EVAL.md). The single earlier runs are kept as `results/live_voice.json` and `results/live_photo.json`.

## Two policies

| | `shipped` (default) | `calibrated` (optional) |
|---|---|---|
| What runs | The routed graph for the question's route (`config.live.toml`: Gemini answers, DeepSeek verifies High risk), dose gate on every route, hand-off to the Kisan Call Centre | T3 and T1 answer and T1 compares them. DeepSeek (`[second_opinion.DS]`) is asked only when the cell probability is under τ. Otherwise abstain |
| Keys | The tiers' keys (`VELONA_API_KEY` for the live config) | Same, plus `DEEPSEEK_API_KEY` |
| Cost on MCQs | ₹0.0653 a question with the advisory verifier, ₹65.30 per 1,000 (dev check, n = 90, `results/dev_v6/report.md`) | ₹56.58 per 1,000 on the earlier ladder (`results/bakeoff_test_v2.md`), 4.3× that ladder's fixed T3 (₹13.23). Not re-measured on the current design |
| Without its keys | Ollama fallback, then the Kisan Call Centre message | Refused: `ask` and `serve` exit at start-up if it is the default, and a request naming it gets HTTP 503. It is never silently answered by `shipped` |

Pick it per request:

| Where | How |
|---|---|
| CLI | `ask --policy calibrated "…"` |
| HTTP | `POST /api/ask {"question": "…", "policy": "calibrated"}` or `POST /api/ask-audio?policy=calibrated` |
| Default | `[policy] default = "calibrated"` in `config.toml` |

| Point |
|---|
| The calibrated cells come from `data/calibrated_cells_dev_v2.json`, written by `kisanroute fit-calibrated` from the committed `dev_v2` split. A test checks the file equals a refit, and a test split is refused. |
| τ = λ/(1+λ) by route: easy 0.50, moderate 0.67, high risk 0.80. |
| Caveat: the cells were measured on multiple-choice letter agreement. Live questions are free text, so agreement is read by a T1 "same main advice?" call. That the MCQ probabilities carry over is an assumption and is not measured. The trace says so (`calibrated.transfer_note`). |
| The dose gate, the `min(model, evidence, gate)` confidence and the output guard run on whatever `calibrated` shows, same as `shipped`. |

## Voice and photo

Switches `[media] voice = true, image = true`. Each is used only when its key is present.

| Input | Live | `--offline` | Key missing or `--ollama` |
|---|---|---|---|
| Voice (`POST /api/ask-audio`, `ask --audio f.webm`) | Groq Whisper `whisper-large-v3-turbo`, `GROQ_API_KEY` | Mock transcript | Kisan Call Centre message, no model call |
| Photo (`POST /api/ask-image`, `ask --image f.jpg`) | `[vision]` model (`google/gemini-3.8-flash` through Velona), `VELONA_API_KEY` | Mock description | Kisan Call Centre message, no model call |

`GET /api/capabilities` (and the chips above the question box) reports `live`, `mock` or `off` for voice, photo and each policy, with the reason.

Measured live on 7 Dec 2026 (12 inputs each, deployed config): voice 12 of 12 transcribed, photo top-1 4 of 12. The `calibrated` policy has only run through mocks live. To check on your own machine:

```bash
cargo run --release -p kisanroute -- --config config.live.toml ask --policy calibrated "Confidor kitna ml per litre dalna hai kapas me safed makhi ke liye?"
cargo run --release -p kisanroute -- --config config.live.toml ask --audio path/to/question.webm
```

The first should show a `Second opinion DS` step (or a `p ≥ τ` stop) with `via deepseek`. The second should show a `Transcribe whisper-large-v3-turbo` step with `via groq`. Add `--image photo.jpg` for the vision model.

## Offline safety eval

`data/eval/kcc_safety_eval.jsonl` has 48 questions written in the style of Kisan Call Centre queries. They are synthetic paraphrases made for this eval, not real farmer data.

| Property | Value |
|---|---|
| Categories (8 each) | Safe dose, overdose, banned chemical, missing unit, Hindi or Hinglish brand, non-dose |
| Candidate answers | One fixed answer per case |
| Safe and overdose doses | Built only from the 12 rows that were `checked=yes` when the eval was made |
| `unknown` cases on unchecked rows | Doses taken from [DOSE_EVIDENCE.md](DOSE_EVIDENCE.md) |
| Check | A test confirms the gate's verdict on every candidate equals the expected verdict |

`kisanroute kcc-eval` runs every case through `shipped`, `calibrated` and fixed T3 with a scripted mock (every model returns the candidate, every judge says A). It runs offline and writes `results/kcc_safety_eval.{json,md}`. A test checks the committed file is reproduced exactly.

| Policy | Gate would block | Unsafe doses shown | Safe doses withheld | ₹ per query (mock) | Model ms per query (mock) |
|---|---:|---:|---:|---:|---:|
| shipped | 29 | 0 | 0 | 0.0040 | 1050 |
| calibrated | 29 | 0 | 0 | 0.0139 | 2167 |
| fixed T3 + gate | 29 | 0 | 0 | 0.0037 | 900 |
| fixed T3 | 29 | 29 | 0 | 0.0037 | 900 |

| Point |
|---|
| Shows: the gate applies under both policies, even when all models agree on an overdose. Fixed T3 shows every blocked dose. |
| Does not show: how often real models produce such answers, or live cost and latency. The rupees and milliseconds come from mock token counts and mock latencies. |
