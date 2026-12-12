# Narrador de Mistique: tu voz y tu estilo para el video demo

Este flujo toma tus grabaciones del **Estudio de voz** (`/voz`, sólo admin) y produce:

1. **`estilo.md` / `estilo.json`**: cómo hablas. Palabras por minuto, pausas, muletillas («o sea», «¿no?», «pues», «la neta»…), largo de tus oraciones, frases favoritas y entonación.
2. **`guion.md`**: el guion del video (2:45) reescrito para que suene a ti.
3. **`narracion.wav`** + un WAV por escena: el guion narrado con **tu voz clonada** (Coqui XTTS-v2, en CPU).

Todo corre **en Docker y en CPU** (la Radeon RX 6600 no tiene CUDA). Los modelos se descargan a un volumen de Docker, nunca a la imagen ni al repo.

> **Privacidad.** Es tu voz y tú decides. Las grabaciones viven en `data/voz/` (o en el volumen `mistique_mistique_data` del servidor), los resultados en `tools/voz/salida/`, y ninguno va a git (`.gitignore`). Los scripts montan tus grabaciones **sólo lectura**. Nada sale de tu máquina, salvo que elijas la ruta opcional de ElevenLabs.

---

## Paso 1 · Grabar (30–45 min sentado, ~10 min de audio)

1. Levanta la app y entra como **admin**: `http://localhost:8090/entrar` (usuario `admin`, clave `ADMIN_CLAVE` del `.env`). El micrófono sólo funciona en `https://` o en `localhost`.
2. Ve a **Estudio de voz** (`/voz`) → **Activar micrófono** → elige tu micrófono.
3. Ajusta el volumen del micrófono en Windows para que, hablando normal, el medidor llegue a la zona amarilla (−12 a −6 dB) y **nunca** se encienda **SATURA**.
4. Por cada frase: **Espacio** (cuenta 3-2-1) → habla → **Espacio** para detener. Se guarda sola (WAV 48 kHz mono 16 bits, sin cancelación de eco, supresión de ruido ni ganancia automática). **→** siguiente, **←** anterior, **P** escuchar, **Supr** borrar, **Esc** cancelar. Si regrabas, la nueva toma reemplaza a la anterior.
5. Las cuatro sesiones:
   | Sesión | Frases | Para qué |
   |---|---|---|
   | 1 · Lectura fonética | 23 (la última es una lectura de ~30 s) | Todos los sonidos del español de México: rr, ll/y, ñ, x (México/taxi/Xochimilco), tl, grupos con s, diptongos, preguntas y exclamaciones. Base de la clonación. |
   | 2 · Líneas del guion | 10 | Tu ritmo y tono al narrar el video. Las mejores referencias para XTTS. |
   | 3 · Habla espontánea | 10 × 30–60 s | Tus muletillas, pausas y fraseo reales. **No leas, platica.** |
   | 4 · Emociones | 4 | Emocionado, calmado, ante el jurado, cómplice. |
6. La barra de progreso marca **1 min limpio** (mínimo para clonar) y **10 min** (ideal para el análisis de estilo).

Consejos: cuarto callado con cosas blandas (menos eco), sin ventilador ni aire acondicionado, micrófono a un palmo y siempre a la misma distancia, medio segundo de silencio al inicio y al final.

## Paso 2 · Analizar tu estilo

```bash
cd tools/voz
./run.sh construir            # imagen de análisis (~0.7 GB, 3–5 min la primera vez)
./run.sh analizar small       # o: ./run.sh analizar medium  (más preciso, ~3× más lento)
```

Lee `salida/estilo.md`. `salida/transcripciones.json` trae cada toma transcrita con tiempos por palabra; si ajustas algo del análisis, repítelo sin volver a transcribir con `./run.sh analizar small --reusar`.

**De dónde salen las grabaciones:** si existe `../../data/voz` (app corriendo con `cargo run`) se usa esa carpeta; si no, se monta **directo y sólo lectura** el volumen `mistique_mistique_data` de `docker-compose.yml`. Otra carpeta: `VOZ_DIR=/ruta/a/voz ./run.sh analizar`. Para copiarlas a mano: `./run.sh traer`.

## Paso 3 · Escribir el guion a tu estilo

```bash
./run.sh guion                # LLM: Ollama del host (host.docker.internal:11434), modelo llama3.2:3b
./run.sh guion --sin-llm      # sin LLM: sólo inserta tus muletillas y ajusta el largo de oraciones
./run.sh guion --modelo qwen2.5:14b --intensidad 0.4
```

- La base es `guion_base.md` (9 escenas, 2:45: gancho → problema → Mistique → hospital → **pago real con CoDi y pey** (QR, notificación al celular, webhook firmado → la cita se confirma sola) → escuela → restaurante → impacto → cierre). Las notas `<!-- En pantalla: … -->` son para el editor y no se narran.
- **LLM:** reescribe cada escena con tu perfil. Cada respuesta se valida: no puede perder `Mistique`, `CoDi`, `pey`, `QR`, `CLABE`, `webhook`, ni «Mistique cambia de forma»; tiene que caber en el tiempo de la escena y no pasarse de muletillas. Si falla 3 veces, esa escena usa el modo determinista. Si `llama3.2:3b` no está instalado, usa otro modelo que ya tengas (p. ej. `qwen2.5:7b`) sin descargar nada; para usarlo: `ollama pull llama3.2:3b` (~2 GB).
- **`--sin-llm`:** determinista y reproducible (`--semilla`). Mete tus muletillas «narrables» donde tú las usas (inicio, a media frase, al cerrar), con `--intensidad` × tu densidad real (máximo 1 cada 25 palabras), nunca en el cierre ni en las frases de marca. Las groserías y vacilaciones («güey», «eh», «mmm») nunca entran.
- Al final imprime una tabla con la duración estimada de cada escena contra su tiempo. **Revisa y edita `salida/guion.md` a mano**: es tu voz, y lo que digas es lo que se sintetiza.
- También corre en el host sin Docker (sólo usa la biblioteca estándar): `python escribir_guion.py --estilo salida/estilo.json --salida salida/guion.md`.

## Paso 4 · Clonar tu voz y narrar (Coqui XTTS-v2, CPU)

```bash
./run.sh referencias          # elige y guarda los mejores tramos en salida/referencias/ → ¡escúchalos!
./run.sh construir-xtts       # +2.3 GB, 8–15 min la primera vez
./run.sh clonar --acepto-cpml # descarga XTTS-v2 (~1.9 GB) la primera vez y narra salida/guion.md
```

Qué hace `clonar_voz.py`:
- **Referencias:** tramos de 6–12 s sin saturación (se descartan tomas con recortes), puntuados por relación señal/ruido, nivel (−26 a −12 dBFS ideal), poco silencio interno y tipo de toma (prefiere las líneas del guion y «ante el jurado»); uno por toma, hasta 5 y 60 s. Las espontáneas largas se parten en sus silencios. `referencias.json` guarda también el texto de cada tramo (lo necesita F5-TTS).
- **Velocidad constante:** sintetiza el primer párrafo, mide sus palabras/min y fija `speed` para igualar tu ritmo de `estilo.json` (o `--ppm 140`, o `--velocidad 1.05`). La misma velocidad para todo el video.
- **Por párrafo:** recorta silencios, pone tu pausa típica entre párrafos y una más larga entre escenas, normaliza a −20 dBFS de voz con techo de −1 dBFS y exporta a 48 kHz.
- **Salidas:** `salida/narracion.wav`, `salida/escenas/NN-titulo.wav` (para el editor), `salida/narracion.srt` (subtítulos por párrafo) y `salida/tiempos.json` (inicio/fin real de cada escena vs. lo planeado).
- Útiles: `--escenas 05` (rehacer sólo una), `--semilla 99` (otra «toma»), `--temperatura 0.55` (más estable), `--pronunciacion mis.json` (`{"\\bMistique\\b": "Mistík"}`). Por omisión «pey» se lee «pei», «QR» «cu erre», «webhook» «uebjuk».

## Paso 4b · Acento mexicano: voz base es_MX + tu timbre (recomendado)

XTTS-v2 en «es» suena a español de España. `convertir_voz.py` usa una voz **mexicana nativa** (Piper
`es_MX-claude-high`) y le cambia el **timbre** a tu voz con **kNN-VC** (cada cuadro WavLM se reemplaza por sus
vecinos más cercanos en tus ~11 min de grabaciones). La conversión conserva la pronunciación y la prosodia de la
fuente, así que el acento se queda mexicano. Mismas salidas que `clonar` (el montaje no cambia).

Comparativa (escenas 01/02/05/10; Whisper small = % de palabras; ECAPA = parecido con tu voz, tus propias tomas
entre sí dan 0.79–0.89):

| Variante | Whisper | Parecido |
|---|---|---|
| XTTS-v2 (v1, acento castellano, 130 ppm) | 95 % | 0.74 |
| Piper es_MX-ald sola (sin tu timbre) | 91 % | 0.29 |
| ald + OpenVoice V2 | 80 % | 0.38–0.43 |
| ald + kNN-VC | 78 % | 0.71 |
| **claude-high + kNN-VC (por omisión)** | **90 %** | **0.68** |
| claude-high + kNN-VC `--mezcla 0.8` | 91 % | 0.58 |

```bash
./run.sh construir-vc                     # imagen mistique-voz:vc (= xtts + ~0.3 GB), 1–2 min
./run.sh convertir                        # claude-high + kNN-VC a 172 ppm → narracion.wav, escenas/, srt, tiempos.json
                                          # (1a vez: baja WavLM-Large 1.2 GB y arma tu conjunto kNN, ~7 min; luego ~10 min)
./run.sh convertir --vc openvoice --base ald   # otras combinaciones
./run.sh convertir --escenas 05 --prueba /salida/ab/prueba --similitud   # A/B sin tocar la narración
./run.sh convertir --fonemas --escenas 05 # ver cómo pronuncia (espeak-ng es-419)
./run.sh verificar                        # Whisper vs. guion, por escena
./run.sh verificar --vocabulario "Mistique, CoDi, pey, CLABE, Banxico, SAT, webhook, QR."  # pista de marcas
```

Opciones útiles: `--ppm 175`, `--pausa-oracion 0.3 --pausa-parrafo 0.4 --pausa-escena 0.6 --cola-final 0.8`,
`--base ald` (otra voz es_MX), `--mezcla 0.8` (kNN-VC: deja 20 % de la fuente, más claro y menos tú), `--topk 4`,
`--tau 0.3` (OpenVoice), `--escala 0.80` (fija la velocidad, sin calibrar), `--pronunciacion mis.json`.
Cada párrafo se sintetiza hasta `--intentos 4` veces (Piper es estocástico) y se queda la toma que Whisper
entiende mejor (para en cuanto llega a `--umbral 0.95`); `--intentos 1` lo apaga.
El conjunto kNN de tu voz se guarda en `salida/vc/knnvc_conjunto.pt` (privado: bórralo si cambias tus grabaciones).
Master: pasa-altos 70 Hz, de-esser suave, **−16 LUFS** integrados y limitador a −1.5 dBFS.
Las marcas se reescriben sólo para la síntesis: Mistique→«Mis tík», pey→«péi», CoDi→«Códi», CLABE→«clábe»,
SAT→«sat», Banxico→«Bansjíco», webhook→«uébjuk», QR→«cu erre», plugins→«plóguins».

Licencias (modelos bajados de sus fuentes oficiales, revisión fija en el código):
- Piper `piper-tts==1.9.1` (código GPL-3.0; sólo se ejecuta). Voces de `rhasspy/piper-voices` (repo MIT):
  `es_MX-ald-medium` (dataset «Ald Mexican Spanish», Unlicense; afinado del modelo base rdh, CC0) y
  `es_MX-claude-high` (dataset HirCoir, Apache-2.0).
- OpenVoice V2 (código y pesos `myshell-ai/OpenVoiceV2`: MIT). Se usa sin marca de agua (wavmark no se instala).
- kNN-VC (`bshall/knn-vc`, MIT; WavLM-Large de Microsoft y HiFi-GAN de sus releases).
- ECAPA (`speechbrain/spkrec-ecapa-voxceleb`, Apache-2.0) sólo para medir parecido con `--similitud`.

### Licencia de XTTS-v2 (léela)

XTTS-v2 se publica bajo la **Coqui Public Model License (CPML)**: **sólo uso no comercial**. Un video para un hackatón suele entrar ahí, pero si Mistique se vuelve un producto o el video es publicidad comercial, usa la ruta de ElevenLabs (según su plan) o un modelo con licencia comercial. `run.sh` exige `--acepto-cpml` (pone `COQUI_TOS_AGREED=1`). Usamos el fork mantenido `coqui-tts` (idiap); el código es MPL-2.0, los pesos siguen bajo CPML.

### Alternativa local: F5-TTS (ajuste fino en español)

F5-TTS suena muy natural y existe un ajuste fino en español (`jpgallegoar/F5-Spanish` en Hugging Face). Necesita el **texto** de cada referencia: úsalo de `salida/referencias/referencias.json`. En CPU es más lento que XTTS (≈ 3–6× tiempo real). Los pesos base de F5-TTS son **CC-BY-NC** (no comercial); revisa la tarjeta del modelo en español.

```bash
MSYS_NO_PATHCONV=1 docker run --rm -it -v "$(pwd -W):/app" -v mistique_voz_modelos:/modelos -e HF_HOME=/modelos/hf -w /app \
  mistique-voz:xtts bash -c "pip install f5-tts --extra-index-url https://download.pytorch.org/whl/cpu && \
  f5-tts_infer-cli --model F5TTS_Base \
    --ckpt_file hf://jpgallegoar/F5-Spanish/<checkpoint>.safetensors --vocab_file hf://jpgallegoar/F5-Spanish/vocab.txt \
    --ref_audio salida/referencias/ref_01_g01.wav --ref_text '<texto de esa referencia>' \
    --gen_file salida/guion_texto.txt --output_dir salida/f5"
```
(`<checkpoint>`: el nombre exacto del archivo en la tarjeta del modelo. `guion_texto.txt`: copia sólo el texto narrado de `guion.md`.) Agrega ~1.5 GB al volumen de modelos.

### Alternativa en la nube: ElevenLabs (clonación instantánea)

Sin disco ni CPU, calidad muy alta, uso comercial según tu plan (la clonación instantánea requiere un plan de pago). **Tu voz se sube a ElevenLabs.** La llave nunca va en archivos: tecléala sin eco y pásala por entorno.

```bash
./run.sh referencias
read -rs ELEVENLABS_API_KEY && export ELEVENLABS_API_KEY
./run.sh elevenlabs --acepto-subir-mi-voz            # clona y narra → salida/elevenlabs/*.mp3
./run.sh elevenlabs --velocidad 1.05                 # reusa la voz (voz.json) y vuelve a narrar
```

---

## Disco y tiempo (estimados)

El disco C: está casi lleno: **todo lo de Docker (imágenes, volúmenes, caché) vive dentro del VHDX de Docker Desktop en C:**.

| Qué | Disco | Tiempo (CPU 6–8 núcleos) |
|---|---|---|
| Imagen `mistique-voz:analisis` | ~0.7 GB | 3–5 min de build |
| Whisper `small` / `medium` (volumen) | ~0.5 GB / ~1.5 GB | transcribir 10 min de audio: 3–6 min / 10–20 min |
| Guion con Ollama (modelo ya instalado) | 0 | 1–3 min (`--sin-llm`: instantáneo) |
| Imagen `mistique-voz:xtts` (incluye la anterior) | ~3 GB en total | 8–15 min de build |
| XTTS-v2 (volumen) | ~1.9 GB | carga ~1 min; narrar 2:45 ≈ 5–12 min |
| Caché de build de Docker (temporal) | ~1–1.5 GB | — |
| **Total con `small`** | **≈ 6–6.5 GB** (≈ 7.5 GB con `medium`) | **≈ 30–45 min** de punta a punta |
| Ruta ElevenLabs (sólo imagen de análisis) | ≈ 1.2 GB | 2–3 min de síntesis |

Recomendaciones:
- Revisa antes: `./run.sh espacio` y el espacio libre de C:. Con ~20 GB libres alcanza, pero no dejes nada de sobra.
- Si tienes otro disco, manda los modelos ahí: `MODELOS=D:/modelos-voz ./run.sh analizar` (bind mount fuera del VHDX).
- Al terminar: **`./run.sh limpiar`** (borra imágenes, modelos y caché de build; tus grabaciones y `salida/` se quedan). Ojo: el VHDX de Docker **no se encoge solo**; para recuperar el espacio en C: hay que compactarlo: `wsl --shutdown` y luego `Optimize-VHD` (Hyper-V) o `diskpart` → `compact vdisk` sobre el `ext4.vhdx` de Docker. **No** uses *Clean / Purge data* de Docker Desktop: borraría también el volumen con la base de producción.

## Archivos

| Archivo | Qué hace |
|---|---|
| `run.sh` | Todos los comandos (Docker, montajes, licencia, limpieza). |
| `Dockerfile`, `requirements-*.txt` | Imágenes `analisis` y `xtts` (torch CPU; falla el build si se cuela CUDA). |
| `comun.py` | Manifiesto, formato del guion y utilidades de audio. |
| `analizar_estilo.py` | faster-whisper + métricas de estilo → `transcripciones.json`, `estilo.json`, `estilo.md`. |
| `escribir_guion.py` | `guion_base.md` + `estilo.json` → `guion.md` (Ollama o determinista). Sólo biblioteca estándar. |
| `guion_base.md` | Guion del video (2:45, 9 escenas). Edítalo libremente respetando `## NN · Título [m:ss–m:ss]`. |
| `clonar_voz.py` | Referencias + síntesis XTTS-v2 → `narracion.wav`, escenas, `.srt`, `tiempos.json`. |
| `nube_elevenlabs.py` | Ruta opcional con ElevenLabs. |

El manifiesto (`data/voz/manifiesto.json`) lo reescribe la app en cada toma; también se descarga desde `/voz/manifiesto.json`. Trae por toma: `frase_id`, `texto`, `tipo` (`fonetica`/`guion`/`espontanea`/`emocion`), `archivo`, `duracion_s`, `pico_dbfs`, `rms_dbfs` y `recortes`.

## Problemas comunes

- **«No encuentro grabaciones»**: graba primero en `/voz`, o indica `VOZ_DIR=` / `VOZ_VOLUMEN=`.
- **El navegador no deja usar el micrófono**: entra por `http://localhost:8090` o por `https://`; revisa el permiso del sitio.
- **El estudio avisa que el navegador dejó la cancelación de eco encendida**: usa Chrome o Edge; en Firefox puede ignorarse la restricción.
- **«No pude hablar con Ollama»**: abre Ollama en Windows; o `./run.sh guion --sin-llm`; o corre `escribir_guion.py` en el host con `--ollama http://localhost:11434`.
- **La voz clonada suena genérica**: necesitas más referencias limpias (≥ 30 s) y sin eco; escucha `salida/referencias/`, borra/regraba en `/voz` las malas y repite `./run.sh referencias`.
- **Se pasa de 2:45**: baja `--intensidad`, recorta `guion.md` o usa `--ppm` más alto.
- **Falla el build de `xtts`**: fija versiones en `requirements-xtts.txt` (comentario dentro).
