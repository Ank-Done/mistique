// Escenario 3D reutilizable: un dispositivo con una toma real como pantalla + cámara por claves.
import {ThreeCanvas} from '@remotion/three';
import React, {useMemo} from 'react';
import {AbsoluteFill} from 'remotion';
import {C} from '../marca';
import {Camara, ClaveCam, Estudio, FuenteClip, Laptop, Monitor, Recorte, Tableta, Telefono, Tramo, useLienzo} from './kit';

export type Dispositivo = 'laptop' | 'monitor' | 'tableta' | 'telefono';

const Mundo: React.FC<{tipo: Dispositivo; src: string; tramos: Tramo[]; claves: ClaveCam[]; recorte?: Recorte; aspecto: number; acento?: string; extra?: React.ReactNode}> = ({
  tipo, src, tramos, claves, recorte, aspecto, acento, extra,
}) => {
  const w = tipo === 'telefono' ? 540 : 1920;
  const lienzo = useLienzo(w, Math.round(w / aspecto));
  const destinos = useMemo(() => [{lienzo, recorte}], [lienzo, recorte]);
  const D = {laptop: Laptop, monitor: Monitor, tableta: Tableta, telefono: Telefono}[tipo] as React.FC<any>;
  return (
    <>
      <Camara claves={claves} />
      <Estudio acento={acento} />
      <FuenteClip src={src} tramos={tramos} destinos={destinos} />
      <D tex={lienzo.tex} aspecto={aspecto} />
      {extra}
    </>
  );
};

export const EscenaDispositivo: React.FC<{
  tipo: Dispositivo; src: string; tramos: Tramo[]; claves: ClaveCam[]; recorte?: Recorte; aspecto?: number; acento?: string;
  opacidad?: number; extra?: React.ReactNode; niebla?: [number, number];
}> = ({tipo, src, tramos, claves, recorte, aspecto = 16 / 9, acento = C.azul400, opacidad = 1, extra, niebla = [10, 30]}) => (
  <AbsoluteFill style={{opacity: opacidad}}>
    <ThreeCanvas width={1920} height={1080} gl={{antialias: true}} camera={{fov: 34, near: 0.1, far: 90}}>
      <color attach="background" args={['#05070f']} />
      <fog attach="fog" args={['#05070f', niebla[0], niebla[1]]} />
      <Mundo tipo={tipo} src={src} tramos={tramos} claves={claves} recorte={recorte} aspecto={aspecto} acento={acento} extra={extra} />
    </ThreeCanvas>
    <AbsoluteFill style={{background: 'radial-gradient(ellipse at 50% 45%, transparent 52%, rgba(0,0,0,.6) 100%)'}} />
  </AbsoluteFill>
);
