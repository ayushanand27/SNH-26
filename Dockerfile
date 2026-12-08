# KisanRoute container: `serve` on 0.0.0.0:8080 with the shipped policy.
# Keys come from the environment (VELONA_API_KEY for the three text tiers;
# GROQ_API_KEY for photos and voice; DEEPSEEK_API_KEY only for the optional calibrated policy). Never bake .env into the image: .dockerignore excludes it.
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
# Commit shown by /health and the page footer: --build-arg GIT_SHA=$(git rev-parse --short HEAD)
ARG GIT_SHA=dev
ENV KISANROUTE_COMMIT=$GIT_SHA
RUN cargo build --release --locked -p kisanroute

FROM debian:bookworm-slim
# Pull in Debian security fixes released after the pinned base image was built
# (Trivy fails the build on fixable HIGH findings such as libpam, zlib, zstd).
RUN apt-get update \
    && apt-get -y --no-install-recommends upgrade \
    && rm -rf /var/lib/apt/lists/*
ARG TRUST_PROXY=false
# CA roots for HTTPS to the model APIs, copied from the build stage.
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
RUN useradd --system --uid 10001 --home-dir /app kisan
WORKDIR /app
COPY --from=build /src/target/release/kisanroute /app/kisanroute
COPY config.live.toml /app/config.toml
RUN if [ "$TRUST_PROXY" = "true" ]; then \
    count="$(grep -Fxc 'trust_proxy = false' /app/config.toml || true)"; \
    if [ "$count" -ne 1 ]; then \
        echo "Expected exactly one 'trust_proxy = false' line in /app/config.toml; found $count" >&2; \
        exit 1; \
    fi; \
    sed -i 's/^trust_proxy = false$/trust_proxy = true/' /app/config.toml; \
fi
COPY data/*.csv data/*.json /app/data/
# results/ holds calls.jsonl (live mode); it must be writable by the app user.
RUN mkdir -p /app/results /app/cache && chown -R kisan /app/results /app/cache
USER kisan
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s CMD ["/app/kisanroute", "healthcheck", "--port", "8080"]
ENTRYPOINT ["/app/kisanroute"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8080"]
