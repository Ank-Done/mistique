// Mistique · escena 3D de la portada: un objeto brillante, low-poly, que cambia de forma entre los
// giros (cruz de hospital → birrete → campana de restaurante → mancuerna → casa de servicios).
// Técnica: una icosfera; cada forma es una función de distancia (SDF) y cada vértice se proyecta,
// por su dirección desde el centro, a la superficie de la forma. Las cinco proyecciones son
// "morph targets" de la misma malla, así three.js interpola en la GPU. Contorno de cómic con
// casco invertido. Se pausa fuera de pantalla y con la pestaña oculta.
import * as THREE from '/static/vendor/three/three.module.min.js?r=187';

// ── Funciones de distancia ─────────────────────────────────────────────
const hyp = Math.hypot;
function caja(x, y, z, bx, by, bz, r = 0) {
  const qx = Math.abs(x) - bx + r, qy = Math.abs(y) - by + r, qz = Math.abs(z) - bz + r;
  return hyp(Math.max(qx, 0), Math.max(qy, 0), Math.max(qz, 0)) + Math.min(Math.max(qx, qy, qz), 0) - r;
}
function cilY(x, y, z, r, h) {
  const dx = hyp(x, z) - r, dy = Math.abs(y) - h;
  return Math.min(Math.max(dx, dy), 0) + hyp(Math.max(dx, 0), Math.max(dy, 0));
}
const cilX = (x, y, z, r, h) => cilY(y, x, z, r, h);
// Cilindro con cantos redondeados (las orillas delgadas se ven sin dientes).
const cilYr = (x, y, z, r, h, k) => cilY(x, y, z, r - k, h - k) - k;
const cilXr = (x, y, z, r, h, k) => cilYr(y, x, z, r, h, k);
const esfera = (x, y, z, r) => hyp(x, y, z) - r;

const C45 = Math.SQRT1_2;
const FORMAS = [
  // Hospital: cruz con volumen.
  (x, y, z) => Math.min(caja(x, y, z, 1.0, 0.33, 0.33, 0.07), caja(x, y, z, 0.33, 1.0, 0.33, 0.07)),
  // Escuela: birrete (tabla girada 45°, copa, botón y borla).
  (x, y, z) => {
    const rx = (x + z) * C45, rz = (z - x) * C45;
    return Math.min(
      caja(rx, y - 0.3, rz, 0.74, 0.1, 0.74, 0.08),
      cilY(x, y + 0.14, z, 0.56, 0.36),
      esfera(x, y - 0.4, z, 0.11),
      caja(x - 1.02, y + 0.02, z, 0.06, 0.3, 0.06),
      esfera(x - 1.02, y + 0.36, z, 0.13)
    );
  },
  // Restaurante: campana sobre plato.
  (x, y, z) => Math.min(
    Math.max(esfera(x, y + 0.3, z, 0.95), -(y + 0.3)),
    cilYr(x, y + 0.36, z, 1.12, 0.1, 0.08),
    esfera(x, y - 0.75, z, 0.15)
  ),
  // Gimnasio: mancuerna.
  (x, y, z) => {
    const ax = Math.abs(x);
    return Math.min(cilX(x, y, z, 0.13, 0.98), cilXr(ax - 0.6, y, z, 0.52, 0.11, 0.06), cilXr(ax - 0.84, y, z, 0.4, 0.1, 0.05));
  },
  // Servicios a domicilio: casa con techo de dos aguas y chimenea.
  (x, y, z) => {
    const yy = y - 0.18;
    const techo = Math.max((Math.abs(x) + yy) * C45 - 0.64, -yy - 0.02, Math.abs(z) - 0.72);
    return Math.min(caja(x, y + 0.32, z, 0.78, 0.5, 0.62, 0.03), techo, caja(x - 0.42, y - 0.72, z + 0.22, 0.11, 0.26, 0.11));
  },
];
// Colores de cada giro (giros.rs), un poco aclarados para el brillo.
const COLORES = ['#5CC8FF', '#E86BD0', '#FF5A7A', '#9A6BFF', '#4D7CFF'];

/** Distancia desde el centro, por la dirección (dx,dy,dz), hasta la superficie exterior de la forma. */
function proyectar(f, dx, dy, dz) {
  let fuera = 2.2, t = 2.2;
  while (t > 0) {
    if (f(dx * t, dy * t, dz * t) < 0) break;
    fuera = t;
    t -= 0.02;
  }
  let a = Math.max(t, 0), b = fuera;
  for (let i = 0; i < 10; i++) {
    const m = (a + b) / 2;
    if (f(dx * m, dy * m, dz * m) < 0) a = m; else b = m;
  }
  return (a + b) / 2;
}

const pausa = () => new Promise((r) => setTimeout(r, 0));

async function geometria(detalle) {
  const g = new THREE.IcosahedronGeometry(1, detalle);
  g.deleteAttribute('uv');
  const pos = g.attributes.position;
  const n = pos.count;
  // Direcciones únicas (la icosfera no indexada repite vértices por cara).
  const clave = new Map();
  const dirs = [];
  const indice = new Uint32Array(n);
  for (let i = 0; i < n; i++) {
    const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
    const k = Math.round(x * 1e4) + ',' + Math.round(y * 1e4) + ',' + Math.round(z * 1e4);
    let j = clave.get(k);
    if (j === undefined) { j = dirs.length / 3; clave.set(k, j); const l = hyp(x, y, z); dirs.push(x / l, y / l, z / l); }
    indice[i] = j;
  }
  const objetivos = [];
  for (const f of FORMAS) {
    const r = new Float32Array(dirs.length / 3);
    for (let j = 0; j < r.length; j++) r[j] = proyectar(f, dirs[3 * j], dirs[3 * j + 1], dirs[3 * j + 2]);
    const arr = new Float32Array(n * 3);
    for (let i = 0; i < n; i++) {
      const j = indice[i], d = r[j];
      arr[3 * i] = dirs[3 * j] * d; arr[3 * i + 1] = dirs[3 * j + 1] * d; arr[3 * i + 2] = dirs[3 * j + 2] * d;
    }
    objetivos.push(new THREE.Float32BufferAttribute(arr, 3));
    await pausa(); // tareas cortas: no bloquear el hilo principal
  }
  g.setAttribute('position', objetivos[0].clone());
  g.morphAttributes.position = objetivos;
  g.computeBoundingSphere();
  g.boundingSphere.radius = 1.6;
  return g;
}

function entorno(renderer) {
  // Estudio con paneles de luz azul, carmesí y blanca: los reflejos del objeto son de la marca.
  const pmrem = new THREE.PMREMGenerator(renderer);
  const s = new THREE.Scene();
  s.add(new THREE.Mesh(new THREE.BoxGeometry(12, 12, 12), new THREE.MeshBasicMaterial({ color: 0x05060c, side: THREE.BackSide })));
  const panel = (color, k, p, w, h) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ color: new THREE.Color(color).multiplyScalar(k), side: THREE.DoubleSide }));
    m.position.set(p[0], p[1], p[2]);
    m.lookAt(0, 0, 0);
    s.add(m);
  };
  panel(0xffffff, 4, [0, 5, 2.5], 7, 2.2);
  panel(0x4d7cff, 3, [-5, 0.6, 1.5], 3, 7);
  panel(0xd4163c, 3, [5, -0.4, -1], 3, 7);
  panel(0xffffff, 1.6, [0.5, -1.2, 5], 5, 0.8);
  const tex = pmrem.fromScene(s, 0.02).texture;
  pmrem.dispose();
  return tex;
}

const suave = (t) => t * t * (3 - 2 * t);
const facil = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);

export async function iniciar(contenedor, { alCambiar = () => {} } = {}) {
  if (!contenedor) throw new Error('sin contenedor');
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: 'default' });
  renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 1.75));
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.05;
  renderer.setClearColor(0x000000, 0);

  const ligero = (navigator.hardwareConcurrency || 4) <= 4 || Math.min(screen.width, screen.height) < 700;
  const geo = await geometria(ligero ? 16 : 26);

  const escena = new THREE.Scene();
  escena.environment = entorno(renderer);
  const camara = new THREE.PerspectiveCamera(34, 1, 0.1, 50);
  camara.position.set(0, 0.15, 6.4);

  const material = new THREE.MeshPhysicalMaterial({
    color: new THREE.Color(COLORES[0]), metalness: 0.2, roughness: 0.26, clearcoat: 1, clearcoatRoughness: 0.06,
    flatShading: true, envMapIntensity: 1.25, iridescence: 0.25, iridescenceIOR: 1.4,
  });
  const malla = new THREE.Mesh(geo, material);
  const contorno = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: 0x000000, side: THREE.BackSide }));
  contorno.scale.setScalar(1.045);
  malla.updateMorphTargets();
  contorno.updateMorphTargets();
  contorno.morphTargetInfluences = malla.morphTargetInfluences;

  const objeto = new THREE.Group();
  objeto.add(contorno, malla);
  const grupo = new THREE.Group();
  grupo.add(objeto);
  escena.add(grupo);

  // Anillo y fichas que orbitan (los pagos que llegan).
  const anillo = new THREE.Mesh(new THREE.TorusGeometry(1.85, 0.016, 6, 180), new THREE.MeshBasicMaterial({ color: 0xff4d6a }));
  anillo.rotation.set(1.15, 0.2, 0);
  grupo.add(anillo);
  const fichas = new THREE.Group();
  const fichaGeo = new THREE.OctahedronGeometry(0.11, 0);
  const fichaMat = new THREE.MeshPhysicalMaterial({ color: 0xf5f7ff, metalness: 0.5, roughness: 0.2, clearcoat: 1, flatShading: true });
  for (let i = 0; i < 6; i++) {
    const f = new THREE.Mesh(fichaGeo, fichaMat);
    const a = (i / 6) * Math.PI * 2;
    f.position.set(Math.cos(a) * 1.85, 0, Math.sin(a) * 1.85);
    fichas.add(f);
  }
  fichas.rotation.copy(anillo.rotation);
  fichas.rotation.x -= Math.PI / 2;
  grupo.add(fichas);

  const clave = new THREE.DirectionalLight(0xffffff, 1.6);
  clave.position.set(-3, 4, 5);
  const contra = new THREE.DirectionalLight(0xff4d6a, 2.2);
  contra.position.set(4, -1, -4);
  escena.add(clave, contra, new THREE.AmbientLight(0x4d7cff, 0.25));

  contenedor.appendChild(renderer.domElement);
  const medir = () => {
    const w = contenedor.clientWidth || 1, h = contenedor.clientHeight || 1;
    renderer.setSize(w, h, false);
    camara.aspect = w / h;
    camara.updateProjectionMatrix();
  };
  medir();
  new ResizeObserver(medir).observe(contenedor);

  // Paralaje con el puntero.
  const puntero = { x: 0, y: 0 }, suavizado = { x: 0, y: 0 };
  addEventListener('pointermove', (e) => {
    puntero.x = e.clientX / innerWidth - 0.5;
    puntero.y = e.clientY / innerHeight - 0.5;
  }, { passive: true });

  let visible = true;
  new IntersectionObserver((es) => { visible = es[0].isIntersecting; if (visible) pedir(); }).observe(contenedor);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) pedir(); });
  renderer.domElement.addEventListener('webglcontextlost', (e) => {
    e.preventDefault();
    contenedor.closest('[data-escena]')?.classList.remove('en-3d');
  });

  const CICLO = 3.8, QUIETO = 2.3, N = FORMAS.length;
  const cA = new THREE.Color(), cB = new THREE.Color();
  const pesos = malla.morphTargetInfluences;
  let actual = -1, t0 = performance.now(), ultimo = t0, girar = 0, pendiente = false;
  let resolver;
  const primerCuadro = new Promise((r) => { resolver = r; });

  function cuadro(ahora) {
    pendiente = false;
    if (!visible || document.hidden) return;
    const dt = Math.min((ahora - ultimo) / 1000, 0.05);
    ultimo = ahora;
    const t = (ahora - t0) / 1000;
    const k = Math.floor(t / CICLO);
    const i = k % N, j = (i + 1) % N;
    const fr = t - k * CICLO;
    const m = fr < QUIETO ? 0 : facil((fr - QUIETO) / (CICLO - QUIETO));
    for (let n = 0; n < N; n++) pesos[n] = 0;
    pesos[i] = 1 - m;
    pesos[j] += m;
    const forma = m < 0.5 ? i : j;
    if (forma !== actual) { actual = forma; alCambiar(k + (m < 0.5 ? 0 : 1)); }

    cA.set(COLORES[i]); cB.set(COLORES[j]);
    material.color.copy(cA).lerp(cB, suave(m));
    // Chapoteo de cómic: se infla a media transformación.
    const bulto = Math.sin(m * Math.PI);
    objeto.scale.set(1 + bulto * 0.07, 1 - bulto * 0.05, 1 + bulto * 0.07);

    girar += dt * (0.35 + bulto * 2.4);
    suavizado.x += (puntero.x - suavizado.x) * 0.06;
    suavizado.y += (puntero.y - suavizado.y) * 0.06;
    objeto.rotation.set(0.32 + Math.sin(t * 0.7) * 0.06, girar, Math.sin(t * 0.5) * 0.05);
    grupo.rotation.set(suavizado.y * 0.45, suavizado.x * 0.7, 0);
    grupo.position.y = Math.sin(t * 1.1) * 0.06;
    fichas.rotation.y = t * 0.6;
    anillo.rotation.z = t * 0.1;

    renderer.render(escena, camara);
    if (resolver) { resolver(); resolver = null; }
    pedir();
  }
  function pedir() {
    if (pendiente) return;
    pendiente = true;
    requestAnimationFrame(cuadro);
  }
  pedir();
  return primerCuadro;
}
