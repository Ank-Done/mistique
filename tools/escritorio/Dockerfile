# syntax=docker/dockerfile:1.7
# Mistique de escritorio: un solo ejecutable (plantillas y estáticos incrustados, `--features embebido`)
# para Windows x64 (.exe), Linux x64 y Linux ARM64 (Raspberry Pi, Android con Termux), ambos estáticos (musl).
#
#   tools/escritorio/construir.sh          → dist/ con los tres binarios y SHA256SUMS
#
# Windows: mingw-w64 (enlazador + windres para ícono y versión). Linux musl: cargo-zigbuild (zig como cc/ld).
# Las mismas etapas están copiadas en el Dockerfile principal (la imagen de producción sirve los
# binarios en /descargas); si cambias algo aquí, cámbialo allá también.

FROM rust:1-bookworm AS escritorio-base
RUN apt-get update && apt-get install -y --no-install-recommends mingw-w64 python3-pip librsvg2-bin imagemagick \
 && rm -rf /var/lib/apt/lists/* \
 && pip3 install --no-cache-dir --break-system-packages "ziglang>=0.13,<0.14" "cargo-zigbuild>=0.19" \
 && rustup target add x86_64-pc-windows-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-musl

FROM escritorio-base AS escritorio
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# Ícono del .exe a partir del logotipo (favicon.svg).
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
    cd /out && sha256sum mistique-* > SHA256SUMS && ls -l

FROM scratch AS dist
COPY --from=escritorio /out/ /
