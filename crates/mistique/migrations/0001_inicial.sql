-- Mistique: esquema inicial (SQLite). Montos en centavos (INTEGER). Fechas ISO-8601 en hora de CDMX.

-- Una organización = un negocio cliente de Mistique. `giro` decide qué módulos ve.
CREATE TABLE orgs (
    id            TEXT PRIMARY KEY,               -- slug: 'hospital-san-rafael'
    nombre        TEXT NOT NULL,
    giro          TEXT NOT NULL,                  -- hospital | escuela | restaurante | gimnasio | servicios
    rfc           TEXT NOT NULL DEFAULT '',
    razon_social  TEXT NOT NULL DEFAULT '',
    color         TEXT NOT NULL DEFAULT '#7C5CFF',
    -- Cuenta CLABE propia del negocio registrada en pey (POST /bank-account). Los cobros CoDi
    -- se depositan ahí, nunca en una cuenta de Mistique.
    clabe         TEXT NOT NULL DEFAULT '',
    pey_bank_account_id TEXT NOT NULL DEFAULT '',
    pey_bank_status     TEXT NOT NULL DEFAULT '',  -- PENDING | PROCESSING | ACTIVE | ERROR
    -- Modo demostración: el monto cobrado por CoDi se limita a `tope_demo_c`.
    modo_demo     INTEGER NOT NULL DEFAULT 1,
    creado        TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Personas a las que se cobra: pacientes, alumnos (con tutor), comensales, socios, clientes.
CREATE TABLE clientes (
    id        INTEGER PRIMARY KEY,
    org_id    TEXT NOT NULL REFERENCES orgs(id),
    nombre    TEXT NOT NULL,
    telefono  TEXT NOT NULL DEFAULT '',            -- 10 dígitos: destino de notificaciones CoDi
    email     TEXT NOT NULL DEFAULT '',
    rfc       TEXT NOT NULL DEFAULT '',
    tutor     TEXT NOT NULL DEFAULT '',            -- escuela: madre/padre/tutor que paga
    grupo     TEXT NOT NULL DEFAULT '',            -- escuela: grado/grupo · hospital: aseguradora · gimnasio: plan
    beca_pct  INTEGER NOT NULL DEFAULT 0,          -- escuela: % de beca sobre colegiatura
    notas     TEXT NOT NULL DEFAULT '',
    creado    TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX clientes_org ON clientes(org_id);

-- Catálogo: consultas, estudios, colegiaturas, clases, platillos, membresías...
CREATE TABLE servicios (
    id            INTEGER PRIMARY KEY,
    org_id        TEXT NOT NULL REFERENCES orgs(id),
    nombre        TEXT NOT NULL,
    categoria     TEXT NOT NULL DEFAULT '',
    precio_c      INTEGER NOT NULL,
    duracion_min  INTEGER NOT NULL DEFAULT 0,      -- > 0 = se agenda
    activo        INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX servicios_org ON servicios(org_id);

-- Personal: médicos, enfermería, maestros, meseros, cocineros, entrenadores.
CREATE TABLE personal (
    id            INTEGER PRIMARY KEY,
    org_id        TEXT NOT NULL REFERENCES orgs(id),
    nombre        TEXT NOT NULL,
    rol           TEXT NOT NULL DEFAULT '',
    especialidad  TEXT NOT NULL DEFAULT '',
    salario_c     INTEGER NOT NULL DEFAULT 0,      -- mensual
    clabe         TEXT NOT NULL DEFAULT '',
    activo        INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX personal_org ON personal(org_id);

-- Agenda: citas médicas, clases individuales, clases de gimnasio. Se confirma al pagar.
CREATE TABLE citas (
    id           INTEGER PRIMARY KEY,
    org_id       TEXT NOT NULL REFERENCES orgs(id),
    cliente_id   INTEGER NOT NULL REFERENCES clientes(id),
    personal_id  INTEGER REFERENCES personal(id),
    servicio_id  INTEGER NOT NULL REFERENCES servicios(id),
    inicio       TEXT NOT NULL,                    -- 'YYYY-MM-DDTHH:MM'
    fin          TEXT NOT NULL,
    sala         TEXT NOT NULL DEFAULT '',         -- consultorio / salón / estudio
    estado       TEXT NOT NULL DEFAULT 'por_pagar',-- por_pagar | confirmada | completada | cancelada
    monto_c      INTEGER NOT NULL,
    cobro_id     TEXT,
    notas        TEXT NOT NULL DEFAULT '',
    creado       TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX citas_org_inicio ON citas(org_id, inicio);

-- Cuentas por cobrar: colegiaturas, inscripciones, membresías, cuentas hospitalarias.
CREATE TABLE cargos (
    id          INTEGER PRIMARY KEY,
    org_id      TEXT NOT NULL REFERENCES orgs(id),
    cliente_id  INTEGER NOT NULL REFERENCES clientes(id),
    concepto    TEXT NOT NULL,
    periodo     TEXT NOT NULL DEFAULT '',          -- '2026-12'
    monto_c     INTEGER NOT NULL,                  -- ya con beca aplicada
    recargo_c   INTEGER NOT NULL DEFAULT 0,
    vence       TEXT NOT NULL,                     -- 'YYYY-MM-DD'
    estado      TEXT NOT NULL DEFAULT 'pendiente', -- pendiente | pagado | cancelado
    cobro_id    TEXT,
    creado      TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX cargos_org_estado ON cargos(org_id, estado);

-- Un cobro CoDi creado en pey. canal: qr | pn (notificación al celular) | link.
CREATE TABLE cobros (
    id              TEXT PRIMARY KEY,              -- ULID de Mistique
    org_id          TEXT NOT NULL REFERENCES orgs(id),
    canal           TEXT NOT NULL,
    monto_c         INTEGER NOT NULL,              -- monto del concepto (real)
    monto_cobrado_c INTEGER NOT NULL,              -- monto enviado a CoDi (tope en modo demo; 0 = libre)
    concepto        TEXT NOT NULL,
    num_ref         TEXT NOT NULL DEFAULT '0',     -- referencia numérica CoDi (1-7 dígitos)
    telefono        TEXT NOT NULL DEFAULT '',
    cliente_id      INTEGER,
    pey_id          TEXT NOT NULL DEFAULT '',      -- IDC (qr) · transactionId (pn) · paymentLinkId (link)
    codi_folio      TEXT NOT NULL DEFAULT '',      -- pn: folio CoDi de Banxico (20 dígitos)
    qr_string       TEXT NOT NULL DEFAULT '',
    link_url        TEXT NOT NULL DEFAULT '',
    estado          TEXT NOT NULL DEFAULT 'pendiente', -- pendiente | pagado | expirado | error
    origen_tipo     TEXT NOT NULL DEFAULT 'caja',  -- caja | cita | cargo | comanda | multipago
    origen_id       INTEGER,
    expira_seg      INTEGER NOT NULL DEFAULT 0,
    error           TEXT NOT NULL DEFAULT '',
    pagado_en       TEXT,
    creado          TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX cobros_org_creado ON cobros(org_id, creado);
CREATE INDEX cobros_pey ON cobros(pey_id);
CREATE INDEX cobros_estado ON cobros(estado);

-- Pagos recibidos (un QR puede pagarse varias veces mientras no expire).
CREATE TABLE pagos (
    id              INTEGER PRIMARY KEY,
    cobro_id        TEXT NOT NULL REFERENCES cobros(id),
    transaction_id  TEXT NOT NULL UNIQUE,          -- ULID de pey: idempotencia
    monto_c         INTEGER NOT NULL,
    fuente          TEXT NOT NULL,                 -- webhook | conciliacion
    pagado_en       TEXT NOT NULL,
    raw             TEXT NOT NULL DEFAULT '{}'
);

-- Webhooks recibidos (webhook-id = llave de idempotencia de Standard Webhooks).
CREATE TABLE webhook_eventos (
    webhook_id  TEXT PRIMARY KEY,
    tipo        TEXT NOT NULL,
    recibido    TEXT NOT NULL DEFAULT (datetime('now')),
    payload     TEXT NOT NULL
);

-- Comprobantes CFDI-ready emitidos automáticamente al confirmarse un pago.
CREATE TABLE facturas (
    id            INTEGER PRIMARY KEY,
    org_id        TEXT NOT NULL REFERENCES orgs(id),
    folio         TEXT NOT NULL UNIQUE,
    cobro_id      TEXT REFERENCES cobros(id),
    cliente_nombre TEXT NOT NULL DEFAULT 'Público en general',
    cliente_rfc   TEXT NOT NULL DEFAULT 'XAXX010101000',
    cliente_email TEXT NOT NULL DEFAULT '',
    concepto      TEXT NOT NULL,
    monto_c       INTEGER NOT NULL,
    referencia    TEXT NOT NULL DEFAULT '',
    emitida       TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX facturas_org ON facturas(org_id);

-- Egresos: nómina, transferencias, servicios externos (laboratorio, imagenología), proveedores.
-- Registro y conciliación; la dispersión la hace el banco del negocio.
CREATE TABLE egresos (
    id           INTEGER PRIMARY KEY,
    org_id       TEXT NOT NULL REFERENCES orgs(id),
    tipo         TEXT NOT NULL,                    -- nomina | transferencia | servicio_externo | proveedor
    beneficiario TEXT NOT NULL,
    clabe        TEXT NOT NULL DEFAULT '',
    concepto     TEXT NOT NULL,
    monto_c      INTEGER NOT NULL,
    fecha        TEXT NOT NULL,                    -- 'YYYY-MM-DD'
    estado       TEXT NOT NULL DEFAULT 'programado', -- programado | pagado
    referencia   TEXT NOT NULL DEFAULT '',         -- clave de rastreo SPEI
    personal_id  INTEGER REFERENCES personal(id),
    creado       TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX egresos_org ON egresos(org_id, fecha);

-- Restaurante: insumos, recetas, mesas y comandas.
CREATE TABLE insumos (
    id       INTEGER PRIMARY KEY,
    org_id   TEXT NOT NULL REFERENCES orgs(id),
    nombre   TEXT NOT NULL,
    unidad   TEXT NOT NULL DEFAULT 'pz',           -- kg | l | pz
    stock    REAL NOT NULL DEFAULT 0,
    minimo   REAL NOT NULL DEFAULT 0,
    costo_c  INTEGER NOT NULL DEFAULT 0            -- por unidad
);
CREATE INDEX insumos_org ON insumos(org_id);

CREATE TABLE recetas (
    servicio_id INTEGER NOT NULL REFERENCES servicios(id),
    insumo_id   INTEGER NOT NULL REFERENCES insumos(id),
    cantidad    REAL NOT NULL,
    PRIMARY KEY (servicio_id, insumo_id)
);

CREATE TABLE movimientos_inventario (
    id         INTEGER PRIMARY KEY,
    org_id     TEXT NOT NULL REFERENCES orgs(id),
    insumo_id  INTEGER NOT NULL REFERENCES insumos(id),
    cantidad   REAL NOT NULL,                      -- + entrada / - salida
    motivo     TEXT NOT NULL,                      -- venta | compra | merma | ajuste
    comanda_id INTEGER,
    ts         TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE mesas (
    id      INTEGER PRIMARY KEY,
    org_id  TEXT NOT NULL REFERENCES orgs(id),
    nombre  TEXT NOT NULL,
    lugares INTEGER NOT NULL DEFAULT 4
);

CREATE TABLE comandas (
    id         INTEGER PRIMARY KEY,
    org_id     TEXT NOT NULL REFERENCES orgs(id),
    mesa_id    INTEGER NOT NULL REFERENCES mesas(id),
    mesero_id  INTEGER REFERENCES personal(id),
    estado     TEXT NOT NULL DEFAULT 'abierta',    -- abierta | por_cobrar | pagada | cancelada
    propina_pct INTEGER NOT NULL DEFAULT 0,
    cobro_id   TEXT,
    abierta    TEXT NOT NULL DEFAULT (datetime('now')),
    cerrada    TEXT
);
CREATE INDEX comandas_org_estado ON comandas(org_id, estado);

CREATE TABLE comanda_items (
    id          INTEGER PRIMARY KEY,
    comanda_id  INTEGER NOT NULL REFERENCES comandas(id),
    servicio_id INTEGER NOT NULL REFERENCES servicios(id),
    cantidad    INTEGER NOT NULL DEFAULT 1,
    precio_c    INTEGER NOT NULL
);

-- Bitácora en vivo (lo que se ve en el tablero y en el video demo).
CREATE TABLE bitacora (
    id       INTEGER PRIMARY KEY,
    org_id   TEXT NOT NULL,
    ts       TEXT NOT NULL DEFAULT (datetime('now')),
    tipo     TEXT NOT NULL,                        -- cobro | pago | agenda | inventario | factura | egreso | sistema
    mensaje  TEXT NOT NULL
);
CREATE INDEX bitacora_org ON bitacora(org_id, id);

-- Estudio de voz: grabaciones del dueño para clonar su estilo de narración (privado).
CREATE TABLE voz_muestras (
    id          INTEGER PRIMARY KEY,
    frase_id    TEXT NOT NULL,
    archivo     TEXT NOT NULL,
    duracion_ms INTEGER NOT NULL DEFAULT 0,
    creado      TEXT NOT NULL DEFAULT (datetime('now'))
);
