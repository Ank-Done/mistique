// Mistique · motor de estilos («Tu escritorio»). Sin dependencias.
// Se carga al inicio de <body> (sin defer) para aplicar el estilo de este navegador antes de la
// primera pintura. Después arma la barra de estado, las decoraciones de ventana, el tablero en
// mosaico, los stickers, la mascota y la paleta de comandos (Ctrl+K).
//
//   Rice.aplicar(tema)        → aplica un estilo al vuelo (variables CSS + atributos data-*)
//   Rice.guardarLocal(tema)   → «sólo en este navegador» (localStorage)   Rice.quitarLocal()
//   Rice.sanear(tema)         → mismo criterio que src/estilos.rs (lista blanca, rangos, colores hex)
//   Rice.abrirPaleta('estilo ')  Rice.acomodar(true)  Rice.stickersEditar(true, alCambiar)
(() => {
  'use strict';
  const body = document.body;
  const raiz = document.documentElement;
  const CLAVE = 'mistique:estilo';
  const yo = document.currentScript;
  const V = (yo && new URL(yo.src, location.href).searchParams.get('v')) || '';
  const org = body.dataset.org || '';
  const leer = (id) => { try { return JSON.parse(document.getElementById(id)?.textContent || 'null'); } catch { return null; } };
  let servidor = leer('rice-datos');
  if (!servidor || !servidor.colores) return;
  const quieto = () => matchMedia('(prefers-reduced-motion: reduce)').matches || actual?.efectos?.movimiento === 'reducido';
  const aviso = (t, tipo = 'info', ms) => window.Mistique?.aviso?.(t, tipo, ms);

  // ── Catálogos (espejo de src/estilos.rs) ────────────────────────────────────────────────
  const FUENTES = {
    sistema: '"Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, "Helvetica Neue", Arial, sans-serif',
    'sistema-display': '"Bahnschrift", "Segoe UI Variable Display", "Segoe UI", system-ui, -apple-system, sans-serif',
    'sistema-mono': '"Cascadia Code", "SFMono-Regular", Consolas, monospace',
    jetbrains: '"JetBrains Mono", "Cascadia Code", Consolas, monospace',
    plex: '"IBM Plex Mono", "Cascadia Code", Consolas, monospace',
    grotesk: '"Space Grotesk", "Segoe UI", system-ui, sans-serif',
    serif: 'Georgia, "Times New Roman", serif',
    losa: 'Rockwell, "Roboto Slab", "Courier New", Georgia, serif',
  };
  const OP = {
    fuente: Object.keys(FUENTES),
    lateral: ['izquierda', 'derecha', 'arriba', 'abajo', 'oculta'],
    barra: ['no', 'arriba', 'abajo'],
    deco: ['ninguna', 'titulo', 'ascii', 'cartel'],
    borde: ['solido', 'discontinuo', 'punteado', 'ascii'],
    densidad: ['compacta', 'normal', 'amplia'],
    sombra: ['suave', 'dura', 'ninguna'],
    movimiento: ['normal', 'reducido'],
    patron: ['escamas', 'ninguno', 'puntos', 'rejilla', 'topo', 'trama', 'escenario', 'mapa', 'imagen'],
    tinta: ['acento', 'acento2', 'acento3', 'texto', 'tenue'],
    mascota: ['no', 'quieta', 'pasea'],
    esquina: ['abajo-derecha', 'abajo-izquierda', 'arriba-derecha', 'arriba-izquierda'],
    cursor: ['sistema', 'pixel', 'timon'],
    anim: ['no', 'flota', 'gira', 'late'],
    capa: ['pantalla', 'tablero'],
    modulo: ['espacios', 'reloj', 'negocio', 'pey', 'vivo', 'ecualizador', 'mascota', 'tema'],
  };
  const STICKERS = ['mimi', 'onda', 'gaviota', 'estrella', 'corazon', 'rayo', 'moneda', 'qr', 'nota', 'nota2', 'sinte', 'ola', 'timon', 'bandera', 'brujula', 'cofre', 'nopal', 'chispa', 'calavera'];
  const MASCOTAS = ['mimi', 'onda', 'gaviota'];
  const COLORES = ['fondo', 'fondo2', 'panel', 'panel2', 'borde', 'campo', 'texto', 'tenue', 'acento', 'acento2', 'acento3', 'ok', 'aviso', 'mal'];
  const ULID = /^[0-9A-Z]{26}$/;

  // ── Color ───────────────────────────────────────────────────────────────────────────────
  const hex = (v) => {
    if (typeof v !== 'string') return null;
    const m = v.trim().match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/i);
    if (!m) return null;
    const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join('') : m[1];
    return '#' + h.toUpperCase();
  };
  const rgb = (h) => { const n = parseInt(h.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; };
  const mezcla = (a, b, t) => {
    const x = rgb(a), y = rgb(b);
    return '#' + x.map((v, i) => Math.max(0, Math.min(255, Math.round(v + (y[i] - v) * t))).toString(16).padStart(2, '0')).join('').toUpperCase();
  };
  const lum = (h) => {
    const [r, g, b] = rgb(h).map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contraste = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const sobreAcento = (c) => {
    const oscuro = lum(c.fondo) < lum(c.texto) ? c.fondo : c.texto;
    if (c.acento_giro) return contraste(oscuro, '#4D7CFF') >= 4.5 ? oscuro : '#04050A';
    const propio = [c.fondo, c.texto].find((x) => contraste(x, c.acento) >= 4.5);
    if (propio) return propio;
    return [c.fondo, c.texto, '#000000', '#FFFFFF'].sort((a, b) => contraste(b, c.acento) - contraste(a, c.acento))[0];
  };

  // ── Saneamiento (el servidor vuelve a sanear todo lo que se guarda en el negocio) ───────
  const imagenValida = (v) => {
    if (v === '') return true;
    if (typeof v !== 'string') return false;
    if (v.startsWith('/static/')) return /^\/static\/[A-Za-z0-9/_.-]+\.(png|jpe?g|gif|webp|svg)$/i.test(v) && !v.includes('..');
    if (/^\/o\/[a-z0-9-]+\/estilo\/img\/[0-9A-Z]{26}$/.test(v)) return true;
    return v.length <= 900000 && /^data:image\/(png|jpeg|gif|webp);base64,[A-Za-z0-9+/=]+$/.test(v);
  };
  const spriteValido = (v, lista) => lista.includes(v) || (typeof v === 'string' && v.startsWith('u:') && ULID.test(v.slice(2)));
  const clon = (o) => JSON.parse(JSON.stringify(o));
  function sanear(t, d = servidor) {
    const o = clon(d);
    if (!t || typeof t !== 'object') return o;
    const sub = (k) => (t[k] && typeof t[k] === 'object' && !Array.isArray(t[k]) ? t[k] : {});
    const num = (v, def, min, max, ent) => (typeof v === 'number' && isFinite(v) ? (ent ? Math.round(Math.min(max, Math.max(min, v))) : Math.round(Math.min(max, Math.max(min, v)) * 1000) / 1000) : def);
    const op = (v, def, ops) => (ops.includes(v) ? v : def);
    const bool = (v, def) => (typeof v === 'boolean' ? v : def);
    if (typeof t.nombre === 'string') {
      const n = [...t.nombre].filter((c) => /[\p{L}\p{N} \-_.,·'!¡¿?()#+&]/u.test(c)).slice(0, 40).join('').trim();
      if (n) o.nombre = n;
    }
    if (typeof t.base === 'string' && /^[a-z0-9-]{1,30}$/.test(t.base)) o.base = t.base;
    const c = sub('colores');
    COLORES.forEach((k) => { const h = hex(c[k]); if (h) o.colores[k] = h; });
    o.colores.acento_giro = bool(c.acento_giro, o.colores.acento_giro);
    const f = sub('tipografia');
    ['texto', 'titulos', 'mono'].forEach((k) => { o.tipografia[k] = op(f[k], o.tipografia[k], OP.fuente); });
    o.tipografia.escala = num(f.escala, o.tipografia.escala, 0.85, 1.25);
    const fo = sub('forma');
    o.forma.radio = num(fo.radio, o.forma.radio, 0, 28, true);
    o.forma.borde = num(fo.borde, o.forma.borde, 0, 4, true);
    o.forma.borde_estilo = op(fo.borde_estilo, o.forma.borde_estilo, OP.borde);
    o.forma.sombra = op(fo.sombra, o.forma.sombra, OP.sombra);
    const di = sub('distribucion');
    o.distribucion.lateral = op(di.lateral, o.distribucion.lateral, OP.lateral);
    o.distribucion.ancho_lateral = num(di.ancho_lateral, o.distribucion.ancho_lateral, 200, 340, true);
    o.distribucion.barra = op(di.barra, o.distribucion.barra, OP.barra);
    const usados = new Set();
    ['barra_izq', 'barra_centro', 'barra_der'].forEach((k) => {
      const pedidos = Array.isArray(di[k]) ? di[k] : o.distribucion[k];
      o.distribucion[k] = pedidos.filter((m) => OP.modulo.includes(m) && !usados.has(m) && usados.add(m));
    });
    o.distribucion.decoracion = op(di.decoracion, o.distribucion.decoracion, OP.deco);
    o.distribucion.hueco = num(di.hueco, o.distribucion.hueco, 0, 40, true);
    o.distribucion.relleno = num(di.relleno, o.distribucion.relleno, 8, 36, true);
    o.distribucion.densidad = op(di.densidad, o.distribucion.densidad, OP.densidad);
    const e = sub('efectos');
    [['grano', 0, 1], ['lineas', 0, 1], ['vineta', 0, 1], ['jitter', 0, 3], ['opacidad', 0.3, 1]].forEach(([k, a, b]) => { o.efectos[k] = num(e[k], o.efectos[k], a, b); });
    o.efectos.desenfoque = num(e.desenfoque, o.efectos.desenfoque, 0, 30, true);
    ['cinta', 'glitch', 'niebla'].forEach((k) => { o.efectos[k] = bool(e[k], o.efectos[k]); });
    o.efectos.movimiento = op(e.movimiento, o.efectos.movimiento, OP.movimiento);
    const fd = sub('fondo');
    o.fondo.patron = op(fd.patron, o.fondo.patron, OP.patron);
    o.fondo.opacidad = num(fd.opacidad, o.fondo.opacidad, 0, 1);
    if ('imagen' in fd) o.fondo.imagen = imagenValida(fd.imagen) ? fd.imagen : '';
    o.fondo.tinta = op(fd.tinta, o.fondo.tinta, OP.tinta);
    if (o.fondo.patron === 'imagen' && !o.fondo.imagen) o.fondo.patron = 'ninguno';
    const sp = sub('sprites');
    o.sprites.mascota = op(sp.mascota, o.sprites.mascota, OP.mascota);
    if (spriteValido(sp.figura, MASCOTAS)) o.sprites.figura = sp.figura;
    o.sprites.esquina = op(sp.esquina, o.sprites.esquina, OP.esquina);
    o.sprites.cursor = op(sp.cursor, o.sprites.cursor, OP.cursor);
    if (Array.isArray(sp.colocados)) {
      o.sprites.colocados = sp.colocados.slice(0, 30).filter((x) => x && spriteValido(x.s, STICKERS)).map((x) => ({
        s: x.s, x: num(x.x, 50, 0, 100), y: num(x.y, 50, 0, 100), t: num(x.t, 48, 16, 256, true), r: num(x.r, 0, -180, 180, true),
        capa: op(x.capa, 'pantalla', OP.capa), anim: op(x.anim, 'no', OP.anim),
      }));
    }
    const tb = sub('tablero');
    o.tablero.mosaico = bool(tb.mosaico, o.tablero.mosaico);
    o.tablero.neofetch = bool(tb.neofetch, o.tablero.neofetch);
    if (tb.fichas && typeof tb.fichas === 'object') {
      o.tablero.fichas = {};
      Object.entries(tb.fichas).filter(([k]) => /^[a-z0-9-]{1,24}$/.test(k)).slice(0, 24).forEach(([k, v]) => {
        const w = num(v?.w, 4, 1, 12, true);
        o.tablero.fichas[k] = { x: Math.min(num(v?.x, 0, 0, 11, true), 12 - w), y: num(v?.y, 0, 0, 80, true), w, h: num(v?.h, 3, 1, 24, true) };
      });
    }
    return o;
  }

  // ── Compilación (mismo resultado que estilos::compilar) ─────────────────────────────────
  function asciiSvg(color) {
    const c = color.slice(1);
    const r = (x, y, w, h) => `%3Crect x='${x}' y='${y}' width='${w}' height='${h}'/%3E`;
    let d = '';
    [[4, 4], [20, 4], [4, 20], [20, 20]].forEach(([x, y]) => { d += r(x - 1, y - 4, 2, 8) + r(x - 4, y - 1, 8, 2); });
    d += r(9, 3, 6, 2) + r(9, 19, 6, 2) + r(3, 9, 2, 6) + r(19, 9, 2, 6);
    return `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24'%3E%3Cg fill='%23${c}'%3E${d}%3C/g%3E%3C/svg%3E")`;
  }
  function compilar(t) {
    const c = t.colores;
    const claro = lum(c.fondo) > 0.4;
    const [oscuro, luz] = lum(c.fondo) < lum(c.texto) ? [c.fondo, c.texto] : [c.texto, c.fondo];
    const o = t.efectos.opacidad;
    const sombra = t.forma.sombra === 'ninguna' ? 'none'
      : t.forma.sombra === 'dura' ? `${Math.max(1, t.forma.borde) * 3}px ${Math.max(1, t.forma.borde) * 3}px 0 ${c.borde}`
        : claro ? '0 10px 30px rgba(40, 30, 10, .14), 0 1px 2px rgba(40, 30, 10, .08)' : '0 12px 40px rgba(0, 0, 0, .45), 0 0 0 1px rgba(255, 255, 255, .02) inset';
    const tinta = { acento2: 'var(--carmesi)', acento3: 'var(--azul)', texto: 'var(--texto)', tenue: 'var(--tenue)' }[t.fondo.tinta] || 'var(--acento)';
    const vars = [
      ['--fondo', c.fondo], ['--fondo-2', c.fondo2], ['--panel', c.panel], ['--panel-2', c.panel2], ['--borde', c.borde], ['--borde-campo', c.campo],
      ['--texto', c.texto], ['--tenue', c.tenue], ['--azul-400', c.acento], ['--azul', c.acento3], ['--carmesi', c.acento2],
      ['--azul-200', mezcla(c.acento, c.texto, 0.55)], ['--carmesi-200', mezcla(c.acento2, c.texto, 0.5)], ['--carmesi-400', mezcla(c.acento2, c.texto, 0.22)],
      ['--azul-700', mezcla(c.acento3, c.fondo, 0.35)], ['--azul-900', mezcla(c.acento3, c.fondo, 0.75)], ['--carmesi-800', mezcla(c.acento2, c.fondo, 0.5)],
      ['--ok', c.ok], ['--aviso', c.aviso], ['--mal', c.mal], ['--negro', oscuro], ['--blanco', luz], ['--foco', c.texto],
      ['--rice-acento', c.acento], ['--sobre-acento', sobreAcento(c)],
      ['--radio', t.forma.radio + 'px'], ['--radio-chico', Math.round(t.forma.radio * 0.625) + 'px'], ['--sombra', sombra],
      ['--fuente', FUENTES[t.tipografia.texto]], ['--display', FUENTES[t.tipografia.titulos]], ['--mono', FUENTES[t.tipografia.mono]],
      ['--rice-escala', String(t.tipografia.escala)], ['--rice-borde', t.forma.borde + 'px'], ['--rice-hueco', t.distribucion.hueco + 'px'],
      ['--rice-relleno', t.distribucion.relleno + 'px'], ['--rice-ancho-lateral', t.distribucion.ancho_lateral + 'px'],
      ['--rice-alfa', Math.round(o * 100) + '%'], ['--rice-alfa2', Math.max(0, Math.round(o * 100 - 12)) + '%'], ['--rice-blur', t.efectos.desenfoque + 'px'],
      ['--rice-grano', String(t.efectos.grano)], ['--rice-lineas', String(t.efectos.lineas)], ['--rice-vineta', String(t.efectos.vineta)],
      ['--rice-jitter', String(t.efectos.jitter)], ['--rice-fondo-op', String(t.fondo.opacidad)], ['--rice-tinta', tinta],
      ['--rice-imagen', t.fondo.imagen ? `url("${t.fondo.imagen}")` : 'none'], ['--rice-ascii', asciiSvg(c.borde)],
      ['color-scheme', claro ? 'light' : 'dark'],
    ];
    const e = t.efectos;
    const si = (b) => (b ? 'si' : 'no');
    const attrs = {
      rice: '1', 'rice-base': t.base, lado: t.distribucion.lateral, barra: t.distribucion.barra, deco: t.distribucion.decoracion, borde: t.forma.borde_estilo,
      densidad: t.distribucion.densidad, patron: t.fondo.patron, acento: c.acento_giro ? 'giro' : 'tema', niebla: si(e.niebla), cinta: si(e.cinta),
      glitch: si(e.glitch), movimiento: e.movimiento, cursor: t.sprites.cursor, mascota: t.sprites.mascota, mosaico: si(t.tablero.mosaico),
      esquema: claro ? 'claro' : 'oscuro', vidrio: si(e.desenfoque > 0),
      fx: [['grano', e.grano], ['lineas', e.lineas], ['vineta', e.vineta], ['jitter', e.jitter]].filter(([, v]) => v > 0).map(([k]) => k).join(' '),
    };
    return { css: ':root{' + vars.map(([k, v]) => `${k}:${v};`).join('') + '}', attrs };
  }

  // ── Aplicar ─────────────────────────────────────────────────────────────────────────────
  let actual = servidor;
  let listo = false;
  const estiloEl = document.getElementById('rice');
  function aplicar(t, { animar = true } = {}) {
    actual = sanear(t, servidor);
    const c = compilar(actual);
    if (estiloEl) estiloEl.textContent = c.css;
    for (const [k, v] of Object.entries(c.attrs)) body.setAttribute('data-' + k, v);
    if (listo) { refrescar(); if (animar) glitch(); }
    document.dispatchEvent(new CustomEvent('rice:aplicado', { detail: actual }));
    return actual;
  }
  function leerLocal() { try { const v = JSON.parse(localStorage.getItem(CLAVE) || 'null'); return v && v.tema ? v.tema : null; } catch { return null; } }
  function guardarLocal(t) {
    const limpio = sanear(t, servidor);
    try { localStorage.setItem(CLAVE, JSON.stringify({ tema: limpio, ts: Date.now() })); } catch { aviso('No cupo en este navegador (¿imagen muy pesada?)', 'error'); return null; }
    aplicar(limpio);
    document.dispatchEvent(new CustomEvent('rice:local', { detail: limpio }));
    return limpio;
  }
  function quitarLocal() {
    try { localStorage.removeItem(CLAVE); } catch { /* sin almacenamiento */ }
    aplicar(servidor);
    document.dispatchEvent(new CustomEvent('rice:local', { detail: null }));
  }
  const local = leerLocal();
  if (local) { try { aplicar(local, { animar: false }); } catch { /* estilo local dañado: se ignora */ } }

  function glitch() {
    if (!actual.efectos.glitch || quieto()) return;
    raiz.classList.remove('rice-glitch'); void raiz.offsetWidth; raiz.classList.add('rice-glitch');
    setTimeout(() => raiz.classList.remove('rice-glitch'), 520);
  }
  if (window.Transformacion) {
    const T = window.Transformacion;
    const m = T.metamorfosis, esc = T.escamas;
    T.metamorfosis = (...a) => { glitch(); return m(...a); };
    T.escamas = (...a) => { glitch(); return esc(...a); };
  }

  // ── Sprites ─────────────────────────────────────────────────────────────────────────────
  const FIGURAS = {
    mimi: { nombre: 'Mimí', quieto: ['mimi-0', 'mimi-0', 'mimi-1', 'mimi-1'], parpadeo: 'mimi-parpadeo', paso: ['mimi-paso-0', 'mimi-paso-1'], forma: ['mimi-1', 'mimi-hex', 'mimi-estrella', 'mimi-estrella', 'mimi-hex', 'mimi-0'] },
    onda: { nombre: 'Onda', quieto: ['onda-0', 'onda-1', 'onda-2', 'onda-1'], parpadeo: 'onda-parpadeo', paso: ['onda-0', 'onda-2'], forma: ['onda-1', 'onda-2', 'onda-0', 'onda-2', 'onda-1', 'onda-0'] },
    gaviota: { nombre: 'Gaviota', quieto: ['gaviota-0', 'gaviota-0', 'gaviota-0', 'gaviota-1'], parpadeo: 'gaviota-1', paso: ['gaviota-0', 'gaviota-1'], forma: ['gaviota-vuelo-0', 'gaviota-vuelo-1', 'gaviota-vuelo-0', 'gaviota-vuelo-1', 'gaviota-0'] },
  };
  const simbolo = (id) => (FIGURAS[id] ? FIGURAS[id].quieto[0] : id);
  const SVGNS = 'http://www.w3.org/2000/svg';
  function crearSprite(id) {
    if (id.startsWith('u:')) {
      const img = document.createElement('img');
      img.alt = ''; img.decoding = 'async'; img.draggable = false;
      img.src = org ? `/o/${org}/estilo/img/${id.slice(2)}` : '';
      img.addEventListener('error', () => { img.style.visibility = 'hidden'; });
      return img;
    }
    const s = document.createElementNS(SVGNS, 'svg');
    s.setAttribute('viewBox', '0 0 16 16'); s.setAttribute('aria-hidden', 'true');
    const u = document.createElementNS(SVGNS, 'use');
    u.setAttribute('href', '#sp-' + simbolo(id));
    s.appendChild(u);
    return s;
  }
  async function hojaDeSprites() {
    if (document.getElementById('rice-hoja')) return;
    try {
      const txt = await fetch(`/static/sprites/rice-sprites.svg?v=${V}`).then((r) => (r.ok ? r.text() : ''));
      if (!txt.trim().startsWith('<svg')) return;
      const caja = document.createElement('div');
      caja.id = 'rice-hoja'; caja.hidden = true; caja.innerHTML = txt;
      body.prepend(caja);
    } catch { /* sin sprites */ }
  }

  // ── Barra de estado ─────────────────────────────────────────────────────────────────────
  function barra() {
    const nav = document.querySelector('.rice-barra');
    const reserva = document.querySelector('.rb-reserva');
    if (!nav || !reserva) return;
    const mods = {};
    [...nav.querySelectorAll('[data-mod]'), ...reserva.querySelectorAll('[data-mod]')].forEach((m) => { mods[m.dataset.mod] = m; });
    const d = actual.distribucion;
    const usados = new Set();
    [['izq', d.barra_izq], ['centro', d.barra_centro], ['der', d.barra_der]].forEach(([z, lista]) => {
      const zona = nav.querySelector(`[data-zona="${z}"]`);
      lista.forEach((id) => { if (mods[id]) { zona.appendChild(mods[id]); usados.add(id); } });
    });
    Object.keys(mods).forEach((id) => { if (!usados.has(id)) reserva.appendChild(mods[id]); });
    document.querySelectorAll('.rb-tema-nombre, [data-neo="tema"]').forEach((el) => { el.textContent = actual.nombre; });
  }
  function reloj() {
    const t = new Date().toLocaleString('es-MX', { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hour12: false, timeZone: 'America/Mexico_City' });
    document.querySelectorAll('.rb-reloj').forEach((el) => { el.textContent = t; });
  }
  document.addEventListener('mistique:sse', (e) => {
    const txt = { abierto: 'en vivo', reconectando: 'reconectando…', cerrado: 'sin conexión' }[e.detail] || e.detail;
    document.querySelectorAll('.rb-vivo').forEach((el) => { el.dataset.estado = e.detail; el.querySelector('.rb-vivo-txt').textContent = txt; });
  });
  document.addEventListener('mistique:evento', (e) => {
    document.querySelectorAll('.rb-vivo').forEach((el) => { el.classList.remove('destello'); void el.offsetWidth; el.classList.add('destello'); });
    if (e.detail?.tipo === 'pago') {
      document.querySelectorAll('.rb-eq').forEach((el) => { el.classList.add('fiesta'); setTimeout(() => el.classList.remove('fiesta'), 3000); });
      mascotaFestejo('¡Pago CoDi! ✓');
    }
  });

  // ── Decoraciones de ventana ─────────────────────────────────────────────────────────────
  const recompensa = (txt) => { let h = 0; for (const ch of txt) h = (h * 31 + ch.charCodeAt(0)) >>> 0; return '$' + ((h % 90) + 10).toLocaleString('es-MX') + ',000'; };
  function decorar() {
    const deco = actual.distribucion.decoracion;
    const cinta = actual.efectos.cinta;
    if (deco === 'ninguna' && !cinta) return;
    document.querySelectorAll('.contenido .tarjeta').forEach((el, i) => {
      if (el.closest('dialog, .cobro-qr, .recibo')) return;
      if (deco !== 'ninguna' && !el.querySelector(':scope > .rice-deco')) {
        const titulo = (el.querySelector('h2, h3, .kpi small, small')?.textContent || el.getAttribute('aria-label') || 'ventana').trim().replace(/\s+/g, ' ').slice(0, 48);
        const d = document.createElement('div');
        d.className = 'rice-deco';
        d.innerHTML = '<span class="rd-cartel" aria-hidden="true">SE BUSCA</span><span class="rd-titulo"></span><span class="rd-relleno" aria-hidden="true"></span>'
          + '<span class="rd-botones"><button type="button" data-rd="min" aria-expanded="true">[_]</button><button type="button" data-rd="max" aria-pressed="false">[□]</button></span>';
        d.querySelector('.rd-titulo').textContent = `${i + 1}:${titulo.toLowerCase()}`;
        d.querySelector('[data-rd="min"]').setAttribute('aria-label', `Minimizar «${titulo}»`);
        d.querySelector('[data-rd="max"]').setAttribute('aria-label', `Maximizar «${titulo}»`);
        el.prepend(d);
        const pie = document.createElement('div');
        pie.className = 'rd-pie'; pie.setAttribute('aria-hidden', 'true');
        const monto = el.querySelector('.kpi strong, .monto-grande')?.textContent?.trim();
        pie.textContent = `Recompensa ${monto || recompensa(titulo)} · pago vía CoDi`;
        el.append(pie);
      }
      if (cinta && !el.querySelector(':scope > .rice-cinta')) {
        const c = document.createElement('i');
        c.className = 'rice-cinta'; c.setAttribute('aria-hidden', 'true');
        el.prepend(c);
      }
    });
  }
  document.addEventListener('click', (e) => {
    const b = e.target.closest('[data-rd]');
    if (!b) return;
    const t = b.closest('.tarjeta');
    if (b.dataset.rd === 'min') {
      const min = t.classList.toggle('rice-min');
      b.setAttribute('aria-expanded', String(!min));
    } else {
      const max = t.classList.toggle('rice-max');
      b.setAttribute('aria-pressed', String(max));
      if (max) b.focus();
    }
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') document.querySelectorAll('.tarjeta.rice-max').forEach((t) => { t.classList.remove('rice-max'); t.querySelector('[data-rd="max"]')?.setAttribute('aria-pressed', 'false'); });
  });

  // ── Stickers ────────────────────────────────────────────────────────────────────────────
  let editStickers = null; // { alCambiar }
  function capaStickers(capa) {
    if (capa === 'tablero') {
      if (body.dataset.modulo !== 'tablero') return null;
      let c = document.querySelector('.rice-stickers-tablero');
      if (!c) { c = document.createElement('div'); c.className = 'rice-stickers-tablero'; c.setAttribute('aria-hidden', 'true'); document.getElementById('contenido')?.appendChild(c); }
      return c;
    }
    let c = document.querySelector('.rice-stickers');
    if (!c) { c = document.createElement('div'); c.className = 'rice-stickers'; c.setAttribute('aria-hidden', 'true'); body.appendChild(c); }
    return c;
  }
  function stickers() {
    document.querySelectorAll('.rice-stickers, .rice-stickers-tablero').forEach((c) => { c.replaceChildren(); });
    actual.sprites.colocados.forEach((s, i) => {
      const capa = capaStickers(s.capa);
      if (!capa) return;
      const el = document.createElement('div');
      el.className = 'rice-sticker';
      el.dataset.i = i; el.dataset.anim = s.anim;
      el.style.cssText = `--x:${s.x};--y:${s.y};--t:${s.t};--r:${s.r}`;
      el.appendChild(crearSprite(s.s));
      capa.appendChild(el);
    });
    stickersModo();
  }
  function stickersModo() {
    const on = !!editStickers;
    document.querySelectorAll('.rice-stickers, .rice-stickers-tablero').forEach((c) => { c.classList.toggle('editando', on); c.toggleAttribute('aria-hidden', !on); });
    document.querySelectorAll('.rice-sticker').forEach((el) => {
      if (on) { el.tabIndex = 0; el.setAttribute('role', 'button'); el.setAttribute('aria-label', `Sticker ${actual.sprites.colocados[el.dataset.i]?.s || ''}: flechas para mover, + y − para el tamaño, R para girar, Supr para quitar`); }
      else { el.removeAttribute('tabindex'); el.removeAttribute('role'); el.removeAttribute('aria-label'); }
    });
  }
  function stickersEditar(on, alCambiar) { editStickers = on ? { alCambiar } : null; stickersModo(); }
  const cambiarSticker = (i, cambio) => {
    const lista = clon(actual.sprites.colocados);
    if (cambio === null) lista.splice(i, 1); else Object.assign(lista[i], cambio);
    editStickers?.alCambiar?.(lista);
  };
  document.addEventListener('pointerdown', (e) => {
    const el = e.target.closest('.rice-sticker');
    if (!el || !editStickers) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const caja = el.parentElement.getBoundingClientRect();
    let x = 0, y = 0;
    const mover = (ev) => {
      x = Math.max(0, Math.min(100, ((ev.clientX - caja.left) / caja.width) * 100));
      y = Math.max(0, Math.min(100, ((ev.clientY - caja.top) / caja.height) * 100));
      el.style.setProperty('--x', x); el.style.setProperty('--y', y);
    };
    mover(e);
    const fin = () => { el.removeEventListener('pointermove', mover); cambiarSticker(+el.dataset.i, { x: Math.round(x * 10) / 10, y: Math.round(y * 10) / 10 }); };
    el.addEventListener('pointermove', mover);
    el.addEventListener('pointerup', fin, { once: true });
    el.addEventListener('pointercancel', fin, { once: true });
  });
  document.addEventListener('keydown', (e) => {
    const el = e.target.closest?.('.rice-sticker');
    if (!el || !editStickers) return;
    const s = actual.sprites.colocados[+el.dataset.i];
    if (!s) return;
    const p = e.shiftKey ? 5 : 1;
    const mapa = { ArrowLeft: { x: s.x - p }, ArrowRight: { x: s.x + p }, ArrowUp: { y: s.y - p }, ArrowDown: { y: s.y + p }, '+': { t: s.t + 8 }, '=': { t: s.t + 8 }, '-': { t: s.t - 8 }, r: { r: s.r + 15 }, R: { r: s.r - 15 } };
    if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); cambiarSticker(+el.dataset.i, null); return; }
    if (!mapa[e.key]) return;
    e.preventDefault();
    const i = +el.dataset.i;
    cambiarSticker(i, mapa[e.key]);
    requestAnimationFrame(() => document.querySelector(`.rice-sticker[data-i="${i}"]`)?.focus());
  });

  // ── Mascota ─────────────────────────────────────────────────────────────────────────────
  let pet = null;
  const FRASES = ['¡Cobra sin comisión!', 'CoDi: $0 por transacción', '¿Ya probaste Ctrl+K?', 'Cambio de forma… ✦', 'sudo cobrar --ya', 'Mi estilo, mis reglas', 'Arrástrame a otro estilo'];
  function mascota() {
    const modo = actual.sprites.mascota;
    const fig = actual.sprites.figura;
    // Mini mascota de la barra.
    document.querySelectorAll('.rb-mini').forEach((m) => { m.replaceChildren(crearSprite(fig.startsWith('u:') ? fig : simbolo(fig))); });
    if (modo === 'no') { pet?.el.remove(); pet = null; return; }
    if (!pet || pet.fig !== fig) {
      pet?.el.remove();
      const el = document.createElement('button');
      el.type = 'button'; el.className = 'rice-mascota';
      el.setAttribute('aria-label', `Mascota ${FIGURAS[fig]?.nombre || 'propia'} (decorativa): tócala`);
      el.appendChild(crearSprite(fig));
      body.appendChild(el);
      pet = { el, fig, x: innerWidth * 0.8, dir: -1, pausa: 0, cuadro: 0, forma: -1 };
      el.addEventListener('click', () => mascotaFestejo(FRASES[Math.floor(Math.random() * FRASES.length)]));
    }
    pet.modo = modo;
    colocarMascota();
  }
  function colocarMascota() {
    if (!pet) return;
    const esq = actual.sprites.esquina;
    pet.el.classList.toggle('arriba', pet.modo === 'quieta' && esq.startsWith('arriba'));
    if (pet.modo === 'quieta' || quieto()) {
      pet.x = esq.endsWith('izquierda') ? 18 : innerWidth - 74;
      if (esq.endsWith('izquierda') && actual.distribucion.lateral === 'izquierda' && innerWidth > 860) pet.x = actual.distribucion.ancho_lateral + 18;
    }
    pet.el.style.setProperty('--mx', Math.round(pet.x) + 'px');
  }
  function dibujarMascota(id) {
    if (!pet || pet.fig.startsWith('u:')) return;
    pet.el.querySelector('use')?.setAttribute('href', '#sp-' + id);
  }
  function mascotaFestejo(texto) {
    if (!pet) return;
    pet.el.querySelector('.rice-burbuja')?.remove();
    const b = document.createElement('span');
    b.className = 'rice-burbuja'; b.textContent = texto;
    pet.el.appendChild(b);
    setTimeout(() => b.remove(), 2600);
    if (quieto()) return;
    pet.forma = 0; pet.pausa = 8;
    pet.el.classList.remove('salta'); void pet.el.offsetWidth; pet.el.classList.add('salta');
  }
  let tic = 0;
  setInterval(() => {
    tic++;
    if (tic % 50 === 0) reloj();
    if (document.hidden) return;
    const mini = document.querySelector('.rb-mini use');
    const fig = FIGURAS[actual.sprites.figura];
    if (mini && fig && !quieto() && tic % 3 === 0) mini.setAttribute('href', '#sp-' + fig.quieto[(tic / 3) % fig.quieto.length]);
    if (!pet || !fig) return;
    if (quieto()) { dibujarMascota(fig.quieto[0]); return; }
    if (pet.forma >= 0) { dibujarMascota(fig.forma[pet.forma]); pet.forma = pet.forma + 1 < fig.forma.length ? pet.forma + 1 : -1; return; }
    if (pet.modo === 'pasea' && pet.pausa <= 0) {
      pet.x += pet.dir * 5;
      const min = 10, max = innerWidth - 70;
      if (pet.x < min || pet.x > max) { pet.dir *= -1; pet.x = Math.max(min, Math.min(max, pet.x)); }
      pet.el.classList.toggle('izq', pet.dir < 0);
      pet.el.style.setProperty('--mx', Math.round(pet.x) + 'px');
      dibujarMascota(fig.paso[tic % 2]);
      if (Math.random() < 0.015) pet.pausa = 20 + Math.floor(Math.random() * 40);
      return;
    }
    pet.pausa--;
    if (Math.random() < 0.03) { dibujarMascota(fig.parpadeo); return; }
    if (Math.random() < 0.004) { pet.forma = 0; return; }
    if (tic % 3 === 0) dibujarMascota(fig.quieto[(tic / 3) % fig.quieto.length]);
  }, 140);
  addEventListener('resize', () => colocarMascota());

  // ── Tablero en mosaico ──────────────────────────────────────────────────────────────────
  const esTablero = body.dataset.modulo === 'tablero';
  let mosaico = null, editando = false, posiciones = {};
  const PREDET = {
    'kpi-0': { x: 0, y: 0, w: 3, h: 3 }, 'kpi-1': { x: 3, y: 0, w: 3, h: 3 }, 'kpi-2': { x: 6, y: 0, w: 3, h: 3 }, 'kpi-3': { x: 9, y: 0, w: 3, h: 3 },
    neofetch: { x: 7, y: 3, w: 5, h: 7 }, bitacora: { x: 0, y: 3, w: 7, h: 13 }, codi: { x: 7, y: 3, w: 5, h: 6 }, semana: { x: 7, y: 9, w: 5, h: 6 }, modulos: { x: 0, y: 16, w: 12, h: 6 },
  };
  function prepararMosaico() {
    if (mosaico || !esTablero) return mosaico;
    const kpis = document.getElementById('kpis');
    if (!kpis) return null;
    const w = document.createElement('div');
    w.className = 'rice-mosaico';
    kpis.before(w);
    let n = w.nextElementSibling;
    const mover = [];
    while (n) { if (!/^(SCRIPT|TEMPLATE|DIALOG)$/.test(n.tagName) && !n.classList.contains('rice-stickers-tablero')) mover.push(n); n = n.nextElementSibling; }
    w.append(...mover);
    kpis.querySelectorAll(':scope > *').forEach((k, i) => { k.dataset.ficha = 'kpi-' + i; });
    let extra = 0;
    const nombrar = (s) => {
      if (s.dataset.ficha) return;
      s.dataset.ficha = s.querySelector('#bitacora') ? 'bitacora' : s.id === 'semana' ? 'semana' : s.querySelector('.lista-codi') ? 'codi' : s.querySelector('.giros') ? 'modulos' : 'ficha-' + extra++;
    };
    w.querySelectorAll('.rejilla-2 > section, .rejilla-2 > div > *').forEach(nombrar);
    [...w.children].filter((c) => c !== kpis && !c.classList.contains('rejilla-2')).forEach(nombrar);
    mosaico = w;
    return w;
  }
  const fichas = () => (mosaico ? [...mosaico.querySelectorAll('[data-ficha]')] : []);
  const choca = (f, puestas) => puestas.some((p) => f.x < p.x + p.w && p.x < f.x + f.w && f.y < p.y + p.h && p.y < f.y + f.h);
  function compactar(fija) {
    const ids = Object.keys(posiciones).sort((a, b) => (a === fija ? -1 : b === fija ? 1 : 0) || posiciones[a].y - posiciones[b].y || posiciones[a].x - posiciones[b].x);
    const puestas = [];
    ids.forEach((id) => {
      const f = { ...posiciones[id] };
      if (id !== fija) { while (f.y > 0) { f.y--; if (choca(f, puestas)) { f.y++; break; } } }
      while (choca(f, puestas)) f.y++;
      puestas.push(f); posiciones[id] = f;
    });
  }
  function pintarFichas() {
    fichas().forEach((el) => {
      const p = posiciones[el.dataset.ficha];
      if (!p) return;
      el.style.setProperty('--fx', p.x + 1); el.style.setProperty('--fy', p.y + 1);
      el.style.setProperty('--fw', p.w); el.style.setProperty('--fh', p.h);
    });
  }
  function neofetch() {
    const plantilla = document.getElementById('rice-neofetch');
    const ya = mosaico?.querySelector('[data-ficha="neofetch"]') || document.querySelector('.contenido > [data-ficha="neofetch"]');
    if (!esTablero || !plantilla) return;
    if (!actual.tablero.neofetch) { ya?.remove(); return; }
    if (ya) return;
    const nodo = plantilla.content.firstElementChild.cloneNode(true);
    const hoy = document.querySelector('[data-kpi="hoy"]')?.textContent;
    if (hoy) nodo.querySelector('[data-neo="hoy"]').textContent = hoy;
    nodo.querySelector('[data-neo="tema"]').textContent = actual.nombre;
    const kpis = document.getElementById('kpis');
    if (mosaico) mosaico.appendChild(nodo); else kpis?.after(nodo);
  }
  function tablero() {
    if (!esTablero) return;
    const activo = actual.tablero.mosaico || editando;
    if (activo) prepararMosaico();
    neofetch();
    if (!mosaico) return;
    mosaico.classList.toggle('activo', activo);
    if (!activo) return;
    if (!editando) {
      posiciones = {};
      fichas().forEach((el) => { const id = el.dataset.ficha; posiciones[id] = { ...(actual.tablero.fichas[id] || PREDET[id] || { x: 0, y: 40, w: 12, h: 6 }) }; });
      compactar();
    }
    pintarFichas();
  }

  // Acomodar (arrastrar / Alt+flechas)
  let barraAcomodar = null;
  const vivo = (() => { const r = document.createElement('div'); r.className = 'rice-vivo-sr'; r.setAttribute('aria-live', 'polite'); return r; })();
  const anunciar = (t) => { if (!vivo.isConnected) body.appendChild(vivo); vivo.textContent = t; };
  function acomodar(on) {
    if (!esTablero) { if (org) location.href = `/o/${org}?acomodar=1`; return; }
    if (on) { tablero(); mosaico.classList.add('activo'); }
    editando = on;
    mosaico?.classList.toggle('editando', on);
    fichas().forEach((el) => {
      if (on) {
        el.tabIndex = 0;
        el.setAttribute('aria-roledescription', 'ficha movible');
        if (!el.querySelector(':scope > .rice-asa')) {
          const a = document.createElement('span'); a.className = 'rice-asa'; a.setAttribute('aria-hidden', 'true'); el.appendChild(a);
          const etq = document.createElement('span'); etq.className = 'rice-ficha-etq'; etq.setAttribute('aria-hidden', 'true'); etq.textContent = el.dataset.ficha; el.appendChild(etq);
        }
      } else {
        el.removeAttribute('tabindex'); el.removeAttribute('aria-roledescription');
        el.querySelectorAll(':scope > .rice-asa, :scope > .rice-ficha-etq').forEach((x) => x.remove());
      }
    });
    if (on && !barraAcomodar) {
      barraAcomodar = document.createElement('div');
      barraAcomodar.className = 'rice-acomodar';
      barraAcomodar.setAttribute('role', 'toolbar');
      barraAcomodar.setAttribute('aria-label', 'Acomodar el tablero');
      barraAcomodar.innerHTML = '<p>✥ <strong>Acomodando el tablero.</strong> Arrastra las fichas (la esquina cambia el tamaño) o enfócalas y usa <kbd>Alt</kbd>+<kbd>flechas</kbd>; con <kbd>Shift</kbd> cambias el tamaño.</p>'
        + '<button type="button" class="btn btn-chico btn-acento" data-ac="negocio">Guardar para el negocio</button>'
        + '<button type="button" class="btn btn-chico" data-ac="local">Sólo en este navegador</button>'
        + '<button type="button" class="btn btn-chico" data-ac="reset">Posiciones de fábrica</button>'
        + '<button type="button" class="btn btn-chico" data-ac="listo">Listo</button>';
      mosaico.before(barraAcomodar);
      barraAcomodar.addEventListener('click', (e) => { const b = e.target.closest('[data-ac]'); if (b) accionAcomodar(b.dataset.ac); });
    }
    if (!on) { barraAcomodar?.remove(); barraAcomodar = null; tablero(); }
    if (on) fichas()[0]?.focus();
  }
  async function accionAcomodar(ac) {
    const conFichas = (t) => { const n = clon(t); n.tablero.mosaico = true; n.tablero.fichas = clon(posiciones); return n; };
    if (ac === 'reset') { posiciones = {}; fichas().forEach((el) => { posiciones[el.dataset.ficha] = { ...(PREDET[el.dataset.ficha] || { x: 0, y: 40, w: 12, h: 6 }) }; }); compactar(); pintarFichas(); return; }
    if (ac === 'listo') { acomodar(false); return; }
    if (ac === 'local') { guardarLocal(conFichas(actual)); acomodar(false); aviso('Tablero acomodado en este navegador', 'pago'); return; }
    const r = await window.Mistique?.post(`/o/${org}/estilo`, { tema: conFichas(servidor) });
    if (!r?.ok) { aviso(r?.error || 'No se pudo guardar', 'error'); return; }
    servidor = r.tema;
    const loc = leerLocal();
    if (loc) guardarLocal(conFichas(loc)); else aplicar(servidor, { animar: false });
    acomodar(false);
    aviso('Tablero acomodado para todo el negocio', 'pago');
  }
  document.addEventListener('pointerdown', (e) => {
    if (!editando || !mosaico) return;
    const el = e.target.closest('[data-ficha]');
    if (!el || !mosaico.contains(el)) return;
    e.preventDefault();
    const id = el.dataset.ficha, asa = !!e.target.closest('.rice-asa');
    const ini = { ...posiciones[id] };
    const g = mosaico.getBoundingClientRect(), gap = parseFloat(getComputedStyle(mosaico).columnGap) || 0;
    const colW = (g.width - gap * 11) / 12 + gap;
    const filaH = (el.getBoundingClientRect().height + gap) / Math.max(1, ini.h);
    const x0 = e.clientX, y0 = e.clientY;
    el.setPointerCapture(e.pointerId);
    el.classList.add('arrastrando');
    const mover = (ev) => {
      const dx = Math.round((ev.clientX - x0) / colW), dy = Math.round((ev.clientY - y0) / filaH);
      const p = posiciones[id];
      if (asa) { p.w = Math.max(1, Math.min(12 - p.x, ini.w + dx)); p.h = Math.max(1, Math.min(24, ini.h + dy)); }
      else { p.x = Math.max(0, Math.min(12 - p.w, ini.x + dx)); p.y = Math.max(0, Math.min(80, ini.y + dy)); }
      pintarFichas();
    };
    const fin = () => { el.removeEventListener('pointermove', mover); el.classList.remove('arrastrando'); compactar(id); pintarFichas(); };
    el.addEventListener('pointermove', mover);
    el.addEventListener('pointerup', fin, { once: true });
    el.addEventListener('pointercancel', fin, { once: true });
  });
  document.addEventListener('keydown', (e) => {
    if (!editando || !e.altKey || !e.target.matches?.('[data-ficha]')) return;
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!d) return;
    e.preventDefault();
    const id = e.target.dataset.ficha, p = posiciones[id];
    if (e.shiftKey) { p.w = Math.max(1, Math.min(12 - p.x, p.w + d[0])); p.h = Math.max(1, Math.min(24, p.h + d[1])); }
    else { p.x = Math.max(0, Math.min(12 - p.w, p.x + d[0])); p.y = Math.max(0, p.y + d[1]); }
    compactar(id); pintarFichas();
    anunciar(`${id}: columna ${p.x + 1}, fila ${p.y + 1}, ${p.w} de ancho por ${p.h} de alto`);
  });

  // ── Lanzador (lateral oculto) ───────────────────────────────────────────────────────────
  function lanzador(abrir) {
    const b = document.querySelector('.rice-lanzador');
    const abierto = abrir ?? !body.classList.contains('rice-lanzador-abierto');
    body.classList.toggle('rice-lanzador-abierto', abierto);
    b?.setAttribute('aria-expanded', String(abierto));
    if (abierto) document.querySelector('.lateral .nav a')?.focus();
  }
  document.addEventListener('click', (e) => {
    if (e.target.closest('.rice-lanzador')) { lanzador(); return; }
    if (body.classList.contains('rice-lanzador-abierto') && !e.target.closest('.lateral')) lanzador(false);
    if (e.target.closest('.rb-tema')) abrirPaleta('estilo ');
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && body.classList.contains('rice-lanzador-abierto')) { lanzador(false); document.querySelector('.rice-lanzador')?.focus(); }
  });

  // ── Paleta de comandos (Ctrl+K) ─────────────────────────────────────────────────────────
  let presetsCache = null;
  async function presets() {
    if (presetsCache) return presetsCache;
    try { presetsCache = await fetch('/estilo/presets.json', { headers: { Accept: 'application/json' } }).then((r) => (r.ok ? r.json() : [])); } catch { presetsCache = []; }
    return presetsCache;
  }
  const norm = (s) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  function ajustar(fn, msg) { const t = clon(actual); fn(t); guardarLocal(t); if (msg) aviso(msg, 'info', 3000); }
  function probar(p) { guardarLocal({ ...clon(p.tema), nombre: p.nombre }); aviso(`Estilo «${p.nombre}» en este navegador · Ctrl+K → «usar el del negocio» para volver`, 'info', 5000); }
  async function comandos() {
    const lista = (await presets()).map((p) => ({ tipo: 'estilo', texto: p.nombre, desc: p.descripcion, muestra: p.muestra, hacer: () => probar(p) }));
    lista.push({ tipo: 'estilo', texto: 'Usar el del negocio', desc: 'quitar el estilo de este navegador', hacer: () => { quitarLocal(); aviso('Volviste al estilo del negocio', 'info', 3000); } });
    if (org) lista.push({ tipo: 'abrir', texto: 'Editor de estilo', desc: 'personalizar colores, barra, sprites…', hacer: () => { location.href = `/o/${org}/estilo`; } });
    if (org) lista.push({ tipo: 'tablero', texto: 'Acomodar fichas', desc: 'mover y redimensionar el tablero', hacer: () => acomodar(true) });
    document.querySelectorAll('.lateral .nav a').forEach((a) => lista.push({ tipo: 'ir', texto: a.textContent.trim().replace(/\s+/g, ' '), desc: a.title || '', hacer: () => { location.href = a.href; } }));
    [['izquierda', 'lateral izquierdo'], ['derecha', 'lateral derecho'], ['arriba', 'barra superior'], ['abajo', 'dock abajo'], ['oculta', 'oculto con lanzador']]
      .forEach(([v, txt]) => lista.push({ tipo: 'menú', texto: txt, hacer: () => ajustar((t) => { t.distribucion.lateral = v; }) }));
    [['arriba', 'barra de estado arriba'], ['abajo', 'barra de estado abajo'], ['no', 'sin barra de estado']]
      .forEach(([v, txt]) => lista.push({ tipo: 'barra', texto: txt, hacer: () => ajustar((t) => { t.distribucion.barra = v; }) }));
    [['ninguna', 'ventanas limpias'], ['titulo', 'títulos de ventana (tiling)'], ['ascii', 'marcos ASCII'], ['cartel', 'carteles de «Se busca»']]
      .forEach(([v, txt]) => lista.push({ tipo: 'ventanas', texto: txt, hacer: () => ajustar((t) => { t.distribucion.decoracion = v; }) }));
    lista.push(
      { tipo: 'efecto', texto: 'grano de película', desc: 'encender / apagar', hacer: () => ajustar((t) => { t.efectos.grano = t.efectos.grano > 0 ? 0 : 0.3; }) },
      { tipo: 'efecto', texto: 'scanlines CRT', desc: 'encender / apagar', hacer: () => ajustar((t) => { t.efectos.lineas = t.efectos.lineas > 0 ? 0 : 0.4; t.efectos.vineta = t.efectos.lineas > 0 ? Math.max(0.4, t.efectos.vineta) : t.efectos.vineta; }) },
      { tipo: 'efecto', texto: 'glitch al cambiar de forma', desc: 'encender / apagar', hacer: () => ajustar((t) => { t.efectos.glitch = !t.efectos.glitch; }) },
      { tipo: 'mascota', texto: 'que pasee', hacer: () => ajustar((t) => { t.sprites.mascota = 'pasea'; }) },
      { tipo: 'mascota', texto: 'quieta en su esquina', hacer: () => ajustar((t) => { t.sprites.mascota = 'quieta'; }) },
      { tipo: 'mascota', texto: 'ocultar', hacer: () => ajustar((t) => { t.sprites.mascota = 'no'; }) },
    );
    MASCOTAS.forEach((m) => lista.push({ tipo: 'mascota', texto: `figura: ${FIGURAS[m].nombre}`, hacer: () => ajustar((t) => { t.sprites.figura = m; if (t.sprites.mascota === 'no') t.sprites.mascota = 'pasea'; }) }));
    return lista;
  }
  let paleta = null;
  async function abrirPaleta(prefijo = '') {
    if (!paleta) {
      paleta = document.createElement('dialog');
      paleta.className = 'rice-paleta';
      paleta.setAttribute('aria-label', 'Paleta de comandos');
      paleta.innerHTML = '<div class="rp-cab"><span aria-hidden="true">❯</span><input type="text" role="combobox" aria-expanded="true" aria-controls="rp-lista" aria-autocomplete="list" aria-label="Escribe un comando o un estilo" placeholder="estilo, ir, efecto, mascota…" spellcheck="false" autocomplete="off"></div>'
        + '<ul id="rp-lista" role="listbox" aria-label="Comandos"></ul><div class="rp-pie">↑↓ elegir · Enter aplicar · Esc cerrar · los estilos se prueban sólo en este navegador</div>';
      body.appendChild(paleta);
      const inp = paleta.querySelector('input'), ul = paleta.querySelector('ul');
      let todos = [], vista = [], sel = 0;
      const pintar = () => {
        const q = norm(inp.value).split(/\s+/).filter(Boolean);
        vista = todos.filter((c) => { const h = norm(`${c.tipo} ${c.texto} ${c.desc || ''}`); return q.every((w) => h.includes(w)); }).slice(0, 60);
        sel = Math.min(sel, Math.max(0, vista.length - 1));
        ul.replaceChildren(...vista.map((c, i) => {
          const li = document.createElement('li');
          li.id = 'rp-' + i; li.setAttribute('role', 'option'); li.setAttribute('aria-selected', String(i === sel));
          const tipo = document.createElement('span'); tipo.className = 'rp-tipo'; tipo.textContent = c.tipo;
          const tx = document.createElement('span'); tx.className = 'rp-texto'; tx.textContent = c.texto + (c.desc ? ` — ${c.desc}` : '');
          li.append(tipo, tx);
          if (c.muestra) { const m = document.createElement('span'); m.className = 'rp-muestra'; m.setAttribute('aria-hidden', 'true'); c.muestra.forEach((col) => { const i2 = document.createElement('i'); if (hex(col)) i2.style.background = col; m.appendChild(i2); }); li.appendChild(m); }
          li.addEventListener('click', () => { sel = i; ejecutar(); });
          return li;
        }));
        inp.setAttribute('aria-activedescendant', vista.length ? 'rp-' + sel : '');
        ul.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
      };
      const ejecutar = () => { const c = vista[sel]; if (!c) return; paleta.close(); c.hacer(); };
      inp.addEventListener('input', () => { sel = 0; pintar(); });
      inp.addEventListener('keydown', (e) => {
        if (e.key === 'ArrowDown') { e.preventDefault(); sel = (sel + 1) % Math.max(1, vista.length); pintar(); }
        else if (e.key === 'ArrowUp') { e.preventDefault(); sel = (sel - 1 + vista.length) % Math.max(1, vista.length); pintar(); }
        else if (e.key === 'Enter') { e.preventDefault(); ejecutar(); }
      });
      paleta.addEventListener('click', (e) => { if (e.target === paleta) paleta.close(); });
      paleta.recargar = async () => { todos = await comandos(); pintar(); };
    }
    const inp = paleta.querySelector('input');
    inp.value = prefijo;
    if (!paleta.open) paleta.showModal();
    inp.focus();
    await paleta.recargar();
  }
  document.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'k') { e.preventDefault(); if (paleta?.open) paleta.close(); else abrirPaleta(); }
  });

  // ── Arranque ────────────────────────────────────────────────────────────────────────────
  function refrescar() {
    barra(); decorar(); stickers(); mascota(); tablero();
  }
  document.addEventListener('DOMContentLoaded', async () => {
    listo = true;
    reloj();
    refrescar();
    await hojaDeSprites();
    if (raiz.classList.contains('metamorfosis')) glitch();
    if (new URLSearchParams(location.search).has('acomodar') && esTablero) {
      history.replaceState(null, '', location.pathname);
      acomodar(true);
    }
  });

  window.Rice = {
    actual: () => clon(actual), servidor: () => clon(servidor), local: leerLocal,
    fijarServidor: (t) => { servidor = sanear(t, servidor); },
    aplicar, sanear, compilar, guardarLocal, quitarLocal, contraste, mezcla, hex, lum, sobreAcento,
    presets, abrirPaleta, acomodar, stickersEditar, crearSprite, simbolo, FIGURAS, STICKERS, glitch,
  };
})();
