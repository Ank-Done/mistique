// Toma de pantalla en 2D con «remapeo de tiempo»: cada cuadro de la escena muestra el instante de
// la toma que indique `mapa` (pares [t local, t de la toma], interpolación lineal; fuera del rango
// se congela). Permite acelerar, frenar o congelar sin cortes negros.
import React, {useContext} from 'react';
import {Freeze, OffthreadVideo, staticFile, useCurrentFrame} from 'remotion';
import {LineaCtx} from '../datos';
import {FPS} from '../marca';

export function tiempoToma(t: number, mapa: [number, number][]): number {
  if (t <= mapa[0][0]) return mapa[0][1];
  for (let i = 0; i < mapa.length - 1; i++) {
    const [a, sa] = mapa[i];
    const [b, sb] = mapa[i + 1];
    if (t <= b) return sa + ((t - a) / Math.max(1e-6, b - a)) * (sb - sa);
  }
  return mapa[mapa.length - 1][1];
}

export const Clip2D: React.FC<{src: string; mapa: [number, number][]; estilo?: React.CSSProperties; ajuste?: 'cover' | 'contain'}> = ({src, mapa, estilo, ajuste = 'cover'}) => {
  const L = useContext(LineaCtx);
  const t = useCurrentFrame() / FPS;
  const max = (L?.medios?.duraciones?.[src] ?? 9999) - 0.07;
  const s = Math.max(0, Math.min(max, tiempoToma(t, mapa)));
  return (
    <Freeze frame={Math.floor(s * FPS)}>
      <OffthreadVideo src={staticFile(src)} muted style={{width: '100%', height: '100%', objectFit: ajuste, ...estilo}} />
    </Freeze>
  );
};
