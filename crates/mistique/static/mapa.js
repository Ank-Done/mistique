// Mistique · Mapa de solicitudes (plugin `mapa`). Leaflet vendorizado, sin otras dependencias.
// - Marcadores por estado (nueva, asignada, en camino, atendida, cancelada) con anillo verde si se pagó por CoDi.
// - Lista con filtros (estado, técnico, hoy/semana) y KPIs; clic en la lista = volar al marcador.
// - Alta de solicitudes: clic en el mapa o "Buscar dirección" (Nominatim vía el servidor).
// - Acciones: asignar técnico, en camino → atendida, cancelar y cobrar con CoDi en sitio.
// - Ruta del día de un técnico (vecino más cercano) y repintado en vivo con los eventos `mapa` / `pago`.
(() => {
  'use strict';
  const M = window.Mistique;
  const caja = document.getElementById('mp-mapa');
  if (!caja || !window.L || !M) return;
  const org = document.body.dataset.org;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => Array.from(r.querySelectorAll(s));
  let datos = JSON.parse($('#mp-datos').textContent);

  const ESTADO = { nueva: 'Nueva', asignada: 'Asignada', en_camino: 'En camino', atendida: 'Atendida', cancelada: 'Cancelada' };
  const ABIERTOS = ['nueva', 'asignada', 'en_camino'];
  const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
  const abierta = (s) => ABIERTOS.includes(s.estado);
  const porCobrar = (s) => s.estado === 'atendida' && !s.pagada && s.monto_c > 0;
  const pesos = (c) => M.pesos(c || 0);
  const porId = (id) => datos.solicitudes.find((s) => s.id === Number(id));
  const iniciales = (n) => (n || '').split(/\s+/).filter((p) => p && !p.endsWith('.')).slice(0, 2).map((p) => p[0].toUpperCase()).join('');
  const centavos = (v) => {
    const n = parseFloat(String(v || '').replace(/[,$\s]/g, ''));
    return Number.isFinite(n) ? Math.round(n * 100) : NaN;
  };
  const cuando = (p) => {
    if (!p) return 'Sin fecha';
    const dia = p.slice(0, 10), hora = p.slice(11, 16);
    if (dia === datos.hoy) return `Hoy ${hora}`;
    const [, m, d] = dia.split('-');
    return `${d}/${m} ${hora}`;
  };
  const mostrarError = (el, txt) => { el.textContent = txt; el.classList.remove('oculto'); };
  // GET que espera JSON; si la sesión expiró (redirige a /entrar) lo dice claramente.
  async function pedirJson(url) {
    try {
      const r = await fetch(url, { headers: { Accept: 'application/json' } });
      if (!(r.headers.get('content-type') || '').includes('json')) {
        return { ok: false, error: r.redirected ? 'Tu sesión expiró. Recarga la página y vuelve a entrar.' : `Error ${r.status}` };
      }
      return await r.json();
    } catch (_) {
      return { ok: false, error: 'Sin conexión con el servidor' };
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Mapa (centrado en Monterrey)
  const mapa = L.map(caja, { zoomControl: true }).setView([Number(caja.dataset.lat), Number(caja.dataset.lng)], 11);
  const osm = '&copy; <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener">OpenStreetMap</a>';
  const capaOpc = { maxZoom: 19, referrerPolicy: 'strict-origin-when-cross-origin' };
  // Mosaicos de OpenStreetMap (sin llave). "Oscuro" es el mismo mosaico con un filtro CSS (.mp-oscuro).
  const oscuro = L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', { ...capaOpc, attribution: osm });
  const calles = L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', { ...capaOpc, attribution: osm });
  const usarCapa = (capa) => caja.classList.toggle('mp-oscuro', capa === oscuro);
  const inicial = localStorage.getItem('mp-capa') === 'calles' ? calles : oscuro;
  inicial.addTo(mapa);
  usarCapa(inicial);
  L.control.layers({ 'Oscuro': oscuro, 'Calles (claro)': calles }, null, { position: 'topright' }).addTo(mapa);
  mapa.on('baselayerchange', (e) => { usarCapa(e.layer); localStorage.setItem('mp-capa', e.layer === calles ? 'calles' : 'oscuro'); });
  mapa.attributionControl.setPrefix('<a href="https://leafletjs.com" target="_blank" rel="noopener">Leaflet</a>');
  const capaMarcas = L.layerGroup().addTo(mapa);
  const capaRuta = L.layerGroup().addTo(mapa);
  const marcas = new Map(); // id → L.Marker
  let activa = null;

  function icono(s) {
    const cls = ['mp-m', 'e-' + s.estado];
    if (s.pagada) cls.push('pagada');
    if (porCobrar(s)) cls.push('cobrar');
    if (s.cobro_pendiente) cls.push('espera');
    const letra = { nueva: '+', asignada: iniciales(s.personal) || '•', en_camino: '➜', atendida: '✓', cancelada: '×' }[s.estado] || '•';
    let extra = '';
    if (s.prioridad === 'urgente' && abierta(s)) extra += '<b class="mp-badge" title="Urgente">!</b>';
    if (s.pagada) extra += '<b class="mp-codi">CoDi ✓</b>';
    else if (s.cobro_pendiente) extra += '<b class="mp-codi">CoDi…</b>';
    else if (porCobrar(s)) extra += '<b class="mp-codi">$ cobrar</b>';
    return L.divIcon({
      className: 'mp-icono',
      html: `<span class="${cls.join(' ')}"><span class="mp-pin"><i>${esc(letra)}</i></span>${extra}</span>`,
      iconSize: [34, 42], iconAnchor: [17, 37], popupAnchor: [0, -34],
    });
  }
  const claveIcono = (s) => [s.estado, s.pagada, s.cobro_pendiente, s.prioridad, s.personal, s.monto_c].join('|');

  function popup(s) {
    const tecnicos = datos.personal.map((p) => `<option value="${p.id}"${p.id === s.personal_id ? ' selected' : ''}>${esc(p.nombre)}</option>`).join('');
    const acc = [];
    if (['nueva', 'asignada'].includes(s.estado) && s.personal_id) acc.push(`<button type="button" class="btn btn-chico" data-acc="estado" data-id="${s.id}" data-estado="en_camino">🚐 En camino</button>`);
    if (['asignada', 'en_camino'].includes(s.estado)) acc.push(`<button type="button" class="btn btn-chico" data-acc="estado" data-id="${s.id}" data-estado="atendida">✓ Atendida</button>`);
    if (!s.pagada && s.estado !== 'cancelada') {
      if (s.cobro_pendiente && s.cobro_id) {
        acc.push(`<a class="btn btn-chico btn-acento" href="/o/${esc(org)}/cobros/${esc(s.cobro_id)}">Ver cobro en curso</a>`);
        acc.push(`<button type="button" class="btn btn-chico" data-acc="cobrar" data-id="${s.id}" data-nuevo="1">Cobrar por otro canal</button>`);
      } else {
        acc.push(`<button type="button" class="btn btn-chico btn-acento" data-acc="cobrar" data-id="${s.id}">⌁ Cobrar con CoDi</button>`);
      }
    }
    if (s.pagada && s.cobro_id) acc.push(`<a class="btn btn-chico" href="/o/${esc(org)}/cobros/${esc(s.cobro_id)}">Ver cobro y comprobante</a>`);
    if (abierta(s) && !s.pagada) acc.push(`<button type="button" class="btn btn-chico btn-peligro" data-acc="estado" data-id="${s.id}" data-estado="cancelada">Cancelar</button>`);
    const urg = s.prioridad === 'urgente' && abierta(s) ? '<span class="chip chip-cancelada">Urgente</span>' : '';
    const pago = s.pagada ? '<span class="chip chip-pagada">Pagada por CoDi</span>'
      : s.cobro_pendiente ? '<span class="chip chip-pendiente">Esperando pago CoDi</span>'
      : porCobrar(s) ? '<span class="chip chip-pendiente">Por cobrar</span>' : '';
    return `<div class="mp-pop e-${esc(s.estado)}">
      <div class="fila"><span class="chip"><i class="mp-dot"></i>${ESTADO[s.estado] || esc(s.estado)}</span>${urg}${pago}</div>
      <h4>${esc(s.titulo)}</h4>
      ${s.descripcion ? `<p class="mp-desc">${esc(s.descripcion)}</p>` : ''}
      <dl>
        <dt>Cliente</dt><dd>${esc(s.cliente || '—')}</dd>
        <dt>Dirección</dt><dd>${esc(s.direccion || '—')}</dd>
        <dt>Técnico</dt><dd>${esc(s.personal || 'Sin asignar')}</dd>
        <dt>Programada</dt><dd>${esc(cuando(s.programada))}</dd>
        <dt>Servicio</dt><dd>${esc(s.servicio || '—')}</dd>
        <dt>Monto</dt><dd>${s.monto_c ? pesos(s.monto_c) : 'Por definir'}${s.pagada ? ' · <b class="mp-ok">pagado</b>' : ''}</dd>
      </dl>
      ${abierta(s) && datos.personal.length ? `<div class="mp-asignar"><select data-tecnico="${s.id}" aria-label="Técnico"><option value="">Elegir técnico…</option>${tecnicos}</select><button type="button" class="btn btn-chico" data-acc="asignar" data-id="${s.id}">${s.personal_id ? 'Reasignar' : 'Asignar'}</button></div>` : ''}
      <div class="mp-acciones">${acc.join('')}</div>
    </div>`;
  }

  // ---------------------------------------------------------------------------------------------
  // Filtros, lista y KPIs
  const filtro = { estado: 'activas', tecnico: '', periodo: 'todo' };
  function pasa(s) {
    const e = filtro.estado;
    if (e === 'activas' && s.estado === 'cancelada') return false;
    if (e === 'abiertas' && !abierta(s)) return false;
    if (e === 'por_cobrar' && !porCobrar(s)) return false;
    if (e === 'pagadas' && !s.pagada) return false;
    if (ESTADO[e] && s.estado !== e) return false;
    const t = filtro.tecnico;
    if (t === 'sin' && s.personal_id) return false;
    if (t && t !== 'sin' && String(s.personal_id) !== t) return false;
    const dia = (s.programada || '').slice(0, 10);
    if (filtro.periodo === 'hoy' && dia !== datos.hoy) return false;
    if (filtro.periodo === 'semana' && !(dia >= datos.hoy && dia < datos.semana_hasta)) return false;
    return true;
  }

  function pintar() {
    const visibles = datos.solicitudes.filter(pasa);
    const ids = new Set(visibles.map((s) => s.id));
    for (const [id, m] of marcas) {
      if (!ids.has(id)) { capaMarcas.removeLayer(m); marcas.delete(id); }
    }
    for (const s of visibles) {
      if (s.lat == null || s.lng == null) continue;
      let m = marcas.get(s.id);
      if (!m) {
        m = L.marker([s.lat, s.lng], { icon: icono(s), riseOnHover: true, title: s.titulo, keyboard: true });
        m.bindPopup(popup(s), { maxWidth: 330, autoPanPadding: [30, 30] });
        m.on('click', () => { activa = s.id; marcarLista(); });
        m.mpClave = claveIcono(s);
        capaMarcas.addLayer(m);
        marcas.set(s.id, m);
      } else {
        const k = claveIcono(s);
        if (k !== m.mpClave) { m.setIcon(icono(s)); m.mpClave = k; }
        m.setLatLng([s.lat, s.lng]);
        m.setPopupContent(popup(s));
      }
      m.setZIndexOffset(s.prioridad === 'urgente' && abierta(s) ? 600 : s.estado === 'cancelada' ? -200 : 0);
    }
    lista(visibles);
    kpis();
  }

  function lista(visibles) {
    const ul = $('#mp-lista');
    $('#mp-cuenta').textContent = `${visibles.length} de ${datos.solicitudes.length} solicitudes`;
    if (!visibles.length) { ul.innerHTML = '<li class="vacio">No hay solicitudes con estos filtros.</li>'; return; }
    ul.innerHTML = visibles.map((s) => {
      const chip = s.pagada ? '<span class="chip chip-pagada">CoDi ✓</span>'
        : s.cobro_pendiente ? '<span class="chip chip-pendiente">Esperando pago</span>'
        : porCobrar(s) ? '<span class="chip chip-pendiente">Por cobrar</span>' : '';
      return `<li class="mp-item e-${esc(s.estado)}${s.id === activa ? ' activo' : ''}" data-ir="${s.id}" tabindex="0">
        <span class="mp-dot" title="${esc(ESTADO[s.estado])}"></span>
        <div>
          <strong>${esc(s.titulo)}</strong>
          <small>${esc(s.cliente || 'Sin cliente')}${s.colonia ? ' · ' + esc(s.colonia) : ''}</small>
          <small>${esc(ESTADO[s.estado] || s.estado)} · ${esc(s.personal || 'Sin técnico')} · ${esc(cuando(s.programada))}</small>
        </div>
        <div class="mp-item-der">
          ${s.prioridad === 'urgente' && abierta(s) ? '<span class="chip chip-cancelada">Urgente</span>' : ''}
          ${s.monto_c ? `<b>${pesos(s.monto_c)}</b>` : ''}
          ${chip}
        </div>
      </li>`;
    }).join('');
  }

  function marcarLista() {
    $$('#mp-lista [data-ir]').forEach((li) => li.classList.toggle('activo', Number(li.dataset.ir) === activa));
    $(`#mp-lista [data-ir="${activa}"]`)?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }

  function kpis() {
    const k = datos.kpis || {};
    $$('[data-kpi]').forEach((el) => {
      const v = k[el.dataset.kpi] ?? 0;
      el.textContent = el.hasAttribute('data-pesos') ? pesos(v) : v;
    });
  }

  function enfocar(id, abrir = true) {
    const m = marcas.get(Number(id));
    activa = Number(id);
    marcarLista();
    if (!m) { M.aviso('Esta solicitud no tiene ubicación o está oculta por los filtros.', 'info'); return; }
    let hecho = false;
    const abrirPopup = () => { if (!hecho && abrir) { hecho = true; m.openPopup(); } };
    mapa.once('moveend', abrirPopup);
    setTimeout(abrirPopup, 1100);
    mapa.flyTo(m.getLatLng(), Math.max(mapa.getZoom(), 15), { duration: 0.8 });
  }

  function resaltar(id) {
    const el = marcas.get(id)?.getElement()?.querySelector('.mp-m');
    if (el) { el.classList.remove('recien'); void el.offsetWidth; el.classList.add('recien'); }
    $(`#mp-lista [data-ir="${id}"]`)?.classList.add('recien');
  }

  // ---------------------------------------------------------------------------------------------
  // En vivo: llega un evento `mapa` o `pago` → se piden los datos y se repinta sin recargar.
  let espera = null, rutaActiva = null;
  async function refrescar() {
    const nuevo = await pedirJson(`/o/${org}/mapa/datos`);
    if (!nuevo?.ok) return;
    const antes = new Map(datos.solicitudes.map((s) => [s.id, s]));
    datos = nuevo;
    pintar();
    const hayDialogo = !!document.querySelector('dialog[open]');
    for (const s of datos.solicitudes) {
      const a = antes.get(s.id);
      if (!a) continue;
      if (!a.pagada && s.pagada) {
        // ¡Pagó! El pin brinca y se pone su anillo verde.
        resaltar(s.id);
        const m = marcas.get(s.id);
        if (m && !hayDialogo && !m.isPopupOpen()) mapa.flyTo(m.getLatLng(), Math.max(mapa.getZoom(), 14), { duration: 0.8 });
      } else if (a.estado !== s.estado || a.personal_id !== s.personal_id) {
        resaltar(s.id);
      }
    }
    if (rutaActiva) trazarRuta(true);
  }
  document.addEventListener('mistique:evento', (e) => {
    if (['mapa', 'pago', 'cobro'].includes(e.detail?.tipo)) { clearTimeout(espera); espera = setTimeout(refrescar, 350); }
  });

  async function accion(url, cuerpo, id) {
    const r = await M.post(url, cuerpo);
    if (!r.ok) { M.aviso(r.error || 'No se pudo completar la acción', 'error', 8000); return; }
    await refrescar();
    const m = marcas.get(id);
    if (m && !m.isPopupOpen()) m.openPopup();
  }

  // ---------------------------------------------------------------------------------------------
  // Nueva solicitud: clic en el mapa (o "Marcar en el mapa") para el pin; "Buscar dirección" opcional.
  const dlgNueva = $('#mp-nueva'), formN = $('#mp-nueva-form');
  let pinNuevo = null, coords = null, eligiendo = false, montoAuto = true;

  function ponerPin(ll) {
    coords = { lat: Number(ll.lat.toFixed(6)), lng: Number(ll.lng.toFixed(6)) };
    if (!pinNuevo) {
      pinNuevo = L.marker(ll, {
        draggable: true, zIndexOffset: 1000, title: 'Arrastra para ajustar',
        icon: L.divIcon({ className: 'mp-icono', html: '<span class="mp-m e-nuevo"><span class="mp-pin"><i>＋</i></span></span>', iconSize: [34, 42], iconAnchor: [17, 37] }),
      }).addTo(mapa);
      pinNuevo.on('dragend', () => ponerPin(pinNuevo.getLatLng()));
    } else {
      pinNuevo.setLatLng(ll);
    }
    $('#mp-coords').textContent = `📍 Ubicación marcada: ${coords.lat.toFixed(5)}, ${coords.lng.toFixed(5)}`;
    $('#mp-ubicacion').classList.add('ok');
  }
  function quitarPin() {
    if (pinNuevo) { mapa.removeLayer(pinNuevo); pinNuevo = null; }
    coords = null;
    $('#mp-coords').textContent = 'Sin ubicación: búscala o márcala en el mapa';
    $('#mp-ubicacion').classList.remove('ok');
  }
  function abrirNueva(pre = {}) {
    formN.reset();
    montoAuto = true;
    $('#mp-cli-nuevo').classList.add('oculto');
    $('#mp-resultados').classList.add('oculto');
    $('#mp-nueva-error').classList.add('oculto');
    quitarPin();
    if (pre.lat != null) ponerPin(L.latLng(pre.lat, pre.lng));
    dlgNueva.showModal();
    formN.titulo.focus();
  }
  function elegir() {
    eligiendo = true;
    dlgNueva.close();
    document.body.classList.add('mp-eligiendo');
    caja.scrollIntoView({ block: 'center', behavior: 'smooth' });
  }
  function terminarEleccion(reabrir) {
    eligiendo = false;
    document.body.classList.remove('mp-eligiendo');
    if (reabrir) dlgNueva.showModal();
  }
  dlgNueva.addEventListener('close', () => { if (!eligiendo) quitarPin(); });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && eligiendo) terminarEleccion(true); });

  mapa.on('click', (e) => {
    if (eligiendo) { ponerPin(e.latlng); terminarEleccion(true); return; }
    L.popup({ closeButton: true, autoPan: false })
      .setLatLng(e.latlng)
      .setContent(`<button type="button" class="btn btn-chico btn-acento" data-acc="nueva-aqui" data-lat="${e.latlng.lat.toFixed(6)}" data-lng="${e.latlng.lng.toFixed(6)}">＋ Nueva solicitud aquí</button>`)
      .openOn(mapa);
  });

  formN.cliente_id.addEventListener('change', () => {
    const nuevo = formN.cliente_id.value === 'nuevo';
    $('#mp-cli-nuevo').classList.toggle('oculto', !nuevo);
    if (nuevo) formN.cliente_nuevo.focus();
  });
  formN.servicio_id.addEventListener('change', () => {
    const precio = Number(formN.servicio_id.selectedOptions[0]?.dataset.precio || 0);
    if (montoAuto || !formN.monto.value.trim()) { formN.monto.value = precio ? (precio / 100).toFixed(2) : ''; montoAuto = true; }
    if (!formN.titulo.value.trim() && precio) formN.titulo.value = formN.servicio_id.selectedOptions[0].textContent.split(' · ')[0];
  });
  formN.monto.addEventListener('input', () => { montoAuto = false; });
  formN.direccion.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); buscar(); } });

  async function buscar() {
    const q = formN.direccion.value.trim();
    const ul = $('#mp-resultados');
    ul.classList.remove('oculto');
    if (q.length < 4) { ul.innerHTML = '<li class="tenue">Escribe la dirección: calle y número, colonia y municipio.</li>'; return; }
    const btn = $('[data-acc="buscar"]', formN);
    btn.disabled = true;
    ul.innerHTML = '<li class="tenue">Buscando en OpenStreetMap…</li>';
    try {
      const r = await pedirJson(`/o/${org}/mapa/geocodificar?q=${encodeURIComponent(q)}`);
      if (!r.ok) { ul.innerHTML = `<li class="tenue">${esc(r.error || 'No se pudo buscar')}</li>`; return; }
      if (!r.resultados.length) { ul.innerHTML = '<li class="tenue">Sin resultados. Marca el punto directamente en el mapa.</li>'; return; }
      ul.innerHTML = r.resultados.map((l) => `<li><button type="button" class="mp-lugar" data-acc="lugar" data-lat="${l.lat}" data-lng="${l.lng}">${esc(l.nombre)}</button></li>`).join('');
    } catch (_) {
      ul.innerHTML = '<li class="tenue">No se pudo buscar. Marca el punto directamente en el mapa.</li>';
    } finally { btn.disabled = false; }
  }

  formN.addEventListener('submit', async (e) => {
    e.preventDefault();
    const err = $('#mp-nueva-error');
    err.classList.add('oculto');
    if (!formN.titulo.value.trim()) { mostrarError(err, 'Escribe qué hay que hacer.'); formN.titulo.focus(); return; }
    if (!coords) { mostrarError(err, 'Marca la ubicación: busca la dirección o usa «Marcar en el mapa».'); return; }
    const cli = formN.cliente_id.value;
    const cuerpo = {
      titulo: formN.titulo.value,
      descripcion: formN.descripcion.value,
      cliente_id: cli && cli !== 'nuevo' ? Number(cli) : null,
      cliente_nuevo: cli === 'nuevo' ? formN.cliente_nuevo.value : '',
      servicio_id: Number(formN.servicio_id.value) || null,
      monto: formN.monto.value,
      direccion: formN.direccion.value,
      lat: coords.lat,
      lng: coords.lng,
      prioridad: formN.prioridad.value,
      personal_id: Number(formN.personal_id.value) || null,
      programada: formN.programada.value,
    };
    const btn = $('#mp-nueva-ok');
    btn.disabled = true;
    try {
      const r = await M.post(`/o/${org}/mapa`, cuerpo);
      if (!r.ok) { mostrarError(err, r.error || 'No se pudo guardar la solicitud'); return; }
      dlgNueva.close();
      await refrescar();
      if (!marcas.has(r.id)) {
        // Que se vea aunque los filtros la escondieran.
        Object.assign(filtro, { estado: 'activas', tecnico: '', periodo: 'todo' });
        sincronizarFiltros();
        pintar();
      }
      enfocar(r.id);
    } finally { btn.disabled = false; }
  });

  // ---------------------------------------------------------------------------------------------
  // Cobrar con CoDi en sitio: el técnico termina y cobra ahí (QR en su celular o notificación al cliente).
  const dlgCobro = $('#mp-cobro'), formC = $('#mp-cobro-form');
  function abrirCobro(s, nuevo) {
    if (!s) return;
    dlgCobro.dataset.id = s.id;
    dlgCobro.dataset.nuevo = nuevo ? '1' : '';
    $('#mp-cobro-concepto').textContent = s.concepto;
    $('#mp-cobro-cliente').textContent = [s.cliente, s.direccion].filter(Boolean).join(' · ');
    formC.monto.value = s.monto_c ? (s.monto_c / 100).toFixed(2) : '';
    formC.canal.value = 'qr';
    formC.telefono.value = '';
    formC.telefono.required = false;
    $('#mp-tel').classList.add('oculto');
    $('#mp-cobro-error').classList.add('oculto');
    mapa.closePopup();
    dlgCobro.showModal();
    if (!s.monto_c) formC.monto.focus();
  }
  formC.addEventListener('change', () => {
    const pn = formC.canal.value === 'pn';
    $('#mp-tel').classList.toggle('oculto', !pn);
    formC.telefono.required = pn;
    if (pn) formC.telefono.focus();
  });
  formC.addEventListener('submit', async (e) => {
    e.preventDefault();
    const err = $('#mp-cobro-error');
    err.classList.add('oculto');
    const canal = formC.canal.value;
    const telefono = canal === 'pn' ? formC.telefono.value.replace(/\D/g, '') : '';
    const monto_c = centavos(formC.monto.value);
    if (!(monto_c > 0)) { mostrarError(err, 'Escribe el monto a cobrar.'); return; }
    if (canal === 'pn' && telefono.replace(/^52(?=\d{10}$)/, '').length !== 10) { mostrarError(err, 'El celular debe tener 10 dígitos.'); return; }
    const btn = $('#mp-cobro-ok');
    btn.disabled = true;
    btn.textContent = 'Creando cobro…';
    try {
      const r = await M.post(`/o/${org}/mapa/${dlgCobro.dataset.id}/cobro`, { canal, telefono, monto_c, nuevo: !!dlgCobro.dataset.nuevo });
      if (!r.ok) { mostrarError(err, r.error || 'No se pudo crear el cobro'); return; }
      if (r.canal === 'pn' && !r.existente) {
        M.aviso('📲 Notificación CoDi enviada al celular del cliente. El pin se pondrá verde en cuanto pague.', 'pago', 9000);
        formC.telefono.value = '';
        dlgCobro.close();
        refrescar();
      } else {
        location.href = r.url; // Pantalla del cobro: QR para mostrar en el celular o enlace para compartir.
      }
    } finally {
      btn.disabled = false;
      btn.textContent = 'Cobrar con CoDi';
    }
  });

  // ---------------------------------------------------------------------------------------------
  // Ruta del día (vecino más cercano, calculada en el servidor; sin API de rutas externa)
  async function trazarRuta(silencio = false) {
    const pid = (rutaActiva && silencio) ? rutaActiva.pid : $('#mp-r-tecnico').value;
    const dia = (rutaActiva && silencio) ? rutaActiva.dia : ($('#mp-r-dia').value || datos.hoy);
    if (!pid) { M.aviso('Elige un técnico', 'error'); return; }
    rutaActiva = { pid, dia };
    const r = await pedirJson(`/o/${org}/mapa/ruta?personal_id=${encodeURIComponent(pid)}&dia=${encodeURIComponent(dia)}`);
    capaRuta.clearLayers();
    const res = $('#mp-ruta-res');
    if (!r.ok) { res.innerHTML = `<p class="alerta mal">${esc(r.error)}</p>`; return; }
    if (!r.paradas.length) {
      res.innerHTML = `<p class="vacio">${esc(r.tecnico)} no tiene visitas con ubicación ese día.</p>`;
      return;
    }
    const acento = getComputedStyle(document.body).getPropertyValue('--acento').trim() || 'currentColor';
    const pts = r.paradas.map((p) => [p.solicitud.lat, p.solicitud.lng]);
    L.polyline(pts, { color: acento, weight: 9, opacity: 0.22, interactive: false }).addTo(capaRuta);
    L.polyline(pts, { color: acento, weight: 3, opacity: 0.95, dashArray: '8 8', interactive: false }).addTo(capaRuta);
    r.paradas.forEach((p) => {
      L.marker([p.solicitud.lat, p.solicitud.lng], {
        interactive: false, zIndexOffset: 900, keyboard: false,
        icon: L.divIcon({ className: 'mp-icono', html: `<span class="mp-num">${p.orden}</span>`, iconSize: [24, 24], iconAnchor: [-6, 46] }),
      }).addTo(capaRuta);
    });
    if (!silencio) mapa.flyToBounds(L.latLngBounds(pts).pad(0.25), { duration: 0.8, maxZoom: 15 });
    res.innerHTML = `<p class="mp-ruta-resumen"><b>${esc(r.tecnico)}</b> · ${r.paradas.length} visita${r.paradas.length === 1 ? '' : 's'} · ~${r.km} km en línea recta${r.sin_ubicacion ? ` · ${r.sin_ubicacion} sin ubicación` : ''}</p>
      <ol class="mp-ruta-lista">${r.paradas.map((p) => `<li data-ir="${p.solicitud.id}" class="e-${esc(p.solicitud.estado)}">
        <span class="mp-num">${p.orden}</span>
        <div><strong>${esc(p.solicitud.titulo)}</strong><small>${esc(cuando(p.solicitud.programada))} · ${esc(p.solicitud.colonia || p.solicitud.direccion)}${p.km ? ` · +${p.km} km` : ''}</small></div>
        <span class="mp-dot" title="${esc(ESTADO[p.solicitud.estado])}"></span></li>`).join('')}</ol>
      <p class="tenue mp-nota">Orden sugerido: empieza por la visita más temprana y sigue con la más cercana. Distancias aproximadas, sin tráfico.</p>
      <button type="button" class="btn btn-chico" data-acc="quitar-ruta">Quitar ruta</button>`;
  }
  function quitarRuta() {
    rutaActiva = null;
    capaRuta.clearLayers();
    $('#mp-ruta-res').innerHTML = '';
  }

  // ---------------------------------------------------------------------------------------------
  // Controles
  function sincronizarFiltros() {
    $('#mp-f-estado').value = filtro.estado;
    $('#mp-f-tecnico').value = filtro.tecnico;
    $$('[data-periodo]').forEach((b) => b.classList.toggle('activo', b.dataset.periodo === filtro.periodo));
  }
  $('#mp-f-estado').addEventListener('change', (e) => { filtro.estado = e.target.value; pintar(); });
  $('#mp-f-tecnico').addEventListener('change', (e) => { filtro.tecnico = e.target.value; pintar(); });
  $('#mp-lista').addEventListener('keydown', (e) => {
    const li = e.target.closest('[data-ir]');
    if (li && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); enfocar(li.dataset.ir); }
  });

  document.addEventListener('click', async (e) => {
    const t = e.target;
    if (t.tagName === 'DIALOG') { t.close(); return; }
    const cerrar = t.closest('[data-cerrar]');
    if (cerrar) { cerrar.closest('dialog')?.close(); return; }
    const per = t.closest('[data-periodo]');
    if (per) { filtro.periodo = per.dataset.periodo; sincronizarFiltros(); pintar(); return; }
    const tab = t.closest('[data-tab]');
    if (tab) {
      $$('[data-tab]').forEach((b) => b.classList.toggle('activo', b === tab));
      $('#mp-tab-lista').classList.toggle('oculto', tab.dataset.tab !== 'lista');
      $('#mp-tab-ruta').classList.toggle('oculto', tab.dataset.tab !== 'ruta');
      return;
    }
    const b = t.closest('[data-acc]');
    if (!b) {
      const ir = t.closest('[data-ir]');
      if (ir) enfocar(ir.dataset.ir);
      return;
    }
    const id = Number(b.dataset.id);
    switch (b.dataset.acc) {
      case 'nueva': abrirNueva(); break;
      case 'nueva-aqui': mapa.closePopup(); abrirNueva({ lat: Number(b.dataset.lat), lng: Number(b.dataset.lng) }); break;
      case 'elegir': elegir(); break;
      case 'cancelar-eleccion': terminarEleccion(true); break;
      case 'buscar': buscar(); break;
      case 'lugar': {
        const ll = L.latLng(Number(b.dataset.lat), Number(b.dataset.lng));
        ponerPin(ll);
        mapa.setView(ll, 16);
        $('#mp-resultados').classList.add('oculto');
        break;
      }
      case 'asignar': {
        const sel = document.querySelector(`[data-tecnico="${id}"]`);
        if (!sel?.value) { M.aviso('Elige un técnico de la lista', 'error'); return; }
        b.disabled = true;
        await accion(`/o/${org}/mapa/${id}/asignar`, { personal_id: Number(sel.value) }, id);
        break;
      }
      case 'estado': {
        const s = porId(id);
        if (b.dataset.estado === 'cancelada' && !confirm(`¿Cancelar «${s?.titulo || 'la solicitud'}»?`)) return;
        b.disabled = true;
        await accion(`/o/${org}/mapa/${id}/estado`, { estado: b.dataset.estado }, id);
        break;
      }
      case 'cobrar': abrirCobro(porId(id), !!b.dataset.nuevo); break;
      case 'trazar': trazarRuta(); break;
      case 'quitar-ruta': quitarRuta(); break;
      default: break;
    }
  });

  // ---------------------------------------------------------------------------------------------
  // Arranque: pinta y encuadra todas las solicitudes activas.
  pintar();
  const puntos = [...marcas.values()].map((m) => m.getLatLng());
  if (puntos.length) mapa.fitBounds(L.latLngBounds(puntos).pad(0.15), { maxZoom: 14 });
  // ?solicitud=ID abre directamente una solicitud (enlaces desde la bitácora u otras pantallas).
  const pedida = new URLSearchParams(location.search).get('solicitud');
  if (pedida && porId(pedida)) setTimeout(() => enfocar(pedida), 400);
})();
