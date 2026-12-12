# Mistique · edición final (Remotion + three.js)

Edición «motion graphics» del video demo: las tomas reales de `../salida/*.mp4` como pantallas de
dispositivos 3D (laptop, monitor, celular, terminal punto de venta), el flujo CoDi de la escena 05 como
una toma 3D continua, una mascota original en pixel art que cambia de forma, tipografía cinética,
subtítulos animados, y música + efectos de sonido **compuestos por código** (sin muestras ni música de
terceros). Todo se renderiza localmente.

El montaje anterior (`../montar.py`, ffmpeg) sigue intacto como respaldo.

## Requisitos

- Node 20+ y, una vez, `npm install` aquí (Remotion 4.0.549, three 0.187, @react-three/fiber 9, drei 10).
  Remotion descarga su propio Chrome Headless Shell la primera vez que renderiza.
- Python 3 con `numpy` y `scipy` (música, SFX y mezcla).
- Docker con la imagen `mistique-video-ffmpeg:2` (de `../ffmpeg/`) sólo para las hojas de contacto.

**Licencia de Remotion:** gratuita para personas y equipos de hasta 3 personas (y organizaciones sin fines de
lucro). Si Mistique crece a una empresa de 4+ personas que use Remotion, hace falta la *Company License*
(https://remotion.dev/license). three.js, R3F y drei son MIT.

## Comandos

```sh
cd tools/video/remotion
npm run render        # final → ../salida/mistique-v2.mp4 (1920×1080, 30 fps, H.264 high CRF 18 tope 14 Mb/s, AAC 192k)
npm run preview       # rápido → ../salida/mistique-v2-preview.mp4 (960×540)
npm run escena05      # sólo la escena 05 (prueba) → ../salida/mistique-v2-05.mp4
npm run hoja          # hoja de contacto (un cuadro cada 6 s) → ../salida/mistique-v2-hoja.png
npm run hoja:tomas    # una hoja por toma cruda → ../salida/hojas/ (para ajustar src/tomas.ts)
npm run estudio       # Remotion Studio para revisar en vivo (abre el navegador)
npm run temas         # sólo el montaje de temas → ../salida/mistique-v2-temas.mp4
```

`render`/`preview` hacen los 3 pasos: `scripts/preparar.mjs` (copia medios a `public/`, escribe
`public/linea.json`), `audio/componer.py` (música + SFX + mezcla → `public/audio/mezcla.wav`) y Remotion.
Opciones: `--solo=NN`, `--concurrencia=N`, `--salida=archivo.mp4`, `--sin-audio-nuevo` (no recompone).
Con npm, pásalas después de `--`: `npm run render -- --solo=05`.

**Tiempos medidos** (CPU de 12 hilos + RX 6600, `--gl=angle`, concurrencia 6, narración de 2:42):
final 1080p ≈ 9–11 min · preview 540p ≈ 8 min · escena 05 sola en preview ≈ 1.6 min.
Si algo falla al final con «Permission denied» en `C:\Cowork.mp4…`, es la ruta con espacios: `render.mjs`
ya llama al CLI con `node` directo (sin shell) para evitarlo.

## Cómo está sincronizado (todo sale de la narración)

`src/linea.js` es la única fuente de tiempos. Lee `tools/voz/salida/tiempos.json` y `narracion.srt`:

- Cada escena dura lo que dura su voz + un respiro (`PLAN`: `lead` antes de la voz, `extra` después). Si el
  total pasara de 2:59, los respiros se escalan solos.
- Los «momentos» de cada escena se anclan a **palabras** del subtítulo (p. ej. escena 05: «notificación»,
  «autoriza», «webhook», «verifica», «comprobante», «confirma») por interpolación dentro de la frase. Si una
  palabra no aparece en un guion nuevo, se usa una fracción de respaldo (`MOMENTOS`).
- La narración se toma de `narracion.wav` por trozos (`inicio_s`–`fin_s` de cada escena) y se coloca en su
  lugar; la música alinea su rejilla (104 BPM) para que el *drop* caiga exacto en el cambio de forma de la 06;
  los SFX se colocan en los mismos momentos que las animaciones.

### (a) Cambiar la narración

Deja los archivos nuevos (mismo contrato: `tiempos.json`, `narracion.srt`, `narracion.wav`) en
`tools/voz/salida/` y corre `npm run render`. Si están en otra carpeta: `npm run render -- --voz=C:/ruta`.
Antes de renderizar todo conviene `npm run preview` + `npm run hoja` para revisar.

### (b) Toma real del celular en la escena 05

`npm run render -- --escena05Real=C:/ruta/pago-real.mp4`

El video (vertical, sólo la pantalla del celular, idealmente recortado al momento del pago: notificación →
autorizar → «pago enviado», ~8–10 s) se copia a `public/media/escena05-real.mp4`, se muestra en el celular 3D
desde el momento «notificación» a velocidad normal, y **desaparecen las etiquetas «Simulación»**. El monitor
sigue mostrando la toma de Mistique (`05b-pago-celular.mp4`, recorte izquierdo); si se regraba Mistique contra
producción, sustituye ese archivo y ajusta los tramos `pago.a/b/c` en `src/tomas.ts`.

### (c) Regrabar las tomas tras el nuevo tema de la interfaz

1. Graba de nuevo con `../grabar.mjs` (mismos nombres de archivo en `../salida/`).
2. `npm run hoja:tomas` y revisa en `../salida/hojas/` en qué segundo pasa cada cosa.
3. Ajusta los tiempos en `src/tomas.ts` (único lugar donde viven; p. ej. `pago.b` = notificación→pago enviado,
   o los recortes `pago.mistique` / `pago.celular` si cambia la composición).
4. `npm run render`. Para tomas en otra carpeta: `--clips=C:/ruta`.

El montaje de temas usa la toma real `06t-temas.mp4` (motor de estilo de la app); sus tramos están en `TOMAS.temas.cortes`
(`grabar.mjs 06t` imprime las marcas «⏱» de cada paso). Para sustituirla: una toma corta (o PNG) por tema en una carpeta y
`--temas=C:/ruta/temas` (orden alfabético). Las tomas `00-landing.mp4` (presentación) y `11-descargas.mp4` se anclan en
`TOMAS.presentacion` / `TOMAS.descargas`.

## Qué hay en cada escena

| # | Escena | Qué se ve |
|---|---|---|
| 01 | Gancho | La mascota se arma de pixeles; «¿Cuánto te cuesta cobrar?», «No vender: cobrar.»; tarjeta genérica 3D (CSS) y «2–4 %» gigante que estalla en esquirlas. |
| 02 | Problema | Tres pantallas flotantes en 3D (hospital: comisiones; escuela: colegiaturas vencidas; restaurante: mesas) con tomas reales; lluvia de tickets y sello «A MANO». |
| 03 | Crea tu Mistique | Revelación de marca (emblema + wordmark), la presentación pública real con su objeto 3D que cambia de forma; luego el asistente `/crear` en una laptop 3D con preguntas y plugins. |
| 04 | Hospital | La mascota se vuelve cruz; monitor 3D con tablero → nueva cita → «Por pagar». |
| 05 | Pago CoDi | Toma 3D continua: monitor de recepción (Mistique real) → paquete a **pey** → **banco del cliente** → celular (simulación etiquetada) con notificación y autorización → paquete verde de vuelta como **webhook** con «HMAC-SHA256 ✓ firma verificada» y tarjeta con las cabeceras Standard Webhooks → comprobante impreso → la cita gira a «Confirmada». |
| 06 | Escuela y restaurante | *Drop*: la mascota estalla, montaje «Personaliza todo» con el motor de estilo real (presets Diva Digital, Fósforo, Gran Travesía, Riso y Papel en `/estilo`; tablero con barra de estado y neofetch; paleta Ctrl+K; fichas arrastradas); laptop 3D (escuela, con la metamorfosis hexagonal real de la app) → terminal punto de venta (restaurante). |
| 07 | A domicilio | La camioneta de pixeles cruza; laptop 3D con mapa, ruta y cobro en la puerta; pines de pixel. |
| 08 | Más allá de CoDi | Monitor 3D con conectores; salen tarjetas: validador de CLABE, referencias, CEP de Banxico, complemento de pago (REP). |
| 09 | Impacto | Antes de la voz, «Córrelo donde quieras» (presentación → `/descargas`: Windows, Linux, Raspberry Pi/ARM, PWA). Tablero real en pantalla inclinada; «directo a la CLABE», «en tiempo real», «ya conciliado», «− comisiones, − filas, 0 cuentas por perseguir». |
| 10 | Cierre | Emblema + Mistique, la mascota recorre todas sus formas, «Cobra con CoDi · cobra con pey», URL. |

Capas globales: grano de película, fugas de luz (más fuertes en los cortes), viñeta, aberración cromática y
barras de glitch en cada corte, y transición de pixeles en los cortes de «cambio de forma».

## Audio

`audio/componer.py` (numpy/scipy, determinista):

- **Música original**, 104 BPM, La menor (Am–F–C–G): intro oscura (01–02) → pulso con arpegio (03–04) →
  tensión que abre filtros y acelera el redoble durante el pago (05) → *drop* con bombo, clap, bajo con
  sidechain y un gancho de supersaw en el cambio de forma (06) → groove (07–09) → resolución en Do mayor (10).
- **SFX sintetizados**: whooshes en los cortes, risers, impactos, blips, clics, «ding» de notificación, timbre
  de confirmación, arpegio 8-bit de la mascota, glitch, esquirlas, impresora del comprobante, firma.
- **Mezcla**: la música baja −12 dB bajo la voz (ducking por envolvente), normalización BS.1770 a **−15 LUFS**
  integrados y limitador de pico real a **−1.5 dBTP** (verificado con `ebur128` de ffmpeg).
- Salidas: `public/audio/mezcla.wav`, `public/audio/musica.wav` (música sola), `public/audio/mezcla.json`.

## Archivos

- `src/linea.js` — línea de tiempo (tiempos, momentos anclados, subtítulos, SFX, estructura musical).
- `src/tomas.ts` — qué segmentos de cada toma usa cada escena.
- `src/Principal.tsx` — composición: escenas + capas + subtítulos + audio. `src/Root.tsx` — composiciones.
- `src/escenas/E01…E10.tsx`, `Temas.tsx` — escenas; `src/comp/` — mascota, texto, efectos, subtítulos, tomas 2D.
- `src/three/kit.tsx` — dispositivos procedurales, texturas de video, estudio de luz, cámara por claves.
- `scripts/` — `preparar.mjs`, `render.mjs`, `hoja.mjs`. `audio/componer.py` — música y mezcla.
