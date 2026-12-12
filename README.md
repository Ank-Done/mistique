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

## Escritorio (modo local, un solo ejecutable)

Para empresas que quieren correr Mistique en su propio equipo: un archivo, sin instalar nada.

| Archivo | Dónde corre |
|---|---|
| `mistique-windows-x64.exe` | Windows 10/11 (doble clic) |
| `mistique-linux-x64` | Linux x86-64 (estático, cualquier distribución) |
| `mistique-linux-arm64` | Raspberry Pi 3/4/5 (64 bits), servidores ARM, Android con Termux |

```bash
tools/escritorio/construir.sh       # compila los tres en Docker → dist/ + SHA256SUMS
```

- Plantillas y estáticos van **dentro** del binario (`--features embebido`, `src/activos.rs`); el servidor y
  el desarrollo los siguen leyendo del disco (`ASSETS_DIR`). Si `ASSETS_DIR` está definido, el disco manda.
- Al abrirlo (`src/escritorio.rs`): crea la base en `%APPDATA%\Mistique` (Windows) o
  `~/.local/share/mistique` (Linux; `$XDG_DATA_HOME`, `DATA_DIR` o `--datos` la cambian), aplica migraciones,
  siembra los negocios demo, genera la clave de `admin` (en `secretos.env`), imprime URL y accesos,
  los guarda en `credenciales.txt` y abre el navegador en `http://127.0.0.1:8080/entrar`.
- `--red`: escucha en toda la red local e imprime la URL y un **QR** para entrar desde celulares y tabletas
  en la misma Wi-Fi. `--puerto N`, `--sin-navegador`, `--servidor`, `--ayuda`.
- Llaves de pey opcionales: `mistique.env` (o `.env`) junto al ejecutable o en la carpeta de datos con
  `PEY_API_KEY=...`. Sin llave, modo demo («sin llave»).
- Limitaciones: los **webhooks** de pey no pueden llegar a un equipo local; los pagos se confirman con la
  **conciliación activa** (consulta a pey cada 8 s los cobros recientes, cada ~2 min hasta 24 h). El `.exe`
  no está firmado: Windows SmartScreen pide «Más información → Ejecutar de todas formas». No hay binario
  para macOS ni iOS: ahí (y en cualquier dispositivo con navegador) se usa la versión web instalable (PWA)
  o el modo `--red` de otro equipo.
- La imagen de producción incluye los tres binarios en `/app/descargas` (página `/descargas`). Para un
  despliegue rápido sin compilarlos: `docker build --build-arg ESCRITORIO=0 ...`.

## Seguridad

- La llave de pey y el secreto del webhook sólo viven en `.env` del servidor (nunca en el repo ni en el navegador).
- Sesiones firmadas (HMAC), CSRF, límites de uso por sesión, tope de notificaciones diarias, contenedor de solo lectura.
- Modo demo: CoDi cobra como máximo `TOPE_DEMO` (por defecto $0.01). Sólo el dueño puede apagarlo.
- Datos demo ficticios, sin celulares: ninguna notificación llega a terceros.
