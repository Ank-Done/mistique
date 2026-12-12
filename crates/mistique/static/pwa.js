/* Mistique como app (PWA): registra el service worker y maneja el botón «Instalar app».
   Botones: cualquier elemento con [data-instalar] (se muestra cuando el navegador permite instalar).
   iOS/iPadOS no tiene `beforeinstallprompt`: se muestra [data-instalar-ios] con la instrucción. */
(function () {
  'use strict';
  if ('serviceWorker' in navigator && (location.protocol === 'https:' || location.hostname === 'localhost' || location.hostname === '127.0.0.1')) {
    addEventListener('load', function () {
      navigator.serviceWorker.register('/sw.js', { scope: '/' }).catch(function () {});
    });
  }

  var aviso = null;
  var instalada = matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;

  function botones(sel) { return Array.prototype.slice.call(document.querySelectorAll(sel)); }
  function mostrar(sel, si) { botones(sel).forEach(function (b) { b.hidden = !si; }); }

  addEventListener('beforeinstallprompt', function (e) {
    e.preventDefault();
    aviso = e;
    mostrar('[data-instalar]', true);
  });
  addEventListener('appinstalled', function () {
    aviso = null;
    mostrar('[data-instalar]', false);
    mostrar('[data-instalar-ios]', false);
  });

  document.addEventListener('click', function (e) {
    var b = e.target.closest && e.target.closest('[data-instalar]');
    if (!b || !aviso) return;
    aviso.prompt();
    aviso.userChoice.finally(function () { aviso = null; mostrar('[data-instalar]', false); });
  });

  document.addEventListener('DOMContentLoaded', function () {
    var ios = /iphone|ipad|ipod/i.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
    if (ios && !instalada) mostrar('[data-instalar-ios]', true);
  });
})();
