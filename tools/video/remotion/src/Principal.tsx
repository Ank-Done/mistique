// Composición principal: escenas en secuencia según linea.json + capas de acabado + audio.
import React from 'react';
import {AbsoluteFill, Audio, Sequence, staticFile} from 'remotion';
import {FiltrosSVG, Fugas, Glitch, Grano, TransicionPixel, Vineta} from './comp/efectos';
import {Subtitulos} from './comp/Subtitulos';
import {Linea, Prov} from './datos';
import {FPS} from './marca';
import {E01} from './escenas/E01';
import {E02} from './escenas/E02';
import {E03} from './escenas/E03';
import {E04} from './escenas/E04';
import {E05} from './escenas/E05';
import {E06} from './escenas/E06';
import {E07} from './escenas/E07';
import {E08} from './escenas/E08';
import {E09} from './escenas/E09';
import {E10} from './escenas/E10';

const ESCENAS: Record<string, React.FC> = {'01': E01, '02': E02, '03': E03, '04': E04, '05': E05, '06': E06, '07': E07, '08': E08, '09': E09, '10': E10};

export type PropsPrincipal = {linea: Linea | null; subtitulos: boolean; audio: boolean};

export const Principal: React.FC<PropsPrincipal> = ({linea, subtitulos = true, audio = true}) => {
  if (!linea) return <AbsoluteFill style={{background: '#000'}} />;
  const cortes = linea.escenas.slice(1).map((e) => e.ini);
  // transiciones de pixeles en los cortes con «cambio de forma»; el resto usa glitch + fuga de luz
  const pixel = new Set(['02', '03', '04', '07', '10']);
  return (
    <Prov value={linea}>
      <AbsoluteFill style={{background: '#04050A'}}>
        <FiltrosSVG />
        <Glitch cortes={cortes}>
          {linea.escenas.map((e) => {
            const Comp = ESCENAS[e.id];
            if (!Comp) return null;
            return (
              <Sequence key={e.id} from={Math.round(e.ini * FPS)} durationInFrames={Math.max(1, Math.round(e.fin * FPS) - Math.round(e.ini * FPS))} name={`${e.id} · ${e.titulo}`}>
                <Comp />
              </Sequence>
            );
          })}
        </Glitch>
        <Fugas cortes={cortes} />
        <Vineta fuerza={0.4} />
        <Grano opacidad={0.04} />
        {linea.escenas.slice(1).filter((e) => pixel.has(e.id)).map((e, i) => (
          <TransicionPixel key={e.id} t0={e.ini} dur={0.62} sentido={i % 2 ? -1 : 1} />
        ))}
        {subtitulos && <Subtitulos />}
        {audio && <Audio src={staticFile('audio/mezcla.wav')} />}
      </AbsoluteFill>
    </Prov>
  );
};
