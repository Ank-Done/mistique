# Tomas de pantalla del video

> **Edición final (v2):** `remotion/` monta estas tomas en dispositivos 3D, con el flujo CoDi en 3D,
> mascota en pixel art, música y SFX originales y subtítulos animados: `cd remotion && npm run render`
> → `salida/mistique-v2.mp4`. Ver `remotion/README.md`. `montar.py` (abajo) queda como respaldo.

Graba, escena por escena, las tomas de pantalla del video de Mistique (1920×1080, 30 fps, H.264,
sin audio). La narración se produce aparte (`tools/voz/`) y todo se monta al final. Cada clip dura un
poco más que su ventana en `tools/voz/guion_base.md` para poder recortarlo a la voz.

## Requisitos

- Docker Desktop con la imagen **del árbol actual** construida aparte de producción (no se usa ni se retoca `mistique:latest`):
  `docker build --build-arg ESCRITORIO=0 -t mistique-video:actual ../..` (otra imagen: `VIDEO_IMAGEN=…`). Si existe `dist/` con los
  binarios de escritorio, se monta de sólo lectura para que `/descargas` los liste.
- Node.js 20 o más nuevo. Una vez: `npm install` dentro de `tools/video/` (sólo instala `puppeteer-core`, sin navegador).
- Un Chrome o Chromium ya instalado. El script busca, en orden: `CHROME=…`, Google Chrome, los Chromium de
  Playwright en `%LOCALAPPDATA%\ms-playwright` y Microsoft Edge. No descarga nada.
- La imagen de ffmpeg (≈200 MB, Alpine): `docker build -t mistique-video-ffmpeg:2 ffmpeg/`.

## Uso

```sh
cd tools/video
node grabar.mjs                # todas las escenas, en orden
node grabar.mjs 05 05s 09      # sólo algunas
node grabar.mjs 01 --mantener  # deja la instancia local corriendo al terminar…
node grabar.mjs 02 --reusar    # …y la reutiliza en la siguiente corrida
```

Escenas: `00` `01` `02` `03` `04` `05` `05s` `06` `06t` `07` `08` `09` `10` `11` (`05b`, la variante con la maqueta del
celular, ya no entra al video: sólo se graba si se pide por nombre). Salen en `salida/`:

| Archivo | Escena del guion |
|---|---|
| `00-landing.mp4` | presentación pública (`/` sin sesión): objeto 3D que cambia de forma y recorrido por las secciones |
| `01-gancho.mp4` | 01 · negro → logo; las escamas se reacomodan en hospital, escuela y restaurante |
| `02-problema.mp4` | 02 · colegiaturas vencidas + recargos, comisión de tarjeta (comparador), mesas ocupadas |
| `03-crear.mp4` | 03 · asistente `/crear` para un negocio de servicios a domicilio, recomendación y revelación |
| `04-hospital.mp4` | 04 · tablero → agenda → cita mañana 10:00 → queda «por pagar» |
| `05-pago.mp4` | 05 · Mistique a pantalla completa, con la cita de la escena 04: cobro con QR → webhook → PAGADO → comprobante → cita confirmada → bitácora |
| `05b-pago-celular.mp4` | (fuera del video) composición vieja con el celular simulado y cobro por notificación CoDi |
| `05-pago-sin-telefono.mp4` | 05 · igual que `05-pago.mp4` con otra cita y ~6 s más con el QR en espera (para montar encima la toma real del celular) |
| `06-escuela-restaurante.mp4` | 06 · cambio de forma a escuela, cobro masivo; mesa → comanda → QR → pago → mesa libre → inventario |
| `06t-temas.mp4` | motor de estilo real: presets en `/o/{org}/estilo` (Diva Digital, Fósforo, Gran Travesía, Riso, Papel), tablero con barra de estado y ficha neofetch, paleta Ctrl+K y fichas arrastradas. Imprime marcas «⏱» para `remotion/src/tomas.ts` |
| `07-domicilio.mp4` | 07 · mapa, filtro por técnico, ruta del día, cobro CoDi en la puerta, el pin brinca al pagarse |
| `08-conectores.mp4` | 08 · catálogo de conectores, validador de CLABE, borrador REP 2.0, comparador de costos |
| `09-impacto.mp4` | 09 · tablero con pagos del día, ahorro contra tarjeta y barras de 7 días |
| `10-cierre.mp4` | 10 · tarjeta de cierre (`cierre.html`) |
| `11-descargas.mp4` | `/descargas`: Windows, Linux, Raspberry Pi/ARM, Android y PWA («Córrelo donde quieras») |

Las escenas también se pueden grabar sueltas: cada una prepara sus propios datos. Para encadenar 04 → 05 con
la misma cita de Valentina (10:00), grábalas en la misma corrida (`node grabar.mjs 04 05`). Si una escena se
repite sobre la misma instancia (`--reusar`), puede encontrar datos de la corrida anterior (p. ej. un cobro ya
abierto para esa cita); para tomas limpias, corre sin `--reusar`.

Cada escena imprime marcas «⏱» con el segundo de la toma en que pasa cada cosa (anclajes de `remotion/src/tomas.ts`).
El cobro masivo de la escena 06 va al celular registrado de cada cliente: antes de grabar se registran celulares
ficticios (`5500000001`…) con la ruta del Directorio (`POST /o/{org}/clientes/{id}/telefono`) en la instancia local.

Variables útiles: `VIDEO_TRAZA=1` registra cuánto tarda cada paso; `VIDEO_DEPURAR=<carpeta>` guarda una captura
si una escena falla; `VIDEO_TMP` cambia la carpeta temporal de cuadros; `CHROME` fija el navegador.

## Cómo funciona

1. Levanta una instancia **desechable y local** de Mistique: contenedor `mistique-video`, base SQLite en
   `/tmp` del contenedor, `127.0.0.1:18099`, con un secreto `whsec_` nuevo en cada corrida. Nunca toca
   producción (contenedor `mistique`, su volumen, el túnel ni `.env`). Al terminar la borra.
2. Arranca `pey-local.mjs`, un **doble local de la API de pey** en `127.0.0.1:18098`: responde a
   `POST /codi/qr`, `/codi/pn` y `/payment-link/create` con IDs ficticios, para que los botones «Cobrar»
   de la interfaz sigan su flujo real (pey aún no habilita CoDi en la cuenta). No llama a pey ni a ningún banco.
3. Para que un cobro se pague, envía a `/webhooks/pey` un evento `codi.qr.payment_received` /
   `codi.pn.payment_received` **firmado con Standard Webhooks** igual que lo verifica `webhook.rs`
   (`webhook.mjs`). A partir de ahí todo es la app real: verifica la firma, registra el pago, emite el
   comprobante, confirma la cita / salda la colegiatura / libera la mesa / marca la solicitud, y empuja el
   evento en vivo que se ve en pantalla.
4. Chrome sin ventana a 1920×1080 (escala 1, perfil temporal) graba con el *screencast* de DevTools
   (JPEG de alta calidad con marca de tiempo por cuadro). ffmpeg en Docker respeta esas marcas y lo
   convierte a 30 fps constantes (H.264, yuv420p, CRF 18). Los cuadros se guardan temporalmente en
   `D:\mistique-video-tmp` (o `VIDEO_TMP`) y se borran al codificar.
5. Variante `05b`: `escena05.html` monta Mistique en un iframe (mismo origen, servido en `/__video/` por el
   navegador de grabación) y el celular a la derecha. Sólo en ese navegador se quita la cabecera
   `X-Frame-Options` de las páginas de la instancia local y se desactivan las View Transitions dentro del
   iframe (Chromium se congela con ellas en un iframe). La app no se modifica.
6. El cursor es un punto sutil inyectado en la página que se mueve con *easing* y late al hacer clic; se
   escribe a ritmo humano y cada transición tiene su pausa para que las animaciones terminen.

En pantalla se ven a lo más los 2 avisos más recientes, para que no tapen la tabla.

Datos de la escena 09: las barras de 7 días se llenan con pagos enviados por webhook con `datePaid` de
días anteriores (instancia desechable). Los montos del tablero son el monto del concepto, el mismo que viaja a CoDi.

## Qué es real y qué es recreación

- **Grabación real (escena 05, primera parte):** producción, 13 de diciembre de 2026. Mistique pide el cobro a pey, sale
  el QR, la app del banco lo lee con el mismo folio y el pago se **rechaza**. `real05.sh` genera los derivados con los datos
  bancarios y de terceros tapados; los originales nunca van al repositorio.
- **Gráfico (vencimiento):** dibuja cómo Mistique cierra un cobro sin pago. Rotulado «Interfaz de Mistique · gráfico».
- **Recreación (escena 05, segunda parte):** el aviso de pago lo firmamos nosotros, no pey, contra la instancia local.
  Lleva la etiqueta «Recreación» todo el tiempo. Lo que se ve en Mistique (¡PAGADO!, comprobante, cita confirmada) es la
  reacción de la aplicación a ese aviso.
- **Demás tomas:** instancia local con datos ficticios y el doble local de pey.
- `telefono.html` y la toma `05b` (maqueta de celular) ya no se usan en el video.

Las reglas del hackatón no permiten presentar un pago simulado como real: si se regraba, conserva las etiquetas.

## Archivos

- `grabar.mjs` — instancia local, guion de cada escena, grabación y codificación.
- `pey-local.mjs` — doble local de la API de pey (sólo para esta grabación).
- `webhook.mjs` — firma Standard Webhooks y envío del evento de pago.
- `real05.sh` — derivados con datos tapados de la grabación real.
- `telefono.html` — maqueta de celular (ya no se usa en el video).
- `escena05.html` — composición 1920×1080: Mistique a la izquierda, celular a la derecha.
- `cierre.html` — tarjeta de cierre.
- `ffmpeg/Dockerfile` — ffmpeg en Alpine.
