# Optional 3-tier ladder (reference config)

This page covers `config.three_tier.toml` and the switches in the reference `config.toml`. Everything here is off by default. The live build (`config.live.toml`) turns voice and photo on: see [LIVE_POLICIES.md](LIVE_POLICIES.md).

With the switches off, text routing uses the reference two-tier ladder. A voice note or photo fails closed to the Kisan Call Centre (1800-180-1551) with no model call.

## Switches

| Switch | Default | When on |
|---|---|---|
| `[media] voice` | off | `/api/ask-audio` and `ask --audio FILE` transcribe with Groq `whisper-large-v3-turbo` ($0.04 per audio hour, at least 10 s billed per clip), then route the words like text |
| `[media] image` | off | `/api/ask-image` and `ask --image FILE` send the photo to the `[vision]` model (OpenAI-compatible, base64 `image_url`), then route its description like text |
| `[routing] three_tier` | off | Ladder T1, T2, T3 by name. Easy is T1 plus a self-check (a "no" escalates to T2). Moderate is retrieve, T2 and a self-check (a "no" escalates to T3). High risk is retrieve, T3, `routing.verifier` and the dose gate |

`config.three_tier.toml` turns all three on, with T2 = Mistral `mistral-small-latest`, the High-risk judge = Gemini and vision = Gemini.

## What happens on failure

| Situation | Result |
|---|---|
| Switch off, or key missing | Fails closed to the Kisan Call Centre (`unsupported_input`, 0 calls) |
| Transcription or vision call fails, hears nothing, or the model says `UNREADABLE` | Abstains to the Kisan Call Centre (`transcription_failed`). The failed step shows in the trace with its cost |
| Transcription or vision cost | Charged to the question's ₹ budget before any answer call |
| Dose gate | Still runs last on every High-risk plan, whatever the judge says |

## Not verified

| Item | Status |
|---|---|
| Gemini model ids (`gemini-3.8-flash`, `gemini-3.5-flash-lite`) and the Mistral and Gemini prices in `config.three_tier.toml` | Placeholders. Check before quoting any cost |
| Accuracy or cost gain of the 3-tier ladder | None claimed. The frozen MCQ replay records only the 2-tier ladder, so the comparison below uses the free-form eval cases, never `test_v1` |

## Dev check on a machine with the keys

```powershell
cd C:\Users\Ayush\SNH-26
git pull
# 1. add MISTRAL_API_KEY to .env (GROQ_API_KEY and GEMINI_API_KEY are already there)
# 2. confirm every tier answers (one tiny call each)
cargo run --release -- --config config.three_tier.toml smoke
# 3. same free-form cases, 2-tier against 3-tier
cargo run --release -- eval --out results/freeform_2tier.json
cargo run --release -- --config config.three_tier.toml eval --out results/freeform_3tier.json
# 4. voice and photo, live
cargo run --release -- --config config.three_tier.toml ask x --audio C:\path\to\note.m4a
cargo run --release -- --config config.three_tier.toml ask x --image C:\path\to\leaf.jpg
```

Compare the two eval files on cost per question, abstentions and unsafe doses shown. Claim only a difference these files show.
