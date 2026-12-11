-- Mistique por plugins: cada negocio puede tener su propia combinación de módulos (no sólo la del giro),
-- el perfil que contestó en el asistente "Crea tu Mistique" y usuarios propios por empresa.
ALTER TABLE orgs ADD COLUMN plugins TEXT NOT NULL DEFAULT '';   -- ids separados por coma; vacío = los del giro
ALTER TABLE orgs ADD COLUMN perfil  TEXT NOT NULL DEFAULT '{}'; -- respuestas del asistente (JSON)

CREATE TABLE usuarios (
    id          INTEGER PRIMARY KEY,
    usuario     TEXT NOT NULL UNIQUE,
    clave_hash  TEXT NOT NULL,
    -- Demo: el dueño del proyecto pidió poder ver todas las claves para revisar cada interfaz.
    clave_demo  TEXT NOT NULL DEFAULT '',
    org_id      TEXT REFERENCES orgs(id),
    nombre      TEXT NOT NULL DEFAULT '',
    rol         TEXT NOT NULL DEFAULT 'dueno',
    creado      TEXT NOT NULL DEFAULT (datetime('now'))
);
