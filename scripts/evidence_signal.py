#!/usr/bin/env python3
"""Evidence support vs MCQ correctness on dev (see docs/EVIDENCE_SIGNAL.md).

Offline, no API. Needs data/raw/kcc_raw.jsonl for passage text.
Port of crates/core/src/evidence.rs::support and bm25::tokenize.
"""
import json,re,sys
STOP=set("a about an and are as at be by can do does for from has have how i if in into is it its me my of on or our should so that the their then this to was we what when which with".split())
FILL=set("also answer any been but correct each may more not only option other such than these they use used using you your".split())
def wc(c): return c.isalnum() or ('ऀ'<=c<='ॿ' and c not in '।॥॰')
def tok(t):
    out=[];w=''
    for c in t:
        if wc(c): w+=c.lower()
        elif w:
            if w not in STOP: out.append(w)
            w=''
    if w and w not in STOP: out.append(w)
    return out
def support(ans,ptexts):
    terms={w for w in tok(ans) if (len(w)>=3 or any(ch.isdigit() for ch in w)) and w not in FILL}
    if not terms: return 0.0
    pw=set(); [pw.update(tok(p)) for p in ptexts]
    return len([t for t in terms if t in pw])/len(terms)
need=set()
reps={}
for f in ['results/replay_dev_sweep.jsonl','results/replay_dev_v2.jsonl']:
    reps[f]=[json.loads(l) for l in open(f)]
    for r in reps[f]: need.update(r['passages'] or [])
docs={}
for i,l in enumerate(open('data/raw/kcc_raw.jsonl',encoding='utf-8')):
    k=f'kcc-{i}'
    if k in need:
        r=json.loads(l); docs[k]=' '.join(f"q: {r.get('questions','')} a: {r.get('answers','')}".lower().split())
gold={}
for f in ['data/splits/dev_sweep.jsonl','data/splits/dev_v2.jsonl']:
    for l in open(f):
        s=json.loads(l); gold[s['id']]=(s.get('gold'),s['route'])
def letter(t):
    m=re.findall(r'answer\s*[:\-]?\s*\**\(?([A-D])\b',t or '',re.I); return m[-1].upper() if m else None
def auc(pairs):
    pos=[s for s,y in pairs if y]; neg=[s for s,y in pairs if not y]
    if not pos or not neg: return float('nan')
    w=sum((p>n)+0.5*(p==n) for p in pos for n in neg); return w/(len(pos)*len(neg))
for f,rows in reps.items():
    roles={c['role'] for r in rows for c in r['calls']}
    for role in sorted(roles):
        if not role.startswith('answer'): continue
        pairs=[];byroute={}
        for r in rows:
            g,route=gold.get(r['id'],(None,None))
            if not g or len(g)!=1: continue
            c=[c for c in r['calls'] if c['role']==role]
            if not c: continue
            t=c[0].get('text') or ''
            s=support(t,[docs.get(p,'') for p in (r['passages'] or [])])
            y=letter(t)==g
            pairs.append((s,y)); byroute.setdefault(route,[]).append((s,y))
        if len(pairs)<20: continue
        acc=sum(y for _,y in pairs)/len(pairs)
        lo=[y for s,y in pairs if s<0.2]; hi=[y for s,y in pairs if s>=0.2]
        print(f"{f.split('/')[-1]:24} {role:10} n={len(pairs):3} acc={acc:.2f} AUC={auc(pairs):.2f} below0.2 n={len(lo)} acc={sum(lo)/max(1,len(lo)):.2f} above n={len(hi)} acc={sum(hi)/max(1,len(hi)):.2f}")
