# syntax=docker/dockerfile:1.7
# Mistique · imagen de producción (Rust → binario único + plantillas/estáticos).
#   docker compose up -d --build
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,id=mistique-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=mistique-target,target=/src/target \
    cargo build --release --locked --bin mistique \
 && cp target/release/mistique /mistique

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /app --no-create-home mistique \
 && mkdir -p /app/data && chown 10001:10001 /app/data
WORKDIR /app
COPY --from=build /mistique /app/mistique
COPY crates/mistique/templates /app/templates
COPY crates/mistique/static /app/static
ENV DATA_DIR=/app/data ASSETS_DIR=/app PORT=8080 TZ=America/Mexico_City RUST_LOG=info,sqlx=warn
USER 10001:10001
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/app/mistique", "salud"]
CMD ["/app/mistique"]
