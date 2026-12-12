-- Modo temporal «SPEI directo»: cobros que se pagan por transferencia SPEI a una CLABE configurada
-- (`SPEI_DIRECTO_CLABE`) mientras pey habilita CoDi. `metodo` distingue estos cobros de los CoDi de pey
-- en la bitácora, los reportes y los comprobantes.
ALTER TABLE cobros ADD COLUMN metodo TEXT NOT NULL DEFAULT 'codi';        -- codi | spei_directo
ALTER TABLE cobros ADD COLUMN spei_rastreo TEXT NOT NULL DEFAULT '';      -- clave de rastreo SPEI (opcional)
ALTER TABLE cobros ADD COLUMN spei_cep TEXT NOT NULL DEFAULT '';          -- '' | verificado (CEP de Banxico)
