# Security

Audit of 3 Dec 2026 on `origin/main` `2daf5ee`, updated 6 Dec 2026 for the deployed build (rows marked *(6 Dec)* changed). Scope: secrets, HTTP server, web page, LLM output safety, supply chain.

## Mitigations in place (verified in code)

| Area | Mitigation | Where |
|---|---|---|
| Secrets | Keys held as `SecretString`, redacted in `Debug`; `.env` git-ignored; only `.env.example` tracked; CI needs no secrets | `crates/core/src/config.rs`, `crates/llm/src/groq.rs` test `gsk_supersecret` redaction, `.gitignore`, `.github/workflows/ci.yml` |
| Secrets in history | `git log --all -p` scanned for Groq/OpenAI/Google/HF key shapes and DB URLs with passwords: only the test fixture `gsk_supersecret` found | audit 3 Dec 2026 |
| Server exposure | binds `127.0.0.1` by default; the container binds `0.0.0.0:8080` behind Azure ingress, with a per-client rate limit, request body caps, at most 4 asks in flight, an optional bearer token (`KISANROUTE_API_TOKEN`) and a daily rupee cap (`max_inr_per_day`) *(6 Dec)* | `crates/app/src/server.rs`, `config.live.toml`, `Dockerfile` |
| Input validation | question 1–1000 chars, else 400; bad JSON → 4xx | `server.rs`; `ps_offline::serve_api_end_to_end` |
| XSS on page | every trace string goes through `esc()`; answer set with `textContent` | `crates/app/src/page.html` |
| Harmful output | dose gate fails closed (UNKNOWN / UNSAFE remove the dose and hand off to KCC 1800-180-1551); banned chemicals; output guard; budget cap | `dose.rs`, `guard.rs`, `budget.rs`; `ps_coverage` |
| Cost abuse | hard per-question rupee cap before every call (₹0.50 in `config.toml`, ₹4.00 in `config.live.toml`; see `docs/EXPERIMENT_V5.md` for why) *(6 Dec)*; rate limiter and circuit breaker in the client | `budget.rs`, `crates/llm/src/limiter.rs`, `breaker.rs` |
| Supply chain | `cargo audit`, `cargo deny` in `just check` / CI | `justfile`, `deny.toml` |
| Prompt injection | input guard refuses off-topic / injection patterns; model output still passes the dose gate, so injected dose text cannot reach the farmer unchecked | `guard.rs`; `ps_offline::off_topic_or_injection_input_makes_no_dose_claim` |

## Unresolved risks

1. **Public demo spend.** The demo is open (no token) with a per-question cap, a per-client rate limit and a daily rupee cap. Anyone can use the whole daily cap; the service then answers 503 until the next UTC day. *(6 Dec)*
2. **No authentication** on the open demo; turn on `KISANROUTE_API_TOKEN` to gate it. *(6 Dec)*
3. **Dose table provenance**: 40 of 44 rows are `checked=yes` after one person (the owner) compared them with the MUP PDF; 4 are `checked=no` (`docs/DOSE_EVIDENCE.md`). There is no independent second reviewer. *(6 Dec)* The gate fails closed on unverified rows, but a wrong *verified* row would pass. Needs the human check in `docs/VERIFY_DOSE_ROWS.md`.
4. **NaN config values** pass validation (ignored test `config_nan_values_are_invalid`): every cost becomes NaN, and how the budget check behaves on NaN is untested. Config is local and trusted, so low risk, but fix it.
5. **Third-party LLM data flow**: farmer questions go to the Velona gateway (and on to DeepSeek, Google and Moonshot) and, for photo and voice, to Groq. *(6 Dec)* Disclose this; do not send personal data.
6. **`.env` handling**: a malformed line (e.g. hyphenated name) breaks parsing. Never print `.env` in logs or chat.

## Reporting

Solo project. Report issues privately to the repository owner via GitHub.
