-- Plugin "Mapa de solicitudes": pedidos, visitas y servicios a domicilio con ubicación y cobro CoDi.
CREATE TABLE solicitudes (
    id            INTEGER PRIMARY KEY,
    org_id        TEXT NOT NULL REFERENCES orgs(id),
    cliente_id    INTEGER REFERENCES clientes(id),
    personal_id   INTEGER REFERENCES personal(id),
    servicio_id   INTEGER REFERENCES servicios(id),
    titulo        TEXT NOT NULL,
    descripcion   TEXT NOT NULL DEFAULT '',
    direccion     TEXT NOT NULL DEFAULT '',
    lat           REAL,
    lng           REAL,
    prioridad     TEXT NOT NULL DEFAULT 'normal',   -- baja | normal | urgente
    estado        TEXT NOT NULL DEFAULT 'nueva',    -- nueva | asignada | en_camino | atendida | cancelada
    programada    TEXT NOT NULL DEFAULT '',         -- 'YYYY-MM-DDTHH:MM'
    monto_c       INTEGER NOT NULL DEFAULT 0,
    pagada        INTEGER NOT NULL DEFAULT 0,
    cobro_id      TEXT,
    creado        TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX solicitudes_org ON solicitudes(org_id, estado);
