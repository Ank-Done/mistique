// Línea de tiempo del video: la ÚNICA fuente de tiempos.
// La importan Remotion (escenas), scripts/preparar.mjs (que la escribe en public/linea.json)
// y, a través de ese JSON, audio/componer.py (narración, música y efectos de sonido).
//
// Entrada: tiempos.json + narracion.srt de tools/voz/salida. Si cambia la narración, todo se
// re-acomoda: cada escena dura lo que dura su voz (+ un respiro), y los «momentos» clave
// (p. ej. «notificación», «webhook», «confirma») se anclan a la palabra dentro del subtítulo.
// Si una palabra ya no aparece en el guion nuevo, se usa la fracción de respaldo.
//
// JavaScript puro, sin dependencias (Node y el bundler de Remotion lo leen igual).

export const FPS = 30;
export const MAX_TOTAL_S = 177.0; // tope del video: 2:57

// Segundos antes de que empiece la voz (lead) y aire extra después (extra), por escena.
// Si el total se pasa de MAX_TOTAL_S, leads y extras se escalan hacia abajo.
const PLAN = {
  '01': {lead: 1.4, extra: 0.6},
  '02': {lead: 0.0, extra: 0.4},
  '03': {lead: 0.2, extra: 1.6},
  '04': {lead: 0.0, extra: 0.6},
  '05': {lead: 0.5, extra: 2.6},
  '06': {lead: 11.5, extra: 1.4}, // lead largo: montaje REAL del motor de estilo antes de «Con un clic…»
  '07': {lead: 0.0, extra: 0.8},
  '08': {lead: 0.0, extra: 1.4},
  '09': {lead: 5.2, extra: 0.6}, // lead: «Córrelo donde quieras» (presentación → /descargas)
  '10': {lead: 0.3, extra: 3.2},
};

// Momentos de cada escena: [nombre, palabra(s) a buscar, fracción de respaldo (0..1 de la voz)].
// Para la escena 05 los nombres los usa el flujo 3D de CoDi.
export const MOMENTOS = {
  '01': [['pregunta', '¿cuánto', 0.0], ['vender', 'vender', 0.2], ['tarjeta', 'tarjeta', 0.55], ['numero', 'dos y cuatro', 0.75]],
  '02': [['hospital', 'hospital', 0.02], ['escuela', 'escuela', 0.3], ['restaurante', 'restaurante', 0.55], ['mano', 'concilia', 0.82]],
  '03': [['hicimos', 'hicimos', 0.0], ['codi', 'banco de méxico', 0.22], ['forma', 'cambia de forma', 0.35], ['preguntas', 'preguntas', 0.45], ['plugins', 'plugins', 0.8], ['porque', 'por qué', 0.95]],
  '04': [['hospital', 'hospital', 0.05], ['agendo', 'agendo', 0.45], ['falta', 'falta', 0.88]],
  // 05: grabación real (QR → escaneo → mismo folio → rechazo) → gráfico «venció sin pago» → recreación etiquetada (webhook → cita).
  '05': [['bueno', 'bueno', 0.0], ['real', 'esto es real', 0.04], ['pide', 'pide', 0.1], ['qr', 'qr', 0.2],
         ['escaneo', 'escaneo', 0.25], ['ahi', 'ahí están', 0.31], ['monto', 'el monto', 0.36], ['folio', 'folio', 0.4],
         ['nadie', 'nadie', 0.38], ['rechazo', 'lo rechazo', 0.48], ['nada', 'no da nada', 0.52], ['vence', 'vence', 0.57],
         ['denuevo', 'volver', 0.6], ['paga', 'cliente', 0.65], ['webhook', 'webhook', 0.7],
         ['recrea', 'recreamos', 0.74], ['firma', 'verifica', 0.8], ['registra', 'registra', 0.86],
         ['comprobante', 'comprobante', 0.91], ['confirma', 'confirma', 0.96]],
  '06': [['clic', 'clic', 0.03], ['escuela', 'escuela', 0.18], ['comision', 'comisión', 0.45], ['restaurante', 'restaurante', 0.55], ['inventario', 'inventario', 0.75], ['mesa', 'mesa', 0.9]],
  '07': [['casa', 'casa', 0.08], ['mapa', 'mapa', 0.3], ['ruta', 'ruta', 0.5], ['puerta', 'puerta', 0.62], ['cobras', 'cobras', 0.8], ['actualiza', 'actualiza', 0.92]],
  '08': [['clabe', 'clabe', 0.25], ['referencias', 'referencias', 0.38], ['cep', 'banxico', 0.52], ['sat', 'sat', 0.68], ['fuente', 'fuente', 0.9]],
  '09': [['peso', 'peso', 0.05], ['tiempo', 'tiempo real', 0.35], ['menos', 'menos', 0.62], ['cero', 'cero', 0.85]],
  '10': [['marca', 'mistique', 0.0], ['formas', 'muchas formas', 0.22], ['manera', 'una sola manera', 0.45], ['codi', 'cobra con codi', 0.7], ['pey', 'cobra con pey', 0.88]],
};

const quitarAcentos = (s) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();

/** Lee un .srt y devuelve [{ini, fin, texto}] (segundos). */
export function leerSrt(texto) {
  const bloques = texto.replace(/\r/g, '').split(/\n\s*\n/);
  const t = (s) => {
    const m = s.trim().match(/(\d+):(\d+):(\d+)[,.](\d+)/);
    return +m[1] * 3600 + +m[2] * 60 + +m[3] + +m[4] / 1000;
  };
  const out = [];
  for (const b of bloques) {
    const lineas = b.split('\n').filter((l) => l.trim() !== '');
    const i = lineas.findIndex((l) => l.includes('-->'));
    if (i < 0) continue;
    const [a, z] = lineas[i].split('-->');
    out.push({ini: t(a), fin: t(z), texto: lineas.slice(i + 1).join(' ').trim()});
  }
  return out;
}

/** Parte un texto en frases cortas para subtítulos (≤ maxCar caracteres, corta en puntuación si puede). */
function trozos(texto, maxCar = 44) {
  const palabras = texto.split(/\s+/).filter(Boolean);
  const out = [];
  let actual = [];
  const largo = (ws) => ws.join(' ').length;
  for (let i = 0; i < palabras.length; i++) {
    const w = palabras[i];
    if (actual.length && largo([...actual, w]) > maxCar) {
      // retrocede al último signo de puntuación si deja un trozo razonable
      let corte = -1;
      for (let j = actual.length - 1; j >= 2; j--) if (/[,.:;?!]$/.test(actual[j - 1])) { corte = j; break; }
      if (corte > 0 && corte < actual.length) {
        out.push(actual.slice(0, corte));
        actual = actual.slice(corte);
      } else {
        out.push(actual);
        actual = [];
      }
    }
    actual.push(w);
    if (/[.?!]$/.test(w) && largo(actual) > 14) { out.push(actual); actual = []; }
  }
  if (actual.length) out.push(actual);
  return out;
}

/** Construye la línea de tiempo. `tiempos` = tiempos.json, `cues` = leerSrt(narracion.srt). */
export function construirLinea(tiempos, cues) {
  const esc = tiempos.escenas;
  const n = esc.length;
  const narrTotal = (tiempos.duracion_s ?? esc[n - 1].fin_s);
  // Voz + huecos naturales (de inicio a inicio), la última escena hasta su fin.
  const base = esc.map((e, i) => (i + 1 < n ? esc[i + 1].inicio_s - e.inicio_s : e.fin_s - e.inicio_s));
  const sumaBase = base.reduce((a, b) => a + b, 0);
  const sumaPlan = esc.reduce((a, e) => a + (PLAN[e.escena]?.lead ?? 0) + (PLAN[e.escena]?.extra ?? 0.5), 0);
  const disponible = MAX_TOTAL_S - sumaBase;
  const k = Math.max(0, Math.min(1, disponible / sumaPlan));

  let t = 0;
  const escenas = [];
  const narracion = [];
  for (let i = 0; i < n; i++) {
    const e = esc[i];
    const p = PLAN[e.escena] ?? {lead: 0, extra: 0.5};
    const lead = (p.lead ?? 0) * k;
    const extra = (p.extra ?? 0.5) * k;
    const dur = base[i] + lead + extra;
    const ini = round(t);
    const fin = round(t + dur);
    const narrIni = round(t + lead);
    escenas.push({
      id: e.escena, titulo: e.titulo, ini, fin, dur: round(fin - ini),
      narrIni, narrFin: round(narrIni + (e.fin_s - e.inicio_s)),
      origIni: e.inicio_s, origFin: e.fin_s,
    });
    // Trozo de narracion.wav: un poco de colchón sin pisar a la escena vecina.
    const srcIni = Math.max(i ? esc[i - 1].fin_s : 0, e.inicio_s - 0.05);
    const srcFin = Math.min(i + 1 < n ? esc[i + 1].inicio_s - 0.02 : narrTotal, e.fin_s + 0.25);
    narracion.push({escena: e.escena, src_ini: round(srcIni), src_fin: round(srcFin), dst: round(narrIni - (e.inicio_s - srcIni))});
    t += dur;
  }
  const total = round(t);

  // Convierte un tiempo de la narración original al tiempo del video.
  const escenaDe = (s) => {
    let j = 0;
    for (let i = 0; i < n; i++) if (s >= esc[i].inicio_s - 0.3) j = i;
    return j;
  };
  const mapear = (s) => {
    const j = escenaDe(s);
    return round(escenas[j].narrIni + (s - esc[j].inicio_s));
  };

  // Subtítulos: cada cue se parte en frases cortas; tiempos proporcionales a los caracteres.
  const subtitulos = [];
  for (const c of cues) {
    const ini = mapear(c.ini);
    const fin = mapear(c.ini) + (c.fin - c.ini);
    const ts = trozos(c.texto);
    const pesos = ts.map((ws) => ws.join(' ').length + 6);
    const tot = pesos.reduce((a, b) => a + b, 0);
    let acc = ini;
    ts.forEach((ws, idx) => {
      const d = ((fin - ini) * pesos[idx]) / tot;
      const pw = ws.map((w) => w.length + 2);
      const tw = pw.reduce((a, b) => a + b, 0);
      let a2 = acc;
      const palabras = ws.map((w, wi) => {
        const dd = (d * pw[wi]) / tw;
        const r = {w, ini: round(a2), fin: round(a2 + dd)};
        a2 += dd;
        return r;
      });
      subtitulos.push({ini: round(acc), fin: round(acc + d), texto: ws.join(' '), palabras});
      acc += d;
    });
  }

  // Momentos anclados a palabras.
  const momentos = {};
  for (const e of escenas) {
    const defs = MOMENTOS[e.id] ?? [];
    const cuesEsc = cues.filter((c) => c.ini >= e.origIni - 0.3 && c.ini < e.origFin);
    const m = {};
    let ultimo = e.narrIni;
    for (const [nombre, palabra, frac] of defs) {
      let tt = null;
      const aguja = quitarAcentos(palabra);
      for (const c of cuesEsc) {
        const txt = quitarAcentos(c.texto);
        const idx = txt.indexOf(aguja);
        if (idx >= 0) {
          const s = c.ini + (c.fin - c.ini) * (idx / Math.max(1, txt.length));
          const cand = mapear(s);
          if (cand >= ultimo - 0.05) { tt = cand; break; }
        }
      }
      if (tt == null) tt = round(e.narrIni + frac * (e.narrFin - e.narrIni));
      tt = Math.max(tt, ultimo);
      m[nombre] = round(tt);
      ultimo = tt;
    }
    momentos[e.id] = m;
  }

  const E = Object.fromEntries(escenas.map((e) => [e.id, e]));
  const M = momentos;
  // Momento del «drop» musical: el cambio de forma de la escena 06.
  const drop = round(E['06'].ini + 0.25);

  // Efectos de sonido (tipo, tiempo, ganancia en dB). Los sintetiza audio/componer.py.
  const sfx = [];
  const fx = (tipo, tt, g = 0, extra = {}) => sfx.push({tipo, t: round(tt), g, ...extra});
  for (const e of escenas.slice(1)) if (e.id !== '06') fx('whoosh', e.ini - 0.25, -4);
  fx('impacto', E['01'].ini + 0.15, -2);
  fx('blip', M['01'].pregunta, -10);
  fx('pixel', M['01'].tarjeta, -8);
  fx('impacto', M['01'].numero, -1);
  fx('shatter', E['01'].fin - 0.55, -3);
  fx('blip', M['02'].hospital, -9); fx('blip', M['02'].escuela, -9); fx('blip', M['02'].restaurante, -9);
  fx('papel', M['02'].mano, -8);
  fx('riser', E['03'].ini - 1.2, -6, {dur: 1.2});
  fx('impacto', E['03'].ini, -3);
  fx('pixel', M['03'].forma, -7);
  fx('chime', M['03'].plugins, -10);
  fx('pixel', E['04'].ini + 0.2, -8);
  fx('click', M['04'].agendo, -8);
  // Escena 05: grabación real (QR, escaneo, folio, rechazo) → recreación (webhook, firma, comprobante, cita)
  fx('riser', M['05'].pide - 0.1, -9, {dur: Math.max(1, M['05'].qr - M['05'].pide)});
  fx('click', M['05'].qr, -8);
  fx('ding', M['05'].escaneo + 0.7, -7);
  fx('blip', M['05'].ahi + 0.2, -9); fx('blip', M['05'].monto, -9); fx('blip', M['05'].folio, -8);
  fx('chime', M['05'].folio + 0.55, -9);
  fx('click', M['05'].nadie + 0.5, -7);
  fx('impacto', M['05'].rechazo - 0.15, -6);
  fx('whoosh', M['05'].nada + 0.3, -9);
  fx('blip', M['05'].vence, -8);
  fx('click', M['05'].denuevo + 0.1, -8);
  fx('whoosh', M['05'].paga - 0.45, -6);
  fx('envio', M['05'].webhook - 0.3, -5);
  fx('firma', M['05'].firma, -4);
  fx('papel', M['05'].comprobante, -5);
  fx('chime', M['05'].confirma, -1);
  fx('riser', drop - 2.2, -3, {dur: 2.2});
  fx('glitch', drop - 0.1, -4);
  fx('boom', drop, 0);
  fx('pixel', M['06'].escuela - 0.2, -9);
  fx('blip', M['06'].restaurante, -9);
  fx('chime', M['06'].mesa + 0.4, -10);
  fx('pixel', E['07'].ini + 0.2, -8);
  fx('ding', M['07'].puerta + 0.3, -9);
  fx('blip', M['08'].clabe, -10); fx('blip', M['08'].referencias, -10); fx('blip', M['08'].cep, -10); fx('blip', M['08'].sat, -10);
  fx('chime', M['09'].tiempo, -11);
  fx('impacto', M['09'].cero, -6);
  fx('riser', E['10'].ini - 1.0, -7, {dur: 1.0});
  fx('impacto', E['10'].ini, -2);
  fx('pixel', M['10'].formas, -8);
  fx('chime', M['10'].pey, -4);
  sfx.sort((a, b) => a.t - b.t);

  const musica = {
    bpm: 104,
    drop,
    // la sección de tensión arranca con la escena 05 y crece hasta el drop
    tension: E['05'].ini,
    calma: E['03'].ini,
    outro: E['10'].ini,
    final: round(M['10'].pey + 0.8),
    fin: total,
  };

  return {
    version: 1,
    fps: FPS,
    total_s: total,
    frames: Math.ceil(total * FPS),
    escala_extras: round(k),
    escenas,
    narracion,
    subtitulos,
    momentos,
    sfx,
    musica,
  };
}

function round(x) {
  return Math.round(x * 1000) / 1000;
}
