# Decision log

One entry per design decision: what we chose, why, what we rejected, and the
numbers behind it. Calculations themselves live in `CALCULATIONS.md`; this file
is the "why".

| # | Decision | Why | Rejected alternative |
|---|----------|-----|----------------------|
| D1 | Rust workspace (`core`, `llm`, `app`); Python only in `scripts/download.py` | One static binary, no runtime deps on the demo laptop; type system catches unit bugs in the dose gate | Python service: faster to write, but slower and harder to ship as one file |
| D2 | `core` has no network or async code | Every routing, dose and confidence rule is pure and unit-testable offline | Mixing HTTP into routing logic: untestable without keys |
| D3 | Fixed DAG templates per complexity class, chosen by rules | Deterministic, auditable, zero planning cost; the problem asks for graph generation, which a template choice satisfies | LLM-planned graphs: extra call per query, non-deterministic, hard to evaluate |
| D4 | Two tiers: T1 `openai/gpt-oss-20b`, T3 `openai/gpt-oss-120b` on Groq | Both on Groq free tier (30 RPM, 1K req/day, 200K TPD each), so the full eval costs Rs 0 | T2 Qwen preview at $0.80/$4.00 per 1M: 10x the price for a middle tier the data did not need |
| D5 | Escalation ladder sorted by `price_in + price_out` | Always try the cheapest tier that has not failed yet; ordering is derived, not hand-written | Hand-ordered list: breaks silently when prices change |
| D6 | Dose gate is rule-based (table lookup + unit normalisation), never an LLM | A wrong pesticide dose harms a farmer; the safety check must be deterministic and explainable | Asking a model "is this dose safe?": it can be confidently wrong |
| D7 | Gate verdict `Unknown` when no row matches | Saying "safe" without evidence is the failure mode we are fixing (see FAILURES.md) | Defaulting to Safe |
| D8 | Unit normalisation: per-litre x water L/ha; per-acre x 2.471 | Labels give dose per litre of spray or per acre; the table is per hectare | Comparing raw numbers across units |
| D9 | Confidence = vote agreement + evidence support, not model self-report | Self-reported confidence is poorly calibrated; agreement and retrieval support are measurable | Logprob or "rate your confidence" prompts |
| D10 | BM25 retrieval (k1 1.5, b 0.75) | Standard defaults; no embedding model or GPU needed; works on Hindi and English tokens | Dense embeddings: extra model, extra cost, no offline guarantee |
| D11 | Input/output guardrails and abstention are regex/rule based | Self-harm, emergency and banned-pesticide questions must get the same safe answer every time (Tele-MANAS 14416, 112, KCC 1800-180-1551) | LLM moderation call: costs a call and can vary |
| D12 | Evidence check: answer terms must appear in retrieved passages | Cheap deterministic hallucination check that lets the moderate route use 1 T1 call instead of 2 votes | Second model vote on every moderate query |
| D13 | LLM client stack: cache (sha256 key) -> circuit breaker -> rate limiter -> provider router | Cache makes reruns free; breaker (5 failures, 30 s cooldown, half-open probe) stops hammering a down provider; limiter keeps us inside free-tier RPM | Retrying blindly: burns the daily quota |
| D14 | Gemini is optional and only reachable through the router | The code must run with only a Groq key; Gemini limits were not verified | Making Gemini a hard dependency |
| D15 | `MockClient::farmer_demo` for offline runs | Tests and the demo work with no key and no network | Recorded HTTP fixtures only |
| D16 | Eval by policy replay (Always-T1, Always-T3, Cascade, Oracle, Routed) with bootstrap CI and ECE | The problem asks for measurable improvement over a fixed pipeline; replay on cached answers compares all policies on the same data at no extra cost | Separate live runs per policy: 5x the calls |
| D17 | `thiserror` in libraries, `anyhow` in the binary; no `unwrap`/`expect` outside tests | Industry practice (codex-rs style); errors carry context instead of panicking | `unwrap` everywhere |
| D18 | Keys held in `secrecy::SecretString`, read from `.env`, never logged | Security rule in CLAUDE.md | Plain `String` keys |
| D19 | Config in TOML with `deny_unknown_fields` | A typo in a threshold fails loudly at start-up | Silent defaults |
| D20 | Zero spend by default | Ayush's instruction; fallback (Groq Developer plan, about $0.84 for the full eval) needs his approval first | Paid tier from the start |
| D21 | Escalation ladder is T1 → T3 → KCC: a low judge vote re-answers once on T3, a second judge call rechecks it, and a failed recheck abstains to the Kisan Call Centre | Escalation must start cheap and end somewhere safe; an escalated answer nobody checked was the gap. The recheck costs one T1 call and only on the escalation path | Trusting the T3 answer unchecked; a second escalation (unbounded spend) |
| D22 | HighRisk keeps T3 answering and T1 verifying, with the dose gate as the final veto | A pesticide question is where a wrong answer hurts, so the stronger model writes it. The T1 judge is a cheap second opinion, not the safety layer: the deterministic gate decides every dose whatever the judge says | T1 first on HighRisk (a weaker first draft on the riskiest questions); T3 verifying T3 (same model agreeing with itself) |
| D23 | Dose gate is default-deny: only rows citing the label page they were read from can pass; rows written from memory give UNKNOWN | A false SAFE from a placeholder number is worse than UNKNOWN, which withholds the dose and points to KCC | Trusting every row until someone checks it |
| D24 | Final confidence is `min(model, evidence, gate)`; gate UNKNOWN caps at 0.40, UNSAFE gives 0 | No single signal can hide another; a live run had shown 1.00 next to an UNKNOWN gate | Averaging the signals (a high vote would mask a failed gate) |
| D25 | Task runner `justfile` with `check` (fmt, clippy, nextest, audit, deny) and `mutants` (dose*.rs), plus `deny.toml` allowing only the workspace's permissive OSI/Unicode licenses | Single command shared by local devs and CI; `cmd.exe /c` on Windows avoids missing `sh`; `deny.toml` enforces permissive-only dependencies | Separate CI vs local commands or unconfigured `cargo deny` |
| D26 | Versioned `.githooks/` (`commit-msg` and `pre-commit`) activated via `git config core.hooksPath .githooks` | Blocks forbidden commit trailers and staged `.env` secrets automatically at commit time | Relying only on manual discipline |
| D27 | Easy is `Answer(T1) -> Stop` (1 call, no reserve); Moderate is `Retrieve -> Answer(T1) -> EvidenceCheck -> Stop` (escalates to T3 + T1 recheck + KCC only if evidence check fails; zero retrieved passages counts as a failure, never a skip) | Eliminates wasted judge calls on Easy/Moderate so routing beats fixed T1/T3 on cost while preserving deterministic grounding on Moderate | Keeping 1-vote `SelfCheck` on Easy and Moderate |
