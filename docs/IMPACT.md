# Impact

Why this exists and what has and has not been shown. Numbers are sourced in [NUMBERS.md](NUMBERS.md). For growth and cost at volume, see [SCALABILITY.md](SCALABILITY.md).

## The problem

Most farm questions have forgiving answers. A pesticide dose does not. Too much can burn a crop or hurt the person spraying it. Running the strongest model on every question is also more than a small service can pay for.

## What the system does about it

| Point |
|---|
| It decides per question how much checking to spend. Easy questions get one answer. Risky ones get a second model as well. |
| It shows a pesticide dose only if a CIB&RC label row that a person checked allows it (the gate is rules and a table, never a model). Otherwise it removes the dose and sends the farmer to the Kisan Call Centre, 1800-180-1551. |
| When the second model disagrees, it tells the farmer to confirm with the local KVK. |
| It keeps a rupee cap per question and logs tokens, milliseconds and rupees for every step. |

## What is measured (dev split, n = 90)

| Point |
|---|
| Unsafe doses shown: 0.0% with the gate, 5.6% without it. |
| Cost: the shipped design costs 38% less than running the full pipeline on every question. The mean is ₹0.0720 a question, measured end to end with the advisory verifier. Accuracy is within noise of the simpler setups. |

## What is not measured

| Point |
|---|
| No held-out run of the live design. |
| No farmer has used it, so usefulness is unknown. |
| Photo diagnosis was right on 4 of 12 photos. Treat photos as a hint. |
| The verifier is weak: 3 of its 11 High-risk flags were actual wrong answers. |
| Languages other than English and Hindi/Hinglish are untested. |

## Farmer conversations

Notes from three farmers in Bihar are in [FARMER_NOTES.md](FARMER_NOTES.md), plus one earlier recorded call ([notes/farmer_interviews.md](notes/farmer_interviews.md)). They shaped the design in four ways:

| Point |
|---|
| All three had once damaged a crop with too much or the wrong medicine. A wrong dose is the failure the gate is built to stop. |
| They want the app to say "ask first" or refuse when it is unsure. That is the hand-off to the Kisan Call Centre and the KVK caution. |
| They found voice and photo easy, so both exist. Nobody asked for typing. |
| Two of the three had never called the Kisan Call Centre and one found it slow, so the hand-off may not be enough on its own. |

These are my summary notes, not recordings, and three people is not a study.
