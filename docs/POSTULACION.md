# Mistique · Postulación al Hackatón México 2026

> Textos listos para copiar al portal. Revisa los campos marcados con ✏️.

## 1. Nombre

**Mistique** — la plataforma de cobro CoDi que cambia de forma según tu negocio.

## 2. Descripción (≤ 500 palabras)

En México, millones de negocios cobran con efectivo, transferencias que hay que revisar a mano o terminales que se quedan con 3–4 % más IVA de cada venta. Cada giro, además, cobra distinto: un hospital necesita confirmar citas y saldar cuentas de pacientes; una escuela persigue colegiaturas cada mes; un restaurante cobra mesa por mesa y pierde control del inventario. Hoy eso significa un software distinto por giro, y casi ninguno habla CoDi.

**Mistique es un solo motor de cobro CoDi que toma la forma de cada negocio.** El usuario dice qué es —hospital, escuela, restaurante, gimnasio o servicios— y Mistique enciende los módulos, el vocabulario y, sobre todo, la *reacción* a cada pago:

- **Hospital:** el anticipo de una cita se pide por notificación CoDi al celular del paciente; cuando pey confirma el pago, la cita pasa sola de “por pagar” a “confirmada”. Cuentas de hospitalización con abonos por QR, nómina, transferencias y servicios externos (laboratorio, imagenología) con layout de dispersión para la banca del hospital.
- **Escuela:** colegiaturas del mes generadas con becas y recargos, y **cobro masivo**: una notificación CoDi por tutor. Clases individuales que se apartan al pagar.
- **Restaurante:** cada mesa abre su comanda; cada platillo descuenta sus insumos por receta; “pedir la cuenta” convierte el total con propina en un QR CoDi en la mesa. Al pagarse, la mesa se libera y se emite el comprobante.
- **Gimnasio y servicios:** membresías, clases con cupo y caja rápida.

**Cómo usa la API de pey (producción):**
1. `POST /codi/qr` — QR CoDi con concepto, referencia numérica, vigencia y metadata; también QR de monto libre (multipago) para propinas.
2. `POST /codi/pn` — notificación de cobro al celular (citas, colegiaturas, cobro masivo).
3. `POST /payment-link/create` — enlace de pago para WhatsApp/correo.
4. **Webhooks** `codi.qr.payment_received`, `codi.pn.payment_received` y `payment_link.status_updated`, verificados con firma Standard Webhooks (HMAC-SHA256, tolerancia de 5 min, idempotencia por `webhook-id` y por `transactionId`).
5. **Conciliación activa** como respaldo: `GET /transaction/codi/qr/{id}`, `GET /transaction/{id}` y `GET /payment-link/{id}`.
6. `POST /bank-account` / `GET /bank-account/{id}` — cada negocio registra **su propia CLABE**; los cobros se depositan ahí (`bankAccountId`), nunca en una cuenta de Mistique.

Al confirmarse un pago, Mistique ejecuta la reacción del giro, emite un **comprobante CFDI-ready** (con importe con letra y la referencia CoDi) y lo muestra en vivo en el tablero por Server-Sent Events. El tablero calcula cuánto se ahorró el negocio frente a una terminal de tarjeta.

**Técnica:** Rust (axum, tokio, sqlx/SQLite), un solo binario de ~15 MB, plantillas del lado del servidor, QR generado en Rust, sesiones firmadas, CSRF, límites de uso para proteger la cuenta pey, contenedor de solo lectura y túnel de Cloudflare. Pruebas automatizadas, incluido el vector oficial de Standard Webhooks.

**Impacto:** cero comisión por transacción, conciliación automática y una herramienta que se adapta al negocio en lugar de obligar al negocio a adaptarse a ella.

## 3. Demo pública

- URL: **https://mistique-frentefrio.online**
- Usuario: `jurado` · Clave: ✏️ (valor de `DEMO_CLAVE` en `.env`)
- Las organizaciones están en *modo demo*: el concepto conserva su monto real pero CoDi cobra **$0.01**, para que el jurado pueda pagar de verdad sin gastar.

## 4. Video

**Video (2:49):** https://github.com/Ank-Done/mistique/releases/download/v1.0-hackaton/mistique-demo-1080p.mp4 ✏️ (súbelo también donde pida el portal: YouTube/Drive). Guion de narración: `tools/voz/guion_base.md` (reescrito en el estilo del autor por `tools/voz/escribir_guion.py`).

## 5. Repositorio

Privado en GitHub: `Ank-Done/mistique`. ✏️ Dar acceso de lectura a la cuenta que indique el portal.

## 6. Componentes pre-existentes y de terceros (declaración)

**Pre-existente, del equipo (antes del 14 de noviembre de 2026):** el crate `crates/mistique-facturacion` se adaptó del motor de facturación de Ankin Cloud, un proyecto anterior del mismo autor:
- `pdf/mod.rs`, `pdf/afm.rs`, `pdf/invoice.rs`: lienzo PDF y comprobante de pago *CFDI-ready* (de `ankin-core::pdf`). Durante el hackatón se agregó el importe con letra, la referencia CoDi y la identidad Mistique.
- `letra.rs`: cantidad con letra (de `ankin-finance::words`).
- `comisiones.rs`: estimador de comisiones de tarjeta (de `ankin-finance::fees`).
- `dinero.rs`: formato de montos (de `ankin-core::util`/`text`).

**Construido durante el hackatón:** todo el crate `crates/mistique`: integración con la API CoDi de pey (cliente, webhooks firmados, conciliación, cuentas CLABE), motor de cobros y reacciones por giro, sistema de giros/módulos, agenda, colegiaturas y cargos, egresos y nómina, mesas, comandas e inventario por receta, tablero en vivo, comprobantes automáticos, estudio de voz y despliegue.

**Terceros (código abierto):** Rust y crates públicos (axum, tokio, sqlx, minijinja, reqwest, printpdf, qrcode, hmac, sha2, chrono, rust_decimal, ulid, entre otros; ver `Cargo.lock`), SQLite, Docker, Cloudflare Tunnel. La narración del video usa un clon de la voz del propio autor (ver `tools/voz/README.md`).

Herramientas de IA: se usó Claude (Anthropic) como asistente de programación.

## 7. Instrucciones de prueba (≤ 1000 palabras)

1. Entra a https://mistique-frentefrio.online con el usuario `jurado` y la clave de arriba.
2. **Mis negocios** muestra cuatro formas de Mistique sobre el mismo motor: *Hospital Valle Alto*, *Colegio Aurora*, *La Frontera Cocina* y *Pulso Estudio*. Abajo, en **“¿Qué es tu negocio?”**, puedes crear uno nuevo: escribe un nombre, elige un giro y Mistique se transforma.
3. **Cobro por QR (cualquier negocio):** botón **“Cobrar con CoDi”** → canal *QR CoDi* → elige un atajo del catálogo → **Crear cobro CoDi**. El QR lo emite pey (`POST /codi/qr`). Escanéalo desde la app de tu banco (sección CoDi / cobro QR) y autoriza: en modo demo se cobran $0.01. En segundos la pantalla cambia a **✓ PAGADO**, aparece el comprobante PDF y el tablero lo anuncia en vivo. “🖥 Mostrar al cliente” abre la vista para la pantalla del mostrador.
4. **Notificación al celular:** en la caja elige *Al celular*, escribe **tu** número de 10 dígitos (registrado en CoDi en tu banco) y crea el cobro. Te llega la solicitud de pago CoDi; al autorizarla, el cobro se confirma solo.
5. **Hospital Valle Alto → Agenda de citas:** las citas “por pagar” tienen **Cobrar anticipo con CoDi**. Paga y observa cómo la cita se vuelve *confirmada* sin tocar nada.
6. **Colegio Aurora → Colegiaturas:** colegiaturas del mes con becas aplicadas. Selecciona varias y usa **Cobro masivo por notificación CoDi**; en modo demo se envían a un *celular de prueba* que escribes tú (los alumnos son ficticios). Cada pago salda su colegiatura.
7. **La Frontera Cocina → Mesas:** abre una mesa, agrega platillos (el inventario se descuenta por receta; revisa *Inventario*), **Pedir la cuenta** con propina → QR CoDi en la mesa. Al pagar, la mesa se libera.
8. **Comprobantes:** cada pago genera un comprobante CFDI-ready en PDF con importe con letra y referencia CoDi.
9. **Configuración:** cambia el giro de un negocio y mira cómo cambian los módulos. Verás también el estado de la integración (API en producción, webhook firmado) y el registro de CLABE propia del negocio.

Notas: los datos de personas son ficticios y no tienen celular, así que ninguna notificación llega a terceros. Hay límites de uso por sesión para proteger la cuenta. Si un webhook tarda, Mistique consulta a pey cada pocos segundos; el botón “Consultar a pey ahora” fuerza la conciliación.

## 8. Integrantes

✏️ Lista final (debe coincidir con el portal).
