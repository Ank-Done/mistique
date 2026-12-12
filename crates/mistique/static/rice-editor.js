// Mistique · editor de estilo (/o/{org}/estilo). Cada control cambia el «borrador» y lo aplica al
// instante con Rice.aplicar (variables CSS): la página entera es la vista previa.
(() => {
  'use strict';
  const R = window.Rice;
  const M = window.Mistique;
  let datos;
  try { datos = JSON.parse(document.getElementById('estilo-datos').textContent); } catch { return; }
  if (!R || !datos) return;
  const { org, puede, presets } = datos;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const clon = (o) => JSON.parse(JSON.stringify(o));
  const leerRuta = (o, ruta) => ruta.split('.').reduce((x, k) => x?.[k], o);
  const ponerRuta = (o, ruta, v) => { const ks = ruta.split('.'); const ult = ks.pop(); ks.reduce((x, k) => x[k], o)[ult] = v; };
  const aviso = (t, tipo, ms) => M?.aviso(t, tipo, ms);
  const estado = (t) => { $('#estilo-estado').textContent = t; };

  let borrador = R.actual();
  let sucio = false;
  const marcar = (s) => { sucio = s; $('#estilo-sucio').hidden = !s; };

  // ── Controles ↔ borrador ───────────────────────────────────────────────────────────────
  function salida(el) {
    if (el.type !== 'range') return;
    const o = $(`[data-salida="${el.dataset.ruta}"]`);
    if (o) o.textContent = el.value + (el.dataset.sufijo || '');
  }
  function pintar() {
    $$('[data-ruta]').forEach((el) => {
      const v = leerRuta(borrador, el.dataset.ruta);
      if (el.type === 'checkbox') el.checked = !!v;
      else if (el.tagName === 'SELECT' && v !== undefined && ![...el.options].some((o) => o.value === String(v))) el.value = el.options[0]?.value;
      else el.value = v ?? '';
      salida(el);
    });
    $$('[data-hex]').forEach((el) => { el.value = leerRuta(borrador, el.dataset.hex) || ''; });
    const d = borrador.distribucion;
    $$('[data-barra-mod]').forEach((s) => {
      const id = s.dataset.barraMod;
      s.value = d.barra_izq.includes(id) ? 'izq' : d.barra_centro.includes(id) ? 'centro' : d.barra_der.includes(id) ? 'der' : 'no';
    });
    const fi = $('#estilo-fondo-imagen');
    if (fi) fi.value = [...fi.options].some((o) => o.value === borrador.fondo.imagen) ? borrador.fondo.imagen : '';
    $$('[data-preset]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.preset === borrador.base)));
    const p = presets.find((x) => x.id === borrador.base);
    $('#estilo-base').textContent = 'base: ' + (p ? p.nombre : borrador.base);
    colocados();
    contraste();
  }
  function vivo() {
    borrador = R.aplicar(borrador, { animar: false });
    marcar(true);
    contraste();
  }
  document.addEventListener('input', (e) => {
    const el = e.target;
    if (el.matches('input[type="color"][data-ruta]')) {
      ponerRuta(borrador, el.dataset.ruta, el.value.toUpperCase());
      const h = $(`[data-hex="${el.dataset.ruta}"]`); if (h) h.value = el.value.toUpperCase();
      vivo();
    } else if (el.matches('input[type="range"][data-ruta]')) {
      ponerRuta(borrador, el.dataset.ruta, Number(el.value)); salida(el); vivo();
    } else if (el.matches('input[type="text"][data-ruta]')) {
      ponerRuta(borrador, el.dataset.ruta, el.value); vivo();
    }
  });
  document.addEventListener('change', (e) => {
    const el = e.target;
    if (el.matches('[data-hex]')) {
      const h = R.hex(el.value);
      if (!h) { el.value = leerRuta(borrador, el.dataset.hex); aviso('Color inválido: usa #RRGGBB', 'error', 3000); return; }
      ponerRuta(borrador, el.dataset.hex, h);
      const c = $(`input[type="color"][data-ruta="${el.dataset.hex}"]`); if (c) c.value = h.toLowerCase();
      vivo();
    } else if (el.matches('select[data-ruta]')) {
      ponerRuta(borrador, el.dataset.ruta, el.value); vivo();
      if (el.dataset.ruta === 'fondo.patron' && el.value === 'imagen' && !borrador.fondo.imagen) aviso('Elige o sube una imagen de fondo', 'info', 3500);
    } else if (el.matches('input[type="checkbox"][data-ruta]')) {
      ponerRuta(borrador, el.dataset.ruta, el.checked); vivo();
    } else if (el.matches('[data-barra-mod]')) {
      const id = el.dataset.barraMod, d = borrador.distribucion;
      ['barra_izq', 'barra_centro', 'barra_der'].forEach((k) => { d[k] = d[k].filter((m) => m !== id); });
      if (el.value !== 'no') d['barra_' + el.value].push(id);
      if (d.barra === 'no') { d.barra = 'arriba'; $('[data-ruta="distribucion.barra"]').value = 'arriba'; }
      vivo();
    } else if (el.id === 'estilo-fondo-imagen') {
      borrador.fondo.imagen = el.value;
      if (el.value) borrador.fondo.patron = 'imagen';
      vivo(); pintar();
    } else if (el.id === 'estilo-mover') {
      R.stickersEditar(el.checked, alCambiarStickers);
    }
  });

  // ── Pestañas (roving tabindex) ─────────────────────────────────────────────────────────
  const pestanas = $$('[role="tab"]');
  function elegir(tab) {
    pestanas.forEach((t) => { const on = t === tab; t.setAttribute('aria-selected', String(on)); t.tabIndex = on ? 0 : -1; $('#' + t.getAttribute('aria-controls')).hidden = !on; });
    if (tab.id === 'pest-sprites' && !$('#estilo-mover').checked) { /* el usuario decide si mueve */ }
  }
  pestanas.forEach((t, i) => {
    t.addEventListener('click', () => elegir(t));
    t.addEventListener('keydown', (e) => {
      const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!d) return;
      const n = pestanas[(i + d + pestanas.length) % pestanas.length];
      elegir(n); n.focus();
    });
  });

  // ── Presets ────────────────────────────────────────────────────────────────────────────
  $$('[data-preset]').forEach((b) => b.addEventListener('click', () => {
    const p = presets.find((x) => x.id === b.dataset.preset);
    if (!p) return;
    borrador = clon(p.tema);
    borrador.nombre = p.nombre;
    borrador = R.aplicar(borrador);
    marcar(true); pintar();
    estado(`Probando «${p.nombre}». Aplícalo al negocio o sólo a este navegador.`);
  }));

  // ── Contraste ──────────────────────────────────────────────────────────────────────────
  const aHex = (v) => {
    v = (v || '').trim();
    if (R.hex(v)) return R.hex(v);
    const m = v.match(/\d+(\.\d+)?/g);
    return m && m.length >= 3 ? '#' + m.slice(0, 3).map((n) => Math.round(+n).toString(16).padStart(2, '0')).join('').toUpperCase() : null;
  };
  function contraste() {
    const c = borrador.colores;
    const acento = c.acento_giro ? (aHex(getComputedStyle(document.body).getPropertyValue('--acento')) || c.acento) : c.acento;
    const sobre = R.sobreAcento({ ...c, acento });
    const pares = [
      ['Texto sobre panel', c.texto, c.panel, 4.5], ['Texto tenue sobre panel', c.tenue, c.panel, 4.5], ['Texto sobre fondo', c.texto, c.fondo, 4.5],
      ['Texto tenue sobre panel 2', c.tenue, c.panel2, 4.5], ['Botón de acento', sobre, acento, 4.5], ['Acento sobre panel (íconos, foco)', acento, c.panel, 3],
      ['Éxito sobre panel', c.ok, c.panel, 4.5], ['Aviso sobre panel', c.aviso, c.panel, 4.5], ['Error sobre panel', c.mal, c.panel, 4.5],
    ];
    let malos = 0;
    $('#estilo-contraste').replaceChildren(...pares.map(([n, a, b, min]) => {
      const r = R.contraste(a, b);
      const li = document.createElement('li');
      const ok = r >= min;
      if (!ok) malos++;
      li.className = ok ? 'ok' : 'mal';
      li.innerHTML = '<span></span><b></b>';
      li.firstChild.textContent = n + (min < 4.5 ? ' (mín. 3:1)' : '');
      li.lastChild.textContent = r.toFixed(2) + ':1';
      if (!ok) li.title = `Contraste bajo: mínimo ${min}:1`;
      return li;
    }));
    if (malos) $('#estilo-contraste').setAttribute('aria-label', `${malos} combinaciones con contraste bajo`);
    else $('#estilo-contraste').removeAttribute('aria-label');
  }

  // ── Stickers ───────────────────────────────────────────────────────────────────────────
  function alCambiarStickers(lista) { borrador.sprites.colocados = lista; vivo(); colocados(); }
  function colocados() {
    const ul = $('#estilo-colocados');
    ul.replaceChildren(...borrador.sprites.colocados.map((s, i) => {
      const li = document.createElement('li');
      li.appendChild(R.crearSprite(s.s));
      const mini = document.createElement('div');
      mini.className = 'mini';
      mini.innerHTML = `<label>Tamaño <input type="number" min="16" max="256" step="4" data-st="t"></label>
        <label>Giro <input type="number" min="-180" max="180" step="5" data-st="r"></label>
        <label>Anim. <select data-st="anim"><option value="no">ninguna</option><option value="flota">flota</option><option value="gira">gira</option><option value="late">late</option></select></label>
        <label>Capa <select data-st="capa"><option value="pantalla">pantalla</option><option value="tablero">sólo tablero</option></select></label>`;
      mini.querySelectorAll('[data-st]').forEach((c) => {
        c.value = s[c.dataset.st];
        c.addEventListener('change', () => { borrador.sprites.colocados[i][c.dataset.st] = c.type === 'number' ? Number(c.value) : c.value; vivo(); });
      });
      const quitar = document.createElement('button');
      quitar.type = 'button'; quitar.className = 'btn btn-chico btn-peligro'; quitar.textContent = 'Quitar';
      quitar.setAttribute('aria-label', `Quitar sticker ${s.s}`);
      quitar.addEventListener('click', () => { borrador.sprites.colocados.splice(i, 1); vivo(); colocados(); });
      li.append(mini, quitar);
      return li;
    }));
  }
  $('#estilo-paquete').addEventListener('click', (e) => {
    const b = e.target.closest('[data-agregar]');
    if (!b) return;
    if (borrador.sprites.colocados.length >= 30) { aviso('Máximo 30 stickers', 'error', 3000); return; }
    borrador.sprites.colocados.push({ s: b.dataset.agregar, x: 40 + Math.round(Math.random() * 20), y: 35 + Math.round(Math.random() * 20), t: 56, r: 0, capa: 'pantalla', anim: 'no' });
    vivo(); colocados();
    const mover = $('#estilo-mover');
    if (!mover.checked) { mover.checked = true; R.stickersEditar(true, alCambiarStickers); }
    aviso('Sticker pegado: arrástralo a donde quieras', 'info', 3000);
  });
  $('#estilo-quitar-stickers').addEventListener('click', () => { borrador.sprites.colocados = []; vivo(); colocados(); });
  $('#estilo-fichas-reset').addEventListener('click', () => { borrador.tablero.fichas = {}; vivo(); aviso('Posiciones del tablero de fábrica (aplica para guardar)', 'info', 3000); });

  // ── Imágenes propias ───────────────────────────────────────────────────────────────────
  async function subir(archivo) {
    if (archivo.size > 1_500_000) { aviso(`«${archivo.name}» pesa más de 1.5 MB`, 'error'); return null; }
    const fd = new FormData();
    fd.append('archivo', archivo);
    const r = await fetch(`/o/${org}/estilo/imagenes`, { method: 'POST', headers: { 'X-CSRF': M.csrf }, body: fd }).then((x) => x.json()).catch(() => null);
    if (!r?.ok) { aviso(r?.error || 'No se pudo subir la imagen', 'error'); return null; }
    agregarImagen(r);
    return r;
  }
  function agregarImagen(r) {
    const id = 'u:' + r.id;
    const op = (sel, valor) => { const s = $(sel); if (!s) return; const o = document.createElement('option'); o.value = valor; o.textContent = (sel === '#estilo-figura' ? 'Propia: ' : '') + r.nombre; s.appendChild(o); };
    op('#estilo-figura', id);
    op('#estilo-fondo-imagen', r.url);
    const b = document.createElement('button');
    b.type = 'button'; b.className = 'estilo-sprite'; b.dataset.agregar = id; b.title = r.nombre; b.setAttribute('aria-label', 'Pegar ' + r.nombre);
    b.appendChild(R.crearSprite(id));
    $('#estilo-paquete').appendChild(b);
    const li = document.createElement('li');
    li.dataset.img = r.id;
    li.appendChild(R.crearSprite(id));
    const n = document.createElement('span'); n.textContent = r.nombre; li.appendChild(n);
    if (puede) {
      const x = document.createElement('button');
      x.type = 'button'; x.className = 'btn btn-chico btn-peligro'; x.dataset.borrarImg = r.id; x.textContent = 'Borrar'; x.setAttribute('aria-label', 'Borrar ' + r.nombre);
      li.appendChild(x);
    }
    $('#estilo-imagenes').appendChild(li);
  }
  $$('[data-subir]').forEach((inp) => inp.addEventListener('change', async () => {
    if (!puede) { aviso('Sólo quien administra el negocio puede subir imágenes', 'error'); inp.value = ''; return; }
    const st = $('#estilo-subida');
    let ultima = null;
    for (const f of inp.files) { if (st) st.textContent = `Subiendo ${f.name}…`; ultima = (await subir(f)) || ultima; }
    if (st) st.textContent = '';
    inp.value = '';
    if (ultima && inp.dataset.subir === 'fondo') { borrador.fondo.imagen = ultima.url; borrador.fondo.patron = 'imagen'; vivo(); pintar(); }
    if (ultima) aviso('Imagen lista en tu paquete de sprites', 'pago', 3000);
  }));
  $('#estilo-imagenes').addEventListener('click', async (e) => {
    const b = e.target.closest('[data-borrar-img]');
    if (!b || !confirm('¿Borrar esta imagen del paquete del negocio?')) return;
    const r = await M.post(`/o/${org}/estilo/imagenes/${b.dataset.borrarImg}/borrar`, {});
    if (!r?.ok) { aviso(r?.error || 'No se pudo borrar', 'error'); return; }
    const id = b.dataset.borrarImg;
    b.closest('li').remove();
    $$(`[data-agregar="u:${id}"]`).forEach((x) => x.remove());
    $$(`option[value="u:${id}"], option[value$="/estilo/img/${id}"]`).forEach((x) => x.remove());
    borrador.sprites.colocados = borrador.sprites.colocados.filter((s) => s.s !== 'u:' + id);
    if (borrador.sprites.figura === 'u:' + id) borrador.sprites.figura = 'mimi';
    if (borrador.fondo.imagen.endsWith('/' + id)) { borrador.fondo.imagen = ''; borrador.fondo.patron = 'ninguno'; }
    vivo(); pintar();
  });

  // ── Aplicar / guardar ──────────────────────────────────────────────────────────────────
  $('#estilo-negocio')?.addEventListener('click', async (e) => {
    const b = e.currentTarget;
    b.disabled = true; b.classList.add('cargando');
    const r = await M.post(`/o/${org}/estilo`, { tema: borrador }).catch(() => null);
    b.disabled = false; b.classList.remove('cargando');
    if (!r?.ok) { aviso(r?.error || 'No se pudo guardar', 'error'); return; }
    R.fijarServidor(r.tema);
    if (R.local()) R.quitarLocal(); else R.aplicar(r.tema, { animar: false });
    borrador = R.actual();
    marcar(false); pintar(); avisos(r.avisos);
    estado(`Listo: «${r.tema.nombre}» es el estilo de todo el negocio.`);
    aviso('Estilo aplicado a todo el negocio ✦', 'pago');
  });
  $('#estilo-navegador').addEventListener('click', () => {
    const t = R.guardarLocal(borrador);
    if (!t) return;
    borrador = R.actual();
    marcar(false); pintar();
    estado(`«${t.nombre}» se aplica sólo en este navegador.`);
    aviso('Estilo guardado en este navegador', 'pago', 3500);
  });
  $('#estilo-descartar').addEventListener('click', () => {
    borrador = R.aplicar(R.local() || R.servidor());
    marcar(false); pintar();
    estado('Cambios descartados.');
  });
  $('#estilo-quitar-local').addEventListener('click', () => {
    R.quitarLocal();
    borrador = R.actual();
    marcar(false); pintar();
    estado('Este navegador vuelve a usar el estilo del negocio.');
  });
  $('#estilo-fabrica')?.addEventListener('click', async () => {
    if (!confirm('¿Volver al estilo de fábrica (Mistique) para todo el negocio?')) return;
    const r = await M.post(`/o/${org}/estilo/restablecer`, {});
    if (!r?.ok) { aviso(r?.error || 'No se pudo restablecer', 'error'); return; }
    R.fijarServidor(r.tema);
    if (R.local()) R.quitarLocal(); else R.aplicar(r.tema);
    borrador = R.actual();
    marcar(false); pintar();
    estado('Este negocio usa el estilo de fábrica.');
  });
  document.addEventListener('rice:local', () => { borrador = R.actual(); marcar(false); pintar(); });

  // ── Importar / exportar ────────────────────────────────────────────────────────────────
  $('#estilo-exportar').addEventListener('click', () => {
    const blob = new Blob([JSON.stringify(borrador, null, 2) + '\n'], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob); a.download = 'mistique.estilo.json';
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  });
  function avisos(lista) {
    const ul = $('#estilo-avisos');
    ul.replaceChildren(...(lista || []).map((t) => { const li = document.createElement('li'); li.textContent = t; return li; }));
  }
  async function importar(texto) {
    let v;
    try { v = JSON.parse(texto); } catch { avisos(['El archivo no es JSON válido.']); aviso('JSON inválido', 'error', 3000); return; }
    const r = await M.post('/estilo/sanear', { tema: v.tema || v }).catch(() => null);
    if (!r?.ok) { aviso('No se pudo validar el estilo', 'error'); return; }
    borrador = R.aplicar(r.tema);
    marcar(true); pintar(); avisos(r.avisos);
    estado(`Importado «${r.tema.nombre}»${r.avisos.length ? ` con ${r.avisos.length} ajuste(s)` : ''}. Aplícalo para conservarlo.`);
  }
  $('#estilo-archivo').addEventListener('change', async (e) => {
    const f = e.target.files[0];
    if (!f) return;
    if (f.size > 2_000_000) { aviso('Archivo demasiado grande', 'error'); return; }
    await importar(await f.text());
    e.target.value = '';
  });
  $('#estilo-importar').addEventListener('click', () => { const t = $('#estilo-pegar').value.trim(); if (t) importar(t); });

  addEventListener('beforeunload', (e) => { if (sucio) { e.preventDefault(); e.returnValue = ''; } });
  pintar();
  if (R.local()) estado('Este navegador tiene su propio estilo (encima del del negocio).');
})();
