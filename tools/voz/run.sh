#!/usr/bin/env bash
# Narrador de Mistique — comandos exactos (Git Bash en Windows o cualquier bash). Todo corre en
# Docker y en CPU. Lee las grabaciones de ../../data/voz (o VOZ_DIR) y escribe en ./salida.
#
#   ./run.sh construir              imagen de análisis (~0.7 GB)
#   ./run.sh analizar [small|medium] transcribe y mide tu estilo → salida/estilo.{json,md}
#   ./run.sh guion [--sin-llm] [...] reescribe guion_base.md a tu estilo → salida/guion.md (Ollama del host)
#   ./run.sh referencias            elige los mejores tramos de tu voz → salida/referencias/
#   ./run.sh construir-xtts         imagen con XTTS-v2 en CPU (~3 GB en total)
#   ./run.sh clonar --acepto-cpml [...]  narración con tu voz → salida/narracion.wav + escenas/
#   ./run.sh construir-vc           imagen «vc»: Piper es_MX + OpenVoice V2 / kNN-VC (≈ +0.3 GB sobre xtts)
#   ./run.sh convertir [...]        narración con ACENTO MEXICANO y tu timbre (convertir_voz.py) → mismas salidas
#   ./run.sh elevenlabs [...]       alternativa en la nube (requiere ELEVENLABS_API_KEY)
#   ./run.sh traer                  copia data/voz desde el contenedor de la app (opcional: si no hay
#                                   ../../data/voz se monta directo el volumen de la app, sólo lectura)
#   ./run.sh espacio | limpiar      cuánto disco usa / borrar imágenes, modelos y caché de build
#
# Variables: VOZ_DIR, VOZ_VOLUMEN, SALIDA, MODELOS (volumen o ruta en otro disco), OLLAMA_URL, CONTENEDOR.
set -euo pipefail
cd "$(dirname "$0")"

IMAGEN=mistique-voz
VOZ_DIR="${VOZ_DIR:-../../data/voz}"                # grabaciones locales (app corriendo con cargo run)
VOZ_VOLUMEN="${VOZ_VOLUMEN:-mistique_mistique_data}" # o el volumen de la app en Docker (docker-compose.yml)
SALIDA="${SALIDA:-./salida}"
MODELOS="${MODELOS:-mistique_voz_modelos}"          # p. ej. MODELOS=D:/modelos-voz para no usar C:
OLLAMA_URL="${OLLAMA_URL:-http://host.docker.internal:11434}"
export MSYS_NO_PATHCONV=1                            # que Git Bash no reescriba /app, /voz...

abs() { (cd "$1" && (pwd -W 2>/dev/null || pwd)); }
hay_imagen() { docker image inspect "$IMAGEN:$1" >/dev/null 2>&1 || { echo "Falta la imagen $IMAGEN:$1. Corre: ./run.sh construir$([ "$1" != analisis ] && echo "-$1")"; exit 1; }; }

correr() {  # correr <etapa> <script.py> [args...]
  local etapa=$1; shift
  hay_imagen "$etapa"
  local voz
  if [ -d "$VOZ_DIR" ]; then
    voz=(-v "$(abs "$VOZ_DIR"):/datos/voz:ro")
  elif docker volume inspect "$VOZ_VOLUMEN" >/dev/null 2>&1; then
    voz=(-v "$VOZ_VOLUMEN:/datos:ro")   # sólo lectura: los scripts nunca tocan tus grabaciones
  else
    echo "No encuentro grabaciones: ni $VOZ_DIR ni el volumen $VOZ_VOLUMEN. Graba en /voz o usa VOZ_DIR=..."; exit 1
  fi
  mkdir -p "$SALIDA"
  local tty=(); if [ -t 1 ]; then tty=(-t); fi
  # Docker Desktop (Windows/macOS) ya resuelve host.docker.internal hacia el host; en Linux hay que pedirlo.
  local host=(); case "$(uname -s)" in Linux*) host=(--add-host=host.docker.internal:host-gateway) ;; esac
  docker run --rm "${tty[@]+"${tty[@]}"}" \
    -v "$(abs .):/app" "${voz[@]}" -v "$(abs "$SALIDA"):/salida" -v "$MODELOS:/modelos" \
    "${host[@]+"${host[@]}"}" \
    -e OMP_NUM_THREADS="$(nproc 2>/dev/null || echo 4)" -e COQUI_TOS_AGREED="${COQUI_TOS_AGREED:-}" \
    -e ELEVENLABS_API_KEY="${ELEVENLABS_API_KEY:-}" \
    "$IMAGEN:$etapa" python "$@"
}

cmd="${1:-ayuda}"; shift || true
case "$cmd" in
  construir)       docker build --target analisis -t "$IMAGEN:analisis" . ;;
  construir-xtts)  docker build --target xtts -t "$IMAGEN:xtts" . ;;
  construir-vc)    docker build --target vc -t "$IMAGEN:vc" . ;;
  analizar)        correr analisis analizar_estilo.py --voz /datos/voz --salida /salida --modelo "${1:-small}" "${@:2}" ;;
  guion)           correr analisis escribir_guion.py --estilo /salida/estilo.json --base /app/guion_base.md \
                     --salida /salida/guion.md --ollama "$OLLAMA_URL" "$@" ;;
  referencias)     correr analisis clonar_voz.py --voz /datos/voz --salida /salida --solo-referencias "$@" ;;
  clonar)
    args=()
    for a in "$@"; do if [ "$a" = "--acepto-cpml" ]; then COQUI_TOS_AGREED=1; else args+=("$a"); fi; done
    if [ "${COQUI_TOS_AGREED:-}" != "1" ]; then
      echo "XTTS-v2 usa la Coqui Public Model License: sólo uso NO comercial (https://coqui.ai/cpml)."
      echo "Si la aceptas: ./run.sh clonar --acepto-cpml"; exit 1
    fi
    export COQUI_TOS_AGREED
    correr xtts clonar_voz.py --voz /datos/voz --salida /salida "${args[@]+"${args[@]}"}" ;;
  convertir)       correr vc convertir_voz.py --voz /datos/voz --salida /salida "$@" ;;
  elevenlabs)      correr analisis nube_elevenlabs.py --salida /salida "$@" ;;
  verificar)       correr analisis verificar_narracion.py --salida /salida "$@" ;;
  traer)
    c="${CONTENEDOR:-mistique}"; d="${DATA_EN_CONTENEDOR:-/app/data}"
    mkdir -p "$(dirname "$VOZ_DIR")"
    docker cp "$c:$d/voz" "$(dirname "$VOZ_DIR")/" && echo "✓ $c:$d/voz → $VOZ_DIR" ;;
  espacio)
    docker image ls "$IMAGEN" --format '{{.Repository}}:{{.Tag}}  {{.Size}}'
    docker system df -v 2>/dev/null | grep -E "VOLUME NAME|$MODELOS" || true
    docker system df ;;
  limpiar)
    docker image rm "$IMAGEN:xtts" "$IMAGEN:analisis" 2>/dev/null || true
    docker volume rm "$MODELOS" 2>/dev/null || true
    docker builder prune -f
    echo "✓ Imágenes, modelos y caché de build borrados (tus grabaciones y ./salida siguen ahí)." ;;
  todo)  # todo menos la síntesis, que exige aceptar la licencia de XTTS a mano
    "$0" construir && "$0" analizar "${1:-small}" && "$0" guion && "$0" referencias && "$0" construir-xtts
    echo "Revisa salida/estilo.md y salida/guion.md; luego: ./run.sh clonar --acepto-cpml" ;;
  *) sed -n '2,18p' "$0" ;;
esac
