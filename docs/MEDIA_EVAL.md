# Voice and photo evaluation

Twelve voice notes and twelve photos sent through the live build (`config.live.toml`) on 7 Dec 2026. Traces: `results/media_eval/voice_*.json`, `velona_photo_*.json` (Gemini 3.8 Flash through Velona) and `photo_*.json` (Groq `qwen/qwen3.8-27b`, earlier run). The tables are rebuilt from those files by `python scripts/media_eval.py` and checked in `just reproduce`: [MEDIA_EVAL_TABLES.md](MEDIA_EVAL_TABLES.md).

n = 12 each. No confidence intervals are claimed; at this size they would be wider than the differences. The match judgements are the owner's manual reading of each saved answer against its label, stored in `data/eval/media_photos.jsonl`. Nothing here is a farmer user study.

## Voice (Groq `whisper-large-v3-turbo`)

- **12/12 transcribed**, and the graph had a Transcribe node in 12/12. Mean Whisper time 572 ms (note 10 took 2,124 ms).
- Routes and stop kinds per note, ₹ per note and times are in the table. Routed ₹ per note is ₹0.055 to ₹0.085 except the three dose questions at about ₹0.56 to ₹0.58 (the verifier path).
- **Dose questions 5, 7 and 11: the gate blocked all three** (verdicts Unsafe, Unknown, Unknown; each ended `dose_gate_blocked`).
- **Note 6 lost its first clause.** Spoken: "तनाछेदक लग गया है, कौन सा कीटनाशक डालूं और प्रति एकड़ उसकी कितनी मात्रा रखूं।" Whisper returned only the last clause ("प्रति एकर उसकी कितनी मात्रा रखूं।"). The system asked which crop and product instead of guessing a dose, so the loss did not become a wrong answer. It also did not recover the question.
- **Note 10 is a disease question routed Easy.** The transcript spells tomato as "माटर" and disease as "बिमारी"; those misspellings missed the estimator's keywords. The answer then carried a dose the gate could not verify and was blocked, so this was caught by the gate, not by routing.
- **Timing.** Whisper itself is under a second. The rest is the answering model. The saved `wall_ms` of some notes does not match the sum of node times (note 9: 65.1 s wall against 4.5 s of nodes), so both are shown; treat wall time as including queueing and retries, and do not read it as model speed.

## Photo (Gemini 3.8 Flash through Velona, 12 photos)

- **Describe node present in 12/12 graphs.** Mean ₹0.133 per photo.
- **Top-1 disease match 4/12** (photos 1, 3, 5, 6). **Label anywhere in the answer 7/12** (adds 7, 8, 10).
- **Healthy leaves recognised 0/2** (photos 11 and 12).
- **Photo 11 (healthy tomato) was read as pest damage.** The answer named fruit borers and advised chlorantraniliprole 18.5% SC at 150 ml per hectare. The dose gate returned SAFE because 150 ml per hectare is a registered label dose for tomato. The gate checks the dose, not whether a spray is needed. A healthy leaf therefore got a correctly dosed, unneeded spray recommendation.
- **Time.** The Describe step took 7 to 54 s per photo on this run (mean of the node times is in the table). That is seconds, not the milliseconds of the problem statement's examples.
- Labels come from PlantDoc and Wikimedia photos listed in `data/eval/media_photos.jsonl`, with the licence and source URL of each. The image files are not committed (`.gitignore`); the file records the SHA-256 of each local image (`data/eval/NNk.jpg` on the author's machine, in the order of the file).

## Photo on Groq, why it moved

The same 12 photos on Groq `qwen/qwen3.8-27b`: photos 1 and 2 were answered; photos 3 to 12 failed with HTTP 429 (free tier, 7,000 input tokens a minute, about 3 photos a minute) and ended in a Kisan Call Centre hand-off. That is a rate limit, not a model result, and says nothing about Qwen's accuracy. `config.live.toml` now sends photos to Gemini 3.8 Flash through Velona; voice stays on Groq.

## What this does not show

- Accuracy on a representative farmer population; 12 photos from public datasets are not field photos.
- Whether the Hindi misrecognitions in notes 6 and 10 are typical; Whisper has not been scored against reference transcripts beyond these cases.
- Any gain over a fixed pipeline: this checks that media paths work and fail closed, not that they beat a baseline.
