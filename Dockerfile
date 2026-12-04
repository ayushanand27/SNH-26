# KisanRoute container: `serve` on 0.0.0.0:8080 with the shipped policy.
# Keys come from the environment (GROQ_API_KEY; DEEPSEEK_API_KEY for the
# calibrated policy; GEMINI_API_KEY for photos). Never bake .env into the image: .dockerignore excludes it.
# Set KISANROUTE_API_TOKEN whenever the port is reachable from outside.

FROM rust:1.97-bookworm AS chef
RUN cargo install cargo-chef --locked
WORKDIR /src

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS build
COPY --from=planner /src/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked -p kisanroute

FROM debian:bookworm-slim
# CA roots for HTTPS to the model APIs, taken from the build stage so the
# runtime stage needs no package download.
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
RUN useradd --system --uid 10001 --home-dir /app kisan
WORKDIR /app
COPY --from=build /src/target/release/kisanroute /app/kisanroute
COPY config.toml /app/config.toml
COPY data/*.csv data/*.json /app/data/
# results/ holds calls.jsonl (live mode); it must be writable by the app user.
RUN mkdir -p /app/results /app/cache && chown -R kisan /app/results /app/cache
USER kisan
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s CMD ["/bin/bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8080"]
ENTRYPOINT ["/app/kisanroute"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8080"]
