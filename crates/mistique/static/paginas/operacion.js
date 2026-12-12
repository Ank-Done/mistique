// Mistique · operación (mapa, egresos, configuración): reloj de la cabecera y fichas de técnicos del mapa.
// Ligero y sin dependencias: el mapa lo sigue manejando mapa.js; aquí sólo se mueve su filtro de técnico.
(() => {
  'use strict';
  const relojes = document.querySelectorAll('[data-op-reloj]');
  if (relojes.length) {
    const pinta = () => {
      const t = new Date().toLocaleTimeString('es-MX', { hour: '2-digit', minute: '2-digit', hour12: false });
      relojes.forEach((r) => { r.textContent = t; });
    };
    pinta();
    setInterval(pinta, 20000);
  }

  const equipo = document.getElementById('mp-equipo');
  const filtro = document.getElementById('mp-f-tecnico');
  if (!equipo || !filtro) return;
  const org = document.body.dataset.org;
  const abiertas = new Set(['nueva', 'asignada', 'en_camino']);

  const contar = (solicitudes) => {
    const n = new Map();
    let total = 0;
    (solicitudes || []).forEach((s) => {
      if (!abiertas.has(s.estado)) return;
      total += 1;
      if (s.personal_id != null) n.set(String(s.personal_id), (n.get(String(s.personal_id)) || 0) + 1);
    });
    equipo.querySelectorAll('[data-op-n]').forEach((b) => {
      const id = b.dataset.opN;
      b.textContent = id === '' ? total : (n.get(id) || 0);
    });
  };
  const marcar = () => {
    equipo.querySelectorAll('[data-op-tec]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.opTec === filtro.value)));
  };

  // Iniciales de cada técnico (sin títulos como «Ing.» o «Dra.»).
  equipo.querySelectorAll('[data-op-nombre]').forEach((c) => {
    const partes = c.dataset.opNombre.split(/\s+/).filter((x) => x && !/\.$/.test(x));
    c.textContent = partes.slice(0, 2).map((x) => x[0]).join('').toUpperCase() || c.textContent;
  });

  try { contar(JSON.parse(document.getElementById('mp-datos').textContent).solicitudes); } catch (_) { /* sin datos iniciales */ }
  marcar();

  equipo.addEventListener('click', (e) => {
    const b = e.target.closest('[data-op-tec]');
    if (!b) return;
    filtro.value = filtro.value === b.dataset.opTec ? '' : b.dataset.opTec;
    filtro.dispatchEvent(new Event('change', { bubbles: true }));
    marcar();
  });
  filtro.addEventListener('change', marcar);

  // Los conteos se refrescan cuando algo cambia (evento en vivo o una acción propia en el mapa).
  let t = null;
  const refrescar = () => {
    clearTimeout(t);
    t = setTimeout(async () => {
      try {
        const r = await fetch(`/o/${org}/mapa/datos`, { headers: { accept: 'application/json' } });
        if (r.ok) contar((await r.json()).solicitudes);
      } catch (_) { /* sin red: se quedan los conteos anteriores */ }
    }, 1500);
  };
  document.addEventListener('mistique:evento', refrescar);
  document.addEventListener('click', (e) => { if (e.target.closest('[data-acc="asignar"], [data-acc="estado"], #mp-nueva-ok')) refrescar(); });
})();
