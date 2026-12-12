// Agenda: nueva cita, cobro CoDi, repintado en vivo y «flip» de la tarjeta al confirmarse el pago.
// Sin dependencias; usa window.Mistique (mistique.js). Respeta prefers-reduced-motion.
document.addEventListener('DOMContentLoaded', () => {
  const M = window.Mistique;
  const org = document.body.dataset.org;
  const $ = (s, r = document) => r.querySelector(s);
  const dlgCobro = $('#ag-cobro'), dlgNueva = $('#ag-nueva');
  const formNueva = $('#ag-nueva-form'), formCobro = $('#ag-cobro-form');
  const hhmm = (m) => String(Math.floor(m / 60)).padStart(2, '0') + ':' + String(m % 60).padStart(2, '0');
  const quieto = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const cal = () => $('#agenda-vivo .ag-cal');
  const ppm = (c) => parseFloat(getComputedStyle(c).getPropertyValue('--ppm')) || 2.1;

  // Modo lista (escritorio), recordado entre visitas.
  if (localStorage.getItem('ag-lista') === '1') document.body.classList.add('ag-modo-lista');
  // Animación de entrada sólo en la primera carga (no en cada repintado en vivo).
  document.body.classList.add('ag-inicio');
  setTimeout(() => document.body.classList.remove('ag-inicio'), 1800);

  // Coloca el calendario en la primera cita (o en «ahora», o a las 9:00).
  function encuadrar() {
    const c = cal();
    if (!c) return;
    const inis = [...c.querySelectorAll('.ag-bloque')].map((b) => Number(b.style.getPropertyValue('--ini')));
    const ahora = c.querySelector('.ag-ahora');
    const min = inis.length ? Math.min(...inis) : ahora ? Number(ahora.style.getPropertyValue('--t')) : 120;
    c.scrollTop = Math.max(0, (min - 50) * ppm(c));
  }
  encuadrar();

  // ---- Nueva cita ----
  function resumen() {
    const op = formNueva.servicio_id.selectedOptions[0];
    const [h, m] = (formNueva.hora.value || '').split(':').map(Number);
    const previa = $('#ag-previa');
    if (!op || isNaN(h)) { $('#ag-resumen').textContent = ''; previa.classList.add('oculto'); return; }
    const fin = h * 60 + m + Number(op.dataset.dur);
    $('#ag-resumen').innerHTML = `Termina a las <b>${hhmm(fin)}</b> · <b>${M.pesos(Number(op.dataset.precio))}</b> por pagar con CoDi`;
    const cli = formNueva.cliente_id.selectedOptions[0];
    const per = formNueva.personal_id.selectedOptions[0];
    const pon = (k, t) => { const e = previa.querySelector(`[data-p="${k}"]`); if (e) e.textContent = t; };
    pon('cliente', cli && cli.value ? cli.dataset.nombre : previa.dataset.sin);
    pon('hora', `${hhmm(h * 60 + m)}–${hhmm(fin)}` + (formNueva.sala.value.trim() ? ` · ${formNueva.sala.value.trim()}` : ''));
    pon('detalle', [op.dataset.nombre, per && per.dataset.nombre].filter(Boolean).join(' · '));
    pon('monto', M.pesos(Number(op.dataset.precio)));
    previa.classList.remove('oculto');
  }
  function abrirNueva(pre = {}) {
    $('#ag-nueva-error').classList.add('oculto');
    if (pre.personal) formNueva.personal_id.value = pre.personal;
    if (pre.fecha) formNueva.fecha.value = pre.fecha;
    if (pre.hora) formNueva.hora.value = pre.hora;
    resumen();
    dlgNueva.showModal();
    formNueva.cliente_id.focus();
  }
  formNueva.addEventListener('input', resumen);
  formNueva.addEventListener('submit', async (e) => {
    e.preventDefault();
    const btn = formNueva.querySelector('.btn-acento');
    btn.disabled = true;
    try {
      const r = await fetch(formNueva.action, {
        method: 'POST',
        headers: { 'Accept': 'application/json', 'Content-Type': 'application/x-www-form-urlencoded', 'X-CSRF': M.csrf },
        body: new URLSearchParams(new FormData(formNueva)),
      });
      const j = await r.json().catch(() => ({ ok: false, error: `Error ${r.status}` }));
      if (j.ok) { location.href = j.url; return; }
      const err = $('#ag-nueva-error');
      err.textContent = j.error || 'No se pudo agendar';
      err.classList.remove('oculto');
    } finally { btn.disabled = false; }
  });

  // ---- Cobrar con CoDi ----
  function abrirCobro(b) {
    const monto = Number(b.dataset.monto);
    dlgCobro.dataset.cita = b.dataset.cita || b.dataset.cobrar;
    dlgCobro.dataset.monto = monto;
    dlgCobro.dataset.nuevo = b.dataset.nuevo ? '1' : '';
    $('#ag-cobro-concepto').textContent = b.dataset.concepto;
    $('#ag-m-total').textContent = M.pesos(monto);
    $('#ag-m-mitad').textContent = M.pesos(Math.ceil(monto / 2));
    $('#ag-montos').classList.toggle('oculto', monto < 2);
    formCobro.monto.value = 'total';
    $('#ag-cobro-error').classList.add('oculto');
    b.closest('dialog')?.close();
    dlgCobro.showModal();
  }
  formCobro.addEventListener('change', () => {
    const pn = formCobro.canal.value === 'pn';
    $('#ag-tel').classList.toggle('oculto', !pn);
    formCobro.telefono.required = pn;
    if (pn) formCobro.telefono.focus();
  });
  formCobro.addEventListener('submit', async (e) => {
    e.preventDefault();
    const btn = $('#ag-cobro-ok');
    const canal = formCobro.canal.value;
    const total = Number(dlgCobro.dataset.monto);
    const monto_c = formCobro.monto.value === 'mitad' ? Math.ceil(total / 2) : total;
    const telefono = canal === 'pn' ? formCobro.telefono.value.replace(/\D/g, '') : '';
    const err = $('#ag-cobro-error');
    if (canal === 'pn' && telefono.replace(/^52(?=\d{10}$)/, '').length !== 10) {
      err.textContent = 'El celular debe tener 10 dígitos.'; err.classList.remove('oculto'); return;
    }
    btn.disabled = true; btn.textContent = 'Creando cobro…';
    try {
      const r = await M.post(`/o/${org}/agenda/${dlgCobro.dataset.cita}/cobro`, { canal, telefono, monto_c, nuevo: !!dlgCobro.dataset.nuevo });
      if (!r.ok) { err.textContent = r.error || 'No se pudo crear el cobro'; err.classList.remove('oculto'); return; }
      if (r.canal === 'pn' && !r.existente) {
        // Nos quedamos en la agenda: la tarjeta se volteará a verde en cuanto entre el pago.
        M.aviso('📲 Notificación CoDi enviada al celular. La cita se confirmará sola al pagarse.', 'pago', 9000);
        dlgCobro.close();
        formCobro.telefono.value = '';
        refrescar();
      } else {
        location.href = r.url;
      }
    } finally { btn.disabled = false; btn.textContent = 'Cobrar con CoDi'; }
  });

  // ---- Clics (delegados: el contenido en vivo se reemplaza) ----
  const minutoEn = (col, clientY) => {
    const c = col.closest('.ag-cal');
    const y = clientY - col.getBoundingClientRect().top;
    return Math.min(23 * 60 + 45, Number(c.dataset.h0) * 60 + Math.floor(y / ppm(c) / 15) * 15);
  };
  document.addEventListener('click', (e) => {
    const t = e.target;
    const cerrar = t.closest('[data-cerrar]');
    if (cerrar) { cerrar.closest('dialog')?.close(); return; }
    const cobrar = t.closest('[data-cobrar]');
    if (cobrar) { abrirCobro(cobrar); return; }
    if (t.closest('[data-nueva]')) { abrirNueva(); return; }
    if (t.closest('[data-modo-lista]')) {
      const on = document.body.classList.toggle('ag-modo-lista');
      localStorage.setItem('ag-lista', on ? '1' : '0');
      if (!on) encuadrar();
      return;
    }
    const bloque = t.closest('#agenda-vivo [data-cita]');
    if (bloque) { document.getElementById('cita-' + bloque.dataset.cita)?.showModal(); return; }
    const col = t.closest('.ag-col');
    if (col && t === col) abrirNueva({ personal: col.dataset.personal, fecha: col.dataset.fecha, hora: hhmm(minutoEn(col, e.clientY)) });
  });
  // Clic en el fondo del diálogo lo cierra.
  document.addEventListener('click', (e) => { if (e.target.tagName === 'DIALOG') e.target.close(); });
  document.addEventListener('submit', (e) => {
    const msg = e.target.dataset?.confirmar;
    if (msg && !confirm(msg)) e.preventDefault();
  });

  // Hueco fantasma: muestra dónde caería la cita nueva («＋ 10:15») bajo el puntero.
  let fantasma = null;
  const quitaFantasma = () => { fantasma?.remove(); fantasma = null; };
  document.addEventListener('pointermove', (e) => {
    if (e.pointerType !== 'mouse') return;
    const col = e.target.classList?.contains('ag-col') ? e.target : null;
    if (!col) { quitaFantasma(); return; }
    const c = col.closest('.ag-cal');
    const min = minutoEn(col, e.clientY);
    if (!fantasma) { fantasma = document.createElement('div'); fantasma.className = 'ag-fantasma'; fantasma.setAttribute('aria-hidden', 'true'); }
    if (fantasma.parentNode !== col) col.appendChild(fantasma);
    fantasma.style.top = `${(min - Number(c.dataset.h0) * 60) * ppm(c) + 1}px`;
    fantasma.textContent = `＋ ${hhmm(min)}`;
  });
  document.addEventListener('pointerleave', quitaFantasma, true);

  // ---- Flip: la tarjeta gira de su cara anterior (ámbar) a la nueva (verde ✓) ----
  function estallido(b) {
    const caja = b.offsetParent;
    if (!caja) return;
    const e = document.createElement('div');
    e.className = 'ag-estallido-caja';
    e.setAttribute('aria-hidden', 'true');
    e.innerHTML = '<div class="ag-estallido">¡PAGADO!</div>';
    e.style.left = `${Math.max(0, b.offsetLeft + b.offsetWidth - 62)}px`;
    e.style.top = `${b.offsetTop - 66}px`;
    caja.appendChild(e);
    setTimeout(() => e.remove(), 2100);
  }
  function voltear(b, antes) {
    const pagada = b.dataset.estado === 'confirmada';
    const fin = () => {
      b.classList.remove('voltea');
      delete b.dataset.cara;
      b.classList.add('recien');
      if (pagada && b.offsetParent) estallido(b);
      setTimeout(() => b.classList.remove('recien'), 2400);
    };
    if (quieto || !antes) { fin(); return; }
    b.dataset.cara = antes;
    b.classList.add('voltea');
    setTimeout(() => { delete b.dataset.cara; }, 450);
    setTimeout(fin, 900);
  }

  // Para ensayar la escena sin un pago real: MistiqueAgenda.voltear(document.querySelector('.ag-bloque.e-confirmada'), 'por_pagar')
  window.MistiqueAgenda = { voltear };

  // ---- En vivo: al llegar un pago o un cambio de agenda, se repinta sin recargar ----
  let espera = null, pendiente = false;
  async function refrescar() {
    if (document.querySelector('dialog[open]')) { pendiente = true; return; }
    pendiente = false;
    const vivo = document.getElementById('agenda-vivo');
    const antes = {};
    vivo.querySelectorAll('[data-cita][data-estado]').forEach((b) => { antes[b.dataset.cita] = b.dataset.estado; });
    const c0 = cal();
    const pos = c0 ? [c0.scrollTop, c0.scrollLeft] : null;
    try {
      const r = await fetch(location.href, { headers: { Accept: 'text/html' } });
      if (!r.ok) return;
      const doc = new DOMParser().parseFromString(await r.text(), 'text/html');
      const nuevo = doc.getElementById('agenda-vivo');
      if (!nuevo) return;
      quitaFantasma();
      vivo.replaceWith(document.adoptNode(nuevo));
      const c1 = cal();
      if (c1 && pos) { c1.scrollTop = pos[0]; c1.scrollLeft = pos[1]; }
      nuevo.querySelectorAll('[data-cita][data-estado]').forEach((b) => {
        const a = antes[b.dataset.cita];
        if (a && a !== b.dataset.estado) voltear(b, a);
      });
    } catch (_) { /* sin red: se intentará con el siguiente evento */ }
  }
  document.addEventListener('mistique:evento', (e) => {
    if (['agenda', 'pago', 'cobro'].includes(e.detail?.tipo)) { clearTimeout(espera); espera = setTimeout(refrescar, 450); }
  });
  // Si llegó un evento con un diálogo abierto, repinta al cerrarlo.
  document.addEventListener('close', () => { if (pendiente) setTimeout(refrescar, 50); }, true);
});
