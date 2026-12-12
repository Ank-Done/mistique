// «Escama»: mascota original en pixel art (16×16) que cambia de forma según el giro del negocio.
// Arte propio: blob cambiaformas con dos ojos que conserva en todas sus formas.
import React from 'react';
import {C, azar, forma as curvaForma, lerp} from '../marca';

const PALETA: Record<string, string> = {
  a: C.azul400, b: C.azul, c: C.azul200, w: C.blanco, k: C.negro, r: C.carmesi, p: C.carmesi400, d: C.azul700,
};

const BLOB = [
  '................',
  '......aaaa......',
  '....aaaaaaaa....',
  '...aaccaaaaaa...',
  '..aaccaaaaaaab..',
  '..acaaaaaaaaab..',
  '.aaaawkaaawkaab.',
  '.aaaakkaaakkaab.',
  '.aaaaaaaaaaaabb.',
  '.aaapaaaaaapabb.',
  '.aaaaaakkaaaabb.',
  '.aaaaaaaaaaabbb.',
  '.aaaaaaaaaaabbb.',
  '.abaaabaaabaabb.',
  '.b.bab.bab.bab..',
  '................',
];
const CRUZ = [
  '................',
  '.....aaaaaa.....',
  '.....awwwca.....',
  '.....awwwca.....',
  '.....awwwca.....',
  '.aaaaawwwcaaaaa.',
  '.awwwwwwwwwwwwa.',
  '.awwwwkwwkwwwca.',
  '.awwwwkwwkwwwca.',
  '.acccccwwccccca.',
  '.aaaaawwwcaaaaa.',
  '.....awwwca.....',
  '.....awwwca.....',
  '.....acccca.....',
  '.....aaaaaa.....',
  '................',
];
const BIRRETE = [
  '................',
  '................',
  '.......cc.......',
  '.....aaccaa.....',
  '...aaaaaaaaaa...',
  '.aaaaaaaaaaaaaa.',
  '...aaaaaaaaaar..',
  '.....aaaaaa..r..',
  '....dddddddd.r..',
  '....dwkddwkd.rr.',
  '....dkkddkkd.rr.',
  '....dddddddd....',
  '....dddppddd....',
  '.....dddddd.....',
  '................',
  '................',
];
const CAMIONETA = [
  '................',
  '................',
  '................',
  '..aaaaaaaaaa....',
  '..accaccaccaa...',
  '..accaccacwkca..',
  '..aaaaaaaakkcaa.',
  '..aaaaaaaaaaaaa.',
  '..aaaaaaaaaaaaa.',
  '..arrrrrrrrrrra.',
  '..aaaaaaaaaaaab.',
  '..bbbbbbbbbbbbb.',
  '...kkk....kkk...',
  '...kck....kck...',
  '....k......k....',
  '................',
];
function plato(): string[] {
  const g: string[][] = Array.from({length: 16}, () => Array(16).fill('.'));
  for (let y = 0; y < 16; y++)
    for (let x = 0; x < 16; x++) {
      const d = Math.hypot(x - 7.5, y - 8);
      if (d < 4.2) g[y][x] = 'w';
      else if (d < 5.6) g[y][x] = 'c';
      else if (d < 6.6) g[y][x] = 'a';
    }
  // ojos y mejillas
  g[7][5] = 'w'; g[7][6] = 'k'; g[8][5] = 'k'; g[8][6] = 'k';
  g[7][9] = 'w'; g[7][10] = 'k'; g[8][9] = 'k'; g[8][10] = 'k';
  g[10][7] = 'p'; g[10][8] = 'p';
  // tenedor (izq.) y cuchillo (der.)
  for (let y = 2; y < 15; y++) g[y][0] = y < 6 && y % 2 === 0 ? '.' : 'c';
  g[2][0] = 'c'; g[3][0] = 'c';
  for (let y = 2; y < 15; y++) g[y][15] = 'c';
  g[2][14] = 'c'; g[3][14] = 'c'; g[4][14] = 'c';
  return g.map((r) => r.join(''));
}
const MONEDA = (() => {
  const g: string[][] = Array.from({length: 16}, () => Array(16).fill('.'));
  for (let y = 0; y < 16; y++)
    for (let x = 0; x < 16; x++) {
      const d = Math.hypot(x - 7.5, y - 7.5);
      if (d < 5) g[y][x] = 'a';
      else if (d < 6.2) g[y][x] = 'b';
      else if (d < 7.3) g[y][x] = 'd';
    }
  g[6][5] = 'w'; g[6][6] = 'k'; g[7][5] = 'k'; g[7][6] = 'k';
  g[6][9] = 'w'; g[6][10] = 'k'; g[7][9] = 'k'; g[7][10] = 'k';
  g[10][6] = 'c'; g[10][7] = 'c'; g[10][8] = 'c'; g[10][9] = 'c'; g[9][5] = 'c'; g[9][10] = 'c';
  g[3][6] = 'c'; g[3][7] = 'c'; g[4][5] = 'c';
  return g.map((r) => r.join(''));
})();
// Escudo con palomita: «verificado».
const ESCUDO = [
  '................',
  '...aaaaaaaaaa...',
  '..abbbbbbbbbba..',
  '..abbbbbbbbbba..',
  '..abwkbbbbwkba..',
  '..abkkbbbbkkba..',
  '..abbbbbbbbwba..',
  '..abbbbbbbwwba..',
  '..abwbbbbwwbba..',
  '..abwwbbwwbbba..',
  '...abwwwwbbba...',
  '...abbwwbbbba...',
  '....abbbbbba....',
  '.....abbbba.....',
  '......aaaa......',
  '................',
];

export const FORMAS: Record<string, string[]> = {
  blob: BLOB, cruz: CRUZ, birrete: BIRRETE, plato: plato(), camioneta: CAMIONETA, moneda: MONEDA, escudo: ESCUDO,
};
export type Forma = keyof typeof FORMAS;

type Px = {x: number; y: number; c: string; ojo: boolean};
function pixeles(nombre: string): Px[] {
  const g = FORMAS[nombre];
  const out: Px[] = [];
  g.forEach((fila, y) =>
    [...fila.padEnd(16, '.')].forEach((ch, x) => {
      if (ch !== '.') out.push({x, y, c: PALETA[ch] ?? C.azul400, ojo: ch === 'k' || ch === 'w'});
    }),
  );
  return out.sort((p, q) => p.y - q.y || p.x - q.x);
}
const CACHE: Record<string, Px[]> = {};
const px = (n: string) => (CACHE[n] ??= pixeles(n));

export type Clave = {t: number; forma: Forma};

/**
 * Mascota en (x, y) del lienzo, tamaño de pixel `tam`. `claves` = formas en el tiempo; cada cambio
 * es una metamorfosis pixel a pixel de `dur` segundos. `t` en segundos locales.
 */
export const Mascota: React.FC<{
  t: number; claves: Clave[]; tam?: number; x?: number; y?: number; dur?: number; opacidad?: number;
  brillo?: boolean; rebote?: boolean; estilo?: React.CSSProperties;
}> = ({t, claves, tam = 14, x = 960, y = 540, dur = 0.7, opacidad = 1, brillo = true, rebote = true, estilo}) => {
  let i = 0;
  for (let k = 0; k < claves.length; k++) if (t >= claves[k].t) i = k;
  const actual = claves[i];
  const previa = i > 0 ? claves[i - 1] : null;
  const k = previa ? Math.min(1, Math.max(0, (t - actual.t) / dur)) : 1;
  const A = px(previa ? previa.forma : actual.forma);
  const B = px(actual.forma);
  const n = Math.max(A.length, B.length);
  const bob = rebote ? Math.sin(t * 3.2) * tam * 0.35 : 0;
  const parpadeo = (t % 3.3) > 3.18;
  const rects: React.ReactNode[] = [];
  for (let j = 0; j < n; j++) {
    const a = A[Math.floor((j * A.length) / n)];
    const b = B[Math.floor((j * B.length) / n)];
    const r = azar(j * 7.1 + i * 13);
    const d = r * 0.35;
    const p = k >= 1 ? 1 : curvaForma(Math.min(1, Math.max(0, (k - d) / 0.65)));
    const arco = Math.sin(Math.PI * p) * (r - 0.5) * 10;
    const xx = lerp(a.x, b.x, p) + arco * 0.4;
    const yy = lerp(a.y, b.y, p) - Math.abs(arco);
    const c = p < 0.5 ? a.c : b.c;
    const ojo = (p < 0.5 ? a.ojo : b.ojo) && parpadeo;
    const s = 1 + Math.sin(Math.PI * p) * 0.5;
    rects.push(
      <rect key={j} x={xx * tam + (tam * (1 - s)) / 2} y={yy * tam + (ojo ? tam * 0.4 : (tam * (1 - s)) / 2)}
        width={tam * s + 0.6} height={ojo ? tam * 0.25 : tam * s + 0.6} fill={ojo ? C.azul400 : c} />,
    );
  }
  const W = 16 * tam;
  return (
    <svg width={W} height={W} viewBox={`0 0 ${W} ${W}`} shapeRendering="crispEdges"
      style={{position: 'absolute', left: x - W / 2, top: y - W / 2 + bob, opacity: opacidad, overflow: 'visible',
        filter: brillo ? `drop-shadow(0 0 ${tam * 1.4}px ${C.azul400}88) drop-shadow(0 ${tam * 0.6}px 0 #00000055)` : undefined, ...estilo}}>
      {rects}
    </svg>
  );
};

/** Ráfaga de pixeles (chispas cuadradas) desde (x, y) a partir de t0. */
export const Chispas: React.FC<{t: number; t0: number; x: number; y: number; n?: number; radio?: number; tam?: number; colores?: string[]; dur?: number}> = ({
  t, t0, x, y, n = 28, radio = 260, tam = 10, colores = [C.azul400, C.azul200, C.carmesi400, C.blanco], dur = 0.9,
}) => {
  const k = (t - t0) / dur;
  if (k < 0 || k > 1) return null;
  return (
    <>
      {Array.from({length: n}, (_, i) => {
        const ang = azar(i + t0 * 3) * Math.PI * 2;
        const v = 0.4 + azar(i * 3.3 + 1) * 0.6;
        const e = 1 - (1 - k) ** 3;
        const s = tam * (1 - k) * (0.6 + azar(i * 1.7) * 0.8);
        return (
          <div key={i} style={{position: 'absolute', left: x + Math.cos(ang) * radio * v * e - s / 2, top: y + Math.sin(ang) * radio * v * e + k * k * 60 - s / 2,
            width: s, height: s, background: colores[i % colores.length], boxShadow: `0 0 ${s}px ${colores[i % colores.length]}`}} />
        );
      })}
    </>
  );
};
