-- Restaurante: cuenta dividida. Una comanda puede cobrarse con varios QR CoDi (uno por comensal).
-- Los cobros de cada parte se crean con origen_tipo 'caja' (para que `cobros::reaccionar` no cierre
-- la comanda con el primer pago); el módulo `mesas` cierra la comanda cuando todas las partes están pagadas.
CREATE TABLE comanda_cobros (
    comanda_id INTEGER NOT NULL REFERENCES comandas(id),
    cobro_id   TEXT NOT NULL REFERENCES cobros(id),
    parte      INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (comanda_id, cobro_id)
);
CREATE INDEX comanda_cobros_cobro ON comanda_cobros(cobro_id);
