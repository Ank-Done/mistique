// Capas de acabado: fondo de marca, grano de película, fugas de luz, viñeta,
// transición de pixeles («cambio de forma») y aberración cromática para los cortes.
import React, {useMemo} from 'react';
import {AbsoluteFill, useCurrentFrame} from 'remotion';
import {C, FPS, azar} from '../marca';

/** Fondo oscuro con resplandores azul/carmesí que derivan y una trama de escamas muy tenue. */
export const Fondo: React.FC<{tono?: 'azul' | 'carmesi' | 'mixto'; intensidad?: number}> = ({tono = 'mixto', intensidad = 1}) => {
  const f = useCurrentFrame();
  const t = f / FPS;
  const a = tono === 'carmesi' ? C.carmesi : C.azul;
  const b = tono === 'azul' ? C.azul700 : C.carmesi;
  return (
    <AbsoluteFill style={{background: C.negro, overflow: 'hidden'}}>
      <div style={{position: 'absolute', width: 1500, height: 1500, left: -500 + Math.sin(t * 0.21) * 120, top: -700 + Math.cos(t * 0.17) * 90,
        background: `radial-gradient(circle, ${a}${hex(0.42 * intensidad)} 0%, transparent 62%)`}} />
      <div style={{position: 'absolute', width: 1400, height: 1400, right: -560 + Math.cos(t * 0.19) * 140, bottom: -760 + Math.sin(t * 0.23) * 100,
        background: `radial-gradient(circle, ${b}${hex(0.34 * intensidad)} 0%, transparent 60%)`}} />
      <AbsoluteFill style={{
        backgroundImage: `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='48' height='48'%3E%3Cpath d='M0 0a24 24 0 0 0 48 0M-24 24a24 24 0 0 0 48 0M24 24a24 24 0 0 0 48 0' fill='none' stroke='%23A9BDFF' stroke-width='1'/%3E%3C/svg%3E")`,
        backgroundSize: '48px 48px', backgroundPosition: `${t * 6}px ${t * 3}px`, opacity: 0.045,
        maskImage: 'radial-gradient(ellipse at 50% 40%, black 10%, transparent 75%)'}} />
    </AbsoluteFill>
  );
};

const hex = (o: number) => Math.round(Math.max(0, Math.min(1, o)) * 255).toString(16).padStart(2, '0');

/** Grano: 4 teselas de ruido precalculadas; cada cuadro cambia tesela y desplazamiento. */
export const Grano: React.FC<{opacidad?: number}> = ({opacidad = 0.07}) => {
  const f = useCurrentFrame();
  const teselas = useMemo(() => {
    const out: string[] = [];
    for (let k = 0; k < 4; k++) {
      const c = document.createElement('canvas');
      c.width = c.height = 256;
      const ctx = c.getContext('2d')!;
      const img = ctx.createImageData(256, 256);
      for (let i = 0; i < 256 * 256; i++) {
        const v = azar(i * 1.37 + k * 9173.1);
        img.data[i * 4] = img.data[i * 4 + 1] = img.data[i * 4 + 2] = v > 0.5 ? 255 : 0;
        img.data[i * 4 + 3] = Math.floor(Math.abs(v - 0.5) * 2 * 255);
      }
      ctx.putImageData(img, 0, 0);
      out.push(c.toDataURL('image/png'));
    }
    return out;
  }, []);
  return (
    <AbsoluteFill style={{backgroundImage: `url(${teselas[f % 4]})`, backgroundPosition: `${Math.floor(azar(f) * 256)}px ${Math.floor(azar(f + 0.5) * 256)}px`,
      opacity: opacidad, pointerEvents: 'none'}} />
  );
};

/** Fugas de luz: manchas cálidas/frías que cruzan lentamente; más fuertes cerca de los cortes. */
export const Fugas: React.FC<{cortes: number[]}> = ({cortes}) => {
  const f = useCurrentFrame();
  const t = f / FPS;
  let cerca = 0;
  for (const c of cortes) cerca = Math.max(cerca, Math.exp(-((t - c) ** 2) / 0.18));
  const base = 0.06 + 0.32 * cerca;
  return (
    <AbsoluteFill style={{mixBlendMode: 'screen', pointerEvents: 'none'}}>
      <div style={{position: 'absolute', width: 1300, height: 900, left: -400 + ((t * 70) % 2600) - 300, top: -300,
        background: `radial-gradient(ellipse, ${C.carmesi400}${hex(base)} 0%, transparent 65%)`, transform: 'rotate(-18deg)'}} />
      <div style={{position: 'absolute', width: 1100, height: 800, right: -300 + Math.sin(t * 0.4) * 200, bottom: -380,
        background: `radial-gradient(ellipse, ${C.azul400}${hex(base * 0.9)} 0%, transparent 65%)`}} />
      <div style={{position: 'absolute', inset: 0, background: `linear-gradient(100deg, transparent 30%, #FFD9C0${hex(cerca * 0.22)} 50%, transparent 70%)`,
        transform: `translateX(${(cerca > 0.01 ? 1 : 0) * Math.sin(t * 3) * 300}px)`}} />
    </AbsoluteFill>
  );
};

export const Vineta: React.FC<{fuerza?: number}> = ({fuerza = 0.55}) => (
  <AbsoluteFill style={{background: `radial-gradient(ellipse at 50% 46%, transparent 55%, rgba(0,0,0,${fuerza}) 100%)`, pointerEvents: 'none'}} />
);

/**
 * Transición de pixeles: bloques en colores de marca cubren la pantalla en diagonal y luego la
 * destapan. Centrada en `t0` (s, absoluto), dura `dur`.
 */
export const TransicionPixel: React.FC<{t0: number; dur?: number; tam?: number; sentido?: 1 | -1}> = ({t0, dur = 0.7, tam = 80, sentido = 1}) => {
  const f = useCurrentFrame();
  const t = f / FPS;
  const k = (t - (t0 - dur / 2)) / dur;
  if (k <= 0 || k >= 1) return null;
  const cols = Math.ceil(1920 / tam);
  const filas = Math.ceil(1080 / tam);
  const celdas: React.ReactNode[] = [];
  const colores = [C.azul, C.azul400, C.azul700, C.carmesi, C.negro, C.azul900];
  for (let y = 0; y < filas; y++)
    for (let x = 0; x < cols; x++) {
      const diag = ((sentido > 0 ? x : cols - 1 - x) / cols) * 0.6 + (y / filas) * 0.15 + azar(x * 31 + y * 7) * 0.25;
      // cubre en [diag*0.5, …] y destapa en [0.5 + diag*0.5, …]
      const cub = Math.min(1, Math.max(0, (k - diag * 0.45) / 0.12));
      const des = Math.min(1, Math.max(0, (k - 0.5 - diag * 0.45) / 0.12));
      const s = cub * (1 - des);
      if (s <= 0.001) continue;
      celdas.push(
        <div key={`${x}-${y}`} style={{position: 'absolute', left: x * tam + (tam * (1 - s)) / 2, top: y * tam + (tam * (1 - s)) / 2, width: tam * s + 1, height: tam * s + 1,
          background: colores[Math.floor(azar(x * 3 + y * 11) * colores.length)]}} />,
      );
    }
  return <AbsoluteFill style={{pointerEvents: 'none'}}>{celdas}</AbsoluteFill>;
};

/** Definición del filtro SVG de aberración cromática (se monta una vez). */
export const FiltrosSVG: React.FC = () => (
  <svg width="0" height="0" style={{position: 'absolute'}}>
    <defs>
      {[2, 6, 12, 20].map((d) => (
        <filter key={d} id={`ca${d}`} x="0" y="0" width="100%" height="100%" colorInterpolationFilters="sRGB">
          <feColorMatrix in="SourceGraphic" type="matrix" values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0" result="r" />
          <feOffset in="r" dx={d} dy="0" result="r2" />
          <feColorMatrix in="SourceGraphic" type="matrix" values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0" result="g" />
          <feColorMatrix in="SourceGraphic" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" result="b" />
          <feOffset in="b" dx={-d} dy="0" result="b2" />
          <feBlend in="r2" in2="g" mode="screen" result="rg" />
          <feBlend in="rg" in2="b2" mode="screen" />
        </filter>
      ))}
    </defs>
  </svg>
);

/** Envuelve el contenido y le aplica aberración cromática + desplazamiento cerca de los cortes. */
export const Glitch: React.FC<{cortes: number[]; children: React.ReactNode; ancho?: number}> = ({cortes, children, ancho = 0.16}) => {
  const f = useCurrentFrame();
  const t = f / FPS;
  let d = Infinity;
  for (const c of cortes) d = Math.min(d, Math.abs(t - c));
  const k = d < ancho ? 1 - d / ancho : 0;
  const nivel = k > 0.75 ? 20 : k > 0.5 ? 12 : k > 0.25 ? 6 : k > 0 ? 2 : 0;
  const salto = k > 0.4 ? (azar(f) - 0.5) * 40 * k : 0;
  return (
    <AbsoluteFill style={{filter: nivel ? `url(#ca${nivel})` : undefined, transform: salto ? `translateX(${salto}px)` : undefined}}>
      {children}
      {k > 0.3 && (
        <AbsoluteFill style={{pointerEvents: 'none'}}>
          {Array.from({length: 6}, (_, i) => (
            <div key={i} style={{position: 'absolute', left: 0, right: 0, top: azar(f * 7 + i) * 1080, height: 4 + azar(f + i * 3) * 26,
              background: i % 2 ? `${C.azul400}66` : `${C.carmesi400}55`, transform: `translateX(${(azar(f + i) - 0.5) * 200}px)`, mixBlendMode: 'screen'}} />
          ))}
        </AbsoluteFill>
      )}
    </AbsoluteFill>
  );
};
