-- Motor de estilos («Tu escritorio»): el tema de cada negocio como JSON ya saneado
-- (ver src/estilos.rs) y el paquete de sprites propio (imágenes subidas por el negocio).
CREATE TABLE estilos (
    org_id      TEXT PRIMARY KEY REFERENCES orgs(id),
    json        TEXT NOT NULL,
    actualizado TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE estilo_imagenes (
    id      TEXT PRIMARY KEY,                 -- ULID
    org_id  TEXT NOT NULL REFERENCES orgs(id),
    nombre  TEXT NOT NULL DEFAULT '',
    mime    TEXT NOT NULL,                    -- tipo real por olfateo de bytes
    tam     INTEGER NOT NULL,
    datos   BLOB NOT NULL,
    creado  TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX estilo_imagenes_org ON estilo_imagenes(org_id);
