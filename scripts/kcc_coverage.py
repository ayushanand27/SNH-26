#!/usr/bin/env python3
"""Which (chemical, crop) pairs do real KCC officer answers need most?

Offline, no API. Reads data/raw/kcc_raw.jsonl, data/aliases.csv and
data/dose_table.csv. Prints a ranked list so the owner can verify the
highest-impact MUP rows first. It does not edit the dose table.
"""
import csv, json, re, collections

CROPS = """paddy rice wheat maize cotton sugarcane soybean groundnut mustard gram chickpea pigeonpea
redgram arhar tur moong urad potato tomato brinjal chilli onion cabbage cauliflower okra bhindi
banana mango citrus lemon grape pomegranate apple coconut tea coffee jute sunflower sesame
cucumber bittergourd pea bean cardamom pepper turmeric ginger""".split()
CROP_MAP = {"paddy": "rice", "bhindi": "okra", "chickpea": "gram", "redgram": "pigeonpea",
            "arhar": "pigeonpea", "tur": "pigeonpea"}

def norm(s):
    return re.sub(r"[-_]", " ", s.lower())

aliases = {}
for line in open("data/aliases.csv", encoding="utf-8"):
    if line.startswith("#") or line.startswith("name,"):
        continue
    p = line.strip().split(",")
    if len(p) >= 2:
        aliases[norm(p[0])] = p[1]
banned = set()
for line in open("data/banned.csv", encoding="utf-8"):
    if line.startswith("#") or line.startswith("chemical"):
        continue
    banned.add(line.split(",")[0].strip().lower())
have = set()
for r in csv.DictReader(l for l in open("data/dose_table.csv", encoding="utf-8") if not l.startswith("#")):
    have.add((r["chemical"], r["crop"], r["checked"]))
verified = {(c, k) for c, k, ch in have if ch == "yes"}
listed = {(c, k) for c, k, _ in have}

pairs = collections.Counter()
chem_total = collections.Counter()
banned_rec = collections.Counter()
n = 0
for line in open("data/raw/kcc_raw.jsonl", encoding="utf-8"):
    d = json.loads(line)
    q, a = norm(d.get("questions") or ""), norm(d.get("answers") or "")
    if not a:
        continue
    hit = {c for name, c in aliases.items() if re.search(r"\b" + re.escape(name) + r"\b", a)}
    if not hit:
        continue
    n += 1
    crop = next((CROP_MAP.get(c, c) for c in CROPS if re.search(r"\b" + c + r"\b", q)), None)
    for c in hit:
        chem_total[c] += 1
        if c in banned:
            banned_rec[c] += 1
        else:
            pairs[(c, crop or "(crop not in question)")] += 1

print(f"answers naming one of the {len(set(aliases.values()))} alias chemicals: {n}\n")
print("Banned chemicals named in real answers (data/banned.csv; note KCC records are undated here):")
for c, k in banned_rec.most_common():
    print(f"  {c}: {k}")
print("\nTop non-banned (chemical, crop) pairs, and whether the table covers them:")
for (c, crop), k in pairs.most_common(30):
    status = "VERIFIED" if (c, crop) in verified else "listed, unverified" if (c, crop) in listed else "not in table"
    print(f"  {k:5d}  {c:22s} {crop:24s} {status}")
