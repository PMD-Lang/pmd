# Pmd 1.0.24 — multi-stage build: compile with Rust, ship only the binary.
#   docker build -t pmd:1.0.24 .
#   docker run --rm -p 8080:8080 pmd:1.0.24
# Then open http://localhost:8080/ (health: /health, metrics: /metrics).

# ---- build stage -----------------------------------------------------------
FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY . .
# Pmd has no external crate dependencies; a plain release build is enough.
RUN cargo build --release --locked \
 && strip target/release/pmd

# ---- runtime stage ---------------------------------------------------------
FROM debian:bookworm-slim AS runtime

LABEL org.opencontainers.image.title="Pmd" \
      org.opencontainers.image.version="1.0.24" \
      org.opencontainers.image.description="Pmd (.pd) — a binary programming language for AI agents" \
      org.opencontainers.image.url="https://pmdlang.com" \
      org.opencontainers.image.source="https://github.com/PMD-Lang/pmd" \
      org.opencontainers.image.licenses="MIT"

# curl is only needed for the HEALTHCHECK below.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && groupadd --system pmd \
 && useradd --system --gid pmd --home-dir /app --shell /usr/sbin/nologin pmd \
 && mkdir -p /app/public \
 && printf '%s\n' '<!doctype html><title>Pmd</title><h1>Pmd 1.0.24</h1><p>Served by <code>pmd serve</code>. See <a href="/health">/health</a> and <a href="/metrics">/metrics</a>.</p>' > /app/public/index.html \
 && chown -R pmd:pmd /app

COPY --from=build /src/target/release/pmd /usr/local/bin/pmd

WORKDIR /app
USER pmd
EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8080/health || exit 1

# Serves /app (static files from public/ if present) plus the built-in
# /health and /metrics endpoints. Mount your own project over /app to serve it:
#   docker run --rm -p 8080:8080 -v "$PWD:/app:ro" pmd:1.0.24
CMD ["pmd", "serve", "--host", "0.0.0.0", "--port", "8080"]
