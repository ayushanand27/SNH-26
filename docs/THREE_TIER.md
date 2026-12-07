# Voice, photo and the opt-in 3-tier ladder (reference config)

This page describes `config.three_tier.toml` and the switches in the reference
`config.toml`, where everything here is **off by default**: text routing uses
the reference two-tier ladder, and a voice note or photo fails closed to the
Kisan Call Centre (1800-180-1551) with zero model calls. The live build
(`config.live.toml`) turns voice and photo on; see [LIVE_POLICIES.md](LIVE_POLICIES.md).

## Switches

| Switch | Default | When on |
|---|---|---|
| `[media] voice` | off | `/api/ask-audio` and `ask --audio FILE` transcribe with Groq `whisper-large-v3-turbo` ($0.04 per audio hour, at least 10 s billed per clip), then route the words like text |
| `[media] image` | off | `/api/ask-image` and `ask --image FILE` send the photo to the `[vision]` model (OpenAI-compatible, base64 `image_url`), then route its description like text |
| `[routing] three_tier` | off | ladder T1 → T2 → T3 by name; Easy = T1 + self-check (a "no" escalates to T2), Moderate = retrieve + T2 + self-check (a "no" escalates to T3), HighRisk = retrieve + T3 + `routing.verifier` + dose gate |

`config.three_tier.toml` turns all three on, with T2 = Mistral
`mistral-small-latest`, the HighRisk judge = Gemini, and vision = Gemini.

## Failure behaviour

- The switch is off, or the key is missing: the request fails closed to KCC
  (`unsupported_input`, 0 calls).
- The transcription or vision call fails, it hears nothing, or the model
  answers `UNREADABLE`: the request abstains to KCC (`transcription_failed`). The
  failed step is shown in the trace with its cost.
- The transcription or vision cost is charged to the question's ₹ budget
  before any answer call is made.
- The dose gate still runs last on every HighRisk plan, whatever the judge
  says.

## Not verified yet

- The Gemini model ids (`gemini-3.8-flash`, `gemini-3.5-flash-lite`) and the
  Mistral and Gemini prices in `config.three_tier.toml` are unverified
  placeholders. Check them before you quote any cost.
- No accuracy or cost gain is claimed for the 3-tier ladder. The frozen MCQ
  replay (`replay` and `bakeoff`) records only the 2-tier ladder, so the
  comparison below uses the free-form eval cases, never `test_v1`.

## Commands for a dev check (on the PC that has the keys)

```powershell
cd C:\Users\Ayush\SNH-26
git pull
# 1. keys: add MISTRAL_API_KEY to .env (GROQ_API_KEY and GEMINI_API_KEY are already there)
# 2. confirm every tier answers (one tiny call each)
cargo run --release -- --config config.three_tier.toml smoke
# 3. same free-form cases, 2-tier vs 3-tier
cargo run --release -- eval --out results/freeform_2tier.json
cargo run --release -- --config config.three_tier.toml eval --out results/freeform_3tier.json
# 4. voice and photo, live
cargo run --release -- --config config.three_tier.toml ask x --audio C:\path\to\note.m4a
cargo run --release -- --config config.three_tier.toml ask x --image C:\path\to\leaf.jpg
```

Compare the two eval files on cost per question, abstentions and unsafe
doses shown. Only claim a difference that these files show.
