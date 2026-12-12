# syntax=docker/dockerfile:1.7
# Mistique · imagen de producción (Rust → binario único + plantillas/estáticos).
#   docker compose up -d --build
# Incluye los binarios de escritorio (Windows/Linux x64/Linux ARM64) en /app/descargas → página /descargas.
# Despliegue rápido sin compilarlos:  docker build --build-arg ESCRITORIO=0 ...
ARG ESCRITORIO=1

FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,id=mistique-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=mistique-target,target=/src/target \
    cargo build --release --locked --bin mistique \
 && cp target/release/mistique /mistique

# ── Binarios de escritorio (mismas etapas que tools/escritorio/Dockerfile; mantenerlas iguales) ──
FROM rust:1-bookworm AS escritorio-base
RUN apt-get update && apt-get install -y --no-install-recommends mingw-w64 python3-pip librsvg2-bin imagemagick \
 && rm -rf /var/lib/apt/lists/* \
 && pip3 install --no-cache-dir --break-system-packages "ziglang>=0.13,<0.14" "cargo-zigbuild>=0.19" \
 && rustup target add x86_64-pc-windows-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-musl

FROM escritorio-base AS escritorio
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN for s in 16 24 32 48 64 128 256; do rsvg-convert -w $s -h $s crates/mistique/static/favicon.svg -o /tmp/ico-$s.png; done \
 && convert /tmp/ico-*.png /tmp/mistique.ico
ENV MISTIQUE_ICONO=/tmp/mistique.ico CARGO_TERM_COLOR=never
RUN --mount=type=cache,id=mistique-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=mistique-escritorio-target,target=/src/target \
    set -eux; mkdir -p /out; \
    cargo build --release --locked -p mistique --features embebido --target x86_64-pc-windows-gnu; \
    cp target/x86_64-pc-windows-gnu/release/mistique.exe /out/mistique-windows-x64.exe; \
    cargo zigbuild --release --locked -p mistique --features embebido --target x86_64-unknown-linux-musl; \
    cp target/x86_64-unknown-linux-musl/release/mistique /out/mistique-linux-x64; \
    cargo zigbuild --release --locked -p mistique --features embebido --target aarch64-unknown-linux-musl; \
    cp target/aarch64-unknown-linux-musl/release/mistique /out/mistique-linux-arm64; \
    cd /out && sha256sum mistique-* > SHA256SUMS

FROM escritorio AS descargas-1
FROM debian:bookworm-slim AS descargas-0
RUN mkdir -p /out
FROM descargas-${ESCRITORIO} AS descargas

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /app --no-create-home mistique \
 && mkdir -p /app/data && chown 10001:10001 /app/data
WORKDIR /app
COPY --from=build /mistique /app/mistique
COPY crates/mistique/templates /app/templates
COPY crates/mistique/static /app/static
COPY --from=descargas /out/ /app/descargas/
ENV DATA_DIR=/app/data ASSETS_DIR=/app PORT=8080 TZ=America/Mexico_City RUST_LOG=info,sqlx=warn
USER 10001:10001
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/app/mistique", "salud"]
CMD ["/app/mistique"]
