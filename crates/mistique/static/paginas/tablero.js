// Mistique · tablero. Detalles de presentación; la lógica (SSE, refresco de KPI) sigue en tablero.html.
// - El prompt «./tomar-forma --giro=…» se teclea al cargar.
// - Estallido «¡PAGADO!» cuando llega un pago CoDi.
// - Los KPI que quedaron fuera de la vista al cargar cuentan cuando aparecen.
// - Los módulos aparecen al hacer scroll.
(() => {
  const quieto = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const T = window.Transformacion;

  const giro = document.getElementById('t-giro');
  if (giro && !quieto) {
    const txt = giro.textContent;
    giro.setAttribute('aria-label', txt);
    giro.textContent = '';
    let i = 0;
    const teclear = () => { giro.textContent = txt.slice(0, ++i); if (i < txt.length) setTimeout(teclear, 70); };
    setTimeout(teclear, 450);
  }

  const estampa = document.getElementById('t-estampa');
  document.addEventListener('mistique:evento', (e) => {
    if (e.detail?.tipo !== 'pago' || !estampa) return;
    estampa.classList.remove('pop'); void estampa.offsetWidth; estampa.classList.add('pop');
    if (quieto) setTimeout(() => estampa.classList.remove('pop'), 2400);
  });

  if (quieto || !('IntersectionObserver' in window)) return;
  const t0 = performance.now();
  const ver = new IntersectionObserver((entradas) => {
    entradas.forEach((en) => {
      if (!en.isIntersecting) return;
      ver.unobserve(en.target);
      if (en.target.classList.contains('t-revela')) { en.target.classList.add('visible'); return; }
      // KPI: si ya estaba a la vista al cargar, transformacion.js ya lo contó.
      if (performance.now() - t0 > 1200) T?.contar(en.target, null, en.target.textContent);
    });
  }, { threshold: 0.2 });
  document.querySelectorAll('#kpis .kpi strong').forEach((el) => ver.observe(el));
  // Aparición al hacer scroll: sólo fuera del mosaico (ahí rice.js acomoda las fichas).
  if (document.body.dataset.mosaico !== 'si' && !new URLSearchParams(location.search).has('acomodar')) {
    document.documentElement.classList.add('t-js');
    document.querySelectorAll('.t-modulos').forEach((el) => { el.classList.add('t-revela'); ver.observe(el); });
  }
})();
