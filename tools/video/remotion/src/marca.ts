// Tokens de marca (de crates/mistique/static/mistique.css) y utilidades de animación.
import {Easing, interpolate} from 'remotion';

export const C = {
  negro: '#04050A',
  fondo2: '#0A0E1C',
  panel: '#0E1428',
  panel2: '#151D3A',
  borde: '#26325E',
  azul900: '#0A1240',
  azul700: '#1631B8',
  azul: '#2346E8',
  azul400: '#4D7CFF',
  azul200: '#A9BDFF',
  carmesi800: '#6E0A1E',
  carmesi: '#D4163C',
  carmesi400: '#FF4D6A',
  carmesi200: '#FF9AAB',
  blanco: '#F5F7FF',
  tenue: '#A6B0D4',
  ok: '#2EDB8F',
  aviso: '#FFC24B',
};

export const F = {
  texto: '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif',
  display: 'Bahnschrift, "Segoe UI Variable Display", "Segoe UI", sans-serif',
  mono: '"Cascadia Code", "Cascadia Mono", Consolas, monospace',
};

export const GRAD = `linear-gradient(135deg, ${C.azul} 0%, ${C.azul700} 48%, ${C.carmesi} 100%)`;
export const GRAD_H = `linear-gradient(90deg, ${C.azul400}, ${C.azul} 45%, ${C.carmesi} 80%, ${C.carmesi400})`;

export const FPS = 30;
export const sale = Easing.bezier(0.16, 1, 0.3, 1); // --ease-sale
export const resorte = Easing.bezier(0.34, 1.56, 0.64, 1); // --ease-resorte
export const forma = Easing.bezier(0.77, 0, 0.18, 1); // --ease-forma

/** 0→1 entre t0 y t0+dur, con curva. */
export function prog(t: number, t0: number, dur = 0.6, curva = sale): number {
  return interpolate(t, [t0, t0 + dur], [0, 1], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp', easing: curva});
}

/** Entra en t0 (dur) y sale en t1 (dur2): 0→1→0. */
export function ventana(t: number, t0: number, t1: number, dur = 0.5, dur2 = 0.4): number {
  return Math.min(prog(t, t0, dur), 1 - prog(t, t1 - dur2, dur2, forma));
}

export function lerp(a: number, b: number, k: number) {
  return a + (b - a) * k;
}

export function lerp3(a: number[], b: number[], k: number): [number, number, number] {
  return [lerp(a[0], b[0], k), lerp(a[1], b[1], k), lerp(a[2], b[2], k)];
}

/** Pseudoaleatorio determinista. */
export function azar(i: number): number {
  const x = Math.sin(i * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}
