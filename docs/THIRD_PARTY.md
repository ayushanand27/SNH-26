# Third-party tech disclosure

Every outside model, dataset and paper this project uses. Moved from the root README on 7 Dec 2026.

## Third-party tech disclosure

Everything below is used by this project and is not ours. "Off" means it runs only when its key or flag is set.

| Item | Use | Licence / terms |
|------|-----|-----------------|
| Velona gateway (velona.in) serving `deepseek/deepseek-v4.1-flash` (T1), `google/gemini-3.8-flash` (T2) and `moonshotai/kimi-k3.1-pro` (T3) | Every live answer and verifier call in the deployed build (`config.live.toml`) | Provider terms |
| Groq API serving `openai/gpt-oss-20b` and `openai/gpt-oss-120b` | Frozen reference ladder: offline tests and the v1 to v4 replays | Open-weight models (Apache-2.0); served under Groq's terms |
| Groq Whisper (`whisper-large-v3-turbo`) | Voice notes: `ask --audio`, `POST /api/ask-audio` (off without `GROQ_API_KEY`; not tested live) | Groq's terms |
| Groq `qwen/qwen3.8-27b` (image input) | Reads a leaf photo into words for `ask --image` and `/api/ask-image` with the same `GROQ_API_KEY` as the tiers (not yet tested live) | Groq / Alibaba terms |
| DeepSeek (`deepseek/deepseek-v4.1-flash`) via the Velona gateway (velona.in) | Second opinion `DS` for the cross-family policies (tiebreak, calibrated), recorded in the test_v2 replay; the default router never calls it. `deepseek-v4-pro` is an optional, commented-out T3 setting | Provider terms |
| BhashaBench-Krishi (`bharatgenai/BhashaBench-Krishi`, BharatGen; paper arXiv 2510.25409) | Headline MCQ benchmark | CC BY 4.0, gated on Hugging Face |
| Kisan Call Centre Q&A (`mr-oogway/kccdata`) | Retrieval corpus, safety slice, demo questions | See the dataset card; KCC data originates from the Government of India |
| Hugging Face (Hub and `HF_TOKEN`) | Hosts and gates both datasets; used by the download script only | Hugging Face terms |
| CIB&RC "Major Uses of Pesticides (Insecticides)" as on 30.09.2026 (ppqs.gov.in PDF), and PPQS bio-insecticides list as on 31.03.2024 | Dose table | Government publications, "for guidance, not legal purposes" |
| Kisan Call Centre helpline 1800-180-1551 | Hand-off for blocked doses | Government of India service |
| RouteLLM (Apache-2.0), FrugalGPT, AutoMix | Ideas only, no code copied: judge a router against fixed strong and weak baselines (RouteLLM); cheap-to-strong cascade with a stop rule (FrugalGPT); self-verification before escalating (AutoMix) | Papers; see [NOTICE](../NOTICE) |

Design references: RouteLLM, FrugalGPT, AutoMix, Hybrid LLM, RouterBench, RouterEval, HybridFlow, Conformal Cascade, NeMo Guardrails; engineering practice from openai/codex (`codex-rs`) and TensorZero. Sources with links are in [LIMITATIONS.md](LIMITATIONS.md) and `docs/notes/research.md`.

Related work. The routing ideas here are not ours: model cascades with a stop rule and a learned or scored threshold (FrugalGPT, Chen et al. 2023), self-verification before escalating (AutoMix, Madaan et al. 2023), and routers judged against fixed strong/weak baselines on cost vs quality (RouteLLM, Ong et al. 2024). Our tuner is a small instance of that cascade-threshold idea, and like many routers in those papers' baselines it did not beat the strong fixed model on our test split. Confidence calibration uses Platt scaling (Platt 1999).

Ideas used, no code copied: the cheap-to-strong cascade with a stop rule (FrugalGPT, Chen et al. 2023), self-verification before escalating (AutoMix, Madaan et al. 2023), answer agreement between a small and a large model as the confidence signal (Yue et al. 2023, "LLM cascades with mixture of thoughts"), and router evaluation as cost vs quality against fixed baselines (RouteLLM, Ong et al. 2024, Apache-2.0). See [NOTICE](../NOTICE).

Code licence: MIT (see `Cargo.toml`).
