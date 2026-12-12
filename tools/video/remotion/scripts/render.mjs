#!/usr/bin/env node
// Orquesta todo: preparar (línea de tiempo + medios) → componer (música, SFX, mezcla) → Remotion.
//
//   npm run render                         → ../salida/mistique-v2.mp4 (1080p30, H.264 high CRF 18, AAC 192k)
//   npm run preview                        → ../salida/mistique-v2-preview.mp4 (960×540, rápido)
//   npm run render -- --solo=05            → sólo la escena 05 (prueba), a ../salida/mistique-v2-05.mp4
//   npm run render -- --voz=C:/otra/voz    → otra narración (tiempos.json + narracion.srt + narracion.wav)
//   npm run render -- --escena05Real=C:/videos/pago-real.mp4   → celular real en la escena 05
//   npm run render -- --temas=C:/tomas/temas                    → tomas reales para el montaje de temas
//   npm run render -- --clips=C:/otra/salida                    → tomas de pantalla regrabadas
//   Otras: --sin-audio-nuevo (no recompone la música), --concurrencia=N, --salida=archivo.mp4
import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {opciones, preparar} from './preparar.mjs';

const AQUI = path.dirname(fileURLToPath(import.meta.url));
const RAIZ = path.resolve(AQUI, '..');
const SALIDA = path.resolve(RAIZ, '..', 'salida');

const op = opciones();
const o = op.resto;
const preview = !!o.preview;
const inicio = Date.now();

console.log('1/3 · Preparando línea de tiempo y medios…');
const linea = preparar(op);

if (!o['sin-audio-nuevo'] || !fs.existsSync(path.join(RAIZ, 'public', 'audio', 'mezcla.wav'))) {
  console.log('2/3 · Componiendo música, efectos y mezcla…');
  const py = process.env.PYTHON ?? (process.platform === 'win32' ? 'python' : 'python3');
  const r = spawnSync(py, [path.join(RAIZ, 'audio', 'componer.py')], {stdio: 'inherit', env: {...process.env, PYTHONIOENCODING: 'utf-8'}});
  if (r.status !== 0) process.exit(r.status ?? 1);
} else {
  console.log('2/3 · (se reutiliza public/audio/mezcla.wav)');
}

let frames = null;
let nombre = o.salida ?? (preview ? 'mistique-v2-preview.mp4' : 'mistique-v2.mp4');
if (o.solo) {
  const e = linea.escenas.find((x) => x.id === String(o.solo).padStart(2, '0'));
  if (!e) throw new Error(`No existe la escena ${o.solo}`);
  frames = `${Math.round(e.ini * 30)}-${Math.round(e.fin * 30) - 1}`;
  if (!o.salida) nombre = `mistique-v2-${e.id}${preview ? '-preview' : ''}.mp4`;
}
fs.mkdirSync(SALIDA, {recursive: true});
const destino = path.isAbsolute(nombre) ? nombre : path.join(SALIDA, nombre);

const args = ['remotion', 'render', 'src/index.ts', 'Mistique', destino,
  '--codec=h264', '--audio-codec=aac', '--audio-bitrate=192k', '--gl=angle', '--log=warn',
  `--concurrency=${o.concurrencia ?? 6}`];
if (preview) args.push('--scale=0.5', '--crf=26', '--x264-preset=veryfast');
else args.push('--crf=18', '--x264-preset=slow', '--color-space=bt709', '--max-rate=14M', '--buffer-size=28M');
if (frames) args.push(`--frames=${frames}`);

console.log(`3/3 · Renderizando ${frames ? `cuadros ${frames}` : `${linea.frames} cuadros`} → ${destino}`);
// Llama al CLI de Remotion con node directamente (sin shell: rutas con espacios llegan intactas).
const cli = path.join(RAIZ, 'node_modules', '@remotion', 'cli', 'remotion-cli.js');
const r = spawnSync(process.execPath, [cli, ...args.slice(1)], {cwd: RAIZ, stdio: 'inherit'});
if (r.status !== 0) process.exit(r.status ?? 1);
const min = ((Date.now() - inicio) / 60000).toFixed(1);
console.log(`Listo en ${min} min → ${destino}`);
