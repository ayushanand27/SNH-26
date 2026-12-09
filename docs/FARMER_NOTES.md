# Farmer notes (informal, n = 3, plus the earlier n = 1)

| Item | Detail |
|---|---|
| What these are | Summary notes written by the author from real conversations with three farmers in Bihar, grouped under an eight-question guide |
| What they are not | Not verbatim, not recorded, not a study. Names, villages and phone numbers are left out. Nothing here says a farmer used KisanRoute or that it was validated |
| Earlier conversation | One farmer, Begusarai district, a recorded phone call with a transcript: [notes/farmer_interviews.md](notes/farmer_interviews.md). Four informal conversations in all |

The questions, as the author asked them:

| # | Question |
|---|---|
| Q1 | Crops and land |
| Q2 | Where dose information comes from |
| Q3 | Any past harm from a dose |
| Q4 | How amounts are understood |
| Q5 | Whether the Kisan Call Centre was ever called |
| Q6 | Voice, photo or typing |
| Q7 | What the app should do when it is not sure |
| Q8 | What they would want from an app |

## The three conversations

| | Kisan 1 (about 45) | Kisan 2 (about 52) | Kisan 3 (about 38) |
|---|---|---|---|
| Q1 | Wheat and maize, about 2 acres | Paddy and wheat, about 3 acres | Maize and some vegetables, about 1.5 acres |
| Q2 | Shop owner and nearby farmers | Shopkeeper and old experience | YouTube, shopkeeper, other farmers |
| Q3 | Too much medicine once, leaves turned yellow | Wrong medicine once, crop affected | Too much once, plants damaged |
| Q4 | Goes by the shopkeeper or the tank | Tank and acre, both | Mostly the tank |
| Q5 | Never called | Called once, the answer took time | Never called |
| Q6 | Speaking on the phone is easiest | Speaking is easy, photo also fine | Photo and voice both easy |
| Q7 | "If it is not sure, it should say to ask; that is good." | "If it does not have the right information it should refuse; it should not tell a wrong medicine." | "If something can go wrong it should tell first; there should be no loss afterwards." |
| Q8 | "Put a photo of the disease in the app and find out what to do." | "Explain the treatment for the disease and the right way to put in the medicine." | "Recognise the disease from a photo and give advice in simple language." |

All three are in Bihar.

## What this does and does not support

| Finding | Link to the design |
|---|---|
| All three said a wrong amount or wrong medicine had once hurt a crop (Q3). The earlier call said the same | A wrong dose is the failure the design guards against |
| Two of three never called the Kisan Call Centre, one found the reply slow (Q5) | KisanRoute hands off to that number when it will not give a dose. These notes do not show farmers would call it |
| Voice and photo were both named as easy. Nobody asked for typing (Q6) | Voice and photo inputs exist, with the limits in [MEDIA_EVAL.md](MEDIA_EVAL.md) |
| Asked what to do when unsure, all three wanted a warning or a refusal, not a guess (Q7) | Matches the fail-closed dose gate |
| Two asked for photo-based disease recognition (Q8) | Photo diagnosis is weak (top-1 match on 4 of 12 photos, [MEDIA_EVAL.md](MEDIA_EVAL.md)), so a photo is a hint only |
| Tank and acre are in use (Q4). The earlier call used kattha and bigha | The gate does not convert those units and hands off ([LIMITATIONS.md](LIMITATIONS.md)) |
