/* Mistique · presentación: apariciones al hacer scroll, prompt de terminal, probador de estilo y
   carga diferida de la escena 3D (three.js sólo si hay WebGL y no se pidió reducir movimiento). */
(function () {
  'use strict';
  var raiz = document.documentElement;
  var guion = document.currentScript;
  var v = guion && guion.src ? new URL(guion.src).searchParams.get('v') || '' : '';
  var quieto = matchMedia('(prefers-reduced-motion: reduce)').matches;
  if ('IntersectionObserver' in window && !quieto) raiz.classList.add('js-revela');

  // Las formas que recorre la escena, en el mismo orden que hero3d.js.
  var FORMAS = [
    { id: 'hospital', nombre: 'Hospital / Clínica' },
    { id: 'escuela', nombre: 'Escuela / Academia' },
    { id: 'restaurante', nombre: 'Restaurante / Cafetería' },
    { id: 'gimnasio', nombre: 'Gimnasio / Estudio' },
    { id: 'servicios', nombre: 'Servicios a domicilio' }
  ];

  function listo(fn) { if (document.readyState !== 'loading') fn(); else document.addEventListener('DOMContentLoaded', fn); }

  listo(function () {
    // ── Apariciones ──
    var revelar = document.querySelectorAll('.revela');
    if (raiz.classList.contains('js-revela')) {
      var io = new IntersectionObserver(function (es) {
        es.forEach(function (e) { if (e.isIntersecting) { e.target.classList.add('visible'); io.unobserve(e.target); } });
      }, { rootMargin: '0px 0px -8% 0px', threshold: 0.12 });
      revelar.forEach(function (el) { io.observe(el); });
    } else {
      revelar.forEach(function (el) { el.classList.add('visible'); });
    }

    // ── Sección actual en la barra de estado ──
    var enlaces = document.querySelectorAll('.be-espacios a');
    if ('IntersectionObserver' in window && enlaces.length) {
      var porId = {};
      enlaces.forEach(function (a) { porId[a.getAttribute('href').slice(1)] = a; });
      var io2 = new IntersectionObserver(function (es) {
        es.forEach(function (e) {
          if (!e.isIntersecting) return;
          enlaces.forEach(function (a) { a.classList.remove('actual'); a.removeAttribute('aria-current'); });
          var a = porId[e.target.id];
          if (a) { a.classList.add('actual'); a.setAttribute('aria-current', 'location'); }
        });
      }, { rootMargin: '-45% 0px -50% 0px' });
      Object.keys(porId).forEach(function (id) { var s = document.getElementById(id); if (s) io2.observe(s); });
    }

    // ── Reloj de la barra de estado ──
    var relojes = document.querySelectorAll('[data-reloj]');
    function hora() {
      var t = new Date().toLocaleTimeString('es-MX', { hour: '2-digit', minute: '2-digit', hour12: false });
      relojes.forEach(function (r) { r.textContent = t; });
    }
    hora(); setInterval(hora, 20000);

    // ── Escena: nombre de la forma + prompt de terminal ──
    var escena = document.querySelector('[data-escena]');
    var nombre = document.querySelector('[data-forma-nombre]');
    var comando = document.querySelector('[data-comando]');
    var estampa = document.querySelector('.estampa');
    var tecleo = null;
    function teclear(texto) {
      if (!comando) return;
      clearInterval(tecleo);
      if (quieto) { comando.textContent = texto; return; }
      var n = 0;
      comando.textContent = '';
      tecleo = setInterval(function () { n++; comando.textContent = texto.slice(0, n); if (n >= texto.length) clearInterval(tecleo); }, 28);
    }
    function alCambiar(i) {
      var f = FORMAS[i % FORMAS.length];
      if (nombre) { nombre.textContent = f.nombre; nombre.classList.remove('cambia'); void nombre.offsetWidth; nombre.classList.add('cambia'); }
      teclear('./tomar-forma --giro=' + f.id);
      if (estampa && !quieto && i % FORMAS.length === FORMAS.length - 1) { estampa.classList.remove('pop'); void estampa.offsetWidth; estampa.classList.add('pop'); }
    }

    var ciclo = null;
    function cicloSinWebGL() {
      // Sin 3D: el texto sigue cambiando de forma (salvo con movimiento reducido).
      if (quieto || ciclo) return;
      var i = 0;
      ciclo = setInterval(function () { i++; alCambiar(i); }, 3600);
    }

    function webgl() {
      try {
        var c = document.createElement('canvas');
        return !!(window.WebGLRenderingContext && (c.getContext('webgl2') || c.getContext('webgl')));
      } catch (e) { return false; }
    }

    if (escena && !quieto && webgl() && 'IntersectionObserver' in window) {
      var cargar = function () {
        import('/static/landing/hero3d.js?v=' + v).then(function (m) {
          return m.iniciar(escena.querySelector('[data-lienzo]'), { alCambiar: alCambiar, formas: FORMAS.length });
        }).then(function () {
          escena.classList.add('en-3d');
        }).catch(function () { cicloSinWebGL(); });
      };
      if ('requestIdleCallback' in window) requestIdleCallback(cargar, { timeout: 1500 });
      else setTimeout(cargar, 300);
    } else {
      cicloSinWebGL();
    }

    // ── Probador de estilo (sólo la vista previa de esta página) ──
    var esc = document.querySelector('[data-escritorio]');
    var prob = document.querySelector('[data-probador]');
    if (esc && prob) {
      prob.addEventListener('click', function (e) {
        var b = e.target.closest('button');
        if (!b) return;
        var grupo = b.dataset.acento ? 'acento' : b.dataset.bordes ? 'bordes' : b.dataset.fuente ? 'fuente' : null;
        if (!grupo) return;
        prob.querySelectorAll('[data-' + grupo + ']').forEach(function (x) { x.setAttribute('aria-pressed', x === b ? 'true' : 'false'); });
        if (grupo === 'acento') esc.style.setProperty('--e-acento', b.dataset.acento);
        if (grupo === 'bordes') esc.style.setProperty('--e-radio', b.dataset.bordes);
        if (grupo === 'fuente') esc.style.setProperty('--e-fuente', b.dataset.fuente === 'mono' ? 'var(--mono)' : 'var(--fuente)');
      });
    }
  });
})();
