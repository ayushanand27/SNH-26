# Third-party tech disclosure

Every outside model, dataset and paper this project uses. Moved from the root README on 7 Dec 2026.

## Third-party tech disclosure

Everything below is used by this project and is not ours. "Off" means it runs only when its key or flag is set.

| Item | Use | Licence / terms |
|------|-----|-----------------|
| Velona gateway (velona.in) serving `google/gemini-3.8-flash` (answers) and `deepseek/deepseek-v4.1-flash` (verifier) | Every live answer and verifier call in the deployed build (`config.live.toml`) | Provider terms; per-token billing |
| Velona serving `moonshotai/kimi-k3.1-pro` | Configured in `config.live.toml` but not on any live route since 7 Dec; used in the frozen test_v5 experiments | Provider terms |
| Groq Whisper (`whisper-large-v3-turbo`) | Voice notes: `ask --audio`, `POST /api/ask-audio`. Run live once (`results/live_voice.json`) | Groq's terms |
| Groq `qwen/qwen3.8-27b` (image input) | Earlier photo reader; rate-limited on the free tier, replaced in `config.live.toml` by Gemini 3.8 Flash through Velona ([MEDIA_EVAL.md](MEDIA_EVAL.md)). Plant photos used for the evaluation: PlantDoc (CC BY 4.0 as stated by the dataset repository) and Wikimedia, listed in `data/eval/media_photos.jsonl` | Groq / Alibaba terms |
| Groq API serving `openai/gpt-oss-20b` and `openai/gpt-oss-120b` | Frozen reference config `config.toml`: offline tests and the v1 to v4 replays only | Open-weight models (Apache-2.0); served under Groq's terms |
| Ollama (local server) | Optional fallback when a provider call fails, or with `--ollama` | MIT |
| BhashaBench-Krishi (`bharatgenai/BhashaBench-Krishi`, BharatGen; paper arXiv 2510.25409) | MCQ questions in every frozen split, and the experiments | CC BY 4.0 (stated on its Hugging Face page, retrieved 7 Dec 2026). The repository is gated: access needs accepting conditions. The page says to cite the benchmark and states no further terms on redistribution or on reproducing question text |
| Kisan Call Centre Q&A (`mr-oogway/kccdata` on Hugging Face) | Retrieval corpus for local runs and experiments (first 20,000 cleaned rows, **not committed**); 99 test_v1 rows and 49 dev_v1 rows **are committed** in `data/splits/` | The mirror declares no licence and no source; the data originates from the Government of India (data.gov.in). Open question, see below |
| Hugging Face (Hub and `HF_TOKEN`) | Hosts and gates both datasets; used by the download script only | Hugging Face terms |
| CIB&RC "Major Uses of Pesticides (Insecticides)" as on 30.09.2026 (ppqs.gov.in PDF), and PPQS bio-insecticides list as on 31.03.2024 | Dose table | Government publications, "for guidance, not legal purposes" |
| Kisan Call Centre helpline 1800-180-1551 | Hand-off for blocked doses | Government of India service |
| Azure Container Apps and Azure Container Registry | Hosts the public demo | Microsoft terms |
| RouteLLM (Apache-2.0), FrugalGPT, AutoMix, Hybrid LLM, HybridFlow | Ideas only, no code copied | Papers; see [NOTICE](../NOTICE) |

**AI tools used in development.** AI coding assistants (Anthropic Claude) were used to help write code, tests and documentation; the author reviews and can explain every part of the implementation.

**KCC rows committed in `data/splits/`.** `test_v1.jsonl` (99 rows) and `dev_v1.jsonl` (49 rows) hold Kisan Call Centre question and answer text taken from a mirror that states no licence. The rows are used by the v1 experiments and by tests. They are kept and disclosed as coming from an unlicensed mirror of Government of India data; no current result depends on them ([LIMITATIONS.md](LIMITATIONS.md#data-and-service)).

Design references: RouteLLM, FrugalGPT, AutoMix, Hybrid LLM, RouterBench, RouterEval, HybridFlow, Conformal Cascade, NeMo Guardrails; engineering practice from openai/codex (`codex-rs`) and TensorZero. Sources with links are in [LIMITATIONS.md](LIMITATIONS.md) and `docs/notes/research.md`.

Related work. The routing ideas here are not ours: model cascades with a stop rule and a learned or scored threshold (FrugalGPT, Chen et al. 2023), self-verification before escalating (AutoMix, Madaan et al. 2023), and routers judged against fixed strong/weak baselines on cost vs quality (RouteLLM, Ong et al. 2024). Our tuner is a small instance of that cascade-threshold idea, and like many routers in those papers' baselines it did not beat the strong fixed model on our test split. Confidence calibration uses Platt scaling (Platt 1999).

Ideas used, no code copied: the cheap-to-strong cascade with a stop rule (FrugalGPT, Chen et al. 2023), self-verification before escalating (AutoMix, Madaan et al. 2023), answer agreement between a small and a large model as the confidence signal (Yue et al. 2023, "LLM cascades with mixture of thoughts"), and router evaluation as cost vs quality against fixed baselines (RouteLLM, Ong et al. 2024, Apache-2.0). See [NOTICE](../NOTICE).

Code licence: MIT (see `Cargo.toml`).
