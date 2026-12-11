-- Plugin "Conectores de pago": conectores que cada negocio marcó con "me interesa" (se muestran primero).
CREATE TABLE conectores_interes (
    org_id    TEXT NOT NULL REFERENCES orgs(id),
    conector  TEXT NOT NULL,                       -- id del catálogo en modulos/conectores.rs
    creado    TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (org_id, conector)
);
