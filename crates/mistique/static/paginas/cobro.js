// Mistique · flujo de pago: reloj de la pantalla del cliente y confeti del estallido «¡PAGADO!».
// Sin dependencias. No toca la lógica de cobro: sólo observa cuándo la página pasa a `.es-pagado`.
(() => {
  const quieto = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Reloj de la barra (pantalla del cliente).
  const relojes = document.querySelectorAll('[data-reloj]');
  if (relojes.length) {
    const pinta = () => {
      const t = new Date().toLocaleTimeString('es-MX', { hour: '2-digit', minute: '2-digit', hour12: false });
      relojes.forEach((r) => { if (r.textContent !== t) r.textContent = t; });
    };
    pinta();
    setInterval(pinta, 10000);
  }

  // Confeti sutil: unas cuantas piezas con los colores del tema que salen del sello y se desvanecen.
  const COLORES = ['var(--acento)', 'var(--cb2)', 'var(--ok)', 'var(--aviso)', 'var(--texto)'];
  function confeti(raiz) {
    const ancla = raiz.querySelector('.pagado-sello');
    if (!ancla || quieto() || ancla.querySelector('.cb-confeti')) return;
    const caja = document.createElement('span');
    caja.className = 'cb-confeti';
    caja.setAttribute('aria-hidden', 'true');
    const n = 34;
    for (let i = 0; i < n; i++) {
      const p = document.createElement('i');
      const ang = (Math.PI * 2 * i) / n + Math.random() * .5;
      const dist = 120 + Math.random() * 190;
      const s = p.style;
      s.setProperty('--x', `${Math.round(Math.cos(ang) * dist)}px`);
      s.setProperty('--y', `${Math.round(Math.sin(ang) * dist * .75 + 70)}px`);
      s.setProperty('--r', `${Math.round(Math.random() * 720 - 360)}deg`);
      s.setProperty('--c', COLORES[i % COLORES.length]);
      s.setProperty('--w', `${6 + Math.round(Math.random() * 6)}px`);
      s.setProperty('--h', `${6 + Math.round(Math.random() * 8)}px`);
      s.setProperty('--rad', i % 3 === 0 ? '50%' : '2px');
      s.setProperty('--t', `${1.2 + Math.random() * .9}s`);
      s.setProperty('--d', `${.15 + Math.random() * .25}s`);
      caja.appendChild(p);
    }
    ancla.appendChild(caja);
    setTimeout(() => caja.remove(), 3200);
  }

  // Cobro y pantalla: el script de la página añade `.es-pagado` al confirmarse el pago.
  document.querySelectorAll('#cobro, #kiosco').forEach((raiz) => {
    if (raiz.classList.contains('es-pagado')) return;
    const mo = new MutationObserver(() => {
      if (!raiz.classList.contains('es-pagado')) return;
      mo.disconnect();
      confeti(raiz);
    });
    mo.observe(raiz, { attributes: true, attributeFilter: ['class'] });
  });

  // /pagado: quien paga acaba de volver de su banco; celebra al cargar o espera la confirmación.
  const publica = document.querySelector('.pagado-tarjeta');
  if (publica) {
    if (publica.classList.contains('es-pagado')) setTimeout(() => confeti(publica), 350);
    else {
      // Sin sesión no hay eventos en vivo: se vuelve a consultar la página unas cuantas veces.
      const clave = 'mistique:pagado:' + location.pathname;
      const n = Number(sessionStorage.getItem(clave) || 0);
      if (n < 24) setTimeout(() => { sessionStorage.setItem(clave, String(n + 1)); location.reload(); }, 5000);
    }
  }

  window.MistiqueCobro = { confeti };
})();
