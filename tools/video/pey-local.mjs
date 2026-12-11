// Doble local de la API de pey SÓLO para grabar el video en una instancia desechable.
// Responde a los endpoints que usa Mistique (crear QR / notificación / enlace y consultas de
// conciliación) con IDs ficticios, para que la interfaz siga su flujo real. Nunca habla con pey
// ni con ningún banco: el pago se dispara después con un webhook firmado (ver webhook.mjs).
import http from 'node:http';
import crypto from 'node:crypto';

const rnd = (n) => crypto.randomBytes(n).toString('hex').toUpperCase();

// Cadena con forma de QR CoDi (JSON con TYP/v/ic, como los QR de Banxico). Es un marcador:
// no es cobrable en ninguna app bancaria.
function qrCodi(idc, monto, concepto) {
  return JSON.stringify({ TYP: 19, v: { DEV: '00000000000000000000/0' }, ic: { IDC: idc, SER: 1012345678, ENC: 'DEMO' + rnd(6), CON: concepto, MON: monto } });
}

export function iniciarPeyLocal(puerto = 18098, host = '127.0.0.1') {
  const cobros = []; // { tipo, id, monto, concepto, telefono, metadata }
  const srv = http.createServer((req, res) => {
    let cuerpo = '';
    req.on('data', (c) => (cuerpo += c));
    req.on('end', () => {
      let b = {};
      try { b = cuerpo ? JSON.parse(cuerpo) : {}; } catch { /* vacío */ }
      const json = (status, v) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(v)); };
      const url = req.url.split('?')[0];
      if (req.method === 'POST' && url === '/codi/qr') {
        const id = 'IDC' + rnd(7);
        cobros.push({ tipo: 'qr', id, monto: b.amount, concepto: b.concept, metadata: b.metadata });
        return json(200, { id, qrString: qrCodi(id, b.amount, b.concept || '') });
      }
      if (req.method === 'POST' && url === '/codi/pn') {
        const transactionId = '01' + rnd(12);
        const codiId = 'CODI' + rnd(5);
        cobros.push({ tipo: 'pn', id: transactionId, monto: b.amount, concepto: b.concept, telefono: b.phoneNumber, metadata: b.metadata });
        return json(200, { transactionId, codiId });
      }
      if (req.method === 'POST' && url === '/payment-link/create') {
        const id = 'PL' + rnd(6);
        cobros.push({ tipo: 'link', id, monto: b.amount, metadata: b.metadata });
        return json(200, { id, url: `https://pay.pey.mx/demo/${id}` });
      }
      if (req.method === 'GET' && url.startsWith('/transaction/codi/qr/')) return json(200, { items: [] });
      if (req.method === 'GET' && url.startsWith('/transaction/')) return json(200, { id: decodeURIComponent(url.split('/').pop()), status: 'PENDING', amount: 0 });
      if (req.method === 'GET' && url.startsWith('/payment-link/')) return json(200, { id: url.split('/').pop(), status: 'ACTIVE', transactions: [] });
      if (url.startsWith('/bank-account')) return json(200, { id: 'BA' + rnd(4), codiStatus: 'PENDING' });
      return json(404, { error: { type: 'NOT_FOUND', message: 'no simulado' } });
    });
  });
  return new Promise((ok, mal) => {
    srv.once('error', mal);
    srv.listen(puerto, host, () => ok({
      cobros,
      /** Último cobro creado (opcionalmente filtrado por tipo). */
      ultimo: (tipo) => [...cobros].reverse().find((c) => !tipo || c.tipo === tipo),
      cerrar: () => new Promise((r) => srv.close(r)),
    }));
  });
}
