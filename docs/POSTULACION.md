# Mistique · Postulación al Hackatón México 2026

> Textos listos para copiar al portal ([pey.build](https://pey.build)). Revisa los campos marcados con ✏️.
> Cierre de Postulación y Entrega: **15 de diciembre de 2026, 23:59 (hora de la Ciudad de México)**.
> Este repositorio es público: aquí no se escribe ninguna clave, llave, secreto ni CLABE.

## 1. Nombre

**Mistique** — la plataforma de cobro que cambia de forma según tu negocio (integrada con CoDi a través del API de pey).

## 2. Descripción (≤ 500 palabras)

En México, millones de negocios cobran con efectivo, con transferencias que hay que revisar a mano o con terminales que se quedan con 3–4 % más IVA de cada venta. Cada giro, además, cobra distinto: un hospital confirma citas y salda cuentas de pacientes; una escuela persigue colegiaturas cada mes; un restaurante cobra mesa por mesa y pierde control del inventario. Hoy eso significa un software distinto por giro, y casi ninguno habla CoDi.

**Mistique es un solo motor de cobro CoDi que toma la forma de cada negocio.** El usuario dice qué es —hospital, escuela, restaurante, gimnasio o servicios a domicilio— y Mistique enciende los módulos, el vocabulario y, sobre todo, la *reacción* a cada pago:

- **Hospital:** el anticipo de una cita se cobra por QR o por notificación CoDi al celular del paciente; cuando pey confirma el pago, la cita pasa sola de “por pagar” a “confirmada”. También cuentas de pacientes y nómina.
- **Escuela:** colegiaturas del mes con becas y recargos, y **cobro masivo**: una notificación CoDi al celular registrado de cada tutor (hasta 60 por lote).
- **Restaurante:** cada mesa abre su comanda; cada platillo descuenta sus insumos por receta; “pedir la cuenta” convierte el total con propina en un QR CoDi en la mesa. Al pagarse, la mesa se libera.
- **Gimnasio y servicios a domicilio:** membresías, clases con cupo y cobro en la puerta desde un mapa.

**Cómo usa el API de pey (ambiente productivo, montos reales):**
1. `POST /codi/qr` — QR CoDi con concepto, referencia numérica, vigencia y metadata; también QR de monto libre.
2. `POST /codi/pn` — notificación de cobro al celular (citas, colegiaturas, cobro masivo).
3. `POST /payment-link/create` — enlace de pago para WhatsApp o correo.
4. **Webhooks firmados** `codi.qr.payment_received`, `codi.pn.payment_received` y `payment_link.status_updated`, verificados con Standard Webhooks (HMAC-SHA256, tolerancia de 5 min, idempotencia por `webhook-id` y por `transactionId`).
5. **Conciliación activa** de respaldo: un conciliador consulta a pey cada ~8 s los cobros pendientes (`GET /transaction/codi/qr/{id}`, `GET /transaction/{id}`, `GET /payment-link/{id}`); si un webhook se pierde, el pago se confirma igual.
6. `POST /bank-account` y `GET /bank-account/{id}` — cada negocio registra **su propia CLABE** y sus cobros se depositan directo ahí (`bankAccountId`), sin concentrar pagos de terceros.

Al confirmarse un pago, Mistique ejecuta la reacción del giro, emite un **comprobante CFDI-ready** en PDF (importe con letra y referencia CoDi) y lo anuncia en vivo en el tablero por Server-Sent Events. El tablero calcula cuánto ahorró el negocio frente a una terminal de tarjeta.

**Técnica:** Rust (axum, tokio, sqlx/SQLite), un solo binario de ~17 MB, QR generado en Rust, sesiones firmadas, CSRF, límites de uso que protegen la cuenta de pey y contenedor de solo lectura detrás de un túnel de Cloudflare. Pruebas automáticas, incluido el vector oficial de Standard Webhooks. Corre también como app de escritorio y PWA.

**Impacto:** cero comisión por transacción, conciliación automática y una herramienta que se adapta al negocio en lugar de obligar al negocio a adaptarse a ella.

## 3. Sitio en producción y credenciales del jurado

- URL: **https://mistique-frentefrio.online** (producción; la página de presentación se ve sin iniciar sesión).
- Usuario: `jurado` · Clave: **La clave se entrega en el formulario de la postulación** (no se publica en este repositorio).
- **Los cobros son reales.** Mistique crea cada cobro en el ambiente productivo de pey por el monto que se ve en pantalla, sin reducirlo. Para probar gastando poco, crea el cobro tú mismo con un monto pequeño (por ejemplo **$1.00**), como se explica en la sección 7.
- **A dónde va el dinero:** los negocios de ejemplo no tienen CLABE propia registrada, así que lo que pagues llega por CoDi (transferencia SPEI real) a la cuenta bancaria ligada a la llave de pey. Tu banco te muestra el nombre del beneficiario antes de autorizar: revísalo y usa montos mínimos.
- Aviso de privacidad: **https://mistique-frentefrio.online/privacidad**

## 4. Video (≤ 3 minutos)

- **Video (2:55):** https://mistique-frentefrio.online/medios/mistique.mp4
- Copia en 1080p (release `v1.0-hackaton`): https://github.com/Ank-Done/mistique/releases/download/v1.0-hackaton/mistique-1080p.mp4
- ✏️ Si el portal pide YouTube o Drive, sube ahí `tools/video/salida/mistique-final.mp4` y pega el enlace.

**Qué es real y qué es recreación en el video.** La escena del cobro usa una grabación hecha en producción el 13 de diciembre de 2026: Mistique genera el QR con pey, la app del banco lo lee con el mismo folio (`351d200d5f`) y el cliente rechaza el pago. Los datos bancarios y de terceros están tapados. La parte que muestra un pago confirmado (webhook firmado → comprobante → cita confirmada) es una **recreación rotulada en pantalla**: el aviso lo firmamos nosotros contra una instancia local. Las demás tomas de la interfaz usan datos ficticios en esa misma instancia.

El video se generó con código de este repositorio (`tools/video`, `tools/voz`); el guion de narración está en `tools/voz/guion_base.md`.

## 5. Repositorio

Público en GitHub: **https://github.com/Ank-Done/mistique**

## 6. Componentes pre-existentes y de terceros (declaración, reglas 9.2 y 9.4)

### Pre-existente, del equipo (anterior al 14 de noviembre de 2026)

El crate `crates/mistique-facturacion` se adaptó del motor de facturación de Ankin Cloud, un proyecto anterior del mismo autor:
- `pdf/mod.rs`, `pdf/afm.rs`, `pdf/invoice.rs`: lienzo PDF y comprobante de pago *CFDI-ready* (de `ankin-core::pdf`). Durante el hackatón se agregaron el importe con letra, la referencia CoDi y la identidad de Mistique.
- `letra.rs`: cantidad con letra (de `ankin-finance::words`).
- `comisiones.rs`: estimador de comisiones de tarjeta (de `ankin-finance::fees`).
- `dinero.rs`: formato de montos (de `ankin-core::util`/`text`).

### Construido durante el hackatón

Todo el crate `crates/mistique`: integración con el API CoDi de pey (cliente, webhooks firmados, conciliación, cuentas CLABE), motor de cobros y reacciones por giro, sistema de giros y módulos, asistente «Crea tu Mistique», agenda, colegiaturas y cargos, egresos y nómina, mesas, comandas e inventario por receta, mapa de servicios a domicilio, conectores de pago, motor de estilo, tablero en vivo, comprobantes automáticos, estudio de voz, app de escritorio/PWA y despliegue. También `tools/` (video, voz, sprites, compilación de escritorio). La integración con CoDi y pey es nueva.

### Terceros en la aplicación (lo que se ejecuta o se distribuye)

| Componente | Uso | Licencia |
|---|---|---|
| Rust y crates públicos: axum, tokio, sqlx, minijinja, reqwest, tower-http, printpdf, ttf-parser, image, qrcode, hmac, sha2, subtle, base64, rand, chrono, chrono-tz, rust_decimal, serde, ulid, tracing, entre otros (lista completa en `Cargo.lock`) | Servidor, cobros, PDF, QR | MIT y/o Apache-2.0 en su mayoría; cada crate conserva su licencia |
| SQLite (vía sqlx) | Base de datos | Dominio público |
| three.js r187 (`static/vendor/three`) | Objeto 3D de la página de presentación | MIT |
| Leaflet 1.9.4 (`static/vendor/leaflet`) | Mapa de solicitudes | BSD-2-Clause |
| Mosaicos y buscador de direcciones de OpenStreetMap (tile.openstreetmap.org, Nominatim) | Mapa de solicitudes | Datos © colaboradores de OpenStreetMap, ODbL; con atribución en el mapa y respetando sus políticas de uso |
| JetBrains Mono, IBM Plex Mono, Space Grotesk (`static/vendor/fonts`) | Tipografías | SIL Open Font License 1.1 |
| Docker, imágenes base `rust` y `debian:bookworm-slim`, `cloudflare/cloudflared` (Cloudflare Tunnel) | Compilación y despliegue | Las de cada proyecto; cloudflared es Apache-2.0 y el servicio se usa bajo los términos de Cloudflare |
| API CoDi de pey; CEP y páginas informativas de Banco de México | Cobros; consulta y enlaces en «Conectores de pago» | Términos del API de pey; sitios públicos de Banxico |

Las licencias de three.js, Leaflet y las tipografías van junto a cada archivo en `crates/mistique/static/vendor/`.

### Terceros en las herramientas del video y la narración (`tools/`, no forman parte de la aplicación)

| Componente | Uso | Licencia |
|---|---|---|
| Remotion 4.0.549 (`remotion`, `@remotion/cli`, `@remotion/media`, `@remotion/three`) | Edición final del video | Licencia propia de Remotion, no es software libre: gratuita para personas y equipos de hasta 3 personas; una organización de 4 o más necesita la *Company License* (remotion.dev/license) |
| three.js, React Three Fiber, drei, React | Escenas 3D del video | MIT |
| puppeteer-core | Grabación automática de las tomas de pantalla | Apache-2.0 |
| ffmpeg (paquete de Alpine, en Docker) | Codificación del video | GPL/LGPL; sólo se ejecuta |
| TypeScript, NumPy, SciPy | Compilación; música, efectos de sonido y mezcla generados por código | Apache-2.0; BSD |
| Piper (`piper-tts` 1.9.1) con la voz `es_MX-claude-high` | Voz base de la narración final | Código GPL-3.0 (sólo se ejecuta, no se distribuye); voz del repositorio `rhasspy/piper-voices` (MIT), dataset HirCoir (Apache-2.0) |
| kNN-VC (`bshall/knn-vc`), con WavLM-Large y HiFi-GAN | Conversión del timbre a la voz del propio autor en la narración final | MIT |
| faster-whisper, speechbrain (ECAPA), pyloudnorm, PyTorch | Transcripción, medición de parecido, nivel de audio | MIT; Apache-2.0; MIT; BSD |
| OpenVoice V2 (myshell-ai) y la voz Piper `es_MX-ald-medium` | Sólo pruebas comparativas; no están en el video final | MIT; dataset Unlicense |
| Coqui XTTS-v2 (fork `coqui-tts`) | **Sólo experimentos** de narración (`tools/voz/salida/xtts_v1`); **no se usó en la narración final** | Pesos bajo Coqui Public Model License (CPML), uso no comercial; código MPL-2.0 |
| Ollama con un modelo local (opcional) | Reescritura del guion al estilo del autor | MIT (Ollama); la del modelo que se use |

**Narración final:** Piper `es_MX-claude-high` + kNN-VC (motor `piper:claude+knnvc`, registrado en `tools/voz/salida/tiempos.json`). La voz es la del propio autor, grabada por él mismo. La música, los efectos de sonido, los sprites y la mascota son originales, hechos por código para este proyecto; no hay pistas ni imágenes de terceros.

**Herramientas de IA** (regla 9.3; no es obligatorio declararlas): se usó Claude (Anthropic) como asistente de programación.

**Otros concursos** (regla 9.7): ✏️ confirmar; hasta donde está documentado, Mistique no se ha presentado en otro programa.

## 7. Instrucciones de prueba (≤ 1000 palabras)

**Antes de empezar: los cobros son reales.** Mistique está en producción y cada cobro CoDi viaja por el monto que ves en pantalla. Lo que pagues es una transferencia real que llega, vía pey/CoDi, a la cuenta bancaria ligada a la llave de pey; tu banco muestra el beneficiario antes de autorizar. Para probar con poco dinero, crea tú el cobro con un monto pequeño (por ejemplo **$1.00**) como se indica en los pasos 3 y 4. Necesitas la app de tu banco con CoDi activado.

1. Entra a https://mistique-frentefrio.online → **Entrar**, con el usuario `jurado` y la clave que viene en el formulario de la postulación.
2. **Mis negocios** muestra cuatro formas de Mistique sobre el mismo motor: *Hospital Valle Alto*, *Colegio Aurora*, *La Frontera Cocina* y *Pulso Estudio*. Abajo, en **“¿Qué es tu negocio?”**, puedes crear uno nuevo: escribe un nombre, elige un giro y Mistique se transforma.
3. **Cobro por QR (la prueba más barata).** Abre cualquier negocio → botón **Cobrar con CoDi** (Caja) → canal **QR CoDi** → escribe el monto **1.00** y un concepto → **Crear QR CoDi**. El QR lo emite pey (`POST /codi/qr`). Escanéalo desde la app de tu banco (sección CoDi) y autoriza. En segundos la pantalla cambia a **¡PAGADO!**, aparece el comprobante en PDF y el tablero lo anuncia en vivo. **🖥 Mostrar al cliente** abre la vista para la pantalla del mostrador. Si no lo pagas o lo rechazas, pey no reporta ningún pago y, al terminar la vigencia (por ejemplo 10 minutos), Mistique cierra el cobro como *vencido* y ofrece **Cobrar de nuevo**. Otra opción: marca **QR de monto libre** y escribe el monto desde tu banco.
4. **Notificación al celular.** En la misma Caja elige **Al celular**, escribe el monto (1.00) y **tu propio** número de 10 dígitos, el que tienes registrado en CoDi con tu banco → **Enviar cobro al celular** (`POST /codi/pn`). Te llega la solicitud de pago a la app de tu banco; al autorizarla, el cobro se confirma solo.
5. **Enlace de pago.** Canal **Enlace**: Mistique genera un enlace de pey (`POST /payment-link/create`) para mandar por WhatsApp o correo.
6. **Hospital Valle Alto → Agenda de citas.** Las citas “por pagar” tienen **Cobrar anticipo con CoDi** (total o 50 %, por QR, celular o enlace). Al pagarse, la cita pasa sola a *confirmada*. Ojo: aquí el monto es el real del servicio; si no quieres pagarlo, genera el cobro para ver el flujo; el video incluye una recreación rotulada de la reacción al pago.
7. **Colegio Aurora → Colegiaturas.** Verás las colegiaturas del mes con sus becas. Para probar barato: **registra una colegiatura** de $1.00 a cualquier alumno y cóbrala con **⌁ Cobrar** (QR, o notificación escribiendo tu celular). Al pagar, queda saldada y se emite su comprobante.
8. **Cobro masivo por notificación CoDi.** Cada notificación va al celular registrado de su cliente (máximo 60 por lote); los alumnos de ejemplo no tienen celular, así que primero pon el tuyo: en Colegio Aurora → Directorio (`/o/colegio-aurora/clientes`), columna «Celular» de un alumno, pulsa «Agregar», escribe tu celular y «Guardar». Después, en Colegiaturas, selecciona el cargo de ese cliente (de preferencia el de $1.00) → **📲 Cobro masivo por notificación CoDi** → **Enviar notificaciones**. Quien no tenga celular se omite y la pantalla lo indica.
9. **La Frontera Cocina → Mesas y comandas.** Abre una mesa y agrega platillos (el inventario se descuenta por receta; revísalo en *Inventario*). **Pedir la cuenta** con propina genera un QR CoDi en la mesa por el total real de la comanda (lo más barato del menú es un café de olla, $38.00). Al pagar, la mesa se libera.
10. **Comprobantes.** Cada pago genera un comprobante CFDI-ready en PDF, con importe con letra y referencia CoDi.
11. **Configuración.** Cambia el giro de un negocio y observa cómo cambian los módulos. Ahí mismo está el estado de la integración (API en producción, URL del webhook `https://mistique-frentefrio.online/webhooks/pey`, firma Standard Webhooks) y el registro de la CLABE propia del negocio. Por favor no registres una CLABE real de terceros.
12. **Extras.** **Crea tu Mistique** (`/crear`) arma un negocio a partir de unas preguntas; **Estilo** cambia el tema completo; `/descargas` tiene la app de escritorio.

**Cómo se confirma un pago.** pey avisa con un webhook firmado (Standard Webhooks, HMAC-SHA256) a `/webhooks/pey`; Mistique verifica la firma antes de registrar el pago. Como respaldo, un conciliador consulta a pey cada ~8 segundos los cobros pendientes, así que un pago se confirma aunque un webhook se retrase o se pierda. El botón **↻ Consultar a pey ahora** fuerza esa consulta.

**Notas.**
- Los datos de los negocios de ejemplo (personas, RFC, montos) son ficticios y no incluyen celulares: ninguna notificación llega a terceros. Escribe sólo tu propio número; no captures datos personales de otras personas.
- Hay límites de uso para proteger la cuenta de pey: cobros por hora por sesión y un tope diario de notificaciones al celular. Si aparece el aviso de límite, espera o usa QR.
- Lo que pagues es dinero real y no se devuelve en automático; por eso recomendamos $1.00.
- Aviso de privacidad: https://mistique-frentefrio.online/privacidad

## 8. Integrantes (regla 10.1.7)

### Integrantes

Equipo de una persona:

- **Francisco Gonzalez Gonzalez**: diseño, desarrollo, integración con pey/CoDi y video.

(Debe coincidir con el nombre registrado y vinculado al Proyecto en el Portal.)

## 9. Pendientes antes de entregar

- ✏️ Pegar la clave de `jurado` en el formulario del Portal (nunca en el repositorio).
- ✏️ Enlace del video en YouTube/Drive, sólo si el Portal lo pide (sección 4).
- ✏️ Confirmar la declaración de otros concursos (sección 6).
