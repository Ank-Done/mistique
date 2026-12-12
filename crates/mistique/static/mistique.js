// Mistique — utilidades del navegador. Sin dependencias.
// - Mistique.post(url, datos): fetch JSON con token CSRF.
// - Mistique.cobrar({canal, monto_c, concepto, telefono, cliente_id, origen_tipo, origen_id}): crea un cobro CoDi y abre su pantalla.
// - Mistique.aviso(texto, tipo): toast.
// - Eventos en vivo: cada página con data-org escucha /o/{org}/eventos (SSE) y emite 'mistique:evento'.
(() => {
  const csrf = document.querySelector('meta[name="csrf"]')?.content || '';
  const org = document.body.dataset.org;

  function aviso(texto, tipo = 'info', ms = 6000) {
    const caja = document.getElementById('avisos');
    if (!caja) return;
    const el = document.createElement('div');
    el.className = `aviso t-${tipo}`;
    if (tipo === 'error') el.setAttribute('role', 'alert');
    else if (tipo.includes('estallido')) el.setAttribute('role', 'status');
    const cuerpo = document.createElement('span');
    cuerpo.textContent = texto;
    const vida = document.createElement('i');
    vida.className = 'aviso-vida';
    vida.style.animationDuration = ms + 'ms';
    el.append(cuerpo, vida);
    caja.appendChild(el);
    // Sale con su propia animación (o de inmediato si el usuario pidió menos movimiento).
    const quitar = () => {
      if (matchMedia('(prefers-reduced-motion: reduce)').matches) return el.remove();
      el.classList.add('sale');
      el.addEventListener('animationend', (e) => { if (e.target === el) el.remove(); });
      setTimeout(() => el.remove(), 600);
    };
    setTimeout(quitar, ms);
    el.addEventListener('click', quitar);
  }

  async function post(url, datos) {
    const r = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-CSRF': csrf },
      body: JSON.stringify(datos || {}),
    });
    const tipo = r.headers.get('content-type') || '';
    if (tipo.includes('json')) return r.json();
    return { ok: r.ok, error: r.ok ? '' : `Error ${r.status}` };
  }

  async function cobrar(datos, { abrir = true } = {}) {
    if (!org) return;
    const r = await post(`/o/${org}/cobros`, datos);
    if (!r.ok) { aviso(r.error || 'No se pudo crear el cobro', 'error', 9000); return r; }
    if (r.canal === 'pn') aviso('📲 Notificación CoDi enviada al celular', 'pago');
    if (abrir) location.href = r.url;
    return r;
  }

  // Formularios con data-csrf: añade el token como query (los formularios urlencoded no tienen cabecera).
  document.querySelectorAll('form[method="post" i]').forEach((f) => {
    const a = f.getAttribute('action') || location.pathname;
    if (!a.includes('csrf=')) f.setAttribute('action', a + (a.includes('?') ? '&' : '?') + 'csrf=' + encodeURIComponent(csrf));
  });

  // Eventos en vivo.
  if (org && 'EventSource' in window) {
    const es = new EventSource(`/o/${org}/eventos`);
    const manejar = (e) => {
      let ev; try { ev = JSON.parse(e.data); } catch { return; }
      document.dispatchEvent(new CustomEvent('mistique:evento', { detail: ev }));
      if (ev.tipo === 'pago') aviso(ev.mensaje, 'pago estallido', 8000); // estallido «¡PAGADO!» (mistique.css)
      else if (!document.body.classList.contains('silencio')) aviso(ev.mensaje, ev.tipo, 4500);
    };
    ['cobro', 'pago', 'agenda', 'cargo', 'mesa', 'inventario', 'factura', 'egreso', 'sistema', 'mapa'].forEach((t) => es.addEventListener(t, manejar));
    // Estado de la conexión en vivo (lo muestra la barra de estado del motor de estilos).
    const sse = (estado) => document.dispatchEvent(new CustomEvent('mistique:sse', { detail: estado }));
    es.addEventListener('open', () => sse('abierto'));
    es.addEventListener('error', () => sse(es.readyState === 2 ? 'cerrado' : 'reconectando'));
  }

  window.Mistique = { post, cobrar, aviso, csrf, org,
    pesos: (c) => '$' + (c / 100).toLocaleString('es-MX', { minimumFractionDigits: 2, maximumFractionDigits: 2 }) };
})();
