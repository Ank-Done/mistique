#!/usr/bin/env node
// Hoja de contacto: un cuadro cada N segundos con marca de tiempo (ffmpeg en Docker, imagen
// mistique-video-ffmpeg:2 de tools/video/ffmpeg, que trae fuente para drawtext).
//
//   npm run hoja                                  → ../salida/mistique-v2-hoja.png (cada 6 s)
//   node scripts/hoja.mjs ARCHIVO.mp4 [cada_s] [salida.png]
//   npm run hoja:tomas                            → una hoja por toma en ../salida/hojas/ (para ubicar tiempos en src/tomas.ts)
import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const AQUI = path.dirname(fileURLToPath(import.meta.url));
const SALIDA = path.resolve(AQUI, '..', '..', 'salida');

function hoja(video, cada, png, cols = 5, ancho = 384) {
  const dirIn = path.dirname(path.resolve(video));
  const dirOut = path.dirname(path.resolve(png));
  fs.mkdirSync(dirOut, {recursive: true});
  const dur = parseFloat(spawnSync('docker', ['run', '--rm', '-v', `${dirIn}:/i`, '--entrypoint', 'ffprobe', 'mistique-video-ffmpeg:2', '-v', 'error',
    '-show_entries', 'format=duration', '-of', 'csv=p=0', `/i/${path.basename(video)}`], {encoding: 'utf8', env: {...process.env, MSYS_NO_PATHCONV: '1'}}).stdout);
  const n = Math.max(1, Math.ceil(dur / cada));
  const filas = Math.ceil(n / cols);
  const vf = `fps=1/${cada},scale=${ancho}:-1,drawtext=text='%{pts\\:hms}':fontcolor=yellow:fontsize=16:box=1:boxcolor=black@0.6:x=6:y=6,tile=${cols}x${filas}:padding=4:color=0x202020`;
  const r = spawnSync('docker', ['run', '--rm', '-v', `${dirIn}:/i`, '-v', `${dirOut}:/o`, 'mistique-video-ffmpeg:2', '-v', 'error', '-i', `/i/${path.basename(video)}`,
    '-vf', vf, '-frames:v', '1', '-y', `/o/${path.basename(png)}`], {stdio: 'inherit', env: {...process.env, MSYS_NO_PATHCONV: '1'}});
  if (r.status !== 0) process.exit(r.status ?? 1);
  console.log(`→ ${png} (${n} cuadros, cada ${cada} s)`);
}

const [a, b, c] = process.argv.slice(2);
if (a === '--tomas') {
  for (const f of fs.readdirSync(SALIDA).filter((f) => /^\d\d.*\.mp4$/.test(f))) hoja(path.join(SALIDA, f), 2, path.join(SALIDA, 'hojas', f.replace('.mp4', '.png')), 6, 320);
} else {
  const video = a ?? path.join(SALIDA, 'mistique-v2.mp4');
  hoja(video, parseFloat(b ?? '6'), c ?? video.replace(/\.mp4$/, '-hoja.png'));
}
