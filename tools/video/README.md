# Tomas de pantalla del video demo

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
node grabar.mjs 05 05b 09      # sólo algunas
node grabar.mjs 01 --mantener  # deja la instancia local corriendo al terminar…
node grabar.mjs 02 --reusar    # …y la reutiliza en la siguiente corrida
```

Escenas: `00` `01` `02` `03` `04` `05` `05b` `05s` `06` `06t` `07` `08` `09` `10` `11`. Salen en `salida/`:

| Archivo | Escena del guion |
|---|---|
| `00-landing.mp4` | presentación pública (`/` sin sesión): objeto 3D que cambia de forma y recorrido por las secciones |
| `01-gancho.mp4` | 01 · negro → logo; las escamas se reacomodan en hospital, escuela y restaurante |
| `02-problema.mp4` | 02 · colegiaturas vencidas + recargos, comisión de tarjeta (comparador), mesas ocupadas |
| `03-crear.mp4` | 03 · asistente `/crear` para un negocio de servicios a domicilio, recomendación y revelación |
| `04-hospital.mp4` | 04 · tablero → agenda → cita mañana 10:00 → queda «por pagar» |
| `05-pago.mp4` | 05 · composición: Mistique (QR) + celular simulado que escanea y autoriza → webhook → PAGADO → comprobante → cita confirmada → bitácora |
| `05b-pago-celular.mp4` | 05 · igual, pero el cobro va por notificación CoDi al celular (encaja con «le llega una notificación de su banco») |
| `05-pago-sin-telefono.mp4` | 05 · sólo Mistique a pantalla completa (para montar encima la toma real del celular) |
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
5. Escena 05: `escena05.html` monta Mistique en un iframe (mismo origen, servido en `/__video/` por el
   navegador de grabación) y el celular a la derecha. Sólo en ese navegador se quita la cabecera
   `X-Frame-Options` de las páginas de la instancia local y se desactivan las View Transitions dentro del
   iframe (Chromium se congela con ellas en un iframe). La app no se modifica.
6. El cursor es un punto sutil inyectado en la página que se mueve con *easing* y late al hacer clic; se
   escribe a ritmo humano y cada transición tiene su pausa para que las animaciones terminen.

En pantalla se ven a lo más los 2 avisos más recientes, para que no tapen la tabla.

Datos de la escena 09: las barras de 7 días se llenan con pagos enviados por webhook con `datePaid` de
días anteriores (instancia desechable). Los montos del tablero son el monto del concepto; en modo demo
CoDi cobra $0.01, como en producción.

## Qué es simulado

- **Sólo el celular** (`telefono.html`): una maqueta de una app bancaria genérica y ficticia («Tu banco»,
  sin marcas, logotipos ni colores de ningún banco, ni de pey o Banxico) que recibe el «Mensaje de cobro»
  CoDi o escanea el QR. Siempre lleva la etiqueta **«Simulación · demo»** y una clave de rastreo que
  empieza con `DEMO`. Muestra el monto que de verdad viaja a CoDi (en modo demo, $0.01, igual que la app). Las reglas del hackatón no permiten presentar un pago simulado como real.
- El pago llega por un webhook firmado por nosotros (no por pey) y la API de pey la contesta el doble local.
  Todo lo que se ve en Mistique (sello PAGADO, comprobante con folio, cita confirmada, bitácora, KPI) es la
  reacción real de la aplicación.

`telefono.html` también se usa suelto: `telefono.html?variante=pn&auto=1` (o `variante=qr`), o con el
teclado (→ siguiente paso, ← anterior, A reproduce todo).

## Cambiar la escena 05 por la toma real

Cuando la llave de pey tenga CoDi habilitado:

1. Graba con un celular real el pago de un cobro de $0.01 (QR o notificación) en la instancia de producción.
2. Usa `05-pago-sin-telefono.mp4` (Mistique a pantalla completa; tiene ~6 s con el QR en espera para
   que quepa la toma del celular) y monta encima o al lado el video del celular, sincronizando el momento
   en que el celular dice «pago enviado» con el sello PAGADO (en el clip, el webhook se dispara ~0.3 s
   antes de que empiece la animación).
3. O vuelve a grabar Mistique contra producción a mano; ya no hace falta el webhook firmado de prueba.
4. Retira `05-pago.mp4` y `05b-pago-celular.mp4` del montaje: llevan el celular simulado.

## Archivos

- `grabar.mjs` — instancia local, guion de cada escena, grabación y codificación.
- `pey-local.mjs` — doble local de la API de pey (sólo para esta grabación).
- `webhook.mjs` — firma Standard Webhooks y envío del evento de pago.
- `telefono.html` — maqueta del celular (simulación etiquetada).
- `escena05.html` — composición 1920×1080: Mistique a la izquierda, celular a la derecha.
- `cierre.html` — tarjeta de cierre.
- `ffmpeg/Dockerfile` — ffmpeg en Alpine.
