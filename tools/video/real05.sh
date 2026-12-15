#!/usr/bin/env bash
# Escena 05 · derivados de la GRABACIÓN REAL (producción, 13 dic 2026) para remotion/public/media/.
# Los originales (cámara y grabación de pantalla del celular) NO están en el repo ni deben estarlo:
# la grabación del celular muestra datos bancarios personales y de un tercero. Aquí sólo salen derivados:
#   05-real-camara.mp4   cámara 8.5–21.2 s (teclea el monto → sale el QR → lo escanea), sin audio.
#   05-real-celular.mp4  pantalla del celular, 30 fps constantes, SIN nada anterior a la tarjeta «Realizar pago»
#                        y sólo con tramos donde el bloque Desde/Para (nombres, cuentas, saldo, banco) no aparece
#                        o va tapado con una caja opaca: tarjeta (monto, negocio, folio) → «Rechazar pago» → «Otro»
#                        → «esta muy caro» → «¿Confirmas el rechazo…?» [caja] → «¡Rechazo exitoso!» [caja].
#                        Se saltan el desplazamiento con Desde/Para a la vista y la espera atenuada.
# Uso:  ./real05.sh "C:/ruta/Video Demo.mp4" "C:/ruta/Demo Pantalla telefono.mp4"
# Después de regenerar: revisar TODOS los cuadros (p. ej. `-vf tile=10x2`) antes de publicar.
set -euo pipefail
cd "$(dirname "$0")"
CAM="$1"; TEL="$2"
export MSYS_NO_PATHCONV=1
abs() { (cd "$(dirname "$1")" && echo "$(pwd -W 2>/dev/null || pwd)/$(basename "$1")"); }
SAL="$(cd remotion/public/media && (pwd -W 2>/dev/null || pwd))"
FF=(docker run --rm -v "$(abs "$CAM"):/in/cam.mp4:ro" -v "$(abs "$TEL"):/in/tel.mp4:ro" -v "$SAL:/out" mistique-video-ffmpeg:2 -y -v error)
COD=(-an -r 30 -c:v libx264 -preset slow -g 12 -keyint_min 12 -bf 0 -pix_fmt yuv420p -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv -movflags +faststart -map_metadata -1)
caja() { echo "drawbox=x=0:y=$1:w=392:h=$2:color=0x101629:t=fill,drawbox=x=0:y=$1:w=392:h=$2:color=0x4D7CFF:t=3,drawtext=text='Datos personales ocultos':fontsize=20:fontcolor=0xA9BDFF:x=(w-text_w)/2:y=$1+($2-text_h)/2"; }

"${FF[@]}" -ss 8.5 -t 12.7 -i /in/cam.mp4 "${COD[@]}" -crf 15 /out/05-real-camara.mp4

# Tiempos en segundos del original del celular (se pasa primero a 30 fps constantes).
"${FF[@]}" -i /in/tel.mp4 -filter_complex "\
[0:v]fps=30,split=5[v1][v2][v3][v4][v5];\
[v1]trim=18.87:20.93,setpts=PTS-STARTPTS[a];\
[v2]trim=24.0:25.1,setpts=PTS-STARTPTS[b];\
[v3]trim=31.3:34.63,setpts=PTS-STARTPTS[c];\
[v4]trim=34.87:35.5,setpts=PTS-STARTPTS,$(caja 316 194)[d];\
[v5]trim=39.77:41.2,setpts=PTS-STARTPTS,$(caja 332 192)[e];\
[a][b][c][d][e]concat=n=5:v=1[o]" -map "[o]" "${COD[@]}" -crf 14 /out/05-real-celular.mp4
echo "✓ $SAL/05-real-camara.mp4 y 05-real-celular.mp4"
