// Webhook de pey firmado como lo verifica Mistique (crates/mistique/src/webhook.rs):
// Standard Webhooks · firma = base64(HMAC-SHA256(llave, "{id}.{timestamp}.{cuerpo}")),
// llave = base64 decodificado de lo que sigue a `whsec_`, cabecera `webhook-signature: v1,<firma>`.
import crypto from 'node:crypto';

export function secretoNuevo() {
  return 'whsec_' + crypto.randomBytes(24).toString('base64');
}

export function firmar(secreto, id, ts, cuerpo) {
  const llave = Buffer.from(secreto.replace(/^whsec_/, ''), 'base64');
  const mac = crypto.createHmac('sha256', llave).update(`${id}.${ts}.${cuerpo}`).digest('base64');
  return `v1,${mac}`;
}

let n = 0;
/** Envía `codi.qr.payment_received` (canal qr) o `codi.pn.payment_received` (canal pn). */
export async function pagar(base, secreto, { canal, peyId, monto, concepto = '', datePaid }) {
  const ahora = Math.floor(Date.now() / 1000);
  const pagado = datePaid || ahora;
  const tx = '01VID' + crypto.randomBytes(10).toString('hex').toUpperCase();
  const ev = canal === 'pn'
    ? { type: 'codi.pn.payment_received', amount: monto, transactionId: peyId, concept: concepto, datePaid: pagado }
    : { type: 'codi.qr.payment_received', amount: monto, codiQrId: peyId, transactionId: tx, concept: concepto, datePaid: pagado };
  const cuerpo = JSON.stringify(ev);
  const id = `msg_video_${ahora}_${++n}`;
  const r = await fetch(`${base}/webhooks/pey`, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      'webhook-id': id,
      'webhook-timestamp': String(ahora),
      'webhook-signature': firmar(secreto, id, ahora, cuerpo),
    },
    body: cuerpo,
  });
  if (r.status !== 200) throw new Error(`webhook respondió ${r.status}`);
  return { id, transactionId: ev.transactionId };
}
