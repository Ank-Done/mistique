#!/usr/bin/env node
// Graba las tomas de pantalla del video demo de Mistique (sin audio), una por escena.
//
//   node grabar.mjs                 → todas las escenas, en orden
//   node grabar.mjs 05 05s 09       → sólo esas (00…11; 05 y 05s = Mistique a pantalla completa; 05b = variante vieja con la maqueta del celular, fuera del orden por omisión)
//   --mantener                      → deja la instancia desechable corriendo al terminar
//   --reusar                        → usa una instancia «mistique-video» ya levantada por una corrida con --mantener
//   --sin-codificar                 → deja los cuadros sin convertir a MP4 (para depurar)
//
// Todo corre contra una instancia LOCAL y DESECHABLE (contenedor «mistique-video», base en /tmp
// del contenedor, puerto 127.0.0.1:18099). Nunca toca producción. Ver README.md.

import puppeteer from 'puppeteer-core';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { iniciarPeyLocal } from './pey-local.mjs';
import { secretoNuevo, pagar } from './webhook.mjs';

const RAIZ = path.dirname(fileURLToPath(import.meta.url));
const SALIDA = path.join(RAIZ, 'salida');
const TMP = process.env.VIDEO_TMP || (fs.existsSync('D:/') ? 'D:/mistique-video-tmp' : path.join(os.tmpdir(), 'mistique-video-tmp'));
const PUERTO = 18099;
const PEY_PUERTO = 18098;
const BASE = `http://localhost:${PUERTO}`;
const CONTENEDOR = 'mistique-video';
// Imagen del ÁRBOL ACTUAL (no la de producción `mistique:latest`): se construye aparte con
//   docker build --build-arg ESCRITORIO=0 -t mistique-video:actual <raíz del repo>
// Otra imagen: VIDEO_IMAGEN=…
const IMAGEN = process.env.VIDEO_IMAGEN || 'mistique-video:actual';
// Binarios de escritorio ya compilados (dist/ del repo) para que /descargas los liste; sólo lectura.
const DIST = path.resolve(RAIZ, '..', '..', 'dist');
const FFMPEG = 'mistique-video-ffmpeg:2';
const DEMO_CLAVE = 'video-2026';
// Celulares evidentemente ficticios (5500000001, 5500000002…); el doble local de pey no envía nada.
const celularFicticio = (n) => '55000000' + String(n).padStart(2, '0');
const W = 1920, H = 1080;

const args = process.argv.slice(2);
const opc = new Set(args.filter((a) => a.startsWith('--')));
const pedidas = args.filter((a) => !a.startsWith('--'));

const espera = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...m) => console.log(new Date().toISOString().slice(11, 19), ...m);

// ─── Fechas de CDMX ───
const fechaCdmx = (dias = 0) => new Date(Date.now() + dias * 86400000).toLocaleDateString('en-CA', { timeZone: 'America/Mexico_City' });
const HOY = fechaCdmx(0), MANANA = fechaCdmx(1);

// ─── Chrome instalado (no se descarga ningún navegador) ───
function buscarChrome() {
  const candidatos = [
    process.env.CHROME,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    path.join(process.env.LOCALAPPDATA || '', 'Google/Chrome/Application/chrome.exe'),
  ];
  const pw = path.join(process.env.LOCALAPPDATA || '', 'ms-playwright');
  if (fs.existsSync(pw)) {
    for (const d of fs.readdirSync(pw).filter((x) => /^chromium-\d+$/.test(x)).sort((a, b) => b.split('-')[1] - a.split('-')[1])) {
      candidatos.push(path.join(pw, d, 'chrome-win64/chrome.exe'));
    }
  }
  candidatos.push('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe');
  const c = candidatos.find((x) => x && fs.existsSync(x));
  if (!c) throw new Error('No encontré Chrome/Chromium/Edge instalado. Define CHROME=ruta\\chrome.exe');
  return c;
}

// ─── Instancia desechable ───
function docker(a, { silencio = false } = {}) {
  const r = spawnSync('docker', a, { encoding: 'utf8' });
  if (r.status !== 0 && !silencio) throw new Error(`docker ${a.slice(0, 3).join(' ')}…: ${r.stderr || r.stdout}`);
  return r;
}

async function salud() {
  for (let i = 0; i < 60; i++) {
    try { if ((await fetch(`${BASE}/salud`)).ok) return; } catch { /* aún no */ }
    await espera(500);
  }
  throw new Error('La instancia local no respondió en /salud');
}

async function levantarInstancia() {
  const archivo = path.join(SALIDA, '.instancia.json');
  if (opc.has('--reusar')) {
    const { secreto } = JSON.parse(fs.readFileSync(archivo, 'utf8'));
    await salud();
    return secreto;
  }
  const secreto = secretoNuevo();
  docker(['rm', '-f', CONTENEDOR], { silencio: true });
  const descargas = fs.existsSync(path.join(DIST, 'SHA256SUMS')) ? ['-v', `${DIST}:/app/descargas:ro`] : [];
  docker(['run', '--rm', '-d', '--name', CONTENEDOR, '-p', `127.0.0.1:${PUERTO}:8080`, ...descargas,
    '-e', 'COOKIE_SECURE=false', '-e', `DEMO_CLAVE=${DEMO_CLAVE}`, '-e', 'ADMIN_CLAVE=video-admin-2026',
    '-e', `PEY_WEBHOOK_SECRET=${secreto}`,
    // Doble local de pey (pey-local.mjs) para que los botones «Cobrar» sigan su flujo real sin llamar a pey.
    '-e', 'PEY_API_KEY=sk_local_video_simulado', '-e', `PEY_BASE_URL=http://host.docker.internal:${PEY_PUERTO}`,
    '-e', 'LIMITE_COBROS_HORA=500', '-e', `PUBLIC_URL=${BASE}`, '-e', 'DATA_DIR=/tmp/data', IMAGEN]);
  fs.writeFileSync(archivo, JSON.stringify({ secreto }));
  await salud();
  return secreto;
}

async function cookieJurado() {
  const r = await fetch(`${BASE}/entrar`, { method: 'POST', redirect: 'manual', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: `usuario=jurado&clave=${DEMO_CLAVE}` });
  const c = (r.headers.get('set-cookie') || '').split(';')[0];
  if (!c.includes('=')) throw new Error('No pude entrar como jurado');
  const i = c.indexOf('=');
  return { name: c.slice(0, i), value: c.slice(i + 1), url: BASE };
}

// ─── Cursor visible (punto sutil con easing y pulso al hacer clic) ───
// Vive en la capa superior (popover) para quedar por encima de los <dialog> modales.
function cursorEnPagina() {
  if (window.top !== window) return;
  const montar = () => {
    if (document.getElementById('__cursor') || !document.body) return;
    const st = document.createElement('style');
    st.textContent = `
#__cursor{position:fixed;inset:auto;left:0;top:0;margin:0;padding:0;border:0;background:transparent;overflow:visible;width:1px;height:1px;
  pointer-events:none;z-index:2147483647;transition-property:transform,opacity;transition-timing-function:cubic-bezier(.45,.05,.2,1),ease;will-change:transform;color:inherit}
#__cursor .p{position:absolute;left:-12px;top:-12px;width:24px;height:24px;border-radius:50%;background:rgba(245,247,255,.9);
  box-shadow:0 0 0 2px rgba(4,5,10,.6),0 0 0 5px rgba(77,124,255,.28),0 6px 16px rgba(0,0,0,.5);transition:transform .14s ease}
#__cursor.abajo .p{transform:scale(.72)}
#__cursor.oculto{opacity:0}
#__cursor .o{position:absolute;left:-12px;top:-12px;width:24px;height:24px;border-radius:50%;border:2.5px solid rgba(169,189,255,.95);opacity:0}
#__cursor .o.va{animation:__pulso .6s ease-out}
@keyframes __pulso{from{transform:scale(1);opacity:.95}to{transform:scale(2.8);opacity:0}}`;
    document.head.appendChild(st);
    const c = document.createElement('div');
    c.id = '__cursor';
    c.setAttribute('popover', 'manual');
    c.innerHTML = '<div class="p"></div><div class="o"></div>';
    document.body.appendChild(c);
    let pos = { x: innerWidth * .62, y: innerHeight * .62, oculto: false };
    try { pos = { ...pos, ...JSON.parse(sessionStorage.getItem('__cursor') || '{}') }; } catch { /* nada */ }
    const subir = () => { try { if (c.matches(':popover-open')) c.hidePopover(); c.showPopover(); } catch { /* sin popover */ } };
    const poner = (x, y, ms) => {
      c.style.transitionDuration = `${ms}ms, 250ms`;
      c.style.transform = `translate(${x}px, ${y}px)`;
      pos.x = x; pos.y = y;
      try { sessionStorage.setItem('__cursor', JSON.stringify(pos)); } catch { /* nada */ }
    };
    poner(pos.x, pos.y, 0);
    c.classList.toggle('oculto', !!pos.oculto);
    subir();
    window.__cur = {
      ir(x, y, ms) { subir(); poner(x, y, ms); },
      abajo(v) { c.classList.toggle('abajo', v); if (v) { const o = c.querySelector('.o'); o.classList.remove('va'); void o.offsetWidth; o.classList.add('va'); } },
      ocultar(v) { pos.oculto = v; c.classList.toggle('oculto', v); try { sessionStorage.setItem('__cursor', JSON.stringify(pos)); } catch { /* nada */ } },
      subir,
      get pos() { return { ...pos }; },
    };
  };
  if (document.body) montar(); else document.addEventListener('DOMContentLoaded', montar);
}

// ─── Grabación por screencast de DevTools (cuadros JPEG con su marca de tiempo) ───
class Grabadora {
  constructor(page, nombre) { this.page = page; this.nombre = nombre; }

  async iniciar() {
    this.dir = path.join(TMP, this.nombre);
    fs.rmSync(this.dir, { recursive: true, force: true });
    fs.mkdirSync(this.dir, { recursive: true });
    this.cuadros = [];
    this.escrituras = [];
    this.cdp = await this.page.createCDPSession();
    this.cdp.on('Page.screencastFrame', ({ data, metadata, sessionId }) => {
      this.cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {});
      if (this.parado) return;
      const archivo = `${String(this.cuadros.length).padStart(6, '0')}.jpg`;
      this.cuadros.push({ archivo, ts: metadata.timestamp });
      this.escrituras.push(fs.promises.writeFile(path.join(this.dir, archivo), Buffer.from(data, 'base64')));
    });
    await this.cdp.send('Page.startScreencast', { format: 'jpeg', quality: 94, maxWidth: W, maxHeight: H, everyNthFrame: 1 });
    this.t0 = Date.now() / 1000;
    // Fuerza un primer cuadro aunque la página esté quieta.
    await this.page.evaluate(() => new Promise((r) => requestAnimationFrame(() => { document.documentElement.style.outline = '0 solid transparent'; requestAnimationFrame(r); }))).catch(() => {});
  }

  async detener() {
    this.tFin = Date.now() / 1000;
    this.parado = true;
    await this.cdp.send('Page.stopScreencast').catch(() => {});
    await Promise.all(this.escrituras);
    await this.cdp.detach().catch(() => {});
    const dur = this.tFin - (this.cuadros[0]?.ts ?? this.tFin);
    log(`  ${this.nombre}: ${this.cuadros.length} cuadros en ${dur.toFixed(1)} s (${(this.cuadros.length / Math.max(dur, .001)).toFixed(1)} cps)`);
  }

  codificar(salida) {
    const c = this.cuadros;
    if (!c.length) throw new Error(`${this.nombre}: no se capturó ningún cuadro`);
    let lista = '';
    for (let i = 0; i < c.length; i++) {
      const fin = i + 1 < c.length ? c[i + 1].ts : this.tFin;
      const d = Math.max(0.001, fin - c[i].ts);
      lista += `file '${c[i].archivo}'\nduration ${d.toFixed(6)}\n`;
    }
    lista += `file '${c[c.length - 1].archivo}'\n`;
    fs.writeFileSync(path.join(this.dir, 'lista.txt'), lista);
    fs.mkdirSync(SALIDA, { recursive: true });
    const r = spawnSync('docker', ['run', '--rm', '-v', `${this.dir}:/f`, '-v', `${SALIDA}:/o`, FFMPEG,
      '-y', '-loglevel', 'error', '-f', 'concat', '-safe', '0', '-i', '/f/lista.txt',
      '-vf', `fps=30,scale=${W}:${H}:flags=lanczos:in_range=pc:out_range=tv,format=yuv420p`, '-fps_mode', 'cfr', '-r', '30',
      '-pix_fmt', 'yuv420p', '-color_range', 'tv', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-c:v', 'libx264', '-preset', 'slow', '-crf', '18', '-profile:v', 'high', '-movflags', '+faststart', '-an', `/o/${salida}`], { encoding: 'utf8' });
    if (r.status !== 0) throw new Error(`ffmpeg ${salida}: ${r.stderr}`);
    fs.rmSync(this.dir, { recursive: true, force: true });
    log(`  → salida/${salida}`);
  }
}

// ─── Acciones con ritmo humano ───
class Toma {
  constructor(ctx, page) { this.ctx = ctx; this.page = page; this.pos = { x: W * .62, y: H * .62 }; }

  pausa(ms) { return espera(ms); }

  async ir(ruta, { listo = 'body', extra = 0 } = {}) {
    const url = ruta.startsWith('http') || ruta.startsWith('file:') ? ruta : BASE + ruta;
    await this.page.goto(url, { waitUntil: 'domcontentloaded' });
    if (listo) await this.page.waitForSelector(listo, { timeout: 15000 });
    await this.page.evaluate(() => document.fonts?.ready).catch(() => {});
    if (extra) await espera(extra);
  }

  marco(f) { return f || this.page.mainFrame(); }

  async caja(sel, frame) {
    const el = typeof sel === 'string' ? await this.marco(frame).waitForSelector(sel, { visible: true, timeout: 15000 }) : sel;
    await el.evaluate((n) => n.scrollIntoView({ block: 'nearest', inline: 'nearest' })).catch(() => {});
    const b = await el.boundingBox();
    if (!b) throw new Error(`Sin caja para ${sel}`);
    return { el, b };
  }

  /** Mueve el cursor visible (con easing) y el mouse real hacia un elemento o un punto. */
  async mover(objetivo, { frame, ms, dx = 0, dy = 0 } = {}) {
    let x, y;
    if (typeof objetivo === 'object' && 'x' in objetivo) ({ x, y } = objetivo);
    else { const { b } = await this.caja(objetivo, frame); x = b.x + b.width / 2 + dx; y = b.y + b.height / 2 + dy; }
    const dist = Math.hypot(x - this.pos.x, y - this.pos.y);
    const dur = ms ?? Math.round(Math.min(1050, 320 + dist * .45));
    await this.page.evaluate((x, y, d) => window.__cur?.ir(x, y, d), x, y, dur).catch(() => {});
    await this.page.mouse.move(x, y, { steps: Math.max(4, Math.round(dur / 40)) });
    const resto = dur - Math.max(4, Math.round(dur / 40)) * 4;
    if (resto > 0) await espera(resto);
    this.pos = { x, y };
    return { x, y };
  }

  async clic(objetivo, { frame, antes = 140, despues = 380, dx = 0, dy = 0, ms } = {}) {
    const { x, y } = await this.mover(objetivo, { frame, dx, dy, ms });
    await espera(antes);
    await this.page.evaluate(() => window.__cur?.abajo(true)).catch(() => {});
    await this.page.mouse.down();
    await espera(70);
    await this.page.mouse.up();
    await this.page.evaluate(() => window.__cur?.abajo(false)).catch(() => {});
    await espera(despues);
    return { x, y };
  }

  /** Pulso de clic visible sin clic real (p. ej. sobre un <select> nativo, cuyo menú no se pinta en headless). */
  async pulso() {
    await this.page.evaluate(() => window.__cur?.abajo(true)).catch(() => {});
    await espera(110);
    await this.page.evaluate(() => window.__cur?.abajo(false)).catch(() => {});
  }

  async teclear(sel, texto, { frame, limpiar = false, ritmo = 1 } = {}) {
    await this.clic(sel, { frame, despues: 160 });
    if (limpiar) {
      await this.page.keyboard.down('Control'); await this.page.keyboard.press('KeyA'); await this.page.keyboard.up('Control');
      await this.page.keyboard.press('Backspace');
      await espera(120);
    }
    for (const ch of texto) {
      await this.page.keyboard.type(ch);
      await espera((ch === ' ' ? 120 : 55 + Math.random() * 60) * ritmo);
    }
    await espera(250);
  }

  /** Elige una opción de un <select> por texto (o valor) con el cursor encima. */
  async elegir(sel, texto, { frame } = {}) {
    await this.mover(sel, { frame });
    await this.pulso();
    await espera(260);
    const ok = await this.marco(frame).$eval(sel, (s, t) => {
      const o = [...s.options].find((x) => x.value === t || x.textContent.trim().startsWith(t) || x.textContent.includes(t));
      if (!o) return false;
      s.value = o.value;
      s.dispatchEvent(new Event('input', { bubbles: true }));
      s.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    }, texto);
    if (!ok) throw new Error(`Opción «${texto}» no está en ${sel}`);
    await espera(380);
  }

  /** Pone el valor de un campo (fecha, hora) mostrando el cursor sobre él. */
  async valor(sel, v, { frame } = {}) {
    await this.mover(sel, { frame });
    await this.pulso();
    await this.marco(frame).$eval(sel, (i, v) => {
      i.value = v;
      i.dispatchEvent(new Event('input', { bubbles: true }));
      i.dispatchEvent(new Event('change', { bubbles: true }));
    }, v);
    await espera(380);
  }

  async desplazar(y, ms = 900) {
    await this.page.evaluate((y) => window.scrollTo({ top: y, behavior: 'smooth' }), y);
    await espera(ms);
  }

  /** Desplazamiento con easing y duración exacta (no depende del «smooth» del navegador). */
  async deslizar(destino, ms = 1200) {
    await this.page.evaluate((destino, ms) => new Promise((ok) => {
      const el = typeof destino === 'string' ? document.querySelector(destino) : null;
      const y1 = Math.max(0, Math.min(document.documentElement.scrollHeight - innerHeight, el ? el.getBoundingClientRect().top + scrollY - 70 : destino));
      const y0 = scrollY, t0 = performance.now();
      const paso = (t) => {
        const k = Math.min(1, (t - t0) / ms), e = k < .5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2;
        scrollTo({ top: y0 + (y1 - y0) * e, behavior: 'instant' });
        if (k < 1) requestAnimationFrame(paso); else ok();
      };
      requestAnimationFrame(paso);
    }), destino, ms);
  }

  /** Arrastra con el mouse real (eventos de puntero) de un punto a otro, con el cursor visible. */
  async arrastrar(desde, hasta, ms = 900) {
    await this.mover(desde);
    await espera(160);
    await this.page.evaluate(() => window.__cur?.abajo(true)).catch(() => {});
    await this.page.mouse.down();
    await espera(120);
    const pasos = Math.max(8, Math.round(ms / 30));
    await this.page.evaluate((x, y, d) => window.__cur?.ir(x, y, d), hasta.x, hasta.y, ms).catch(() => {});
    for (let i = 1; i <= pasos; i++) {
      const k = i / pasos, e = k < .5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2;
      await this.page.mouse.move(desde.x + (hasta.x - desde.x) * e, desde.y + (hasta.y - desde.y) * e);
      await espera(ms / pasos);
    }
    await espera(200);
    await this.page.mouse.up();
    await this.page.evaluate(() => window.__cur?.abajo(false)).catch(() => {});
    this.pos = { ...hasta };
  }

  async ocultarCursor(v = true) { await this.page.evaluate((v) => window.__cur?.ocultar(v), v).catch(() => {}); }
}

// ─── Contexto de grabación ───
let navegador, pey, secreto, chrome;
const estado = {}; // datos compartidos entre escenas (p. ej. la cita creada en la 04)

async function nuevaPagina({ conSesion = true, interceptar = false } = {}) {
  const ctx = await navegador.createBrowserContext();
  if (conSesion) await ctx.setCookie(await cookieJurado());
  const page = await ctx.newPage();
  await page.setViewport({ width: W, height: H, deviceScaleFactor: 1 });
  await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'no-preference' }, { name: 'prefers-color-scheme', value: 'dark' }]);
  await page.evaluateOnNewDocument(cursorEnPagina);
  // La app ahora es PWA: su service worker interceptaría las navegaciones y rompe la composición /__video/
  // (ERR_INVALID_RESPONSE). En el navegador de grabación no se registra y se ignora si ya existe.
  const sinSW = () => { try { if (navigator.serviceWorker) navigator.serviceWorker.register = () => new Promise(() => {}); } catch { /* nada */ } };
  await page.evaluateOnNewDocument(sinSW);
  await (await page.createCDPSession()).send('Network.setBypassServiceWorker', { bypass: true }).catch(() => {});
  // Para que los avisos no tapen lo importante: a lo más los 2 más recientes en pantalla.
  await page.evaluateOnNewDocument(() => {
    // Chromium sin ventana a veces deja una View Transition colgada mientras se graba: si no termina en
    // 2.5 s se salta (se ve el estado final, igual que en un navegador sin soporte).
    const svt = Document.prototype.startViewTransition;
    if (svt) {
      Document.prototype.startViewTransition = function (...args) {
        const vt = svt.apply(this, args);
        const reloj = setTimeout(() => { try { vt.skipTransition(); } catch {} }, 2500);
        vt.finished.finally(() => clearTimeout(reloj)).catch(() => {});
        return vt;
      };
    }
    // Cada página abre un EventSource; si quedan abiertos al navegar se agota el límite de 6 conexiones por
    // host de Chromium y los fetch de la página nueva se quedan esperando. Se cierran al salir.
    if (window.EventSource) {
      const ES = window.EventSource, abiertos = new Set();
      window.EventSource = class extends ES { constructor(...a) { super(...a); abiertos.add(this); } };
      addEventListener('pagehide', () => abiertos.forEach((e) => e.close()));
    }
    document.addEventListener('DOMContentLoaded', () => {
      const s = document.createElement('style');
      s.textContent = '.avisos .aviso:nth-last-child(n+3) { display: none !important; }';
      document.head.appendChild(s);
    });
  });
  page.on('dialog', (d) => d.accept().catch(() => {}));
  if (process.env.VIDEO_TRAZA) {
    page.on('console', (m) => log('  [consola]', m.text().slice(0, 160)));
    page.on('response', (r) => { if (/estado|eventos/.test(r.url())) log('  [red]', r.status(), r.url().slice(-60)); });
    const pend = new Set();
    page.on('request', (q) => pend.add(q.url()));
    page.on('requestfinished', (q) => pend.delete(q.url()));
    page.on('requestfailed', (q) => pend.delete(q.url()));
    globalThis.__pendientes = pend;
  }
  page.on('pageerror', (e) => log('  [página]', e.message.slice(0, 160)));
  if (interceptar) {
    // Composición de la escena 05: sirve tools/video/*.html en /__video/ del mismo origen (el iframe de
    // Mistique necesita la cookie de sesión) y, SÓLO en este navegador de grabación, quita la cabecera
    // X-Frame-Options de los documentos de la instancia local para poder mostrarlos en el iframe.
    const cdp = await page.createCDPSession();
    await cdp.send('Fetch.enable', { patterns: [{ urlPattern: `${BASE}/*`, resourceType: 'Document', requestStage: 'Response' }] });
    cdp.on('Fetch.requestPaused', async (ev) => {
      const { requestId } = ev;
      try {
        const u = new URL(ev.request.url);
        if (u.pathname.startsWith('/__video/')) {
          const f = path.join(RAIZ, path.basename(u.pathname));
          if (fs.existsSync(f)) {
            return await cdp.send('Fetch.fulfillRequest', { requestId, responseCode: 200, responseHeaders: [{ name: 'Content-Type', value: 'text/html; charset=utf-8' }], body: fs.readFileSync(f).toString('base64') });
          }
        }
        const st = ev.responseStatusCode || 0;
        const cabeceras = ev.responseHeaders || [];
        if (st >= 300 && st < 400 || !cabeceras.some((h) => h.name.toLowerCase() === 'x-frame-options')) return await cdp.send('Fetch.continueRequest', { requestId });
        const { body, base64Encoded } = await cdp.send('Fetch.getResponseBody', { requestId });
        await cdp.send('Fetch.fulfillRequest', { requestId, responseCode: st, responseHeaders: cabeceras.filter((h) => !['x-frame-options', 'content-encoding', 'content-length'].includes(h.name.toLowerCase())), body: Buffer.from((base64Encoded ? Buffer.from(body, 'base64').toString('utf8') : body).replace('</head>', '<style>@view-transition { navigation: none; }</style><script>document.startViewTransition = undefined;</script></head>')).toString('base64') });
      } catch (e) {
        cdp.send('Fetch.continueRequest', { requestId }).catch(() => {});
      }
    });
  }
  // Página auxiliar (no se graba) para preparar datos con los propios endpoints de la app.
  let aux = null;
  const auxiliar = async () => {
    if (!aux) {
      aux = await ctx.newPage();
      await aux.evaluateOnNewDocument(sinSW);
      await aux.goto(`${BASE}/o/hospital-valle-alto/config`, { waitUntil: 'domcontentloaded' });
      await page.bringToFront();
    }
    return aux;
  };
  return { ctx, page, auxiliar, cerrar: () => ctx.close() };
}

async function grabar(nombre, archivo, fn, { conSesion = true, interceptar = false, preparar } = {}) {
  log(`▶ ${nombre}`);
  const { page, auxiliar, cerrar } = await nuevaPagina({ conSesion, interceptar });
  const t = new Toma(null, page);
  t.auxiliar = auxiliar;
  try {
    if (preparar) await preparar(t);
    const rec = new Grabadora(page, path.parse(archivo).name);
    t.rec = rec;
    t.empezar = async () => { await rec.iniciar(); };
    // Marcas «⏱»: segundo de la toma en que pasa cada cosa (anclajes de remotion/src/tomas.ts).
    t.marca = (n) => { if (rec.t0) log(`    ⏱ ${n}: ${(Date.now() / 1000 - rec.t0).toFixed(2)} s`); };
    await fn(t);
    await rec.detener();
    if (!opc.has('--sin-codificar')) rec.codificar(archivo);
  } catch (e) {
    if (globalThis.__pendientes) log('  pendientes:', [...globalThis.__pendientes].join(' | '));
    if (process.env.VIDEO_DEPURAR) await page.screenshot({ path: path.join(process.env.VIDEO_DEPURAR, `error-${path.parse(archivo).name}.png`) }).catch(() => {});
    throw e;
  } finally {
    await cerrar().catch(() => {});
  }
}

// VIDEO_TRAZA=1: registra cuánto tarda cada paso (para ajustar la duración de las escenas).
if (process.env.VIDEO_TRAZA) {
  for (const m of ['ir', 'mover', 'clic', 'teclear', 'elegir', 'desplazar', 'pausa']) {
    const orig = Toma.prototype[m];
    Toma.prototype[m] = async function (...args) {
      const t0 = Date.now();
      try { return await orig.apply(this, args); } finally {
        const ms = Date.now() - t0;
        if (ms > 1500 || m !== 'pausa') log(`    ${m}(${typeof args[0] === 'string' ? args[0].slice(0, 50) : JSON.stringify(args[0])}) ${ms} ms`);
      }
    };
  }
}

// ─── Utilidades de datos (vía la app, en la página auxiliar) ───
async function post(t, url, datos) {
  const a = await t.auxiliar();
  // Si la página auxiliar se recarga sola por un evento en vivo, se reintenta.
  for (let i = 0; ; i++) {
    try {
      await a.waitForFunction(() => window.Mistique && document.readyState !== 'loading', { timeout: 10000 });
      return await a.evaluate((u, d) => window.Mistique.post(u, d), url, datos);
    } catch (e) {
      if (i >= 4 || !/context was destroyed|navigation/i.test(e.message)) throw e;
      await espera(400);
    }
  }
}

async function pagarCobro(mistiqueId, { diasAtras = 0 } = {}) {
  const c = pey.cobros.find((x) => x.metadata?.mistique_cobro === mistiqueId);
  if (!c) throw new Error(`El doble de pey no conoce el cobro ${mistiqueId}`);
  const datePaid = diasAtras ? Math.floor(Date.now() / 1000) - diasAtras * 86400 + Math.floor(Math.random() * 3600) : undefined;
  return pagar(BASE, secreto, { canal: c.tipo, peyId: c.id, monto: c.monto, concepto: c.concepto, datePaid });
}

/** Registra un celular ficticio a cada cliente de un negocio que aún no tenga (ruta del Directorio:
 *  POST /o/{org}/clientes/{id}/telefono). El cobro masivo va al celular registrado de cada cliente. */
async function registrarCelulares(t, org) {
  if (estado['celulares:' + org]) return;
  const a = await t.auxiliar();
  const r = await a.evaluate(async (org, numeros) => {
    const doc = new DOMParser().parseFromString(await fetch(`/o/${org}/clientes`).then((r) => r.text()), 'text/html');
    const formas = [...doc.querySelectorAll('form[action$="/telefono"]')];
    let n = 0, fallas = 0;
    for (const f of formas) {
      n++;
      if (f.querySelector('input[name=telefono]')?.value) continue;
      const u = f.getAttribute('action');
      const res = await fetch(`${u}?csrf=${encodeURIComponent(Mistique.csrf)}`, { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: new URLSearchParams({ telefono: numeros[(n - 1) % numeros.length] }) });
      if (!res.ok) fallas++;
    }
    return { n, fallas };
  }, org, Array.from({ length: 99 }, (_, i) => celularFicticio(i + 1)));
  if (!r.n || r.fallas) throw new Error(`No pude registrar celulares en ${org}: ${JSON.stringify(r)}`);
  estado['celulares:' + org] = true;
}

/** Crea una cita por_pagar con el endpoint de la agenda (mismo formulario que la interfaz). */
async function crearCita(t, { cliente, servicio, personal, fecha, hora, sala }) {
  const a = await t.auxiliar();
  return a.evaluate(async (d) => {
    const org = 'hospital-valle-alto';
    const html = await fetch(`/o/${org}/agenda?dia=${d.fecha}`).then((r) => r.text());
    const doc = new DOMParser().parseFromString(html, 'text/html');
    // ¿Ya existe (p. ej. la creó la escena 04)? Se reutiliza si sigue por pagar.
    const ya = [...doc.querySelectorAll('#agenda-vivo [data-cita][data-estado=por_pagar]')].find((b) => b.textContent.includes(d.cliente) && b.textContent.includes(d.hora));
    if (ya) return { ok: true, id: ya.dataset.cita, existente: true };
    const op = (name, t) => [...doc.querySelectorAll(`#ag-nueva-form select[name=${name}] option`)].find((o) => o.textContent.includes(t))?.value;
    const cuerpo = new URLSearchParams({ cliente_id: op('cliente_id', d.cliente), servicio_id: op('servicio_id', d.servicio), personal_id: op('personal_id', d.personal), fecha: d.fecha, hora: d.hora, sala: d.sala || '', notas: '' });
    const r = await fetch(`/o/${org}/agenda?csrf=${encodeURIComponent(Mistique.csrf)}`, { method: 'POST', headers: { Accept: 'application/json', 'Content-Type': 'application/x-www-form-urlencoded' }, body: cuerpo });
    return r.json();
  }, { cliente, servicio, personal, fecha, hora, sala });
}

/** Abre una mesa del restaurante y le agrega platillos (para que el plano se vea ocupado). */
async function ocuparMesa(t, nombreMesa, platillos) {
  const a = await t.auxiliar();
  return a.evaluate(async (nombre, platillos) => {
    const org = 'la-frontera-cocina';
    const plano = new DOMParser().parseFromString(await fetch(`/o/${org}/mesas`).then((r) => r.text()), 'text/html');
    const enlace = [...plano.querySelectorAll('.mesa[data-id]')].find((x) => x.dataset.nombre === nombre)?.querySelector('a.mesa-enlace');
    if (!enlace) return { ok: false, error: 'mesa ' + nombre };
    const url = enlace.getAttribute('href');
    let doc = new DOMParser().parseFromString(await fetch(url).then((r) => r.text()), 'text/html');
    let datos = JSON.parse(doc.getElementById('cuenta-datos')?.textContent || 'null');
    if (!datos) {
      const mesero = doc.querySelector('button[name=mesero_id]')?.value || '';
      await fetch(`${url}/abrir?csrf=${encodeURIComponent(Mistique.csrf)}`, { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: new URLSearchParams({ mesero_id: mesero }) });
      doc = new DOMParser().parseFromString(await fetch(url).then((r) => r.text()), 'text/html');
      datos = JSON.parse(doc.getElementById('cuenta-datos')?.textContent || 'null');
    }
    if (!datos) return { ok: false, error: 'sin comanda' };
    for (const p of platillos) {
      const b = [...doc.querySelectorAll('.platillo')].find((x) => x.dataset.nombre.includes(p.toLowerCase()));
      if (b) await Mistique.post(`/o/${org}/mesas/comandas/${datos.id}/items`, { servicio_id: Number(b.dataset.id), delta: 1 });
    }
    return { ok: true, id: datos.id, url };
  }, nombreMesa, platillos);
}

async function prepararRestaurante(t) {
  if (estado.restaurante) return;
  for (const [m, p] of [['Mesa 1', ['tacos al pastor', 'horchata', 'horchata']], ['Mesa 4', ['arrachera', 'enchiladas', 'sopa de tortilla', 'café de olla']],
    ['Mesa 6', ['enchiladas', 'flan']], ['Terraza', ['tacos al pastor', 'tacos al pastor', 'guacamole', 'arrachera', 'horchata']]]) {
    const r = await ocuparMesa(t, m, p);
    if (!r.ok) log('  aviso: no pude ocupar', m, r.error);
  }
  estado.restaurante = true;
}

/** Historial de pagos CoDi del hospital (barras de 7 días, KPIs). Devuelve una función para crear un cobro más. */
async function sembrarPagosHospital(t) {
  const conceptos = [['Consulta de cardiología', 120000], ['Ultrasonido abdominal', 140000], ['Consulta de ginecología', 95000], ['Rayos X de tórax', 72000],
    ['Consulta de medicina general', 65000], ['Química sanguínea', 48000], ['Curación y sutura', 90000], ['Consulta de pediatría', 85000]];
  const cobro = async () => {
    const k = estado.pagosHospitalK || 0;
    estado.pagosHospitalK = k + 1;
    const [concepto, monto_c] = conceptos[k % conceptos.length];
    const r = await post(t, '/o/hospital-valle-alto/cobros', { canal: 'qr', monto_c, concepto, origen_tipo: 'caja' });
    if (!r.ok) throw new Error(r.error);
    return r.id;
  };
  if (!estado.pagosHospital) {
    for (const [dias, n] of [[6, 2], [5, 3], [4, 2], [3, 4], [2, 3], [1, 4]]) for (let i = 0; i < n; i++) await pagarCobro(await cobro(), { diasAtras: dias });
    for (let i = 0; i < 5; i++) await pagarCobro(await cobro());
    estado.pagosHospital = true;
  }
  return cobro;
}

/** Paleta de comandos (Ctrl+K): escribe y ejecuta el primer resultado. */
async function paleta(t, texto, { despues = 300 } = {}) {
  await t.page.keyboard.down('Control'); await t.page.keyboard.press('KeyK'); await t.page.keyboard.up('Control');
  await t.page.waitForSelector('dialog.rice-paleta[open] input', { timeout: 8000 });
  await espera(450);
  for (const ch of texto) { await t.page.keyboard.type(ch); await espera(70 + Math.random() * 50); }
  await espera(650);
  await t.page.keyboard.press('Enter');
  await espera(despues);
}

// ─── Escenas ───
const ESCENAS = {
  // 00 · Presentación pública (/ sin sesión): objeto 3D que cambia de forma y recorrido por las secciones.
  async '00'() {
    await grabar('00 · Presentación', '00-landing.mp4', async (t) => {
      await t.ir('/', { listo: '#presentacion', extra: 300 });
      await t.page.waitForSelector('[data-escena].en-3d', { timeout: 15000 }).catch(() => log('  aviso: la escena 3D no cargó (¿sin WebGL?)'));
      await t.pausa(1200);
      await t.mover({ x: 1240, y: 880 }, { ms: 0 });
      await t.ocultarCursor();
      await t.empezar();
      await t.pausa(9500); // el objeto recorre varias formas
      await t.ocultarCursor(false);
      await t.mover({ x: 1500, y: 620 }, { ms: 600 });
      for (const [sec, ms] of [['#problema', 1900], ['#como', 1700], ['#giros', 1900], ['#hazlo-tuyo', 2400], ['#donde', 2400]]) {
        t.marca(sec);
        await t.deslizar(sec, 1100);
        await t.pausa(ms);
      }
      await t.mover('#donde a[href^="/descargas"]').catch(() => {});
      await t.pausa(1200);
    }, { conSesion: false });
  },

  // 11 · Descargas: Windows, Linux, ARM / Raspberry Pi, Android y PWA («Córrelo donde quieras»).
  async '11'() {
    await grabar('11 · Descargas', '11-descargas.mp4', async (t) => {
      await t.ir('/descargas', { listo: '.plataforma', extra: 900 });
      await t.mover({ x: 1300, y: 300 }, { ms: 0 });
      await t.empezar();
      await t.pausa(1400);
      const tarjetas = await t.page.$$('.plataforma');
      for (const el of tarjetas.slice(0, 3)) { await t.mover(el, { dy: -10 }); await t.pausa(1000); }
      await t.deslizar('#android', 1300);
      await t.pausa(900);
      await t.mover('#android h2').catch(() => {});
      await t.pausa(900);
      await t.mover('#dispositivos h2').catch(() => {});
      await t.pausa(1800);
    }, { conSesion: false });
  },

  // 06t · Motor de estilo REAL: presets en /estilo, barra de estado, ficha neofetch, Ctrl+K y arrastrar una ficha.
  // Las marcas «⏱» que imprime son los anclajes de TOMAS.temas en remotion/src/tomas.ts.
  async '06t'() {
    await grabar('06t · Estilo', '06t-temas.mp4', async (t) => {
      const marca = t.marca;
      await t.ir('/o/hospital-valle-alto/estilo', { listo: '.estilo-preset', extra: 900 });
      await t.mover({ x: 1000, y: 620 }, { ms: 0 });
      await t.empezar();
      await t.pausa(900);
      for (const [id, ms] of [['diva-digital', 1700], ['fosforo', 1500], ['gran-travesia', 1700], ['riso', 1400], ['papel', 1400], ['diva-digital', 700]]) {
        await t.clic(`.estilo-preset[data-preset="${id}"]`, { despues: 0, ms: 420, antes: 90 });
        marca(id);
        await t.pausa(ms);
      }
      await t.clic('#estilo-navegador', { despues: 500 });
      marca('tablero');
      await t.ir('/o/hospital-valle-alto', { listo: '#kpis', extra: 300 });
      await t.pausa(1500);
      await t.mover('.rice-mosaico [data-ficha="neofetch"]').catch(() => {});
      await t.pausa(1500);
      await t.mover('.rice-barra .rb-tema').catch(() => {});
      await t.pausa(900);
      marca('paleta-travesia');
      await paleta(t, 'gran');
      marca('travesia');
      await t.pausa(2100);
      marca('paleta-fosforo');
      await paleta(t, 'fósforo');
      marca('fosforo-tablero');
      await t.pausa(1700);
      marca('acomodar');
      await paleta(t, 'acomodar', { despues: 900 });
      const caja = async (id) => (await (await t.page.$(`.rice-mosaico [data-ficha="${id}"]`)).boundingBox());
      const a = await caja('neofetch'), b = await caja('bitacora');
      await t.arrastrar({ x: a.x + a.width / 2, y: a.y + 40 }, { x: b.x + b.width * .35, y: b.y + 60 }, 1100);
      marca('soltada');
      await t.pausa(1500);
      const k = await caja('kpi-3');
      await t.arrastrar({ x: k.x + k.width / 2, y: k.y + k.height / 2 }, { x: k.x + k.width / 2 - k.width * 2.1, y: k.y + k.height / 2 }, 900);
      await t.pausa(1600);
    }, { preparar: async (t) => { await sembrarPagosHospital(t); await espera(400); } });
  },

  // 01 · Gancho: negro → logo; las escamas se reacomodan en hospital, escuela y restaurante.
  async '01'() {
    await grabar('01 · Gancho', '01-gancho.mp4', async (t) => {
      await t.ir('/entrar', { extra: 400 });
      await t.ocultarCursor();
      await t.page.evaluate(() => { const n = document.createElement('div'); n.style.cssText = 'position:fixed;inset:0;background:#04050A;z-index:2147483646'; document.body.appendChild(n); });
      await t.empezar();
      await t.pausa(700);
      await t.ir('/entrar?nuevo=1', { listo: '.entrada' });
      await t.pausa(3000);
      for (const org of ['hospital-valle-alto', 'colegio-aurora', 'la-frontera-cocina']) {
        await t.page.evaluate(() => window.Transformacion.metamorfosis({ modo: 'cubre', dur: 750, origen: { x: .27, y: .3 } }));
        await t.ir(`/o/${org}?nuevo=1`, { listo: '#kpis' });
        await t.pausa(org === 'la-frontera-cocina' ? 2600 : 2100);
      }
    });
  },

  // 02 · El problema: colegiaturas vencidas y recargos; comisión de tarjeta; mesas ocupadas.
  async '02'() {
    await grabar('02 · El problema', '02-problema.mp4', async (t) => {
      await t.ir('/o/colegio-aurora/cargos', { listo: '#cg-tabla', extra: 600 });
      await t.mover('#cg-tabla tbody tr:nth-child(1) .chip', { ms: 0 }).catch(() => {});
      await t.empezar();
      await t.pausa(900);
      await t.mover('#cg-tabla tbody tr:nth-child(3) td:nth-last-child(3)');
      await t.pausa(500);
      await t.mover('#cg-tabla tbody tr:nth-child(5) td:nth-last-child(3)');
      await t.pausa(400);
      await t.clic('form[action*="/cargos/recargos"] button', { despues: 200 });
      await t.page.waitForFunction(() => /Recargo de 10/.test(document.body.innerText), { timeout: 10000 }).catch(() => {});
      await t.pausa(1900);
      // Comparador de costos: lo que se lleva la terminal de tarjeta.
      t.marca('hospital');
      await t.ir('/o/hospital-valle-alto/conectores/h/costos', { listo: 'input[name=monto]', extra: 300 });
      await t.pausa(500);
      await t.teclear('input[name=monto]', '850', { limpiar: true });
      await t.clic('form[data-api=costos] button');
      await t.pausa(600);
      await t.mover('#cx-costos tbody tr:nth-child(2) td.num');
      await t.pausa(2300);
      // Restaurante con las mesas llenas.
      t.marca('restaurante');
      await t.ir('/o/la-frontera-cocina/mesas', { listo: '.mesa[data-id]', extra: 200 });
      await t.pausa(900);
      await t.mover('.mesa[data-id]:nth-of-type(4) .mesa-tablero').catch(() => {});
      await t.pausa(2400);
    }, { preparar: prepararRestaurante });
  },

  // 03 · Crea tu Mistique: asistente para un negocio de servicios a domicilio, recomendación y revelación.
  async '03'() {
    await grabar('03 · Crea tu Mistique', '03-crear.mp4', async (t) => {
      await t.ir('/crear', { listo: '.asis-portada', extra: 800 });
      await t.empezar();
      await t.pausa(900);
      await t.clic('.asis-portada .btn-grande', { despues: 600 });
      t.marca('ini');
      await t.teclear('.asis-texto input', 'Climas y Plomería Cumbres', { ritmo: .6 });
      await t.clic('.asis-texto button', { despues: 700 });
      // Tras un «Sí» la viñeta se queda ~0.8 s (estallido «¡ZAS!»): esperamos a que cambie la pregunta.
      let previa = '';
      const opcion = async (texto, despues = 220) => {
        await t.page.waitForFunction((tx, prev) => {
          const p = [...document.querySelectorAll('.asis-pantalla:not(.sale)')].pop();
          if (!p || p.querySelector('.asis-estallido') || (p.querySelector('h1')?.textContent || '') === prev) return false;
          return [...p.querySelectorAll('.asis-op strong')].some((s) => s.textContent.trim() === tx);
        }, { timeout: 8000 }, texto, previa);
        previa = await t.page.evaluate(() => [...document.querySelectorAll('.asis-pantalla:not(.sale)')].pop()?.querySelector('h1')?.textContent || '');
        const el = await t.page.evaluateHandle((tx) => [...document.querySelectorAll('.asis-pantalla:not(.sale) .asis-op')].find((b) => b.querySelector('strong')?.textContent.trim() === tx), texto);
        await espera(60);
        await t.clic(el.asElement(), { despues, ms: 400, antes: 80 });
      };
      await opcion('Servicios / Comercio', 750);
      for (const r of ['Sí', 'No', 'Sí', 'No', 'No', 'Sí', 'Sí']) await opcion(r); // reservas, mensualidades, domicilio, mesas, insumos, nómina, directorio
      await opcion('Ambos');
      await opcion('2 a 10 personas');
      await opcion('Sí', 300); // rieles (conectores)
      await t.page.waitForSelector('.asis-plugin', { timeout: 15000 });
      t.marca('plugins');
      await t.pausa(1400);
      await t.mover('.asis-plugin:nth-of-type(2)');
      await t.pausa(900);
      await t.desplazar(420, 1100);
      await t.mover('.asis-plugin:nth-of-type(5)');
      await t.pausa(900);
      await t.desplazar(9999, 1000);
      await t.pausa(400);
      t.marca('crear');
      await t.clic('.asis-acceso button[type=submit]', { despues: 200 });
      await t.page.waitForSelector('#revelacion', { timeout: 15000 });
      await t.mover({ x: W - 120, y: H - 90 }, { ms: 700 });
      await t.page.waitForFunction(() => document.getElementById('revelacion')?.dataset.fase === '3', { timeout: 20000 });
      t.marca('listo');
      await t.pausa(1600);
      await t.mover('#rev-clave', { dx: 170, dy: 34 }).catch(() => {});
      await t.pausa(2200);
    }, { conSesion: false });
  },

  // 04 · Hospital: tablero → agenda → nueva cita mañana 10:00 → queda apartada, por pagar.
  async '04'() {
    await grabar('04 · Hospital', '04-hospital.mp4', async (t) => {
      await t.ir('/o/hospital-valle-alto', { listo: '#kpis' });
      await t.mover({ x: 700, y: 560 }, { ms: 0 });
      await t.empezar();
      await t.pausa(1800);
      await t.clic('nav.nav a[href$="/agenda"]', { despues: 200 });
      await t.page.waitForSelector('[data-nueva]');
      await t.pausa(1000);
      await t.clic('[data-nueva]', { despues: 500 });
      t.marca('modal');
      await t.elegir('#ag-nueva-form select[name=cliente_id]', 'Valentina Castro Peña');
      await t.elegir('#ag-nueva-form select[name=servicio_id]', 'Consulta de pediatría');
      await t.elegir('#ag-nueva-form select[name=personal_id]', 'Dra. Mariana Ríos');
      await t.valor('#ag-nueva-form input[name=fecha]', MANANA);
      await t.valor('#ag-nueva-form input[name=hora]', '10:00');
      await t.teclear('#ag-nueva-form input[name=sala]', 'Consultorio 2', { ritmo: .8 });
      await t.mover('#ag-resumen');
      await t.pausa(900);
      await t.clic('#ag-nueva-form .ag-pie .btn-acento', { despues: 200 });
      await t.page.waitForFunction((d) => location.search.includes(d), { timeout: 10000 }, MANANA);
      await t.page.waitForSelector('#agenda-vivo [data-cita]');
      t.marca('apartada');
      await t.pausa(1300);
      const id = await t.page.evaluate(() => [...document.querySelectorAll('#agenda-vivo [data-cita]')].find((b) => b.textContent.includes('Valentina'))?.dataset.cita);
      estado.citaHospital = id;
      await t.clic(`#agenda-vivo [data-cita="${id}"]`, { despues: 400 });
      await t.mover(`#cita-${id} [data-cobrar]`);
      await t.pausa(2400);
    });
  },

  // 05 · El pago, Mistique a pantalla completa: cita → cobro con QR → webhook firmado → «¡Pagado!» → comprobante → cita confirmada → bitácora.
  // 05 sigue con la cita de Valentina de la escena 04; 05s deja el QR más tiempo en espera (para montar encima un celular real).
  // 05b es la variante vieja con la maqueta del celular (telefono.html); ya no entra al video ni al orden por omisión.
  async '05'() { await escenaPago({ archivo: '05-pago.mp4', variante: 'qr', hora: '10:00', cliente: 'Valentina Castro Peña', personal: 'Dra. Mariana Ríos', servicio: 'Consulta de pediatría', reusar: true, sinTelefono: true, esperaQr: 3600 }); },
  async '05b'() { await escenaPago({ archivo: '05b-pago-celular.mp4', variante: 'pn', hora: '12:00', cliente: 'Regina Fuentes Lara', personal: 'Dr. Esteban Lozano', servicio: 'Consulta de cardiología' }); },
  async '05s'() { await escenaPago({ archivo: '05-pago-sin-telefono.mp4', variante: 'qr', hora: '13:00', cliente: 'Diego Martínez León', personal: 'Dra. Paula Ibarra', servicio: 'Consulta de medicina general', sinTelefono: true }); },

  // 06 · Escuela y restaurante.
  async '06'() {
    await grabar('06 · Escuela y restaurante', '06-escuela-restaurante.mp4', async (t) => {
      await t.ir('/', { listo: 'a.org-tarjeta', extra: 900 });
      await t.mover({ x: 900, y: 420 }, { ms: 0 });
      await t.empezar();
      await t.pausa(500);
      await t.clic('a.org-tarjeta[href="/o/colegio-aurora"]', { despues: 100 });
      await t.page.waitForSelector('#kpis');
      await t.pausa(1000);
      await t.clic('nav.nav a[href$="/cargos"]', { despues: 200 });
      await t.page.waitForSelector('#cg-tabla');
      await t.pausa(900);
      for (const n of [1, 3, 5, 6]) await t.clic(`#cg-tabla tbody tr:nth-child(${n}) .cg-sel`, { despues: 160 });
      await t.pausa(400);
      await t.clic('#cg-masivo-abrir', { despues: 500 });
      // Cada notificación va al celular registrado de su cliente (ya no hay «celular de prueba»).
      await t.mover('#cg-m-lista li:nth-child(2)').catch(() => {});
      await t.pausa(1300);
      await t.clic('#cg-m-enviar', { despues: 200 });
      await t.page.waitForFunction(() => document.getElementById('cg-m-enviar')?.classList.contains('oculto'), { timeout: 15000 });
      await t.pausa(900);
      await t.page.keyboard.press('Escape');
      await t.pausa(400);
      await t.page.evaluate(() => document.body.classList.add('silencio')); // sólo los avisos de pago
      for (const c of pey.cobros.filter((x) => x.tipo === 'pn' && x.metadata?.org === 'colegio-aurora' && !x.pagado)) {
        c.pagado = true;
        await pagarCobro(c.metadata.mistique_cobro);
        await t.pausa(420);
      }
      // La tabla se vuelve a pintar con cada pago: se espera a que se asiente antes de señalar la fila.
      await t.pausa(500);
      await t.page.waitForSelector('#cg-tabla tbody tr:nth-child(3) td:nth-last-child(3)', { timeout: 8000 }).catch(() => {});
      await t.mover('#cg-tabla tbody tr:nth-child(3) td:nth-last-child(3)').catch(() => {});
      await t.pausa(1400);

      // Restaurante: mesa → comanda → cuenta con QR → pago → mesa liberada → inventario.
      await t.page.evaluate(() => window.Transformacion.metamorfosis({ modo: 'cubre', dur: 650, origen: { x: .5, y: .45 } }));
      t.marca('fin-escuela');
      await t.ir('/o/la-frontera-cocina/mesas?nuevo=1', { listo: '.mesa[data-id]' });
      t.marca('restaurante');
      await t.pausa(1000);
      // Mesa libre: el plano abre un diálogo «¿Quién atiende?»; al elegir mesero se abre la comanda.
      await t.clic('.mesa[data-id]:nth-of-type(3) .mesa-tablero', { despues: 200 });
      await t.page.waitForSelector('#dlg-abrir[open] .meseros button, .platillo');
      await t.pausa(700);
      if (await t.page.$('#dlg-abrir[open] .meseros button')) {
        await t.clic('#dlg-abrir[open] .meseros button', { despues: 200 });
        await t.page.waitForSelector('.platillo');
      }
      await t.page.evaluate(() => { window.open = (u) => { if (u) window.__abierta = u; return null; }; });
      await t.pausa(500);
      for (const p of ['tacos al pastor', 'guacamole', 'horchata', 'horchata']) {
        await t.clic(`.platillo[data-nombre*="${p}"]`, { despues: 220 });
      }
      await t.pausa(500);
      await t.clic('#ticket [data-prop="10"]', { despues: 400 }).catch(() => {});
      await t.clic('#ticket [data-cobrar="qr"]', { despues: 300 });
      await t.page.waitForFunction(() => window.__abierta, { timeout: 15000 });
      const pantalla = await t.page.evaluate(() => window.__abierta);
      await t.pausa(500);
      await t.ir(pantalla, { listo: '#kiosco' });
      await t.mover({ x: 1500, y: 860 }, { ms: 500 });
      await t.pausa(1400);
      const idCobro = await t.page.$eval('#kiosco', (k) => k.dataset.id);
      const pg = await pagarCobro(idCobro);
      if (process.env.VIDEO_TRAZA) log(`    kiosco ${idCobro} → webhook ${JSON.stringify(pg)} · pey: ${JSON.stringify(pey.cobros.find((x) => x.metadata?.mistique_cobro === idCobro))}`);
      await t.page.waitForSelector('#kiosco.es-pagado', { timeout: 15000 });
      await t.pausa(2000);
      await t.ir('/o/la-frontera-cocina/mesas', { listo: '.mesa[data-id]' });
      await t.pausa(400);
      await t.mover('.mesa[data-id]:nth-of-type(3) .mesa-tablero');
      await t.pausa(1000);
      await t.clic('nav.nav a[href$="/inventario"]', { despues: 200 });
      await t.page.waitForSelector('main table, main .tabla', { timeout: 10000 }).catch(() => {});
      await t.pausa(900);
      await t.mover('main table tbody tr:nth-child(1), main .tabla tbody tr:nth-child(1)').catch(() => {});
      await t.pausa(600);
      await t.mover('main table tbody tr:nth-child(4), main .tabla tbody tr:nth-child(4)').catch(() => {});
      await t.pausa(1800);
    }, { preparar: async (t) => { await registrarCelulares(t, 'colegio-aurora'); await prepararRestaurante(t); } });
  },

  // 07 · A domicilio: mapa, filtro, ruta del día, cobro CoDi en la puerta, el pin brinca al pagarse.
  async '07'() {
    await grabar('07 · A domicilio', '07-domicilio.mp4', async (t) => {
      await t.ir('/o/servicios-tecnicos-norte/mapa', { listo: '#mp-mapa .leaflet-marker-icon', extra: 3500 });
      await t.mover({ x: 900, y: 640 }, { ms: 0 });
      await t.empezar();
      await t.pausa(1500);
      await t.elegir('#mp-f-tecnico', 'Jorge');
      await t.pausa(1300);
      t.marca('ruta');
      await t.clic('[data-tab="ruta"]', { despues: 400 });
      await t.elegir('#mp-r-tecnico', 'Jorge');
      await t.clic('[data-acc="trazar"]', { despues: 300 });
      await t.page.waitForSelector('#mp-ruta-res li', { timeout: 10000 });
      await t.pausa(2600);
      const id = await t.page.evaluate(() => {
        const d = JSON.parse(document.getElementById('mp-datos').textContent);
        return d.solicitudes.find((s) => s.estado === 'atendida' && !s.pagada && s.monto_c > 0 && /Jorge/.test(s.personal || ''))?.id
          ?? d.solicitudes.find((s) => s.estado === 'atendida' && !s.pagada && s.monto_c > 0)?.id;
      });
      t.marca('puerta');
      await t.clic('[data-tab="lista"]', { despues: 300 });
      await t.clic(`#mp-lista [data-ir="${id}"]`, { despues: 1400 });
      await t.clic(`.leaflet-popup [data-acc="cobrar"][data-id="${id}"]`, { despues: 500 });
      await t.clic('#mp-cobro-form input[value=pn] + b', { despues: 300 });
      await t.teclear('#mp-cobro-form input[name=telefono]', '81 0000 0001', { ritmo: .7 });
      await t.clic('#mp-cobro-ok', { despues: 300 });
      await t.page.waitForFunction(() => !document.getElementById('mp-cobro').open, { timeout: 10000 });
      await t.mover({ x: 760, y: 700 }, { ms: 700 });
      await t.pausa(1800);
      const c = [...pey.cobros].reverse().find((x) => x.tipo === 'pn' && x.metadata?.org === 'servicios-tecnicos-norte');
      t.marca('pagado');
      await pagarCobro(c.metadata.mistique_cobro);
      await t.pausa(3800);
    });
  },

  // 08 · Más allá de CoDi: catálogo de conectores, validador de CLABE, borrador REP 2.0, comparador.
  async '08'() {
    await grabar('08 · Conectores', '08-conectores.mp4', async (t) => {
      await t.ir('/o/servicios-tecnicos-norte/conectores', { listo: '#cx-buscar', extra: 600 });
      await t.mover({ x: 1100, y: 520 }, { ms: 0 });
      await t.empezar();
      await t.pausa(1200);
      await t.desplazar(560, 1300);
      await t.pausa(500);
      await t.desplazar(0, 900);
      await t.teclear('#cx-buscar', 'SPEI', { ritmo: 1.2 });
      await t.pausa(1300);
      await t.teclear('#cx-buscar', '', { limpiar: true });
      await t.clic('button.chip[data-cat="Facturación SAT"]', { despues: 1400 }).catch(() => {});
      t.marca('clabe');
      await t.clic('a[href$="/conectores/h/clabe"]', { despues: 200 });
      await t.page.waitForSelector('input[name=clabe]');
      await t.pausa(600);
      await t.teclear('input[name=clabe]', '072580012345678905', { limpiar: true, ritmo: .6 });
      await t.clic('form[data-api=clabe] button', { despues: 500 });
      await t.mover('#cx-clabe');
      await t.pausa(2000);
      t.marca('rep');
      await t.ir('/o/servicios-tecnicos-norte/conectores/h/rep', { listo: 'main' });
      await t.pausa(700);
      await t.mover('a[download]').catch(() => {});
      await t.pausa(1800);
      await t.ir('/o/servicios-tecnicos-norte/conectores/h/costos', { listo: 'input[name=monto]' });
      await t.teclear('input[name=monto]', '1200', { limpiar: true });
      await t.clic('form[data-api=costos] button', { despues: 500 });
      await t.mover('#cx-costos tbody tr:nth-child(1)');
      await t.pausa(2400);
    }, {
      preparar: async (t) => {
        // El borrador REP necesita al menos un pago CoDi en este negocio.
        const r = await post(t, '/o/servicios-tecnicos-norte/cobros', { canal: 'qr', monto_c: 95000, concepto: 'Mantenimiento de minisplit', origen_tipo: 'caja' });
        if (r.ok) { await pagarCobro(r.id); await espera(600); }
      },
    });
  },

  // 09 · Impacto: tablero con pagos del día, ahorro contra tarjeta y barras de 7 días.
  async '09'() {
    let pendiente;
    await grabar('09 · Impacto', '09-impacto.mp4', async (t) => {
      await t.ir('/o/hospital-valle-alto', { listo: '#kpis' });
      await t.mover({ x: 820, y: 600 }, { ms: 0 });
      await t.empezar();
      await t.page.reload({ waitUntil: 'domcontentloaded' });
      await t.page.waitForSelector('#kpis');
      await t.pausa(3300);
      await t.mover('#kpis .kpi:nth-child(3)');
      await t.pausa(1600);
      await pagarCobro(pendiente);
      await t.pausa(1400);
      await t.mover('#bitacora li:first-child');
      await t.pausa(1600);
      await t.mover('#semana');
      await t.pausa(3800);
    }, {
      preparar: async (t) => {
        const cobro = await sembrarPagosHospital(t);
        pendiente = await cobro();
        await espera(500);
      },
    });
  },

  // 10 · Cierre.
  async '10'() {
    await grabar('10 · Cierre', '10-cierre.mp4', async (t) => {
      await t.page.goto(`file:///${path.join(RAIZ, 'cierre.html').replace(/\\/g, '/')}`, { waitUntil: 'domcontentloaded' });
      await t.ocultarCursor();
      await t.page.evaluate(() => { document.body.style.visibility = 'hidden'; });
      await t.empezar();
      await t.pausa(300);
      await t.page.reload({ waitUntil: 'domcontentloaded' });
      await t.pausa(11800);
    }, { conSesion: false });
  },
};

// Variante 05b: notificación al celular. La agenda se queda en pantalla y el bloque se pone verde solo.
async function pagoPorNotificacion(t, { app, citaId, agenda, antes }) {
  const inicio = Date.now();
  while (pey.cobros.length === antes && Date.now() - inicio < 10000) await espera(100);
  const c = pey.cobros[pey.cobros.length - 1];
  const cobroId = c?.metadata?.mistique_cobro;
  if (!cobroId) throw new Error('No se creó el cobro por notificación');
  await t.pausa(1600); // el aviso «Notificación CoDi enviada» de la agenda
  const tel = await (await t.page.$('#tel')).contentFrame();
  await tel.evaluate((m, k) => window.Telefono.configurar({ monto: m, concepto: k }), Number(c.monto ?? 0), c.concepto || 'Consulta');
  await t.mover({ x: 1610, y: 990 }, { ms: 800 });
  await t.ocultarCursor(true);
  await tel.evaluate(() => window.Telefono.ir('aviso'));
  await t.pausa(2100);
  await tel.evaluate(() => window.Telefono.tocar('aviso'));
  await tel.evaluate(() => window.Telefono.ir('detalle'));
  await t.pausa(2300);
  await tel.evaluate(() => window.Telefono.tocar('autorizar'));
  await tel.evaluate(() => window.Telefono.ir('autorizando'));
  await t.pausa(1900);
  await tel.evaluate(() => window.Telefono.ir('enviado'));
  await t.pausa(250);
  await pagarCobro(cobroId);
  await app.waitForSelector(`#agenda-vivo [data-cita="${citaId}"][data-estado=confirmada]`, { timeout: 15000 }).catch(() => {});
  await t.ocultarCursor(false);
  await t.mover(`#agenda-vivo [data-cita="${citaId}"]`, { frame: app, ms: 700 });
  await t.pausa(2600);
  await t.ir('/o/hospital-valle-alto', { listo: '#bitacora' });
  await t.mover('#bitacora li:nth-child(1)');
  await t.pausa(900);
  await t.mover('#bitacora li:nth-child(2)');
  await t.pausa(2200);
}

// Escena 05 (y sus variantes): cita → cobro CoDi → celular autoriza → webhook firmado → reacción en vivo.
async function escenaPago({ archivo, variante, hora, cliente, personal, servicio, reusar = false, sinTelefono = false, esperaQr = 6500 }) {
  let citaId = reusar ? estado.citaHospital : null;
  await grabar(`05 · Pago (${archivo})`, archivo, async (t) => {
    const agenda = `/o/hospital-valle-alto/agenda?dia=${MANANA}`;
    let app = t.page.mainFrame();
    if (sinTelefono) {
      await t.ir(agenda, { listo: `[data-cita="${citaId}"]`, extra: 500 });
    } else {
      const q = new URLSearchParams({ app: agenda, variante, comercio: 'Hospital Valle Alto', concepto: servicio });
      await t.ir(`/__video/escena05.html?${q}`, { listo: '#app' });
      await t.page.waitForFunction(() => document.getElementById('tel').contentWindow?.Telefono && document.getElementById('app').contentDocument?.querySelector('[data-cita]'), { timeout: 20000 });
      app = t.page.frames().find((f) => f.url().includes('/agenda'));
      await espera(600);
    }
    await t.mover({ x: 640, y: 620 }, { ms: 0 });
    await t.empezar();
    await t.pausa(900);
    // Abrir la cita y pedir el cobro.
    await t.clic(`#agenda-vivo [data-cita="${citaId}"]`, { frame: app, despues: 450 });
    await t.clic(`#cita-${citaId} [data-cobrar]:not([data-nuevo])`, { frame: app, despues: 500 });
    await t.mover('#ag-cobro-form input[value=pn] + b', { frame: app });
    await t.pausa(650);
    if (variante === 'pn') {
      await t.clic('#ag-cobro-form input[value=pn] + b', { frame: app, despues: 300 });
      await t.teclear('#ag-cobro-form input[name=telefono]', '55 0000 0001', { frame: app, ritmo: .7 });
    } else {
      await t.clic('#ag-cobro-form input[value=qr] + b', { frame: app, despues: 300 });
    }
    const antes = pey.cobros.length;
    await t.clic('#ag-cobro-ok', { frame: app, despues: 200 });
    if (variante === 'pn') return pagoPorNotificacion(t, { app, citaId, agenda, antes });
    // La página del cobro (dentro del iframe o a pantalla completa).
    await t.page.waitForFunction((s) => {
      const f = document.getElementById('app');
      const d = f ? f.contentDocument : document;
      return d && d.location.pathname.includes('/cobros/') && d.querySelector('#cobro');
    }, { timeout: 15000 }, sinTelefono);
    app = sinTelefono ? t.page.mainFrame() : t.page.frames().find((f) => f.url().includes('/cobros/'));
    const cobroId = await app.$eval('#cobro', (c) => c.dataset.id);
    t.marca('qr');
    const enPey = pey.cobros.find((x) => x.metadata?.mistique_cobro === cobroId);
    await t.pausa(1300);
    const tel = sinTelefono ? null : await (await t.page.$('#tel')).contentFrame();
    if (sinTelefono) {
      await t.mover({ x: 1180, y: 900 }, { ms: 700 });
      await t.pausa(esperaQr); // QR en espera (aquí cabe la toma real de un celular)
    } else if (variante === 'qr') {
      const svg = await app.$eval('#forma svg', (s) => s.outerHTML);
      await tel.evaluate((s, m, c) => window.Telefono.configurar({ qr: s, monto: m, concepto: c }), svg, Number(enPey?.monto ?? 0), enPey?.concepto || 'Consulta');
      await t.mover({ x: 1610, y: 990 }, { ms: 800 });
      await t.ocultarCursor(true);
      await tel.evaluate(() => window.Telefono.tocar('acceso-codi'));
      await tel.evaluate(() => window.Telefono.ir('camara'));
      await t.pausa(2000);
      await tel.evaluate(() => window.Telefono.ir('detectado'));
      await t.pausa(800);
      await tel.evaluate(() => window.Telefono.ir('detalle'));
      await t.pausa(2300);
    } else {
      await t.mover({ x: 1610, y: 990 }, { ms: 800 });
      await t.ocultarCursor(true);
      await t.pausa(500);
      await tel.evaluate(() => window.Telefono.ir('aviso'));
      await t.pausa(2100);
      await tel.evaluate(() => window.Telefono.tocar('aviso'));
      await tel.evaluate(() => window.Telefono.ir('detalle'));
      await t.pausa(2300);
    }
    if (tel) {
      await tel.evaluate(() => window.Telefono.tocar('autorizar'));
      await tel.evaluate(() => window.Telefono.ir('autorizando'));
      await t.pausa(1900);
      await tel.evaluate(() => window.Telefono.ir('enviado'));
      await t.pausa(250);
    }
    // pey avisa con el webhook firmado → Mistique marca pagado, emite comprobante y confirma la cita.
    t.marca('webhook');
    await pagarCobro(cobroId);
    await app.waitForSelector('#cobro.es-pagado', { timeout: 15000 });
    t.marca('pagado');
    await t.pausa(1200);
    await app.waitForFunction(() => /emitido/.test(document.getElementById('folio')?.textContent || ''), { timeout: 8000 }).catch(() => {});
    t.marca('comprobante');
    await t.ocultarCursor(false);
    if (!sinTelefono) await t.mover({ x: 520, y: 620 }, { ms: 700 });
    else await t.mover('#folio', { dy: 26 });
    await t.pausa(2600);
    // Corte: la cita ya está confirmada y la bitácora muestra el webhook.
    await t.ir(agenda, { listo: `[data-cita="${citaId}"]` });
    t.marca('cita-confirmada');
    await t.pausa(500);
    await t.clic(`#agenda-vivo [data-cita="${citaId}"]`, { despues: 300 });
    await t.pausa(1900);
    await t.ir('/o/hospital-valle-alto', { listo: '#bitacora' });
    t.marca('bitacora');
    await t.mover('#bitacora li:nth-child(1)');
    await t.pausa(900);
    await t.mover('#bitacora li:nth-child(2)');
    await t.pausa(2200);
  }, {
    interceptar: !sinTelefono,
    preparar: async (t) => {
      if (!citaId) {
        const r = await crearCita(t, { cliente, servicio, personal, fecha: MANANA, hora, sala: 'Consultorio 2' });
        if (!r.ok) throw new Error(`No pude crear la cita: ${r.error}`);
        citaId = String(r.id);
      }
    },
  });
}

// ─── Principal ───
const ORDEN = ['00', '01', '02', '03', '04', '05', '05s', '06', '06t', '07', '08', '09', '10', '11'];
const lista = pedidas.length ? pedidas : ORDEN;
for (const e of lista) if (!ESCENAS[e]) { console.error(`Escena desconocida: ${e}. Opciones: ${Object.keys(ESCENAS).sort().join(' ')}`); process.exit(2); }

let perfil;
try {
  fs.mkdirSync(SALIDA, { recursive: true });
  fs.mkdirSync(TMP, { recursive: true });
  chrome = buscarChrome();
  log('Chrome:', chrome);
  pey = await iniciarPeyLocal(PEY_PUERTO);
  secreto = await levantarInstancia();
  log('Instancia local lista en', BASE);
  perfil = fs.mkdtempSync(path.join(os.tmpdir(), 'mistique-video-perfil-'));
  navegador = await puppeteer.launch({
    executablePath: chrome, headless: true, userDataDir: perfil, defaultViewport: { width: W, height: H, deviceScaleFactor: 1 },
    args: [`--window-size=${W},${H}`, '--hide-scrollbars', '--lang=es-MX', '--force-color-profile=srgb', '--disable-features=Translate,MediaRouter,BackForwardCache',
      '--autoplay-policy=no-user-gesture-required', '--no-first-run', '--no-default-browser-check'],
    env: { ...process.env, TZ: 'America/Mexico_City' },
  });
  for (const e of lista) await ESCENAS[e]();
  log('Listo. Clips en', SALIDA);
} catch (e) {
  console.error(e);
  process.exitCode = 1;
} finally {
  await navegador?.close().catch(() => {});
  if (perfil) fs.rmSync(perfil, { recursive: true, force: true });
  await pey?.cerrar();
  if (!opc.has('--mantener') && !opc.has('--reusar')) docker(['rm', '-f', CONTENEDOR], { silencio: true });
}
