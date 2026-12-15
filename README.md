<div align="center">

<img src="crates/mistique/static/iconos/mistique.svg" width="96" alt="Logotipo de Mistique">

# Mistique

### La plataforma de cobro CoDi que **cambia de forma** según tu negocio.

Hospital · Escuela · Restaurante · Gimnasio · Servicios a domicilio — un solo motor de cobro, muchas formas.

[![Hackatón México 2026](https://img.shields.io/badge/Hackat%C3%B3n%20M%C3%A9xico-2026-D4163C?style=for-the-badge)](https://hackatonmexico.com/)
[![CoDi con pey](https://img.shields.io/badge/CoDi-API%20de%20pey-4D7CFF?style=for-the-badge)](https://docs.pey.mx)
[![Rust](https://img.shields.io/badge/Rust-2024-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![En producción](https://img.shields.io/badge/en%20producci%C3%B3n-en%20vivo-2EDB8F?style=for-the-badge)](https://mistique-frentefrio.online)

**[🌐 En producción](https://mistique-frentefrio.online)** ·
**[🎬 Ver el video (2:55)](https://mistique-frentefrio.online/medios/mistique.mp4)** ·
**[⬇️ Descargas para escritorio](https://github.com/Ank-Done/mistique/releases/tag/v1.0-hackaton)**

<br>

<img src="docs/media/presentacion-3d.webp" width="900" alt="Página de presentación: un objeto 3D cambia de forma entre cruz de hospital, birrete, cubreplatos, mancuerna y casa">

</div>

---

## 🎬 El video

<div align="center">
<a href="https://mistique-frentefrio.online/medios/mistique.mp4">
  <img src="docs/media/portada-video.webp" width="860" alt="Cuadro del video, grabación real en producción: el folio que muestra la app del banco es el mismo ID que guardó Mistique">
</a>
<br>
<sub><b>▶ Clic para ver el video completo</b> · 2:55 · narrado en español de México · <a href="https://github.com/Ank-Done/mistique/releases/download/v1.0-hackaton/mistique-1080p.mp4">copia en 1080p</a></sub>
</div>

<br>

<table>
<tr>
<td width="50%"><img src="docs/media/gancho.webp" alt="Apertura: ¿Cuánto te cuesta cobrar? El 2–4 % de comisión se rompe"><br><sub><b>01 · El gancho</b>: cada pago con tarjeta se lleva 2–4 %.</sub></td>
<td width="50%"><img src="docs/media/cierre.webp" alt="Cierre: Un negocio. Muchas formas. Una sola manera de cobrar."><br><sub><b>10 · Cierre</b>: un negocio, muchas formas, una sola manera de cobrar.</sub></td>
</tr>
</table>

**Real y recreación.** La escena del cobro usa una grabación hecha en producción: pey emite el QR, el banco lo lee con el mismo
folio y el cliente lo rechaza. La parte del pago confirmado es una recreación rotulada en pantalla, con un webhook firmado por
nosotros en una instancia local.

El video se hizo con código en este repositorio (`tools/video/remotion`): escenas 3D con
three.js, mascota pixel art original, música y efectos de sonido sintetizados (sin pistas con derechos de terceros) y
subtítulos animados palabra por palabra. Se sincroniza solo con la narración (`tools/voz`).

---

## 🧪 Pruébalo (cobros reales)

Mistique corre en **producción** en https://mistique-frentefrio.online: cada cobro se crea en el ambiente
productivo de pey por el monto que se ve en pantalla.

- **Acceso del jurado:** usuario `jurado`; la clave se entrega en el formulario de la postulación (no está en este repositorio).
- **Para probar con poco dinero:** en **Caja** (botón «Cobrar con CoDi») escribe un monto pequeño, por ejemplo **$1.00**
  (o marca «QR de monto libre»), y págalo desde la app de tu banco. Para la notificación al celular, escribe **tu
  propio** número en el cobro.
- **Es dinero real:** lo que pagues llega por CoDi (transferencia SPEI) a la cuenta bancaria ligada a la llave de pey (tu banco muestra el beneficiario antes de autorizar);
  los negocios de ejemplo no tienen CLABE propia.
- Guía completa paso a paso: [`docs/POSTULACION.md`](docs/POSTULACION.md) · [Aviso de privacidad](https://mistique-frentefrio.online/privacidad)

---

## ⚡ El cobro CoDi, de punta a punta

<div align="center">
<img src="docs/media/flujo-codi.webp" width="900" alt="Escena del cobro: grabación real del QR CoDi leído por la app del banco con el mismo folio y rechazado; después, recreación rotulada del webhook firmado, el comprobante y la cita confirmada">
</div>

```mermaid
sequenceDiagram
    autonumber
    participant N as 🏥 Negocio (Mistique)
    participant P as pey · API CoDi
    participant B as 🏦 Banco del cliente
    participant C as 📱 Cliente
    N->>P: POST /codi/pn (o /codi/qr) · monto, concepto, referencia, CLABE del negocio
    P->>B: Mensaje de Cobro CoDi (SPEI)
    B->>C: Notificación en la app del banco
    C->>B: Revisa el monto y autoriza
    B-->>P: Pago liquidado por SPEI
    P-->>N: Webhook firmado (Standard Webhooks · HMAC-SHA256)
    N->>N: Verifica firma + idempotencia → registra el pago
    N->>N: Reacción del giro: cita confirmada · colegiatura pagada · mesa liberada
    N-->>C: Comprobante CFDI-ready (PDF) y tablero en vivo (SSE)
    Note over N,P: Respaldo: la conciliación activa consulta a pey cada 8 s
    Note over N: Sin pago al terminar la vigencia → cobro vencido, se puede cobrar de nuevo
```

| Endpoint de pey | Para qué lo usa Mistique |
|---|---|
| `POST /codi/qr` | QR CoDi con concepto, referencia y vigencia; también QR de monto libre para propinas |
| `POST /codi/pn` | Notificación de cobro al celular: citas, colegiaturas y cobro masivo al celular registrado de cada cliente (hasta 60 por lote) |
| `POST /payment-link/create` | Enlace de pago para WhatsApp o correo |
| Webhooks `codi.qr.payment_received` · `codi.pn.payment_received` · `payment_link.status_updated` | Confirmación firmada y verificada (tolerancia de 5 min, idempotencia por `webhook-id` y `transactionId`) |
| `GET /transaction/…` · `GET /payment-link/{id}` | Conciliación activa de respaldo: el conciliador (`cobros.rs`) consulta a pey cada ~8 s los cobros pendientes |
| `POST /bank-account` | Cada negocio registra **su propia CLABE** y sus cobros se depositan directo ahí; sin CLABE activa, llegan a la cuenta ligada a la llave de pey |

---

## 🦎 Una forma por negocio

<table>
<tr>
<td width="58%"><img src="docs/media/presentacion.webp" alt="Página principal de Mistique"></td>
<td width="42%">

| Giro | Cuando entra el pago CoDi |
|---|---|
| ✚ **Hospital** | La cita se confirma sola; la cuenta del paciente se salda |
| ✎ **Escuela** | La colegiatura se marca pagada (becas, recargos, cobro masivo) |
| ♨ **Restaurante** | La mesa se libera; el inventario ya se descontó por receta |
| ◆ **Gimnasio** | Membresía al corriente; la clase se aparta |
| ⌂ **A domicilio** | El técnico cobra en la puerta; el mapa se actualiza solo |

</td>
</tr>
</table>

**Crea tu Mistique** (`/crear`): un asistente te hace unas preguntas (¿agendas citas?, ¿cobras
mensualidades?, ¿vas a domicilio?) y arma tu sistema con los **plugins que sí necesitas**, explicándote por qué.

<div align="center">
<img src="docs/media/tablero.webp" width="900" alt="Tablero del hospital: cobrado hoy, comisiones ahorradas, en vivo">
</div>

---

## ✦ Hazlo tuyo: un escritorio tuneado como Linux

Cada negocio personaliza Mistique como un escritorio Linux tuneado: paleta, tipografías, barra de estado tipo
polybar/waybar, decoraciones de ventana tipo i3, mosaico con huecos, grano, scanlines, fondos, **sprites pixel art**,
una tarjeta tipo `neofetch` y fichas del tablero que se arrastran. Todo cambia al instante y se exporta como un
*dotfile* (`mistique.estilo.json`).

<div align="center">
<img src="docs/media/estilos.webp" width="900" alt="Montaje de estilos del video: Diva Digital, Gran Travesía, Papel y más">
</div>

<table>
<tr>
<td width="50%"><img src="docs/media/tema-fosforo.webp" alt="Estilo Fósforo: terminal verde con bordes ASCII"><br><sub><b>Fósforo</b>: terminal verde, bordes ASCII, scanlines.</sub></td>
<td width="50%"><img src="docs/media/tema-gran-travesia.webp" alt="Estilo Gran Travesía: pergamino, mapa del tesoro y carteles SE BUSCA"><br><sub><b>Gran Travesía</b>: pergamino, mapa del tesoro y carteles «SE BUSCA».</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/media/editor-estilo.webp" alt="Editor de estilo con 12 estilos listos, verificador de contraste y neofetch"><br><sub><b>Editor</b> (<code>/o/{negocio}/estilo</code>): 12 estilos, verificador de contraste WCAG, importar/exportar.</sub></td>
<td width="50%"><img src="docs/media/paleta.webp" alt="Paleta de comandos Ctrl+K para cambiar de estilo"><br><sub><b>Ctrl + K</b>: paleta de comandos para cambiar de estilo desde cualquier página.</sub></td>
</tr>
</table>

- **12 estilos listos:** Mistique, Brasa, Fiordo, Medianoche, Malvavisco, Papel, Fósforo, Neón CDMX, Riso,
  Alto contraste y las vitrinas **Diva Digital** y **Gran Travesía**. Todos pasan contraste ≥ 4.5:1 (con prueba automática).
- **Sprites propios:** cada negocio sube sus imágenes (PNG/GIF/JPEG/WebP/SVG, verificadas por sus bytes y servidas con
  CSP sandbox) y las coloca como stickers, mascota o fondo.
- **Seguro por diseño:** el JSON pasa por una lista blanca; ningún texto del usuario llega a `<style>`.

---

## 💻 Córrelo donde quieras

<table>
<tr>
<td width="60%"><img src="docs/media/descargas.webp" alt="Página de descargas con Windows, Linux y Raspberry Pi"></td>
<td width="40%">

| | Archivo |
|---|---|
| 🪟 Windows 10/11 | `mistique-windows-x64.exe` |
| 🐧 Linux x86-64 | `mistique-linux-x64` |
| 🍓 Raspberry Pi · ARM · Android (Termux) | `mistique-linux-arm64` |
| 📱 Celular, tableta, Mac, cualquier navegador | App web instalable (PWA) |

**[⬇️ Descargar de Releases](https://github.com/Ank-Done/mistique/releases/tag/v1.0-hackaton)** o desde
[`/descargas`](https://mistique-frentefrio.online/descargas).

</td>
</tr>
</table>

Un **solo archivo** de ~17 MB con todo adentro. Al abrirlo crea su base de datos, siembra los negocios de ejemplo,
imprime los accesos y abre el navegador en la página de entrada. Con `--red`, los celulares de la misma Wi-Fi
entran escaneando un **QR** que aparece en la consola.

<table>
<tr>
<td width="50%"><img src="docs/media/escritorio-windows.webp" alt="Mistique corriendo localmente en Windows tras iniciar sesión"><br><sub>El <code>.exe</code> corriendo en Windows, sesión iniciada.</sub></td>
<td width="50%"><img src="docs/media/presentacion-movil.webp" alt="Mistique en un celular"><br><sub>En el celular, como app instalable.</sub></td>
</tr>
</table>

---

## 🧰 Más allá de CoDi

Herramientas con su fuente oficial, en el módulo **Conectores de pago**: validador de **CLABE** (dígito
verificador), **referencias bancarias**, **CEP de Banxico** (comprobante electrónico de pago SPEI), borrador del
**complemento de pago (REP 2.0)** para el SAT, comparador de costos y un catálogo honesto de rieles de pago (SPEI,
DiMo y más) con lo que cada uno requiere.

<div align="center">
<img src="docs/media/caja-codi.webp" width="860" alt="Caja CoDi: cobrar con QR, notificación al celular o enlace">
</div>

---

## 🏗️ Arquitectura

```mermaid
flowchart LR
    subgraph Clientes
      W[🌐 Navegador / PWA]
      M[📱 Celular en la Wi-Fi]
      E[🪟 .exe · 🐧 Linux · 🍓 ARM]
    end
    subgraph Mistique["Mistique · un binario en Rust"]
      AX[axum + minijinja<br/>plantillas embebidas]
      EST[Motor de estilo]
      COB[Motor de cobros<br/>reacciones por giro]
      WH[Webhooks firmados<br/>+ conciliación]
      DB[(SQLite)]
      PDF[Comprobantes PDF<br/>CFDI-ready]
    end
    PEY[pey · API CoDi]
    BX[Banxico · SPEI / CoDi]
    W & M & E --> AX
    AX --> EST & COB
    COB --> DB & PDF
    COB -- cobro QR / PN / link --> PEY
    PEY -- webhook HMAC --> WH --> COB
    PEY <--> BX
```

```
crates/
  mistique/                  ← construido en el hackatón
    src/pey.rs               cliente de la API CoDi (QR, PN, links, transacciones, cuentas CLABE)
    src/webhook.rs           Standard Webhooks (HMAC-SHA256) + idempotencia
    src/cobros.rs            motor de cobros, reacciones por giro, conciliador
    src/giros.rs             las «formas»: módulos, plugins y vocabulario por giro
    src/asistente.rs         «Crea tu Mistique»: preguntas → plugins
    src/estilos.rs           motor de estilo (temas, sprites, mosaico, saneador)
    src/presentacion.rs      página pública, PWA y descargas
    src/activos.rs           plantillas/estáticos embebidos (feature `embebido`)
    src/escritorio.rs        modo local: datos, accesos, navegador, --red con QR
    src/modulos/             agenda, cargos, egresos, mesas, inventario, mapa, conectores
    migrations/ templates/ static/
  mistique-facturacion/      ← PRE-EXISTENTE (declarado): PDF CFDI-ready, importe con letra, comisiones
tools/
  voz/                       narración: Piper es_MX + conversión de timbre a la voz del autor
  video/remotion/            el video: escenas 3D, música y SFX generados, subtítulos
  escritorio/                compilación cruzada Windows / Linux / ARM en Docker
docs/                        postulación, convenciones y medios del README
```

**En números:** ~17 500 líneas de Rust · más de 120 pruebas automáticas (incluido el vector oficial de Standard
Webhooks) · `clippy` sin advertencias · binario de ~17 MB · contenedor de solo lectura.

---

## 🚀 Correr

```bash
cp .env.example .env            # llena PEY_API_KEY, PEY_WEBHOOK_SECRET, claves y TUNNEL_TOKEN
docker compose up -d --build    # app en 127.0.0.1:8090 + túnel de Cloudflare
./dev.sh cargo test             # pruebas (Rust dentro de Docker, no hace falta instalarlo)
```

Webhook a registrar en el portal de pey (Desarrollador → engrane de la API key): `https://<tu-dominio>/webhooks/pey`.

<details>
<summary><b>Escritorio: compilar y opciones del modo local</b></summary>

```bash
tools/escritorio/construir.sh       # compila los tres en Docker → dist/ + SHA256SUMS
```

- Plantillas y estáticos van **dentro** del binario (`--features embebido`, `src/activos.rs`); el servidor y
  el desarrollo los siguen leyendo del disco (`ASSETS_DIR`). Si `ASSETS_DIR` está definido, el disco manda.
- Al abrirlo (`src/escritorio.rs`): crea la base en `%APPDATA%\Mistique` (Windows) o
  `~/.local/share/mistique` (Linux; `$XDG_DATA_HOME`, `DATA_DIR` o `--datos` la cambian), aplica migraciones,
  siembra los negocios de ejemplo, genera la clave de `admin` (en `secretos.env`), imprime URL y accesos,
  los guarda en `credenciales.txt` y abre el navegador en `http://127.0.0.1:8080/entrar`.
- `--red`: escucha en toda la red local e imprime la URL y un **QR** para entrar desde celulares y tabletas
  en la misma Wi-Fi. `--puerto N`, `--sin-navegador`, `--servidor`, `--ayuda`.
- Llaves de pey opcionales: `mistique.env` (o `.env`) junto al ejecutable o en la carpeta de datos con
  `PEY_API_KEY=...`. Sin llave la app abre, pero no puede crear cobros CoDi.
- Limitaciones: los **webhooks** de pey no pueden llegar a un equipo local; los pagos se confirman con la
  **conciliación activa** (consulta a pey cada 8 s los cobros recientes, cada ~2 min hasta 24 h). El `.exe`
  no está firmado: Windows SmartScreen pide «Más información → Ejecutar de todas formas». No hay binario
  para macOS ni iOS: ahí (y en cualquier dispositivo con navegador) se usa la versión web instalable (PWA)
  o el modo `--red` de otro equipo.
- La imagen de producción incluye los tres binarios en `/app/descargas` (página `/descargas`). Para un
  despliegue rápido sin compilarlos: `docker build --build-arg ESCRITORIO=0 ...`.

</details>

<details>
<summary><b>El video y la voz: cómo se regeneran</b></summary>

```bash
cd tools/voz && ./run.sh construir-vc && ./run.sh convertir   # narración (≈11 min en CPU)
cd tools/video/remotion && npm run render                      # video final (≈10 min)
```

Ver `tools/voz/README.md` y `tools/video/remotion/README.md`.

</details>

---

## 🔒 Seguridad

- La llave de pey y el secreto del webhook sólo viven en `.env` del servidor (nunca en el repo ni en el navegador).
- Sesiones firmadas (HMAC), CSRF y verificación de `Origin`, límites de uso por sesión, tope de notificaciones diarias, contenedor de solo lectura.
- Cada usuario de negocio sólo ve su negocio; el estilo, las imágenes y los cobros están aislados por negocio (con pruebas).
- Cobros por el monto real, en el ambiente productivo de pey. Los datos de ejemplo son ficticios y no tienen celulares: ninguna notificación llega a terceros.
- Webhooks de pey firmados (Standard Webhooks) en `/webhooks/pey`; la conciliación activa cada ~8 s es el respaldo si un aviso se retrasa o se pierde.
- [Aviso de privacidad](https://mistique-frentefrio.online/privacidad).

---

## 👤 Autor

**Francisco González González** · [GitHub @Ank-Done](https://github.com/Ank-Done) · [LinkedIn](https://www.linkedin.com/in/francisco-gonz%C3%A1lez-gonz%C3%A1lez-2331602b0)

---

## 📜 Créditos y licencias

- **CoDi** es una plataforma del Banco de México; la integración usa la API CoDi de **[pey](https://pey.mx)**.
- **En la aplicación:** three.js (MIT) · Leaflet (BSD-2-Clause) con mosaicos y buscador de OpenStreetMap (datos ODbL, © colaboradores
  de OpenStreetMap) · JetBrains Mono, IBM Plex Mono y Space Grotesk (SIL OFL 1.1) · crates de Rust (ver `Cargo.lock`).
- **En el video** (`tools/`, fuera de la aplicación): Remotion (licencia propia: gratuita para personas y equipos de hasta 3 personas;
  4 o más requieren *Company License*) · three.js, React Three Fiber y drei (MIT) · puppeteer-core (Apache-2.0) · ffmpeg.
- **En la narración:** Piper (código GPL-3.0, sólo se ejecuta) con la voz `es_MX-claude-high` (dataset Apache-2.0) · kNN-VC (MIT),
  que le da el timbre de la voz del propio autor. Coqui XTTS-v2 (CPML, no comercial) sólo se usó en experimentos; no está en la narración final.
- Declaración completa de terceros y licencias: [`docs/POSTULACION.md`](docs/POSTULACION.md), sección 6.
- Sprites, mascota, música y efectos de sonido: originales, hechos para este proyecto.
- `crates/mistique-facturacion` es código pre-existente del autor, declarado en `docs/POSTULACION.md`.
- Se usó Claude (Anthropic) como asistente de programación.

<div align="center">
<br>
<b>Un negocio. Muchas formas. Una sola manera de cobrar.</b><br>
<sub>Cobra con CoDi · cobra con pey</sub>
</div>
