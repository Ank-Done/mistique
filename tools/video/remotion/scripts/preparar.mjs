#!/usr/bin/env node
// Prepara public/ para Remotion y el mezclador de audio:
//   · copia la narración (narracion.wav) y lee tiempos.json + narracion.srt
//   · copia las tomas de pantalla (salida/*.mp4) a public/media/
//   · copia, si se dan, la toma real de la escena 05 y las tomas nuevas de temas
//   · escribe public/linea.json (la línea de tiempo; ver src/linea.js)
//
//   node scripts/preparar.mjs [--voz=DIR] [--clips=DIR] [--escena05Real=ARCHIVO] [--temas=DIR]
//
// Variables equivalentes: VOZ, CLIPS, ESCENA05_REAL, TEMAS.
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {execFileSync} from 'node:child_process';
import {construirLinea, leerSrt} from '../src/linea.js';

const AQUI = path.dirname(fileURLToPath(import.meta.url));
const RAIZ = path.resolve(AQUI, '..');
const PUB = path.join(RAIZ, 'public');

export function opciones(argv = process.argv.slice(2)) {
  const o = {};
  for (const a of argv) {
    const m = a.match(/^--([^=]+)(?:=(.*))?$/);
    if (m) o[m[1]] = m[2] ?? true;
  }
  return {
    voz: path.resolve(o.voz ?? process.env.VOZ ?? path.join(RAIZ, '..', '..', 'voz', 'salida')),
    clips: path.resolve(o.clips ?? process.env.CLIPS ?? path.join(RAIZ, '..', 'salida')),
    escena05Real: o.escena05Real ?? process.env.ESCENA05_REAL ?? null,
    temas: o.temas ?? process.env.TEMAS ?? null,
    resto: o,
  };
}

// Tomas que usa la edición (archivo en CLIPS → nombre en public/media).
export const CLIPS = [
  '01-gancho.mp4', '02-problema.mp4', '03-crear.mp4', '04-hospital.mp4',
  '05b-pago-celular.mp4', '06-escuela-restaurante.mp4', '07-domicilio.mp4',
  '08-conectores.mp4', '09-impacto.mp4', '10-cierre.mp4',
];

function copiarSiCambia(de, a) {
  fs.mkdirSync(path.dirname(a), {recursive: true});
  try {
    const s1 = fs.statSync(de);
    const s2 = fs.statSync(a);
    if (s1.size === s2.size && s1.mtimeMs <= s2.mtimeMs) return false;
  } catch {}
  fs.copyFileSync(de, a);
  return true;
}

export function preparar(op) {
  const tiempos = JSON.parse(fs.readFileSync(path.join(op.voz, 'tiempos.json'), 'utf8'));
  const cues = leerSrt(fs.readFileSync(path.join(op.voz, 'narracion.srt'), 'utf8'));
  copiarSiCambia(path.join(op.voz, 'narracion.wav'), path.join(PUB, 'voz', 'narracion.wav'));

  const faltan = [];
  for (const c of CLIPS) {
    const de = path.join(op.clips, c);
    if (!fs.existsSync(de)) { faltan.push(c); continue; }
    if (copiarSiCambia(de, path.join(PUB, 'media', c))) console.log(`  media/${c}`);
  }
  if (faltan.length) throw new Error(`Faltan tomas en ${op.clips}: ${faltan.join(', ')}`);

  const medios = {escena05Real: null, temas: []};
  if (op.escena05Real) {
    const ext = path.extname(op.escena05Real) || '.mp4';
    const destino = `media/escena05-real${ext}`;
    copiarSiCambia(path.resolve(op.escena05Real), path.join(PUB, destino));
    medios.escena05Real = destino;
    console.log(`  escena 05: toma real ${op.escena05Real}`);
  }
  if (op.temas) {
    const dir = path.resolve(op.temas);
    for (const f of fs.readdirSync(dir).filter((f) => /\.(mp4|webm|mov|png|jpe?g)$/i.test(f)).sort()) {
      copiarSiCambia(path.join(dir, f), path.join(PUB, 'media', 'temas', f));
      medios.temas.push(`media/temas/${f}`);
    }
    console.log(`  temas: ${medios.temas.length} tomas de ${dir}`);
  }

  // Duración de cada medio (ffprobe que trae Remotion).
  medios.duraciones = {};
  const ffprobe = path.join(RAIZ, 'node_modules', '@remotion', 'compositor-win32-x64-msvc', 'ffprobe.exe');
  const todos = [...CLIPS.map((c) => `media/${c}`), ...(medios.escena05Real ? [medios.escena05Real] : []), ...medios.temas.filter((f) => !/\.(png|jpe?g)$/i.test(f))];
  for (const m of todos) {
    try {
      const bin = fs.existsSync(ffprobe) ? ffprobe : 'ffprobe';
      const out = execFileSync(bin, ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', path.join(PUB, m)], {encoding: 'utf8'});
      medios.duraciones[m] = Math.round(parseFloat(out) * 1000) / 1000;
    } catch {
      console.warn(`  (sin duración para ${m})`);
    }
  }
  const linea = {...construirLinea(tiempos, cues), medios, fuente: {voz: op.voz, clips: op.clips}};
  fs.writeFileSync(path.join(PUB, 'linea.json'), JSON.stringify(linea, null, 1));
  const mm = Math.floor(linea.total_s / 60);
  const ss = (linea.total_s % 60).toFixed(1).padStart(4, '0');
  console.log(`linea.json: ${linea.escenas.length} escenas, ${mm}:${ss} (${linea.frames} cuadros), extras ×${linea.escala_extras}`);
  for (const e of linea.escenas) console.log(`  ${e.id} ${e.titulo.padEnd(24)} ${e.ini.toFixed(2).padStart(7)} → ${e.fin.toFixed(2).padStart(7)}  (${e.dur.toFixed(2)} s)`);
  return linea;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  preparar(opciones());
}
