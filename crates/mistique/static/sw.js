/* Mistique · service worker (se sirve en /sw.js con alcance "/").
   - /static/*: primero caché (los archivos llevan ?v= de la versión; sin ?v: caché y se refresca en segundo plano).
   - Páginas (navegación): primero red; si no hay red, la copia guardada (sólo páginas públicas que el
     servidor marca con X-Mistique-Publico) o la página /sin-conexion.
   - Nunca toca: POST/PUT/..., eventos en vivo (SSE), webhooks, cobros, salir, descargas de binarios. */
'use strict';

const VERSION = '__VERSION__';
const CACHE_ESTATICOS = 'mistique-estaticos-' + VERSION;
const CACHE_PAGINAS = 'mistique-paginas-' + VERSION;
const SIN_CONEXION = '/sin-conexion';
const PRECARGA = [SIN_CONEXION, '/static/iconos/icono-192.png', '/static/iconos/mistique.svg'];

self.addEventListener('install', (e) => {
  e.waitUntil(caches.open(CACHE_PAGINAS).then((c) => c.addAll(PRECARGA)).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (e) => {
  e.waitUntil(
    caches.keys()
      .then((llaves) => Promise.all(llaves.filter((k) => k.startsWith('mistique-') && k !== CACHE_ESTATICOS && k !== CACHE_PAGINAS).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

/** Rutas que jamás pasan por el service worker. */
function intocable(url, req) {
  const p = url.pathname;
  return (
    req.method !== 'GET' ||
    url.origin !== self.location.origin ||
    (req.headers.get('accept') || '').includes('text/event-stream') ||
    p.endsWith('/eventos') ||
    p.startsWith('/webhooks') ||
    /^\/o\/[^/]+\/cobros(\/|$)/.test(p) ||
    p.startsWith('/pagado/') ||
    p.startsWith('/pantalla/') ||
    p.startsWith('/descargas/') ||
    p === '/salir' ||
    p === '/sw.js'
  );
}

self.addEventListener('fetch', (e) => {
  const req = e.request;
  const url = new URL(req.url);
  if (intocable(url, req)) return;

  if (url.pathname.startsWith('/static/')) {
    e.respondWith(estatico(e, req, url));
    return;
  }
  if (req.mode === 'navigate') {
    e.respondWith(pagina(req));
  }
});

async function estatico(e, req, url) {
  const cache = await caches.open(CACHE_ESTATICOS);
  const guardado = await cache.match(req);
  const versionado = url.searchParams.has('v') || url.pathname.startsWith('/static/vendor/') || url.pathname.startsWith('/static/iconos/');
  const red = fetch(req).then((r) => {
    if (r.ok && r.type === 'basic') cache.put(req, r.clone());
    return r;
  });
  if (guardado) {
    if (!versionado) e.waitUntil(red.catch(() => {}));
    return guardado;
  }
  return red;
}

async function pagina(req) {
  try {
    const r = await fetch(req);
    if (r.ok && r.headers.get('x-mistique-publico') === '1') {
      const c = await caches.open(CACHE_PAGINAS);
      c.put(req, r.clone());
    }
    return r;
  } catch (_) {
    const c = await caches.open(CACHE_PAGINAS);
    return (await c.match(req)) || (await c.match(SIN_CONEXION)) || new Response('Sin conexión', { status: 503, headers: { 'content-type': 'text/plain; charset=utf-8' } });
  }
}
