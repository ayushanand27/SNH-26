# kisanroute-llm

Async model clients behind one `LlmClient` trait.

- `groq`: OpenAI-compatible Groq chat client (keys in `SecretString`).
- `gemini`: optional Gemini client; nothing requires its key.
- `router`: picks the provider for a model id.
- `limiter`: keeps calls inside free-tier RPM.
- `breaker`: circuit breaker (5 failures, 30 s cooldown, half-open probe).
- `cache`: sha256-keyed response cache so reruns cost nothing.
- `mock`: offline `MockClient` for tests and the demo.

Stack order: cache -> breaker -> limiter -> router. Why: docs/DECISIONS.md (D13, D14).
