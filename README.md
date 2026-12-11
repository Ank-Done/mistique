# Mistique

**La plataforma de cobro CoDi que cambia de forma según tu negocio.** Hackatón México 2026 · API CoDi de [pey](https://docs.pey.mx) · Rust.

Un solo motor de cobro (QR CoDi, notificación al celular, enlace de pago, webhooks firmados, conciliación) que se transforma por giro:

| Giro | Módulos | Qué pasa cuando entra el pago CoDi |
|---|---|---|
| ✚ Hospital / Clínica | Agenda de citas, cuentas de pacientes, nómina y pagos | La cita se confirma sola; la cuenta se salda |
| ✎ Escuela / Academia | Colegiaturas (becas, recargos, cobro masivo), clases individuales, nómina docente | La colegiatura se marca pagada; la clase se aparta |
| ♨ Restaurante | Mesas y comandas, inventario por receta | La mesa se libera; el inventario ya se descontó |
| ◆ Gimnasio / Estudio | Membresías, clases con cupo | Membresía al corriente |
| ✦ Servicios / Comercio | Caja, directorio, gastos | Comprobante automático |

Todos los giros comparten **caja CoDi**, **comprobantes CFDI-ready automáticos** (PDF con importe con letra y referencia CoDi) y un **tablero en vivo** (Server-Sent Events) con el ahorro en comisiones frente a una terminal de tarjeta.

## Arquitectura

```
crates/
  mistique/               ← construido en el hackatón
    src/pey.rs            cliente API CoDi (QR, PN, links, transacciones, cuentas CLABE)
    src/webhook.rs        Standard Webhooks (HMAC-SHA256) + idempotencia
    src/cobros.rs         motor de cobros, registro de pagos, reacciones por giro, conciliador
    src/giros.rs          las "formas": módulos + vocabulario por giro
    src/modulos/          agenda, cargos, egresos, mesas, inventario
    src/voz.rs            estudio de grabación (narrador del video)
    migrations/           esquema SQLite
    templates/ static/    interfaz (sin CDNs)
  mistique-facturacion/   ← PRE-EXISTENTE (declarado): PDF CFDI-ready, importe con letra, comisiones
tools/voz/                pipeline del narrador (estilo + clon de voz)
docs/                     postulación, guion del video, convenciones
```

## Correr

```bash
cp .env.example .env            # llena PEY_API_KEY, PEY_WEBHOOK_SECRET, claves y TUNNEL_TOKEN
docker compose up -d --build    # app en 127.0.0.1:8090 + túnel Cloudflare
./dev.sh cargo test             # pruebas (Rust dentro de Docker)
```

Webhook a registrar en el portal de pey (Desarrollador → engrane de la API key): `https://<tu-dominio>/webhooks/pey`.

## Seguridad

- La llave de pey y el secreto del webhook sólo viven en `.env` del servidor (nunca en el repo ni en el navegador).
- Sesiones firmadas (HMAC), CSRF, límites de uso por sesión, tope de notificaciones diarias, contenedor de solo lectura.
- Modo demo: CoDi cobra como máximo `TOPE_DEMO` (por defecto $0.01). Sólo el dueño puede apagarlo.
- Datos demo ficticios, sin celulares: ninguna notificación llega a terceros.
