#!/usr/bin/env bash
# Compila Mistique de escritorio para Windows x64, Linux x64 y Linux ARM64 dentro de Docker
# (no requiere Rust en el host) y deja los binarios en dist/ con SHA256SUMS.
#   tools/escritorio/construir.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
DOCKER_BUILDKIT=1 docker build -f tools/escritorio/Dockerfile --target dist --output type=local,dest=dist .
chmod +x dist/mistique-linux-* 2>/dev/null || true
echo
ls -l dist
echo
cat dist/SHA256SUMS
