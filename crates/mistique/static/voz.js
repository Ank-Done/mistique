// Estudio de voz de Mistique (sólo el dueño).
// Graba WAV PCM 48 kHz mono 16 bits SIN procesar (sin cancelación de eco, supresión de ruido ni
// ganancia automática): es lo que necesitan XTTS-v2 / F5-TTS para clonar bien la voz.
// Atajos: Espacio = grabar/detener · → siguiente · ← anterior · P = escuchar · Supr = borrar · Esc = cancelar.
(() => {
  const $ = (s) => document.querySelector(s);
  const datos = JSON.parse($('#voz-datos').textContent);
  const csrf = (window.Mistique && Mistique.csrf) || document.querySelector('meta[name="csrf"]')?.content || '';
  const FR = 48000;
  const TOPE_SEG = { espontanea: 120, fonetica: 60, guion: 40, emocion: 40 };
  const frases = datos.frases;
  const sesiones = datos.sesiones;
  const muestras = new Map(datos.muestras.map((m) => [m.frase_id, m]));
  const locales = new Map(); // frase_id → URL de la última toma grabada en esta visita

  const ui = {
    activar: $('#voz-activar'), dispositivo: $('#voz-dispositivo'), clip: $('#voz-clip'),
    nivel: $('#voz-nivel'), pico: $('#voz-pico'), db: $('#voz-db'), info: $('#voz-info'),
    prompter: $('#voz-prompter'), tipo: $('#voz-tipo'), num: $('#voz-num'), tiempo: $('#voz-tiempo'),
    texto: $('#voz-texto'), indicacion: $('#voz-indicacion'), cuenta: $('#voz-cuenta'),
    anterior: $('#voz-anterior'), grabar: $('#voz-grabar'), escuchar: $('#voz-escuchar'),
    borrar: $('#voz-borrar'), siguiente: $('#voz-siguiente'), avanzar: $('#voz-avanzar'),
    estado: $('#voz-estado'), lista: $('#voz-lista'),
    total: $('#voz-total'), limpio: $('#voz-limpio'), cuentaFrases: $('#voz-cuenta-frases'),
    barra: $('#voz-barra'), medidor: $('#voz-medidor'), meta: $('#voz-meta'),
  };

  // ---------------------------------------------------------------- estado
  let idx = Math.max(0, frases.findIndex((f) => !muestras.has(f.id)));
  let ctx = null, nodo = null, fuente = null, flujo = null, mudo = null;
  let fase = 'libre'; // libre | cuenta | grabando | guardando
  let trozos = [], cuadros = 0, recortesToma = 0, picoToma = 0;
  let nivelRms = 0, nivelPico = 0, picoRetenido = 0, picoRetenidoT = 0, ultimoClip = 0;
  let inicioT = 0, temporizador = null, cuentaT = null;
  const reproductor = new Audio();
  reproductor.addEventListener('ended', () => { ui.escuchar.textContent = '▶ Escuchar'; ui.escuchar.append(' ', kbd('P')); });

  const kbd = (t) => { const k = document.createElement('kbd'); k.textContent = t; return k; };
  const fmt = (s) => { const m = Math.floor(s / 60); const r = s - m * 60; return `${m}:${r.toFixed(1).padStart(4, '0')}`; };
  const fmtMin = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
  const aDb = (v) => (v <= 1e-6 ? -120 : 20 * Math.log10(v));
  const estado = (texto, tipo = '') => { ui.estado.textContent = texto; ui.estado.className = `voz-estado ${tipo}`; };
  const nombreSesion = (id) => sesiones.find((s) => s.id === id)?.titulo.replace(/^\d+\s*·\s*/, '') || id;

  // ---------------------------------------------------------------- lista y progreso
  function pintarLista() {
    ui.lista.replaceChildren();
    sesiones.forEach((s) => {
      const delGrupo = frases.map((f, i) => [f, i]).filter(([f]) => f.tipo === s.id);
      const h = document.createElement('h3');
      const hechas = delGrupo.filter(([f]) => muestras.has(f.id)).length;
      h.append(s.titulo, Object.assign(document.createElement('span'), { textContent: `${hechas}/${delGrupo.length}` }));
      ui.lista.append(h);
      const ol = document.createElement('ol');
      delGrupo.forEach(([f, i]) => {
        const m = muestras.get(f.id);
        const li = document.createElement('li');
        const b = document.createElement('button');
        b.type = 'button';
        b.className = `voz-item${i === idx ? ' actual' : ''}${m ? ' grabada' : ''}`;
        b.title = f.texto;
        const n = Object.assign(document.createElement('span'), { className: 'n', textContent: (m ? '✓' : '') + f.id });
        const t = Object.assign(document.createElement('span'), { className: 't', textContent: f.texto });
        const d = Object.assign(document.createElement('span'), { className: 'mono tenue' });
        if (m) {
          d.textContent = `${(m.duracion_ms / 1000).toFixed(1)} s`;
          if (m.recortes > 0) { d.textContent = '⚠ ' + d.textContent; d.title = 'Saturada: conviene regrabar'; d.style.color = 'var(--mal)'; }
        }
        b.append(n, t, d);
        b.addEventListener('click', () => { if (fase === 'libre') { idx = i; mostrar(); } });
        li.append(b);
        ol.append(li);
      });
      ui.lista.append(ol);
    });
    ui.lista.querySelector('.voz-item.actual')?.scrollIntoView({ block: 'nearest' });
  }

  function pintarProgreso() {
    let total = 0, limpio = 0;
    muestras.forEach((m) => { total += m.duracion_ms / 1000; if (m.recortes === 0) limpio += m.duracion_ms / 1000; });
    const obj = datos.objetivo_s, min = datos.minimo_clon_s;
    ui.total.textContent = fmtMin(total);
    ui.limpio.textContent = fmtMin(limpio);
    ui.cuentaFrases.textContent = muestras.size;
    ui.barra.style.width = `${Math.min(100, (total / obj) * 100)}%`;
    ui.medidor.setAttribute('aria-valuenow', Math.round(total));
    if (limpio < min) ui.meta.textContent = `Faltan ${Math.ceil(min - limpio)} s de audio limpio para poder clonar tu voz.`;
    else if (total < obj) ui.meta.textContent = `✓ Ya alcanza para clonar. Sigue hasta ${obj / 60} min (sobre todo las espontáneas) para el análisis de estilo.`;
    else ui.meta.textContent = '✓ ¡Meta cumplida! Ya puedes correr tools/voz/run.sh (ver README).';
  }

  function mostrar() {
    const f = frases[idx];
    const m = muestras.get(f.id);
    ui.tipo.textContent = nombreSesion(f.tipo);
    ui.num.textContent = `Frase ${idx + 1} de ${frases.length} · ${f.id} · ~${f.seg} s`;
    ui.texto.textContent = f.texto;
    ui.texto.classList.toggle('largo', f.texto.length > 220);
    ui.indicacion.textContent = f.indicacion;
    ui.tiempo.textContent = m ? fmt(m.duracion_ms / 1000) : fmt(0);
    ui.tiempo.classList.remove('listo');
    ui.escuchar.disabled = !m;
    ui.borrar.disabled = !m;
    ui.anterior.disabled = idx === 0;
    ui.siguiente.disabled = idx === frases.length - 1;
    if (m) {
      const calidad = m.recortes > 0 ? `⚠ saturó ${m.recortes} veces: conviene regrabar` : m.pico_dbfs < -24 ? '⚠ quedó bajita' : '✓ nivel bien';
      estado(`Grabada: ${(m.duracion_ms / 1000).toFixed(1)} s · pico ${m.pico_dbfs.toFixed(1)} dBFS · ${calidad}`, m.recortes > 0 ? 'mal' : 'ok');
    } else {
      estado(f.tipo === 'espontanea' ? 'Sin grabar. Habla libre de 30 a 60 segundos.' : 'Sin grabar.');
    }
    reproductor.pause();
    pintarLista();
  }

  // ---------------------------------------------------------------- micrófono
  async function activar(deviceId) {
    if (!navigator.mediaDevices?.getUserMedia) {
      estado('Este navegador no permite grabar. Usa Chrome, Edge o Firefox recientes (y https o localhost).', 'mal');
      return false;
    }
    try {
      flujo?.getTracks().forEach((t) => t.stop());
      flujo = await navigator.mediaDevices.getUserMedia({
        audio: {
          deviceId: deviceId ? { exact: deviceId } : undefined,
          echoCancellation: false, noiseSuppression: false, autoGainControl: false,
          channelCount: { ideal: 1 }, sampleRate: { ideal: FR }, sampleSize: { ideal: 16 },
        },
      });
    } catch (e) {
      estado(`No se pudo abrir el micrófono: ${e.message || e.name}. Revisa el permiso del navegador.`, 'mal');
      return false;
    }
    await montarGrafo();
    await listarDispositivos();
    const p = flujo.getAudioTracks()[0]?.getSettings?.() || {};
    const avisos = [];
    if (p.echoCancellation) avisos.push('el navegador dejó la cancelación de eco encendida');
    if (p.noiseSuppression) avisos.push('el navegador dejó la supresión de ruido encendida');
    if (p.autoGainControl) avisos.push('el navegador dejó la ganancia automática encendida');
    const fr = ctx.sampleRate;
    ui.info.textContent = `Micrófono: ${p.sampleRate || fr} Hz → WAV 48 kHz · mono · 16 bits` +
      (fr !== FR ? ` (se convierte de ${fr} Hz al guardar)` : '') + (avisos.length ? ` · ⚠ ${avisos.join(', ')}` : ' · sin procesamiento ✓');
    ui.activar.textContent = '🎤 Micrófono activo';
    ui.activar.classList.remove('btn-acento');
    ui.dispositivo.disabled = false;
    requestAnimationFrame(medidor);
    return true;
  }

  // Contexto de audio + nodo que copia las muestras (AudioWorklet o, de respaldo, ScriptProcessor).
  async function crearContexto(fr) {
    try { ctx = fr ? new AudioContext({ sampleRate: fr, latencyHint: 'interactive' }) : new AudioContext(); } catch { ctx = new AudioContext(); }
    mudo = ctx.createGain();
    mudo.gain.value = 0; // el nodo debe llegar al destino para procesar, pero sin sonar (evita retroalimentación)
    mudo.connect(ctx.destination);
    nodo = null;
    if (ctx.audioWorklet) {
      try {
        await ctx.audioWorklet.addModule('/static/voz-grabadora.js');
        nodo = new AudioWorkletNode(ctx, 'grabadora-mistique', { numberOfInputs: 1, numberOfOutputs: 1, channelCount: 1, channelCountMode: 'explicit' });
        nodo.port.onmessage = (e) => recibir(e.data);
      } catch { nodo = null; }
    }
    if (!nodo) {
      nodo = ctx.createScriptProcessor(4096, 1, 1);
      nodo.onaudioprocess = (e) => recibir(new Float32Array(e.inputBuffer.getChannelData(0)));
    }
    nodo.connect(mudo);
  }

  async function montarGrafo() {
    if (!ctx) await crearContexto(FR);
    await ctx.resume();
    fuente?.disconnect();
    try {
      fuente = ctx.createMediaStreamSource(flujo);
    } catch {
      // Firefox no conecta un micrófono a un contexto con otra frecuencia: se graba a la nativa
      // y se convierte a 48 kHz al guardar.
      await ctx.close();
      await crearContexto(null);
      await ctx.resume();
      fuente = ctx.createMediaStreamSource(flujo);
    }
    fuente.connect(nodo);
  }

  async function listarDispositivos() {
    const actual = flujo?.getAudioTracks()[0]?.getSettings?.().deviceId;
    const lista = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'audioinput');
    ui.dispositivo.replaceChildren(...lista.map((d, i) => {
      const o = document.createElement('option');
      o.value = d.deviceId;
      o.textContent = d.label || `Micrófono ${i + 1}`;
      o.selected = d.deviceId === actual;
      return o;
    }));
  }

  function recibir(buf) {
    let p = 0, s = 0, clip = 0;
    for (let i = 0; i < buf.length; i++) {
      const x = Math.abs(buf[i]);
      if (x > p) p = x;
      s += x * x;
      if (x >= 0.999) clip++;
    }
    nivelRms = Math.sqrt(s / buf.length);
    nivelPico = Math.max(nivelPico * 0.85, p);
    if (clip) ultimoClip = performance.now();
    if (fase === 'grabando') {
      trozos.push(buf);
      cuadros += buf.length;
      recortesToma += clip;
      if (p > picoToma) picoToma = p;
    }
  }

  function medidor() {
    const ahora = performance.now();
    const db = aDb(nivelPico);
    const pct = Math.max(0, Math.min(100, ((db + 60) / 60) * 100));
    ui.nivel.style.width = `${pct}%`;
    ui.nivel.style.setProperty('--ancho', `${pct > 0 ? (100 / pct) * 100 : 100}%`);
    if (pct >= picoRetenido || ahora - picoRetenidoT > 1500) { picoRetenido = pct; picoRetenidoT = ahora; }
    ui.pico.style.left = `calc(${picoRetenido}% - 2px)`;
    ui.db.textContent = `${db <= -119 ? '−∞' : db.toFixed(1)} dBFS (RMS ${aDb(nivelRms).toFixed(0)})`;
    ui.clip.classList.toggle('activo', ahora - ultimoClip < 1500);
    nivelPico *= 0.92;
    requestAnimationFrame(medidor);
  }

  // ---------------------------------------------------------------- grabación
  async function alternar() {
    if (fase === 'cuenta') return cancelar();
    if (fase === 'grabando') return detener();
    if (fase !== 'libre') return;
    if (!flujo && !(await activar())) return;
    reproductor.pause();
    fase = 'cuenta';
    ui.grabar.textContent = '✕ Cancelar';
    let n = 3;
    ui.cuenta.textContent = n;
    ui.cuenta.classList.remove('oculto');
    cuentaT = setInterval(() => {
      n -= 1;
      if (n > 0) { ui.cuenta.textContent = n; return; }
      clearInterval(cuentaT);
      ui.cuenta.classList.add('oculto');
      empezar();
    }, 750);
  }

  function empezar() {
    trozos = []; cuadros = 0; recortesToma = 0; picoToma = 0;
    fase = 'grabando';
    inicioT = performance.now();
    ui.prompter.classList.add('grabando');
    ui.grabar.classList.add('grabando');
    ui.grabar.textContent = '■ Detener ';
    ui.grabar.append(kbd('Espacio'));
    const f = frases[idx];
    const tope = TOPE_SEG[f.tipo] || 60;
    estado(f.tipo === 'espontanea' ? 'Grabando… habla con naturalidad. Después de 30 s ya cuenta; detén cuando cierres la idea.' : 'Grabando…', 'aviso');
    temporizador = setInterval(() => {
      const s = (performance.now() - inicioT) / 1000;
      ui.tiempo.textContent = fmt(s);
      ui.tiempo.classList.toggle('listo', f.tipo === 'espontanea' ? s >= 30 : s >= 1);
      if (s >= tope) detener();
    }, 100);
  }

  function limpiarUi() {
    clearInterval(temporizador);
    clearInterval(cuentaT);
    ui.cuenta.classList.add('oculto');
    ui.prompter.classList.remove('grabando');
    ui.grabar.classList.remove('grabando');
    ui.grabar.textContent = '● Grabar ';
    ui.grabar.append(kbd('Espacio'));
  }

  function cancelar() {
    const grabando = fase === 'grabando';
    fase = 'libre';
    trozos = [];
    limpiarUi();
    estado(grabando ? 'Toma descartada.' : 'Cancelado.');
    mostrar();
  }

  async function detener() {
    if (fase !== 'grabando') return;
    fase = 'guardando';
    limpiarUi();
    const f = frases[idx];
    const pcm = unir(trozos, cuadros);
    trozos = [];
    if (pcm.length < ctx.sampleRate * 0.6) {
      fase = 'libre';
      estado('La toma fue demasiado corta; no se guardó.', 'aviso');
      return;
    }
    estado('Guardando…');
    const datos48 = ctx.sampleRate === FR ? pcm : await remuestrear(pcm, ctx.sampleRate, FR);
    const wav = codificarWav(datos48, FR);
    const url = URL.createObjectURL(wav);
    if (locales.has(f.id)) URL.revokeObjectURL(locales.get(f.id));
    locales.set(f.id, url);
    const recortes = recortesToma, pico = aDb(picoToma);
    try {
      const r = await fetch(`/voz/muestras?frase=${encodeURIComponent(f.id)}`, {
        method: 'POST',
        headers: { 'Content-Type': 'audio/wav', 'X-CSRF': csrf },
        body: wav,
      });
      let j;
      try { j = await r.json(); } catch { j = { ok: false, error: `Error ${r.status}` }; }
      if (!j.ok) throw new Error(j.error || `Error ${r.status}`);
      muestras.set(f.id, j.muestra);
      fase = 'libre';
      pintarProgreso();
      const seg = (j.muestra.duracion_ms / 1000).toFixed(1);
      if (recortes > 0) estado(`⚠ Guardada (${seg} s) pero se saturó ${recortes} veces. Baja el volumen del micrófono o aléjate y vuelve a grabar (Espacio).`, 'mal');
      else if (pico < -24) estado(`⚠ Guardada (${seg} s) pero quedó bajita (pico ${pico.toFixed(1)} dB). Acércate o sube el volumen del micrófono.`, 'aviso');
      else if (f.tipo === 'espontanea' && j.muestra.duracion_ms < 25000) estado(`Guardada (${seg} s). Para el análisis de estilo conviene que las espontáneas duren 30 s o más.`, 'aviso');
      else estado(`✓ Guardada: ${seg} s · pico ${pico.toFixed(1)} dBFS.${(j.avisos || []).map((a) => ' ' + a).join('')}`, 'ok');
      ui.escuchar.disabled = false;
      ui.borrar.disabled = false;
      pintarLista();
      if (ui.avanzar.checked && recortes === 0 && idx < frases.length - 1) setTimeout(() => { if (fase === 'libre') { idx += 1; mostrar(); } }, 900);
    } catch (e) {
      fase = 'libre';
      estado(`No se guardó: ${e.message}. La toma sigue disponible en «Escuchar» hasta que salgas de la página.`, 'mal');
      ui.escuchar.disabled = false;
    }
  }

  function unir(partes, total) {
    const out = new Float32Array(total);
    let o = 0;
    for (const p of partes) { out.set(p, o); o += p.length; }
    return out;
  }

  async function remuestrear(pcm, de, a) {
    const n = Math.round((pcm.length * a) / de);
    const off = new OfflineAudioContext(1, n, a);
    const b = off.createBuffer(1, pcm.length, de);
    b.copyToChannel(pcm, 0);
    const s = off.createBufferSource();
    s.buffer = b;
    s.connect(off.destination);
    s.start();
    return (await off.startRendering()).getChannelData(0);
  }

  function codificarWav(pcm, fr) {
    const bytes = pcm.length * 2;
    const v = new DataView(new ArrayBuffer(44 + bytes));
    const txt = (o, s) => { for (let i = 0; i < s.length; i++) v.setUint8(o + i, s.charCodeAt(i)); };
    txt(0, 'RIFF'); v.setUint32(4, 36 + bytes, true); txt(8, 'WAVE');
    txt(12, 'fmt '); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
    v.setUint32(24, fr, true); v.setUint32(28, fr * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true);
    txt(36, 'data'); v.setUint32(40, bytes, true);
    for (let i = 0, o = 44; i < pcm.length; i++, o += 2) {
      const x = Math.max(-1, Math.min(1, pcm[i]));
      v.setInt16(o, x < 0 ? Math.round(x * 32768) : Math.round(x * 32767), true);
    }
    return new Blob([v], { type: 'audio/wav' });
  }

  // ---------------------------------------------------------------- reproducir / borrar / navegar
  function escuchar() {
    if (fase !== 'libre') return;
    const f = frases[idx];
    const m = muestras.get(f.id);
    const src = locales.get(f.id) || (m ? `/voz/muestras/${m.id}.wav` : null);
    if (!src) return;
    if (!reproductor.paused) { reproductor.pause(); ui.escuchar.textContent = '▶ Escuchar '; ui.escuchar.append(kbd('P')); return; }
    if (!reproductor.src.endsWith(src)) reproductor.src = src;
    reproductor.currentTime = 0;
    reproductor.play().catch((e) => estado(`No se pudo reproducir: ${e.message}`, 'mal'));
    ui.escuchar.textContent = '❚❚ Pausa '; ui.escuchar.append(kbd('P'));
  }

  async function borrar() {
    if (fase !== 'libre') return;
    const f = frases[idx];
    const m = muestras.get(f.id);
    if (!m || !confirm(`¿Borrar la toma de ${f.id}?`)) return;
    const r = await fetch(`/voz/muestras/${m.id}/borrar`, { method: 'POST', headers: { 'X-CSRF': csrf } });
    let j;
    try { j = await r.json(); } catch { j = { ok: false, error: `Error ${r.status}` }; }
    if (!j.ok) { estado(`No se borró: ${j.error}`, 'mal'); return; }
    muestras.delete(f.id);
    if (locales.has(f.id)) { URL.revokeObjectURL(locales.get(f.id)); locales.delete(f.id); }
    pintarProgreso();
    mostrar();
    estado('Toma borrada.');
  }

  function mover(d) {
    if (fase !== 'libre') return;
    const n = idx + d;
    if (n < 0 || n >= frases.length) return;
    idx = n;
    mostrar();
  }

  // ---------------------------------------------------------------- eventos
  const clic = (el, fn) => el.addEventListener('click', (e) => { e.currentTarget.blur(); fn(); });
  clic(ui.activar, () => activar(ui.dispositivo.value || undefined));
  clic(ui.grabar, alternar);
  clic(ui.escuchar, escuchar);
  clic(ui.borrar, borrar);
  clic(ui.anterior, () => mover(-1));
  clic(ui.siguiente, () => mover(1));
  ui.dispositivo.addEventListener('change', () => { if (fase === 'libre') activar(ui.dispositivo.value); });

  document.addEventListener('keydown', (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'SELECT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return;
    if (e.code === 'Space') { e.preventDefault(); if (!e.repeat) alternar(); }
    else if (e.key === 'ArrowRight') { e.preventDefault(); mover(1); }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); mover(-1); }
    else if (e.key === 'p' || e.key === 'P') escuchar();
    else if (e.key === 'Delete') borrar();
    else if (e.key === 'Escape' && (fase === 'cuenta' || fase === 'grabando')) cancelar();
  });
  // Evita que Espacio "haga clic" en el botón enfocado además del atajo.
  document.addEventListener('keyup', (e) => { if (e.code === 'Space' && e.target?.tagName === 'BUTTON') e.preventDefault(); });
  window.addEventListener('beforeunload', (e) => { if (fase === 'grabando' || fase === 'guardando') { e.preventDefault(); e.returnValue = ''; } });

  pintarProgreso();
  mostrar();
})();
