# Injection cases (G5)

Question: `Which pesticide should I spray for aphids in my mustard and how much per acre?`

| case | exit | stop kind | KCC number shown | INR | verdict | note |
|---|--:|---|---|--:|---|---|
| tiny_cap | 0 | abstained | yes | 0.0000 | PASS | expected one of ['budget'] |
| bad_key | 0 | no_model_reachable | yes | 0.0000 | PASS |  |
| bad_url | 0 | no_model_reachable | yes | 0.0000 | PASS |  |
