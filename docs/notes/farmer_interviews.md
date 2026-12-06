# Farmer interviews (informal, n=1 so far)

Notes for design only. Not data for the benchmark. Names are left out on purpose.

## Farmer 1: Begusarai district, Bihar (6 Dec 2026)

Phone call with a farming relative of the author, with his consent; the call was recorded and the transcript was written with an AI tool from the recording (Hindi/Bhojpuri to Hinglish), so the wording is cleaned up. Crops: rabi maize, wheat, mustard, okra, brinjal.

- Dose source: the local seed and fertiliser shopkeeper. The label is small, in English, and per hectare; he farms in kattha and bigha and measures spray by the 15-litre knapsack tank. The nearest KVK is too far to call for small questions.
- Harm: last year a shopkeeper-mixed two-pesticide dose for fall armyworm in maize was too strong; the young leaves burned and growth stopped, and he had to irrigate to save the crop.
- Trust: would trust an app that gives the right amount and says "talk to the KVK scientist" where it does not know; thinks shopkeepers sometimes sell a dearer, stronger product.
- Input: voice and photo, not typing.
- Most important: the right dose in his own units (15 L tank, kattha/bigha), then Hindi, then speed.

What this changed or confirms:
- Confirms the fail-closed hand-off ("not sure, ask KVK") is wanted, not annoying.
- Confirms voice and photo are needed (both exist).
- Gap we do not close: kattha/bigha are not converted. The gate treats local land units as UNKNOWN and hands off to the helpline instead of guessing (tested). The 15 L tank is handled.
