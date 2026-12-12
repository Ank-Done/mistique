// Mistique — "Crea tu Mistique": asistente guiado (/crear) y revelación (/crear/listo/{org}).
// Vanilla JS, sin dependencias. La recomendación la decide el servidor (POST /crear/recomendacion).
(() => {
  'use strict';
  const reducido = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const $ = (sel, raiz = document) => raiz.querySelector(sel);
  const el = (tag, attrs = {}, ...hijos) => {
    const n = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v == null || v === false) continue;
      if (k === 'class') n.className = v;
      else if (k === 'style') n.style.cssText = v;
      else if (k.startsWith('on')) n.addEventListener(k.slice(2), v);
      else n.setAttribute(k, v === true ? '' : v);
    }
    for (const h of hijos.flat()) if (h != null && h !== false) n.append(h.nodeType ? h : document.createTextNode(h));
    return n;
  };

  if ($('#asistente')) asistente();
  if ($('#revelacion')) revelar($('#revelacion'));

  // ───────────────────────── Asistente ─────────────────────────
  function asistente() {
    const datos = JSON.parse($('#asistente-datos').textContent);
    const GIROS = Object.fromEntries(datos.giros.map((g) => [g.id, g]));
    const OTRO = { id: 'otro', nombre: 'Otro giro', icono: '✧', color: '#A78BFA', lema: 'Cuéntanos qué haces y armamos tu forma a la medida.', cliente: 'cliente', clientes: 'Clientes', modulos: [] };
    const CAT = Object.fromEntries(datos.catalogo.map((p) => [p.id, p]));
    const CLAVE = 'mistique-asistente';
    const escena = $('#asis-escena');
    const atras = $('#asis-atras');

    const vacio = { nombre: '', giro: '', reservas: null, mensualidades: null, domicilio: null, mesas: null, insumos: null, nomina: null, directorio: null, cobro: '', tamano: '', rieles: null };
    let estado = { r: { ...vacio }, paso: 'portada', revision: null };
    try { const g = JSON.parse(sessionStorage.getItem(CLAVE) || 'null'); if (g && g.r) estado = { ...estado, r: { ...vacio, ...g.r }, paso: g.paso || 'portada' }; } catch { /* nada */ }
    const r = estado.r;

    const giro = () => GIROS[r.giro] || OTRO;
    const quienes = () => (giro().clientes || 'Clientes').toLowerCase();
    const titulo = (id) => (giro().modulos || []).find((m) => m.id === id)?.titulo || CAT[id]?.titulo || id;
    const por = (mapa) => mapa[r.giro] || mapa._;

    // Preguntas. `plugin` = lo que enciende un "sí"; `mostrar` = ramificación.
    const PREGUNTAS = [
      { id: 'nombre', tipo: 'texto', ojo: 'Empecemos', titulo: () => '¿Cómo se llama tu negocio?', sub: () => 'Así lo verán tus clientes en cada cobro CoDi y en sus comprobantes.' },
      { id: 'giro', tipo: 'giro', ojo: 'Tu forma de partida', titulo: () => `¿A qué se dedica ${r.nombre || 'tu negocio'}?`, sub: () => 'Elegimos el vocabulario y la forma típica; después la ajustamos a ti.' },
      { id: 'reservas', tipo: 'sino', plugin: 'agenda', ojo: 'Horarios',
        titulo: () => por({ hospital: '¿Tus pacientes agendan cita?', escuela: '¿Das clases individuales que se reservan?', gimnasio: '¿Tus socios reservan lugar en clases?', restaurante: '¿Tus comensales reservan mesa u horario?', _: `¿Tus ${quienes()} reservan horario?` }),
        sub: () => por({ hospital: 'Consultas, estudios o terapias con día y hora.', escuela: 'Regularización, idiomas, música…', gimnasio: 'Spinning, yoga, entrenamientos con cupo.', _: 'Citas, servicios o visitas con día y hora.' }) },
      { id: 'mensualidades', tipo: 'sino', plugin: 'cargos', ojo: 'Cobranza',
        titulo: () => por({ hospital: '¿Llevas cuentas de pacientes con abonos?', escuela: '¿Cobras colegiaturas o mensualidades?', gimnasio: '¿Tus socios pagan membresía?', _: '¿Cobras mensualidades o cuentas a plazos?' }),
        sub: () => por({ hospital: 'Hospitalización, tratamientos largos, planes de pago.', escuela: 'Con becas, recargos y aviso CoDi al celular de cada tutor.', gimnasio: 'Mensual, anual o por paquete; el aviso llega el día de corte.', _: 'Igualas, suscripciones o pagos en parcialidades.' }) },
      { id: 'domicilio', tipo: 'sino', plugin: 'mapa', ojo: 'En la calle',
        titulo: () => por({ hospital: '¿Haces visitas a domicilio?', escuela: '¿Das clases a domicilio?', restaurante: '¿Entregas pedidos a domicilio?', _: '¿Vas a domicilio o recibes pedidos con dirección?' }),
        sub: () => por({ hospital: 'Consultas, toma de muestras o enfermería en casa.', restaurante: 'Cada pedido con su dirección y su cobro CoDi.', _: 'Instalaciones, reparaciones, entregas, visitas.' }) },
      { id: 'mesas', tipo: 'sino', plugin: 'mesas', ojo: 'Tu local', mostrar: () => ['restaurante', 'servicios', 'otro'].includes(r.giro),
        titulo: () => '¿Atiendes en mesas?', sub: () => 'Cada mesa tendrá su propio QR CoDi y se libera sola al pagar.' },
      { id: 'insumos', tipo: 'sino', plugin: 'inventario', ojo: 'Inventario', mostrar: () => r.giro !== 'escuela',
        titulo: () => por({ restaurante: '¿Quieres que tus platillos descuenten insumos solos?', hospital: '¿Manejas farmacia o insumos que se gastan?', _: '¿Vendes productos o platillos que gastan insumos?' }),
        sub: () => por({ restaurante: 'Recetas que restan tortillas, carne, salsas… y te avisan antes de que se acaben.', _: 'Te avisamos cuando algo esté por acabarse.' }) },
      { id: 'nomina', tipo: 'sino', plugin: 'egresos', ojo: 'Lo que sale',
        titulo: () => por({ escuela: '¿Pagas a maestros o proveedores?', hospital: '¿Pagas nómina al personal o a proveedores?', _: '¿Tienes empleados a los que pagas nómina, o proveedores?' }),
        sub: () => 'Lo que entra por CoDi y lo que sale, en un solo lugar.' },
      { id: 'directorio', tipo: 'sino', plugin: 'clientes', ojo: 'Tus personas',
        titulo: () => `¿Necesitas un directorio de ${quienes()} con RFC?`, sub: () => 'Teléfono para avisos CoDi y datos fiscales listos para sus comprobantes.' },
      { id: 'cobro', tipo: 'opciones', ojo: 'Cómo cobras', titulo: () => '¿Cómo prefieres que te paguen?', sub: () => 'Destacamos el canal CoDi que más vas a usar.',
        opciones: [
          { v: 'mostrador', ico: '▣', t: 'En mostrador', d: 'QR CoDi al frente: escanean y listo.' },
          { v: 'distancia', ico: '📲', t: 'A distancia', d: 'Notificación al celular o enlace por WhatsApp.' },
          { v: 'ambos', ico: '⇆', t: 'Ambos', d: 'QR cuando están enfrente, aviso cuando no.' },
        ] },
      { id: 'tamano', tipo: 'opciones', ojo: 'Tu equipo', titulo: () => '¿Cuántas personas cobran en tu negocio?', sub: () => 'Nos ayuda a preparar tu tablero (puedes cambiarlo después).',
        opciones: [
          { v: 'solo', ico: '●', t: 'Sólo yo', d: 'Lo llevas tú, de punta a punta.' },
          { v: 'equipo', ico: '●●', t: '2 a 10 personas', d: 'Un equipo pequeño.' },
          { v: 'grande', ico: '●●●', t: 'Más de 10', d: 'Varias áreas cobrando.' },
          { v: 'sucursales', ico: '⌂', t: 'Varias sucursales', d: 'Más de un local.' },
        ] },
      { id: 'rieles', tipo: 'sino', plugin: 'conectores', ojo: 'Más allá de CoDi', titulo: () => '¿Te interesan otros rieles de pago?', sub: () => 'SPEI, referencias bancarias, CFDI… conviviendo con CoDi en el mismo tablero.' },
    ];
    const visibles = () => PREGUNTAS.filter((p) => !p.mostrar || p.mostrar());
    const guardar = () => { try { sessionStorage.setItem(CLAVE, JSON.stringify({ r, paso: estado.paso })); } catch { /* nada */ } };

    // ─── Navegación ───
    function ir(paso) {
      estado.paso = paso;
      guardar();
      const vieja = $('.asis-pantalla', escena);
      const pintar = () => { escena.replaceChildren(pantalla(paso)); enfocar(); progreso(); forma(); };
      if (vieja && !reducido) { vieja.classList.add('sale'); setTimeout(pintar, 180); } else pintar();
      atras.hidden = paso === 'portada';
    }
    function anterior() {
      const v = visibles();
      if (estado.paso === 'revision' || estado.paso === 'pensando') return ir(v[v.length - 1].id);
      const i = v.findIndex((p) => p.id === estado.paso);
      if (i <= 0) return ir('portada');
      ir(v[i - 1].id);
    }
    function siguiente() {
      const v = visibles();
      const i = v.findIndex((p) => p.id === estado.paso);
      if (i < v.length - 1) ir(v[i + 1].id); else ir('pensando');
    }
    atras.addEventListener('click', anterior);

    function progreso() {
      const v = visibles();
      const total = v.length + 1;
      let i = estado.paso === 'portada' ? 0 : estado.paso === 'pensando' || estado.paso === 'revision' ? total : v.findIndex((p) => p.id === estado.paso) + 1;
      const pct = Math.round((i / total) * 100);
      $('#asis-progreso span').style.width = pct + '%';
      $('#asis-progreso').setAttribute('aria-valuenow', pct);
      const dos = (n) => String(n).padStart(2, '0');
      const paso = $('#asis-paso');
      paso.textContent = estado.paso === 'portada' ? '' : estado.paso === 'revision' ? 'revisión' : `${dos(Math.min(i, total - 1))}/${dos(total - 1)}`;
      paso.setAttribute('aria-label', estado.paso === 'portada' ? '' : estado.paso === 'revision' ? 'Revisión' : `Pregunta ${Math.min(i, total - 1)} de ${total - 1}`);
      // El prompt de terminal va armando el comando con lo que contestas.
      const n = Object.keys(r).filter((k) => r[k] === true).length;
      $('#asis-args').textContent = `--giro=${r.giro || '?'}${n ? ` --plugins=+${n}` : ''}${estado.paso === 'revision' ? ' --revisar' : ''}`;
    }
    const reloj = $('#asis-reloj');
    const hora = () => { if (reloj) reloj.textContent = new Date().toLocaleTimeString('es-MX', { hour: '2-digit', minute: '2-digit', hour12: false }); };
    hora(); setInterval(hora, 30000);

    function acento() {
      const c = r.giro ? giro().color : '';
      if (c) document.body.style.setProperty('--acento', c);
    }

    // Vista previa: los plugins se encienden conforme contestas (la decisión final es del servidor).
    const prendidos = new Set(Object.keys(vacio).filter((k) => r[k] === true));
    function forma() {
      const caja = $('#asis-forma');
      if (estado.paso === 'portada' || estado.paso === 'revision') { caja.replaceChildren(); return; }
      const deGiro = new Set((giro().modulos || []).map((m) => m.id));
      const chips = datos.catalogo.filter((p) => !p.fijo).map((p) => {
        const preg = PREGUNTAS.find((q) => q.plugin === p.id);
        const v = preg ? r[preg.id] : null;
        let cls = v === true ? 'on' : v === null && deGiro.has(p.id) && r.giro ? 'tal-vez' : '';
        if (preg) {
          if (v === true && !prendidos.has(preg.id)) { prendidos.add(preg.id); cls += ' recien'; }
          if (v !== true) prendidos.delete(preg.id);
        }
        return el('span', { class: cls, title: CAT[p.id].descripcion }, el('i', { 'aria-hidden': 'true' }), `${p.icono} ${titulo(p.id)}`);
      });
      caja.replaceChildren(...chips);
    }

    function enfocar() {
      const f = $('.asis-pantalla input:not([type=hidden]):not([tabindex="-1"]), .asis-pantalla .elegida, .asis-pantalla .asis-op, .asis-pantalla .btn-acento', escena);
      if (f) f.focus({ preventScroll: true });
    }

    // ─── Pantallas ───
    function pantalla(paso) {
      if (paso === 'portada') return portada();
      if (paso === 'pensando') return pensando();
      if (paso === 'revision') return revision();
      const p = PREGUNTAS.find((q) => q.id === paso) || PREGUNTAS[0];
      const num = visibles().findIndex((q) => q.id === p.id) + 1;
      const enchufe = p.plugin ? el('span', { class: `asis-enchufe${r[p.id] === true ? ' on' : ''}` }, el('i', { 'aria-hidden': 'true' }), `${CAT[p.plugin]?.icono || ''} ${titulo(p.plugin)}`) : null;
      const cab = [el('span', { class: 'asis-num', 'aria-hidden': 'true' }, String(num).padStart(2, '0')),
        el('div', { class: 'asis-fila-ojo' }, el('p', { class: 'asis-eyebrow' }, `# ${p.ojo.toLowerCase()}`), enchufe),
        el('h1', {}, p.titulo()), el('p', { class: 'asis-sub' }, p.sub())];
      const cuerpo = p.tipo === 'texto' ? texto(p) : p.tipo === 'giro' ? elegirGiro() : p.tipo === 'sino' ? sino(p) : opciones(p);
      return el('section', { class: 'asis-pantalla asis-vineta' }, cab, cuerpo);
    }

    function portada() {
      const mini = [...datos.giros, OTRO].map((g, i) => el('span', { style: `--c:${g.color};--i:${i}`, title: g.nombre }, g.icono));
      return el('section', { class: 'asis-pantalla asis-portada' },
        el('div', { class: 'asis-sello', 'aria-hidden': 'true' }, marca()),
        el('p', { class: 'asis-eyebrow' }, el('b', {}, '~/mistique'), ' ', el('i', {}, '$'), ' ./crear --tu-negocio'),
        el('h1', {}, 'Un sistema de cobro que ', el('em', {}, 'toma tu forma'), '.'),
        el('p', { class: 'asis-sub' }, 'Contesta unas preguntas rápidas y armamos tu sistema a la medida: sólo los plugins que tu negocio necesita, alrededor del mismo motor de cobro CoDi sin comisión por transacción.'),
        el('div', { class: 'asis-giros-mini', 'aria-hidden': 'true' }, mini),
        el('button', { class: 'btn btn-acento btn-grande', type: 'button', onclick: () => ir(PREGUNTAS[0].id) }, r.nombre ? 'Continuar donde me quedé →' : 'Empezar →'),
        el('p', { class: 'asis-nota' }, 'Toma un minuto. ', el('a', { href: '/entrar' }, '¿Ya tienes tu Mistique? Entra aquí')),
      );
    }

    function marca() {
      const ns = 'http://www.w3.org/2000/svg';
      const s = document.createElementNS(ns, 'svg');
      s.setAttribute('viewBox', '0 0 32 32');
      const p = document.createElementNS(ns, 'path');
      p.setAttribute('d', 'M4 26 L10 6 L16 18 L22 6 L28 26');
      for (const [k, v] of Object.entries({ fill: 'none', stroke: 'currentColor', 'stroke-width': '2.6', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })) p.setAttribute(k, v);
      s.append(p);
      return s;
    }

    function texto(p) {
      const input = el('input', { name: p.id, maxlength: '80', required: true, autocomplete: 'organization', placeholder: 'Ej. Clínica Dental Sonrisa', 'aria-label': 'Nombre de tu negocio', value: r[p.id] || '' });
      const error = el('div', { class: 'alerta mal asis-error', hidden: true, role: 'alert' });
      return el('form', { class: 'asis-texto', onsubmit: (e) => {
        e.preventDefault();
        const v = input.value.trim();
        if (!v) { error.textContent = 'Escribe el nombre de tu negocio.'; error.hidden = false; input.focus(); return; }
        r[p.id] = v; siguiente();
      } }, el('label', { class: 'asis-campo' }, el('span', { 'aria-hidden': 'true' }, '>'), input), el('button', { class: 'btn btn-acento btn-grande', type: 'submit' }, 'Continuar ↵'), error);
    }

    function tarjeta({ ico, t, d, c, elegida, extra, i, n, onclick, sutil }) {
      return el('button', { type: 'button', class: `asis-op${elegida ? ' elegida' : ''}${sutil ? ' sutil' : ''}`, style: `${c ? `--c:${c};` : ''}--i:${i}`, 'aria-pressed': elegida ? 'true' : 'false', onclick },
        n != null ? el('kbd', {}, String(n)) : null, el('span', { class: 'ico', 'aria-hidden': 'true' }, ico), el('strong', {}, t), d ? el('small', {}, d) : null, extra || null);
    }

    // `enciende`: true si la respuesta prende un plugin (estallido + enchufe + chip del rack).
    function elegir(boton, fn, enciende) {
      const vineta = boton.closest('.asis-pantalla');
      vineta?.querySelectorAll('.asis-op').forEach((b) => { b.classList.remove('elegida'); b.setAttribute('aria-pressed', 'false'); });
      boton.classList.add('elegida'); boton.setAttribute('aria-pressed', 'true');
      fn(); guardar(); forma(); progreso();
      vineta?.querySelector('.asis-enchufe')?.classList.toggle('on', !!enciende);
      vineta?.querySelector('.asis-estallido')?.remove();
      if (enciende && !reducido) vineta?.append(el('span', { class: 'asis-estallido', 'aria-hidden': 'true' }, '¡ZAS!'));
      setTimeout(siguiente, reducido ? 0 : enciende ? 760 : 260);
    }

    function elegirGiro() {
      const lista = [...datos.giros, OTRO];
      return el('div', { class: 'asis-opciones' }, lista.map((g, i) => tarjeta({
        ico: g.icono, t: g.nombre, d: g.lema, c: g.color, i, n: i + 1, elegida: r.giro === g.id,
        onclick: (e) => elegir(e.currentTarget, () => {
          if (r.giro !== g.id) { r.mesas = null; r.insumos = null; }
          r.giro = g.id; acento();
        }),
      })));
    }

    function sino(p) {
      const v = r[p.id];
      const activa = el('span', { class: 'asis-activa' }, `Enciende: ${CAT[p.plugin]?.icono || ''} ${titulo(p.plugin)}`);
      return el('div', {},
        el('div', { class: 'asis-opciones dos' },
          tarjeta({ ico: '✓', t: 'Sí', d: CAT[p.plugin]?.descripcion, i: 0, n: 1, elegida: v === true, extra: activa, onclick: (e) => elegir(e.currentTarget, () => { r[p.id] = true; }, true) }),
          tarjeta({ ico: '✕', t: 'No', d: 'Por ahora no; lo puedes encender después.', i: 1, n: 2, elegida: v === false, onclick: (e) => elegir(e.currentTarget, () => { r[p.id] = false; }) }),
        ),
        el('div', { class: 'asis-opciones' },
          tarjeta({ ico: '?', t: 'No estoy seguro', d: 'Usa la forma típica de mi giro.', i: 2, n: 3, sutil: true, elegida: false, onclick: (e) => elegir(e.currentTarget, () => { r[p.id] = null; }) }),
        ),
      );
    }

    function opciones(p) {
      return el('div', { class: 'asis-opciones' }, p.opciones.map((o, i) => tarjeta({
        ico: o.ico, t: o.t, d: o.d, i, n: i + 1, elegida: r[p.id] === o.v, onclick: (e) => elegir(e.currentTarget, () => { r[p.id] = o.v; }),
      })));
    }

    function pensando() {
      const si = PREGUNTAS.filter((q) => q.plugin && r[q.id] === true).map((q) => titulo(q.plugin));
      const linea = (i, ...h) => el('p', { style: `--i:${i}` }, ...h);
      const lineas = [
        linea(0, '$ ./tomar-forma ', el('b', {}, `--giro=${r.giro || 'otro'}`)),
        linea(1, '› leyendo tus respuestas… ', el('span', { class: 'ok' }, 'ok')),
        linea(2, '› motor CoDi (pey)… ', el('span', { class: 'ok' }, 'listo')),
        ...si.slice(0, 5).map((t, i) => linea(3 + i, el('span', { class: 'ok' }, '+ '), t)),
        linea(3 + Math.min(si.length, 5), '› armando tu forma', el('span', { class: 'asis-cursor' })),
      ];
      const s = el('section', { class: 'asis-pantalla asis-pensando' },
        el('div', { class: 'asis-term', 'aria-hidden': 'true' },
          el('div', { class: 'asis-term-barra' }, el('i'), el('i'), el('i'), 'mistique — tomar-forma'),
          el('div', { class: 'asis-term-cuerpo' }, lineas)),
        el('h1', {}, 'Mistique está leyendo tus respuestas…'),
        el('p', { class: 'asis-sub' }, `Buscando la forma ideal para ${r.nombre || 'tu negocio'}.`));
      const espera = new Promise((ok) => setTimeout(ok, reducido ? 0 : 1500));
      Promise.all([pedirRecomendacion(), espera]).then(([rec]) => {
        if (estado.paso !== 'pensando') return;
        estado.revision = rec;
        ir('revision');
      }).catch((e) => {
        s.append(el('div', { class: 'alerta mal', role: 'alert' }, e.message || 'No pudimos armar tu forma.'),
          el('p', {}, el('button', { class: 'btn', type: 'button', onclick: () => ir('pensando') }, 'Reintentar')));
      });
      return s;
    }

    async function pedirRecomendacion() {
      const resp = await fetch('/crear/recomendacion', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(r) });
      const j = await resp.json().catch(() => ({}));
      if (!resp.ok || !j.ok) throw new Error(j.error || `Error ${resp.status}`);
      return j;
    }

    const sugerirUsuario = () => (r.nombre || '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase()
      .replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 24).replace(/-+$/, '');

    function revision() {
      const rec = estado.revision;
      if (!rec) { setTimeout(() => ir('pensando'), 0); return el('section', { class: 'asis-pantalla' }); }
      const elegidos = new Set(rec.elegidos);
      const nombreCanal = { qr: '▣ QR en mostrador', pn: '📲 Notificación al celular', link: '🔗 Enlace de pago' };

      const opcionales = rec.plugins.filter((p) => !p.fijo);
      const fijos = rec.plugins.filter((p) => p.fijo);
      let i = 0;
      const plugin = (p) => {
        const on = p.fijo || elegidos.has(p.id);
        const b = el('button', { type: 'button', class: `asis-plugin${p.fijo ? ' fijo' : ''}`, role: 'switch', 'aria-checked': String(on), 'aria-disabled': p.fijo ? 'true' : null, style: `--i:${i++}`, 'data-id': p.id },
          el('span', { class: 'ico', 'aria-hidden': 'true' }, p.icono),
          el('span', {}, el('strong', {}, p.titulo), ' ', p.recomendado && !p.fijo ? el('span', { class: 'asis-sugerido' }, '· sugerido') : null),
          p.fijo ? el('span', { class: 'asis-candado' }, p.fijado ? '📌 Lo pediste' : '🔒 Incluido') : el('span', { class: 'asis-sw', 'aria-hidden': 'true' }),
          el('p', {}, p.recomendado ? p.razon : `${p.descripcion}. No lo necesitas según tus respuestas, pero puedes encenderlo.`));
        if (!p.fijo) b.addEventListener('click', () => b.setAttribute('aria-checked', String(b.getAttribute('aria-checked') !== 'true')));
        return b;
      };

      const usuario = el('input', { name: 'usuario', required: true, maxlength: '24', autocomplete: 'username', autocapitalize: 'none', spellcheck: 'false', pattern: '[a-z0-9._\\-]{3,24}', value: sugerirUsuario() });
      const generar = el('input', { type: 'checkbox', name: 'generar', checked: true });
      const clave = el('input', { name: 'clave', type: 'password', minlength: '8', autocomplete: 'new-password', placeholder: 'Mínimo 8 caracteres' });
      const filaClave = el('label', { hidden: true }, 'Tu clave', clave);
      generar.addEventListener('change', () => { filaClave.hidden = generar.checked; if (!generar.checked) clave.focus(); });
      usuario.addEventListener('input', () => { const p = usuario.selectionStart; usuario.value = usuario.value.toLowerCase().replace(/\s+/g, '-'); usuario.setSelectionRange(p, p); });
      const trampa = el('div', { class: 'asis-trampa', 'aria-hidden': 'true' }, el('label', {}, 'No llenar', el('input', { name: 'sitio_web', tabindex: '-1', autocomplete: 'off' })));
      const error = el('div', { class: 'alerta mal', hidden: true, role: 'alert' });
      const crearBtn = el('button', { class: 'btn btn-acento btn-grande', type: 'submit' }, '✨ Crear mi Mistique');

      const form = el('form', { class: 'tarjeta form-pila asis-acceso', novalidate: true, onsubmit: async (e) => {
        e.preventDefault();
        error.hidden = true;
        const u = usuario.value.trim().toLowerCase();
        if (!/^[a-z0-9._-]{3,24}$/.test(u)) return falla('El usuario debe tener de 3 a 24 caracteres: minúsculas, números, punto, guion o guion bajo.', usuario);
        if (!generar.checked && clave.value.length < 8) return falla('La clave debe tener al menos 8 caracteres (o deja que la generemos por ti).', clave);
        const plugins = [...escena.querySelectorAll('.asis-plugin:not(.fijo)')].filter((b) => b.getAttribute('aria-checked') === 'true').map((b) => b.dataset.id);
        crearBtn.disabled = true; crearBtn.textContent = 'Dando forma…';
        try {
          const resp = await fetch('/crear', { method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ ...r, plugins, usuario: u, clave: generar.checked ? '' : clave.value, generar: generar.checked, sitio_web: form.querySelector('[name=sitio_web]').value }) });
          const j = await resp.json().catch(() => ({}));
          if (!resp.ok || !j.ok) {
            crearBtn.disabled = false; crearBtn.textContent = '✨ Crear mi Mistique';
            return falla(j.error || `Error ${resp.status}`, j.campo === 'clave' ? clave : j.campo === 'usuario' ? usuario : null, j.campo);
          }
          try { sessionStorage.removeItem(CLAVE); } catch { /* nada */ }
          document.body.classList.add('asis-saliendo');
          location.href = j.url;
        } catch {
          crearBtn.disabled = false; crearBtn.textContent = '✨ Crear mi Mistique';
          falla('No hubo conexión. Intenta de nuevo.');
        }
      } },
        el('h2', {}, 'Tu acceso'),
        el('p', { class: 'tenue', style: 'margin:0' }, 'Con esto entrarás a tu Mistique. Sólo tú verás tu negocio.'),
        el('label', {}, 'Usuario', usuario),
        el('label', { class: 'check' }, generar, 'Generar una clave por mí'),
        filaClave, trampa, error, crearBtn);

      function falla(msg, campo, cual) {
        error.textContent = msg; error.hidden = false;
        if (cual === 'nombre' || cual === 'giro') { setTimeout(() => ir(cual), 1400); }
        if (campo) { if (campo === clave) { generar.checked = false; filaClave.hidden = false; } campo.focus(); campo.select?.(); }
      }

      const g = rec.giro;
      return el('section', { class: 'asis-pantalla' },
        el('p', { class: 'asis-eyebrow' }, `# forma ${g.nombre.toLowerCase()}`),
        el('h1', {}, `Ésta es la forma que elegimos para ${r.nombre}`),
        el('p', { class: 'asis-sub' }, 'Cada plugin explica por qué está aquí. Enciende o apaga lo que quieras; la base viene siempre.'),
        el('div', { class: 'asis-revision' },
          el('div', { class: 'asis-plugins' },
            el('h3', { class: 'asis-grupo' }, 'Tus plugins'), opcionales.map(plugin),
            el('h3', { class: 'asis-grupo' }, 'Siempre incluidos'), fijos.map(plugin)),
          el('aside', { class: 'asis-lado' },
            el('div', { class: 'tarjeta' },
              el('small', { class: 'tenue' }, 'Tu canal CoDi estrella'),
              el('div', { class: 'asis-canales', style: 'margin-top:8px' }, rec.canales.map((c) => el('span', { class: 'chip chip-acento' }, nombreCanal[c] || c)))),
            form)),
      );
    }

    // ─── Teclado ───
    document.addEventListener('keydown', (e) => {
      if (e.altKey || e.ctrlKey || e.metaKey) return;
      const enCampo = /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName);
      if (e.key === 'Escape' && estado.paso !== 'portada') { e.preventDefault(); anterior(); return; }
      if (enCampo) return;
      const ops = [...escena.querySelectorAll('.asis-op')];
      if (/^[1-9]$/.test(e.key) && ops[+e.key - 1]) { e.preventDefault(); ops[+e.key - 1].click(); return; }
      if (['ArrowRight', 'ArrowDown', 'ArrowLeft', 'ArrowUp'].includes(e.key) && ops.length) {
        e.preventDefault();
        const i = ops.indexOf(document.activeElement);
        const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : -1;
        ops[(i + d + ops.length) % ops.length].focus();
      }
      if (e.key === 'Enter' && estado.paso !== 'portada' && estado.paso !== 'revision' && !ops.includes(document.activeElement)) {
        const p = PREGUNTAS.find((q) => q.id === estado.paso);
        if (p && p.tipo !== 'texto' && r[p.id] != null && r[p.id] !== '') { e.preventDefault(); siguiente(); }
      }
    });

    acento();
    if (estado.paso === 'pensando' || estado.paso === 'revision') estado.paso = visibles().at(-1).id;
    ir(estado.paso);
  }

  // ───────────────────────── Revelación ─────────────────────────
  function revelar(rev) {
    const piezas = [...rev.querySelectorAll('.rev-pieza')];
    const svg = $('#rev-lineas', rev);
    const razon = $('#rev-razon', rev);
    const saltar = $('#rev-saltar', rev);
    const n = piezas.length;
    const inicio = n === 2 ? 180 : -90;
    const ns = 'http://www.w3.org/2000/svg';
    piezas.forEach((p, i) => {
      const a = ((inicio + (i * 360) / Math.max(n, 1)) * Math.PI) / 180;
      const x = 50 + Math.cos(a) * 38;
      const y = 50 + Math.sin(a) * 39;
      p.style.setProperty('--x', `${x}%`);
      p.style.setProperty('--y', `${y}%`);
      const l = document.createElementNS(ns, 'line');
      for (const [k, v] of Object.entries({ x1: 50, y1: 50, x2: x, y2: y })) l.setAttribute(k, v);
      svg.append(l);
      p._linea = l;
    });

    const relojes = [];
    const en = (ms, fn) => relojes.push(setTimeout(fn, ms));
    let terminado = false;
    function final() {
      if (terminado) return;
      terminado = true;
      relojes.forEach(clearTimeout);
      piezas.forEach((p) => { p.classList.add('viva'); p.classList.remove('actual'); p._linea.classList.add('viva'); });
      rev.dataset.fase = '3';
      const confeti = $('#rev-confeti', rev);
      if (confeti && !reducido) {
        for (let i = 0; i < 34; i++) {
          const a = Math.random() * Math.PI * 2;
          const d = 160 + Math.random() * Math.min(innerWidth, 900) * 0.5;
          confeti.append(el('i', { style: `--dx:${(Math.cos(a) * d).toFixed(0)}px;--dy:${(Math.sin(a) * d * 0.7 + 120).toFixed(0)}px;--r:${(Math.random() * 720 - 360).toFixed(0)}deg;--d:${(Math.random() * 0.25).toFixed(2)}s;--t:${(1.3 + Math.random() * 0.9).toFixed(2)}s` }));
        }
        setTimeout(() => confeti.replaceChildren(), 3200);
      }
      const entrar = $('#rev-entrar', rev);
      if (entrar) entrar.focus({ preventScroll: true });
      if (!reducido) setTimeout(() => $('#rev-final', rev)?.scrollIntoView({ behavior: 'smooth', block: 'center' }), 500);
    }
    saltar.addEventListener('click', final);
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape' || (e.key === 'Enter' && !terminado)) { if (!terminado) { e.preventDefault(); final(); } } });

    const copiar = $('#rev-copiar', rev);
    if (copiar) copiar.addEventListener('click', async () => {
      const t = `Usuario: ${$('#rev-usuario', rev).textContent}\nClave: ${$('#rev-clave', rev).textContent}`;
      try { await navigator.clipboard.writeText(t); copiar.textContent = '¡Copiada!'; } catch { copiar.textContent = 'Selecciónala y cópiala'; }
    });

    if (reducido) { final(); return; }

    // Chispas que salen del sello.
    const chispas = $('#rev-chispas', rev);
    for (let i = 0; i < 22; i++) {
      const a = Math.random() * Math.PI * 2;
      const d = 90 + Math.random() * 170;
      chispas.append(el('i', { style: `--dx:${Math.cos(a) * d}px;--dy:${Math.sin(a) * d}px;--d:${(0.3 + Math.random() * 0.6).toFixed(2)}s` }));
    }

    // Fase 1: el sello se traza y "cambia de forma" entre giros hasta quedarse con el tuyo.
    rev.dataset.fase = '1';
    const glifo = $('#rev-glifo', rev);
    const formas = Array.from(glifo.dataset.formas || '✦');
    let k = 0;
    const cambio = setInterval(() => {
      glifo.classList.toggle('cambia');
      glifo.textContent = formas[k++ % formas.length];
    }, 110);
    relojes.push(cambio);
    en(1150, () => { clearInterval(cambio); glifo.classList.remove('cambia'); glifo.textContent = glifo.dataset.final; });

    // Fase 2: el núcleo CoDi aparece y cada plugin se materializa en su órbita.
    en(1650, () => { rev.dataset.fase = '2'; });
    const paso = Math.min(520, 2800 / Math.max(n, 1));
    piezas.forEach((p, i) => en(2100 + i * paso, () => {
      piezas.forEach((q) => q.classList.remove('actual'));
      p.classList.add('viva', 'actual');
      p._linea.classList.add('viva');
      razon.classList.remove('entra'); void razon.offsetWidth; razon.classList.add('entra');
      razon.textContent = p.dataset.razon;
    }));
    // Fase 3: la credencial.
    en(2100 + n * paso + 1300, final);
  }
})();
