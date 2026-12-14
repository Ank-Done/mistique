-- Producción: sin modo demo (cobros por el monto real) y sin etiquetas «(demo)» en los datos sembrados.
UPDATE orgs SET modo_demo = 0;
UPDATE clientes SET nombre = REPLACE(nombre, ' (demo)', '') WHERE nombre LIKE '%(demo)%';
UPDATE clientes SET grupo = REPLACE(grupo, ' (demo)', '') WHERE grupo LIKE '%(demo)%';
UPDATE egresos SET beneficiario = REPLACE(beneficiario, ' (demo)', '') WHERE beneficiario LIKE '%(demo)%';
UPDATE facturas SET cliente_nombre = REPLACE(cliente_nombre, ' (demo)', '') WHERE cliente_nombre LIKE '%(demo)%';
UPDATE cobros SET concepto = REPLACE(concepto, ' (demo)', '') WHERE concepto LIKE '%(demo)%';
UPDATE bitacora SET mensaje = REPLACE(mensaje, ' (demo)', '') WHERE mensaje LIKE '%(demo)%';
UPDATE bitacora SET mensaje = REPLACE(mensaje, 'datos demo', 'datos') WHERE mensaje LIKE '%datos demo%';
