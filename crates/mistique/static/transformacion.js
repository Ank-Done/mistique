// Mistique — motor de transformación. Sin dependencias: Canvas 2D, View Transitions y Web Animations.
// Se carga en <head> (sin defer) para poder cubrir la primera pintura cuando toca una metamorfosis.
//
//   Transformacion.metamorfosis({ modo: 'revela'|'cubre', origen: {x, y}, dur })  → Promise
//       Onda de escamas azul → carmesí en pantalla completa. 'cubre' deja el lienzo puesto (antes de navegar).
//   Transformacion.escamas(elemento, { modo, dur, r, origen, paleta, cubierta })  → Promise<{ quitar() }>
//       Lo mismo, dentro de un elemento (QR que se materializa, QR que se vuelve sello).
//   Transformacion.transicion(fn)        → View Transition del mismo documento (o fn() si no hay soporte).
//   Transformacion.contar(el, desde, hacia) → contador animado que termina en el texto exacto del servidor.
//   Transformacion.marcar(origen)        → pide una metamorfosis al cargar la siguiente página.
(() => {
  const CLAVE = 'mistique:metamorfosis';
  const quieto = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
  const raiz = document.documentElement;

  // ── ¿Llegamos transformándonos? (negocio nuevo, cambio de giro, entrar a un negocio) ──
  let pendiente = null;
  try {
    const p = new URLSearchParams(location.search);
    const guardado = sessionStorage.getItem(CLAVE);
    if (guardado) { sessionStorage.removeItem(CLAVE); pendiente = JSON.parse(guardado); }
    if (p.has('nuevo')) pendiente = pendiente || { x: .5, y: .35 };
  } catch { /* almacenamiento bloqueado: sin metamorfosis */ }
  if (pendiente && !quieto()) raiz.classList.add('metamorfosis', 'pre-forma');
  else pendiente = null;

  // Si llegamos con metamorfosis, la onda de escamas sustituye a la View Transition entre páginas.
  addEventListener('pagereveal', (e) => {
    const vt = e.viewTransition;
    if (!pendiente || !vt) return;
    [vt.ready, vt.finished, vt.updateCallbackDone].forEach((p) => p?.catch(() => {}));
    vt.skipTransition();
  });

  // ── Utilidades de color ──
  const rgb = (h) => { h = h.trim().replace('#', ''); if (h.length === 3) h = [...h].map((c) => c + c).join(''); const n = parseInt(h.slice(0, 6), 16); return [n >> 16 & 255, n >> 8 & 255, n & 255]; };
  const mezcla = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
  const enPaleta = (pal, t) => {
    const k = Math.min(pal.length - 2, Math.floor(t * (pal.length - 1)));
    return mezcla(pal[k], pal[k + 1], t * (pal.length - 1) - k);
  };
  const css = (c) => `rgb(${c[0]},${c[1]},${c[2]})`;
  const suave = (t) => t < .5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
  const acentoActual = () => {
    const destino = document.body?.style.getPropertyValue('--acento').trim();
    if (/^#[0-9a-f]{3,8}$/i.test(destino || '')) return destino;
    const v = getComputedStyle(document.body || raiz).getPropertyValue('--acento').trim();
    return /^#[0-9a-f]{3,8}$/i.test(v) ? v : (v.startsWith('rgb') ? '#' + v.match(/\d+/g).slice(0, 3).map((n) => (+n).toString(16).padStart(2, '0')).join('') : '#4D7CFF');
  };

  // ── Núcleo: dibuja una rejilla hexagonal de escamas que se voltean en onda ──
  function onda(lienzo, ancho, alto, { modo = 'revela', dur = 1300, r = 22, origen = { x: .5, y: .5 }, paleta, cubierta = '#04050A', azar = .25, alFin, alProgreso }) {
    const dpr = Math.min(2, devicePixelRatio || 1);
    lienzo.width = Math.ceil(ancho * dpr); lienzo.height = Math.ceil(alto * dpr);
    const g = lienzo.getContext('2d'); g.scale(dpr, dpr);
    const pal = (paleta || ['#4D7CFF', acentoActual(), '#D4163C']).map(rgb);
    const base = rgb(cubierta);
    const w = Math.sqrt(3) * r, h = 1.5 * r;
    const ox = origen.x * ancho, oy = origen.y * alto;
    const celdas = [];
    let max = 1;
    for (let fila = -1, y = 0; y < alto + r * 2; fila++, y = fila * h) {
      for (let x = (fila & 1) ? w / 2 : 0; x < ancho + w; x += w) {
        const d = Math.hypot(x - ox, y - oy);
        max = Math.max(max, d);
        celdas.push({ x, y, d, ruido: Math.random() });
      }
    }
    const extension = dur * .55, vida = dur * .45;
    celdas.forEach((c) => { c.retraso = ((1 - azar) * (c.d / max) + azar * c.ruido) * extension; });
    const hex = (x, y, s) => {
      g.beginPath();
      for (let i = 0; i < 6; i++) {
        const a = Math.PI / 180 * (60 * i - 30);
        const px = x + r * s * Math.cos(a), py = y + r * s * Math.sin(a);
        i ? g.lineTo(px, py) : g.moveTo(px, py);
      }
      g.closePath();
    };
    const dibujar = (t0) => {
      g.clearRect(0, 0, ancho, alto);
      for (const c of celdas) {
        const t = Math.max(0, Math.min(1, (t0 - c.retraso) / vida));
        if (modo === 'revela') {
          if (t >= 1) continue;
          const s = t <= 0 ? 1.04 : 1.04 * (1 - suave(t));
          g.fillStyle = t <= 0 ? css(base) : css(t < .15 ? mezcla(base, pal[0], t / .15) : enPaleta(pal, Math.min(1, (t - .15) / .85)));
        } else {
          if (t <= 0) continue;
          const s0 = 1.04 * suave(t);
          g.fillStyle = css(t > .85 ? mezcla(pal[pal.length - 1], base, (t - .85) / .15) : enPaleta(pal, Math.min(1, t / .85)));
          hex(c.x, c.y, s0); g.fill();
          continue;
        }
        hex(c.x, c.y, t <= 0 ? 1.04 : 1.04 * (1 - suave(t))); g.fill();
      }
    };
    // Primer cuadro síncrono: la cubierta queda puesta antes de la siguiente pintura.
    dibujar(0);
    let inicio = null;
    const cuadro = (ahora) => {
      if (inicio === null) inicio = ahora;
      const t0 = ahora - inicio;
      dibujar(t0);
      alProgreso?.(Math.min(1, t0 / dur));
      if (t0 < dur + 40) requestAnimationFrame(cuadro); else alFin?.();
    };
    requestAnimationFrame(cuadro);
  }

  function metamorfosis({ modo = 'revela', origen = { x: .5, y: .4 }, dur = 1500, paleta, alProgreso } = {}) {
    return new Promise((ok) => {
      if (quieto() || !document.body) { raiz.classList.remove('metamorfosis', 'pre-forma'); return ok(); }
      const c = document.createElement('canvas');
      c.className = 'metamorfosis-lienzo'; c.setAttribute('aria-hidden', 'true');
      document.body.appendChild(c);
      onda(c, innerWidth, innerHeight, {
        modo, dur, origen, r: Math.max(18, Math.min(30, innerWidth / 60)), paleta, alProgreso,
        alFin: () => { if (modo === 'revela') c.remove(); ok(c); },
      });
      raiz.classList.remove('metamorfosis');
    });
  }

  function escamas(el, { modo = 'revela', dur = 900, r = 12, origen = { x: .5, y: .5 }, paleta, cubierta = '#0E1428', azar = .45 } = {}) {
    return new Promise((ok) => {
      const quitar = () => el.querySelectorAll(':scope > canvas.escamas-lienzo').forEach((x) => x.remove());
      if (quieto()) return ok({ quitar });
      quitar();
      const c = document.createElement('canvas');
      c.className = 'escamas-lienzo'; c.setAttribute('aria-hidden', 'true');
      el.appendChild(c);
      const b = el.getBoundingClientRect();
      onda(c, b.width, b.height, { modo, dur, r, origen, paleta, cubierta, azar, alFin: () => { if (modo === 'revela') c.remove(); ok({ quitar }); } });
    });
  }

  function transicion(fn) {
    if (!document.startViewTransition || quieto()) { fn(); return Promise.resolve(); }
    const vt = document.startViewTransition(fn);
    vt.ready.catch(() => {});
    return vt.finished.catch(() => {});
  }

  // ── Contadores ──
  const leer = (txt) => {
    const m = String(txt).trim().match(/^(-?)\$?\s?([\d,]+(?:\.\d+)?)$/);
    if (!m) return null;
    return { n: parseFloat(m[2].replace(/,/g, '')) * (m[1] ? -1 : 1), dinero: /\$/.test(txt), dec: (m[2].split('.')[1] || '').length };
  };
  const escribir = (v, f) => (f.dinero ? '$' : '') + v.toLocaleString('es-MX', { minimumFractionDigits: f.dec, maximumFractionDigits: f.dec });
  function contar(el, desde, hacia, dur = 900) {
    const final = hacia ?? el.textContent;
    const f = leer(final);
    if (!f || quieto()) { el.textContent = final; return; }
    const ini = desde == null ? 0 : (leer(desde)?.n ?? 0);
    if (ini === f.n) { el.textContent = final; return; }
    const kpi = el.closest('.kpi'); kpi?.classList.add('contando');
    const t0 = performance.now();
    const paso = (ahora) => {
      const t = Math.min(1, (ahora - t0) / dur), e = 1 - Math.pow(1 - t, 3);
      el.textContent = escribir(ini + (f.n - ini) * e, f);
      if (t < 1) requestAnimationFrame(paso); else { el.textContent = final; kpi?.classList.remove('contando'); }
    };
    requestAnimationFrame(paso);
  }

  function marcar(origen = { x: .5, y: .4 }) {
    try { sessionStorage.setItem(CLAVE, JSON.stringify(origen)); } catch { /* sin almacenamiento */ }
  }
  const origenDe = (ev, el) => {
    if (ev && ev.clientX) return { x: ev.clientX / innerWidth, y: ev.clientY / innerHeight };
    const b = el?.getBoundingClientRect();
    return b ? { x: (b.left + b.width / 2) / innerWidth, y: (b.top + b.height / 2) / innerHeight } : { x: .5, y: .4 };
  };

  // ── Al cargar ──
  document.addEventListener('DOMContentLoaded', () => {
    if (pendiente) {
      const logo = document.querySelector('.marca-logo');
      logo?.classList.add('muta');
      metamorfosis({
        modo: 'revela', origen: pendiente, dur: 1600,
        alProgreso: (p) => { if (p > .3 && raiz.classList.contains('pre-forma')) raiz.classList.remove('pre-forma'); },
      }).then(() => { raiz.classList.remove('pre-forma'); setTimeout(() => logo?.classList.remove('muta'), 400); });
      if (new URLSearchParams(location.search).has('nuevo')) history.replaceState(null, '', location.pathname);
    }
    // Las cifras de los KPI cuentan hasta su valor (el HTML del servidor queda intacto al final).
    document.querySelectorAll('.kpi strong').forEach((el) => contar(el));
    // Entrar a otro negocio desde una tarjeta: la siguiente página llega transformándose desde el clic.
    document.querySelectorAll('a.org-tarjeta, a[data-metamorfosis]').forEach((a) => a.addEventListener('click', (ev) => {
      if (ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.button) return;
      marcar(origenDe(ev, a));
    }));
  });

  window.Transformacion = { metamorfosis, escamas, transicion, contar, marcar, origenDe, quieto };
})();
