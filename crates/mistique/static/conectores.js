// Mistique — plugin "Conectores de pago": filtros del catálogo, "me interesa" y herramientas.
// Todo el cálculo vive en Rust (/o/{org}/conectores/api/*); aquí sólo se pinta. Sin innerHTML con datos.
(() => {
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const org = document.body.dataset.org;
  if (!org) return;
  const api = (n) => `/o/${org}/conectores/api/${n}`;
  const norm = (s) => (s || '').toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
  const pesos = (c) => '$' + (c / 100).toLocaleString('es-MX', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

  function el(tag, attrs = {}, ...hijos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (k === 'class') e.className = v;
      else if (k === 'text') e.textContent = v;
      else e.setAttribute(k, v);
    }
    for (const h of hijos) if (h != null) e.append(h);
    return e;
  }

  // ------------------------------------------------------------------ catálogo
  const lista = $('#cx-lista');
  if (lista) {
    const tarjetas = $$('.cx-tarjeta', lista).map((t) => ({ t, texto: norm(t.dataset.texto) }));
    let cat = '', est = '', q = '';
    const aplicar = () => {
      let n = 0;
      for (const { t, texto } of tarjetas) {
        const ok = (!cat || t.dataset.cat === cat) && (!est || t.dataset.est === est) && (!q || q.split(/\s+/).every((p) => texto.includes(p)));
        t.classList.toggle('oculto', !ok);
        if (ok) n++;
      }
      $('#cx-vacio')?.classList.toggle('oculto', n > 0);
    };
    const grupo = (sel, attr, fijar) => $$(`${sel} [${attr}]`).forEach((b) => b.addEventListener('click', () => {
      $$(`${sel} [${attr}]`).forEach((x) => x.setAttribute('aria-pressed', x === b ? 'true' : 'false'));
      fijar(b.getAttribute(attr));
      aplicar();
    }));
    grupo('#cx-cats', 'data-cat', (v) => { cat = v; });
    grupo('#cx-estados', 'data-est', (v) => { est = v; });
    $('#cx-buscar')?.addEventListener('input', (e) => { q = norm(e.target.value).trim(); aplicar(); });

    lista.addEventListener('click', async (e) => {
      const b = e.target.closest('[data-interes]');
      if (!b) return;
      b.disabled = true;
      const r = await Mistique.post(`/o/${org}/conectores/interes/${encodeURIComponent(b.dataset.interes)}`, {});
      b.disabled = false;
      if (!r.ok) { Mistique.aviso(r.error || 'No se pudo guardar', 'error'); return; }
      b.setAttribute('aria-pressed', r.interes ? 'true' : 'false');
      const t = b.closest('.cx-tarjeta');
      t.classList.toggle('cx-marcada', r.interes);
      if (r.interes) lista.prepend(t);
      Mistique.aviso(r.interes ? '★ Fijado arriba: te interesa' : 'Quitado de tus intereses', 'info', 2500);
    });
  }

  // ------------------------------------------------------------------ herramientas
  const pintar = {
    referencia(out, r) {
      const caja = el('div', { class: 'tarjeta' });
      if (r.valida !== undefined) {
        caja.append(el('p', { class: r.valida ? 'cx-ok' : 'cx-mal', text: r.valida ? '✓ Referencia válida' : '✗ Referencia no válida' }));
      }
      caja.append(el('div', { class: 'cx-codigo', text: r.impresa || r.referencia }));
      caja.append(el('p', { class: 'cx-nota', text: `${r.algoritmo}. ${r.detalle || ''}` }));
      if (r.sugerida) caja.append(el('p', { class: 'cx-nota' }, '¿Quisiste decir? ', el('code', { text: r.sugerida })));
      if (r.referencia && navigator.clipboard) {
        const b = el('button', { type: 'button', class: 'btn btn-chico', text: 'Copiar' });
        b.addEventListener('click', () => navigator.clipboard.writeText(r.referencia).then(() => Mistique.aviso('Referencia copiada', 'info', 2000)));
        caja.append(b);
      }
      out.replaceChildren(caja);
    },
    clabe(out, r) {
      const c = r.clabe;
      const caja = el('div', { class: 'tarjeta' }, el('p', { class: c.valida ? 'cx-ok' : 'cx-mal', text: (c.valida ? '✓ ' : '✗ ') + c.mensaje }));
      const partes = el('div', { class: 'cx-partes' });
      [[c.codigo_banco, 'Banco'], [c.plaza, 'Plaza'], [c.cuenta, 'Cuenta'], [c.digito, 'Control']].forEach(([v, n]) => partes.append(el('span', { text: v || '—' })));
      [[c.codigo_banco, 'Banco'], [c.plaza, 'Plaza'], [c.cuenta, 'Cuenta'], [c.digito, 'Control']].forEach(([, n]) => partes.append(el('small', { text: n })));
      caja.append(partes);
      if (c.banco) caja.append(el('p', { class: 'cx-nota', text: `Institución según el catálogo de Banxico: ${c.banco}. Plaza ${c.plaza}.` }));
      out.replaceChildren(caja);
    },
    cep(out, r) {
      const caja = el('div', { class: 'tarjeta' });
      (r.errores || []).forEach((m) => caja.append(el('p', { class: 'alerta mal', text: m })));
      (r.avisos || []).forEach((m) => caja.append(el('p', { class: 'alerta', text: m })));
      if (r.ok) {
        const ol = el('ol', { class: 'cx-pasos' });
        (r.pasos || []).forEach((p) => {
          const i = p.indexOf(': ');
          ol.append(i > 0 ? el('li', {}, p.slice(0, i + 2), el('code', { text: p.slice(i + 2) })) : el('li', { text: p }));
        });
        caja.append(ol, el('p', {}, el('a', { class: 'btn btn-acento', href: r.url, target: '_blank', rel: 'noopener noreferrer', text: 'Abrir el CEP de Banxico ↗' })));
      }
      out.replaceChildren(caja);
    },
    costos(out, r) {
      const tbody = el('tbody');
      for (const f of r.filas) {
        const tr = el('tr', f.en_mistique ? { class: 'cx-ya' } : {},
          el('td', {}, f.riel, el('small', { text: f.nota })),
          el('td', { text: f.tarifa }),
          el('td', { class: 'num' }, f.comision_c == null ? '—' : pesos(f.comision_c), f.comision_c == null ? null : el('small', { text: f.pct })),
          el('td', { class: 'num', text: f.neto_c == null ? '—' : pesos(f.neto_c) }),
          el('td', {}, el('a', { href: f.fuente, target: '_blank', rel: 'noopener noreferrer', text: 'ver' })));
        tbody.append(tr);
      }
      const head = el('thead', {}, el('tr', {}, ...['Riel', 'Tarifa publicada', 'Comisión', 'Te queda', 'Fuente'].map((h, i) => el('th', i === 2 || i === 3 ? { class: 'num', text: h } : { text: h }))));
      out.replaceChildren(el('div', { class: 'tabla-scroll' }, el('table', { class: 'tabla cx-tabla' }, head, tbody)));
    },
  };

  $$('form[data-api]').forEach((f) => f.addEventListener('submit', async (e) => {
    e.preventDefault();
    const datos = Object.fromEntries(new FormData(f));
    if (f.dataset.accion) datos.accion = f.dataset.accion;
    const boton = $('button', f);
    if (boton) boton.disabled = true;
    const out = $(f.dataset.salida);
    try {
      const r = await Mistique.post(api(f.dataset.api), datos);
      if (!r.ok && !r.errores) { out.replaceChildren(el('p', { class: 'alerta mal', text: r.error || 'No se pudo procesar' })); return; }
      pintar[f.dataset.render](out, r);
    } finally {
      if (boton) boton.disabled = false;
    }
  }));

  // Referencias: tomar folio y vencimiento de una cuenta por cobrar.
  $$('select[data-relleno]').forEach((s) => s.addEventListener('change', () => {
    const o = s.selectedOptions[0];
    const f = s.closest('form');
    if (!o || !o.dataset.id) return;
    f.elements.id.value = o.dataset.id;
    f.elements.fecha.value = o.dataset.fecha || '';
  }));

  // CEP: usar los datos de un pago recibido.
  $$('[data-prefill]').forEach((b) => b.addEventListener('click', () => {
    let d; try { d = JSON.parse(b.dataset.prefill); } catch { return; }
    const f = $('#cx-form-cep');
    if (!f) return;
    for (const k of ['fecha', 'criterio', 'clave', 'emisor']) if (d[k] != null && f.elements[k]) f.elements[k].value = d[k];
    if (d.monto_c != null) f.elements.monto.value = (d.monto_c / 100).toFixed(2);
    f.requestSubmit();
  }));
})();
