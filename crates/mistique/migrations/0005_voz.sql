-- Estudio de voz: métricas de calidad de cada toma (las calcula el servidor al recibir el WAV).
-- Las herramientas de `tools/voz/` las usan para descartar tomas saturadas o muy bajas.
ALTER TABLE voz_muestras ADD COLUMN pico_dbfs REAL NOT NULL DEFAULT -120;
ALTER TABLE voz_muestras ADD COLUMN rms_dbfs REAL NOT NULL DEFAULT -120;
ALTER TABLE voz_muestras ADD COLUMN recortes INTEGER NOT NULL DEFAULT 0;
CREATE INDEX voz_muestras_frase ON voz_muestras(frase_id);
