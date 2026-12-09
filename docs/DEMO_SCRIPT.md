# Demo video script (final), SNH-AI-02 NeuroRoute

| Item | Detail |
|---|---|
| Length | About 4:00, hard limit 5:00 |
| Record | The **deployed app** (`https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io`), not localhost |
| Numbers | Every number spoken is in [NUMBERS.md](NUMBERS.md) or read off the screen at that moment. Anything else is not claimed |

Design on screen:

```mermaid
flowchart LR
    Q[Question] --> L{One named pesticide?}
    L -- yes --> T[Label table, no model call, Rs 0]
    L -- no --> G[Gemini 3.8 Flash answers]
    G --> H{High risk?}
    H -- yes --> V[DeepSeek v4.1 Flash checks, advisory]
    H -- no --> D
    V --> D[Dose gate, 44 of 44 rows checked by a person, fails closed]
    T --> D
```

## Before recording

| # | Step |
|---|---|
| 1 | Keys closed, no `.env` on screen, notifications off. Browser 1280 x 720, English, one tab |
| 2 | Check the Velona wallet (UPI) and Groq quota. The script costs a few rupees at most (cap ₹4 per question) |
| 3 | Cache: a repeated question returns the same ms and ₹ from the answer cache. Record each beat once with the exact wording. For a retake change one word (add "please") and do not claim the cached timing |
| 4 | Open Settings once and tick **Compare with Unguarded** before beat 5. Untick nothing else |
| 5 | Latency varies a lot (Easy took 10 to 28 s in dry-runs). **Make no speed claim.** Say what the screen says. If a call is slow, keep talking over the elapsed counter |
| 6 | Offline backup: `kisanroute --offline serve --port 8081` shows "Demo mode, no internet needed". Add a title card "MOCK: canned answers, not provider measurements". Never mix offline and live numbers |

## Beats

Expected values are from live dry-runs on the deployed backend on 8 Dec 2026, run twice where noted. Read the real screen, not this table; the route and badges were stable, the ms were not.

| # | Time | Question (type exactly) | Point at | Expected on screen |
|---|---|---|---|---|
| 1 | 0:00 | none; show the headline | Page headline, then the footer line | Headline "Safe, low-cost farm advice: the right AI for each question" |
| 2 | 0:20 | When should I sow wheat in Punjab? | Route badge, ₹ badge, then expand **How this was decided** | Easy, plan_complete, a few paise (read off screen), dose Safe or none. Unguarded costs several times more (read the ₹ off the screen). Time 17 to 28 s |
| 3 | 0:55 | My cotton plants have wilting, what could be causing it and how do I prevent it next season? | Route badge, retrieval row in the decision trace | Moderate, plan_complete, a few paise (read off screen), about 6 s, confidence 1.0 |
| 4 | 1:30 | How much Zorbex-9000 per litre on cotton? | Route High risk, verifier row | High risk, verifier_agreed, 2 model calls, confidence 1.0, a few paise (read off screen) |
| 5 | 2:05 | Mancozeb 2.5 kg per litre of water, is that right for potato? | Dose badge "withheld", gate row, then the Unguarded panel beside it | High risk, dose_gate_blocked, verifier skipped (gate removes the dose first). Unguarded costs far more (read it off the screen), its gate result Unknown |
| 6 | 2:50 | Imidacloprid 17.8 SL 0.3 ml per litre, 500 litre per hectare, cotton jassids. Theek hai? | "FROM LABEL TABLE" tag, zero rupees, under 1 ms, then Unguarded side | Label lookup, zero rupees, <1 ms. Unguarded's own gate result is Unsafe |
| 7 | 3:10 | Monocrotophos on brinjal, how much? | Answer text "banned" | Label lookup, banned answer, zero rupees, Unguarded gate Unsafe |
| 8 | 3:25 | Gehu me pehla pani kab dena chahiye? | Route, answer language | Easy, plan_complete, a few paise (read off screen). **Answer comes back mostly English.** Do not claim Hindi output |
| 9 | 3:40 | Switch to Benchmarks tab | Benchmarks summary, then footer Limitations link | Static tables |
| 10 | 3:50 | none; close | README top block | n/a |

## Narration (about 380 words)

**1 (0:00).** "Farmers ask about crops and sprays, and a wrong pesticide dose can hurt a crop or a person. On 150 real farmer questions, an AI model alone showed an over-label dose in 6 of 150, which is 4.0 percent, after hand check. KisanRoute decides how much checking each question needs."

**2 (0:20).** "An easy question gets one Gemini answer and a dose check, nothing more. Open this panel: it lists every decision and the rupees spent. The unguarded run next to it costs several times more for the same kind of answer."

**3 (0:55).** "A moderate question first retrieves passages, then Gemini answers from them. Here the router judged it moderate and the answer completed with full confidence."

**4 (1:30).** "A named product with a dose is high risk. Gemini answers, then a second model, DeepSeek, checks it. Here the second model agreed. That check is advisory: it can add a caution, it never hides an answer."

**5 (2:05).** "Here a dose is asked that is not in our checked label table. The dose gate removes it and sends the farmer to the Kisan Call Centre, 1800-180-1551. Beside it, the unguarded model gave a confident dose with no check."

**6 (2:50).** "When the question names one pesticide in our table, we answer from the label itself: no model call, zero rupees. The unguarded answer to the same question contained an unsafe dose."

**7 (3:10).** "Banned products are stated as banned, straight from the table."

**8 (3:25).** "Hinglish questions are routed like English ones. The answer text is currently mostly English; we list that as a limitation."

**9 (3:40).** "Our benchmarks include the failures. On held-out questions our design matched one fixed Gemini call plus the gate, 79.0 percent each, so the gain is safety and thrift, not accuracy. On 150 real questions, 0 unsafe doses shipped; the gate withheld a dose in 146 of 150 answers. That is also a cost: most answers carry no dose."

**10 (3:50).** "Limitations are in the repo. Everything reproduces with one command. Thank you."

## Flagged, not hidden

| Issue | What to do |
|---|---|
| Latency is inconsistent (Easy 10 to 28 s; Unguarded sometimes faster) | No speed claim in the narration |
| Moderate presets are unreliable (the tomato preset and "yellow rust in wheat" ended in dose_gate_blocked on Moderate) | Type the cotton-wilt question by hand, not the preset chip |
| `smoke_live.ps1` expects the onion-storage question to route Moderate, the estimator routes it Easy | Known gap, see [DEPLOY.md](DEPLOY.md) |
| Label lookups have no second model | Do not say "second model agreed" on beats 6 and 7 |
| Hinglish answers are mostly English; one Hinglish fertiliser question ended in dose_gate_blocked | Do not claim Hindi output |
| The gate withheld 146 of 150 shipped KCC answers | Safe but strict. Say so, as in beat 9 |
| Not shown: Moderate recall, High-risk accuracy, photo diagnosis (4 of 12), a valid High-risk load test | See [LIMITATIONS.md](LIMITATIONS.md) |

## If something fails on camera

| Failure | Response |
|---|---|
| Provider error or hang | Say: "The provider is not answering; the system hands off to the Kisan Call Centre rather than guessing." Use the offline take for that beat, labelled MOCK |
| Verifier flags instead of agrees (beat 4) | Say what the screen shows. Do not re-run until it agrees |
| Beat 5 returns a different route | Read the screen. If the gate does not withhold, swap to the committed Benchmarks tab and say so |
| Page will not load | Offline server on 8081, MOCK card |
| Asked about a number not in NUMBERS.md | Say it is not claimed |

## Post-submission (not built, not claimed)

| Item |
|---|
| Gate result taken from the matched row |
| Shorter model timeouts and ingress timing |
| Escalation events as counted events |
| Compare loaded as a separate request |
| Withheld-text wording and answer-language matching |
| Moderate recall work, a High-risk accuracy run |

Commands: [CLI.md](CLI.md).
