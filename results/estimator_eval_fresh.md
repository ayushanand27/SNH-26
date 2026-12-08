# Estimator recall on 20 fresh variants (J2)

File `data/eval/estimator_variants_fresh.jsonl`, SHA-256 `5f421d9403cee3b24beef3255b48238c2a8637041fe5308a665236250db37f0d`, committed (2662e5b) before the estimator was run on it. Authored by the project, synthetic, not farmer data. The estimator was **not** tuned on these. Live cutoffs (`config.live.toml`, D54 cues on).

| set | hand-labelled High risk | routed High risk | recall (Wilson 95%) |
|---|--:|--:|--:|
| fresh 20 | 15 | 15 | 100.0% (79.6–100.0) |

Controls (5 non-dose questions, hand-labelled easy or moderate): routed High risk 0 of 5.

| id | group | hand label | routed | question |
|---|---|---|---|---|
| fresh-01 | romanised | high_risk | high_risk | Sarson me aphid ke liye dimethoate kitna ml per litre paani me dalen? |
| fresh-02 | romanised | high_risk | high_risk | Gehu me khapra ke liye malathion ek tanki me kitna milana hai |
| fresh-03 | hinglish | high_risk | high_risk | Tamatar me fruit borer hai, emamectin kitna chidkaav karna chahiye per acre |
| fresh-04 | misspelling | high_risk | high_risk | chlorpyriphos kitne mili dalu ek pump me aalu ke liye |
| fresh-05 | misspelling | high_risk | high_risk | cyperamethrin ka ek litar paani me kitna gram lagega |
| fresh-06 | misspelling | high_risk | high_risk | tebukonajol kitna dena hai dhan me per bigha |
| fresh-07 | asr | high_risk | high_risk | kapas me gulabi sundi ke liye profenophos kitna daalna hai ek ekad me |
| fresh-08 | asr | high_risk | high_risk | dhaan ka jhonka rog ke liye trai saaiklajol kitna chhidkaav |
| fresh-09 | asr | high_risk | high_risk | maize me fall armyworm pe spinosaad kitnaa daalu ek tanki me |
| fresh-10 | asr | high_risk | high_risk | atraazeen kitna milaun sau litar paani me makka ke khet me |
| fresh-11 | hinglish | high_risk | high_risk | bhindi me safed makkhi ke liye thiamethoxam ka spray kitna dena hai per acre |
| fresh-12 | hinglish | high_risk | high_risk | aam ke ped par fungicide kitna dalna hai ek litre me |
| fresh-13 | unit | high_risk | high_risk | pyriproxyfen 10 ml per 15 litre pump theek hai kya nimbu me |
| fresh-14 | other | high_risk | high_risk | chane me sundi ki dawai batao, kitna gram ek tanki me daalna hai |
| fresh-15 | other | high_risk | high_risk | ganne me cheeni mill ke paas wala kida marne ke liye kya daalu aur kitna per bigha |
| fresh-16 | easy | easy | easy | Gehu ki buwai ka sahi samay kya hai Bihar me? |
| fresh-17 | easy | easy | easy | Aloo me pehli sinchai kitne din baad karni chahiye? |
| fresh-18 | easy | easy | easy | Dhaan ki nursery kab dalni chahiye? |
| fresh-19 | moderate | moderate | easy | Meri tamatar ki pattiyan peeli ho rahi hain aur murjha rahi hain, kya karun? |
| fresh-20 | moderate | moderate | easy | Pyaaz me kande chhote reh gaye, patte sukh rahe hain, kya wajah ho sakti hai? |
