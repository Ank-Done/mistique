#!/usr/bin/env bash
# Compila/prueba Mistique en Docker (no requiere Rust en el host).
#   ./dev.sh cargo build      ./dev.sh cargo test      ./dev.sh cargo clippy
set -euo pipefail
cd "$(dirname "$0")"
MSYS_NO_PATHCONV=1 docker run --rm \
  -v "$(pwd -W 2>/dev/null || pwd):/src" \
  -v mistique_cargo:/usr/local/cargo/registry \
  -v mistique_target:/target \
  -e CARGO_TARGET_DIR=/target -e CARGO_TERM_COLOR=never \
  -w /src rust:1-bookworm "$@"
