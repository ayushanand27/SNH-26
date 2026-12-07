# Five-minute demo shot list (SNH-AI-02 NeuroRoute)

Target: 5:00 or less. The narration column totals **368 words**, which is 2.6 minutes at 140 words a minute. Every number spoken is in [NUMBERS.md](NUMBERS.md). The design shown is the live one (D50): Gemini 3.8 Flash answers every route, the dose gate runs on every route, Moderate and High risk retrieve (BM25), and the DeepSeek v4.1 Flash verifier on High risk is advisory (never withholds; stop kind `verifier_flagged`). Voice uses Groq Whisper; photos use Gemini through Velona.

## Before recording

1. **Keys off-screen.** Keep `.env` closed and out of any editor tab; set the terminal prompt short; never run `env` or `cat .env`. Close password managers and notification popups.
2. **Wallet balance.** Check the Velona balance and the Groq quota first (one top-up by UPI if low). Worst case is the ₹4.00 per-question cap; the dev-check mean is ₹0.0653 a question, so the whole demo should cost a few rupees.
3. **Warm-up run.** Start the live server (`cargo run --release -p kisanroute -- --config config.live.toml serve --host 127.0.0.1 --port 8080`), then ask one easy and one high-risk question off camera so connections are open and the cache is warm. Clear the question box before you start.
4. **Capabilities.** Open `http://127.0.0.1:8080/api/capabilities` once: answer model, verifier model (advisory), vision model, speech model and the ₹ caps should be listed. Fix anything missing before recording.
5. **Backup take (offline).** Record a second full take with `cargo run --release -p kisanroute -- --offline serve --port 8081`. The page shows **Demo mode, no internet needed**. Put a title card on every offline clip: **MOCK: canned answers, not provider measurements**. Never mix offline numbers with live ones.
6. **Browser.** 1280 × 720 window, text size A (middle), English. Close other tabs.

## Shot list

| Time | Screen | Exact click or command | Narration (one beat, plain English) |
|---|---|---|---|
| 0:00–0:35 | README top screen, then dashboard hero | Open `README.md` on GitHub (top screen). Then switch to `http://127.0.0.1:8080` (live server). | Farmers ask about crops and sprays, and a wrong pesticide dose can harm a crop or a person. KisanRoute decides, per question, how much checking it needs. Our one honest claim: on 90 development questions, a dose gate left zero unsafe doses, against 5.6 percent without it. The lean pathway is 58 percent cheaper and 69 percent faster at the slow end than running everything, with accuracy within noise. |
| 0:35–1:10 | Easy: one model call, then the dose gate | Click preset **Simple Crop Care**. Point at the route tag, then the **Pathway decisions** table: which model ran, retrieval no, verifier no, compute budget, why it stopped. | An easy question gets one answer from Gemini and a dose check, nothing more. The table shows every decision the router made and why, with the rupees spent and the cap. |
| 1:10–1:50 | Moderate: retrieval, then answer | Click preset **Local Farm Advice**. Point at the Retrieve step in the graph and the retrieval row in the Pathway table (passages from the label table in the public demo). | A moderate question first retrieves passages, then Gemini answers from them. Retrieval did not change accuracy on our test questions, so we keep it for grounding and a clear trace, not for a claimed gain. |
| 1:50–2:50 | High risk: dose blocked, second model verifies | Click preset **Overdose Block Demo**. Point at: route tag high risk; **Second model verified?** row (DeepSeek, verdict, advisory reason); the dose check panel (UNKNOWN or UNSAFE); the answer with the Kisan Call Centre number 1800-180-1551. If the verifier flagged, point at the caution line and the stop kind `verifier_flagged`. | Anything with a pesticide or dose is high risk. Gemini answers, then DeepSeek checks it as a second opinion. This check is advisory: it never hides an answer. If the second model disagrees, the answer stays, with a caution to confirm with your KVK or call 1800-180-1551. The dose gate is separate and strict. If a dose is not in our checked label table, it is removed and the helpline is shown. |
| 2:50–3:20 | Voice, live | Click the microphone, say a short Hindi or Hinglish farm question, stop. Show the transcript step and the route it chose. | Voice notes are transcribed by Whisper, then routed like typed text. A misheard word can change the route, so we measured twelve voice notes and report where it went wrong. |
| 3:20–3:50 | Photo, live | Click **Leaf photo** and pick the prepared maize leaf. Show the Describe step and the answer. | A photo is described by Gemini, and the description is routed as text. Honestly, the disease was the top match on only four of twelve photos, so treat it as a hint and confirm with an expert. |
| 3:50–4:25 | Benchmarks tab: the failed checks, plainly | Click **Benchmarks & Proofs**. Point at the five-row table, the **G1 FAIL** and **G2 FAIL** lines, the **G3 PASS** line, and the flag table (High risk: 3 of 4 wrong answers flagged, 3 of 11 flags were wrong answers). | Here are our checks, fixed before the run. The full pipeline did not beat one Gemini call with the gate, and the router did not beat the full pipeline overall. Both failed. The gate passed. The second model's flag is weak: on high risk only three of eleven flags were wrong answers. This is a development set, with no held-out run. |
| 4:25–4:55 | Impact and close | Show the `docs/IMPACT.md` heading in the browser, then the README top block with `just reproduce`. | The value is safety and thrift: no unchecked dose reaches a farmer, and easy questions stay cheap. We claim only what is measured, and everything reproduces with one command: just reproduce. Thank you. |

Narration word count: **368** (limit 700 for 5:00 at 140 words a minute). Beat words: 69, 31, 35, 72, 30, 37, 61, 33.

## If something fails on camera

- **A provider call errors or hangs (Velona, Groq).** Say: "The provider is not answering right now; the system hands off to the Kisan Call Centre rather than guessing." The Kisan Call Centre number on screen is the designed behaviour. Then cut to the offline backup take for that beat and label it MOCK.
- **The verifier agrees, so no caution appears.** Say: "Here the second model agreed. When it disagrees, the answer stays and a caution is added." Do not re-run until it flags; that would be staged. If you want to show the flagged case, use the committed advisory table on the Benchmarks tab (3 of 11 High-risk flags).
- **The dose gate shows UNKNOWN, not UNSAFE.** Say: "Unknown means the dose is not in our checked table, so it is removed. That is the safe failure." Both are correct outputs.
- **Whisper mishears.** Say: "That is the voice weakness we measured: spelling errors can change the route." Show the transcript and carry on.
- **The photo answer names the wrong disease.** Say: "Top-1 was right on four of twelve photos; this is why the answer tells the farmer to confirm." Carry on.
- **The page does not load.** Switch to the offline server on port 8081 and label the take MOCK.
- **A number is asked about that is not in NUMBERS.md.** Say you do not claim it.

Commands used are listed in [CLI.md](CLI.md). Never describe offline latency, cost or answers as provider measurements.
