// Escena 10 · Cierre: emblema + «Mistique», la mascota recorre todas sus formas, y el remate
// «Cobra con CoDi, cobra con pey».
import React from 'react';
import {AbsoluteFill} from 'remotion';
import {Fondo} from '../comp/efectos';
import {Chispas, Mascota} from '../comp/Mascota';
import {Palabras} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, F, forma, prog, resorte} from '../marca';
import {Emblema} from './E03';

export const E10: React.FC = () => {
  const {t, m, dur} = useEscena('10');
  const f = m.formas;
  const negro = prog(t, dur - 0.9, 0.9, forma);
  return (
    <AbsoluteFill>
      <Fondo intensidad={1.2} />
      <Chispas t={t} t0={0.05} x={960} y={300} n={60} radio={700} tam={16} />
      <div style={{position: 'absolute', left: 0, right: 0, top: 150, display: 'flex', justifyContent: 'center', alignItems: 'center', gap: 34}}>
        <Emblema tam={130} estilo={{transform: `scale(${prog(t, 0.05, 0.6, resorte)})`}} />
        <div style={{fontFamily: F.display, fontWeight: 800, fontSize: 160, letterSpacing: -5, lineHeight: 1,
          background: `linear-gradient(100deg, ${C.blanco} 30%, ${C.azul200} 60%, ${C.carmesi400})`, WebkitBackgroundClip: 'text', WebkitTextFillColor: 'transparent',
          clipPath: `inset(0 ${(1 - prog(t, 0.2, 0.8)) * 100}% 0 0)`}}>Mistique</div>
      </div>
      <Mascota t={t} tam={10} x={960} y={455} opacidad={prog(t, 0.3, 0.4)}
        claves={[{t: 0, forma: 'blob'}, {t: f, forma: 'cruz'}, {t: f + 0.45, forma: 'birrete'}, {t: f + 0.9, forma: 'plato'}, {t: f + 1.35, forma: 'camioneta'}, {t: f + 1.8, forma: 'blob'}]} dur={0.38} />
      <div style={{position: 'absolute', left: 0, right: 0, top: 590}}>
        <Palabras texto="Un negocio. Muchas formas." t={t} t0={f - 0.3} tam={70} peso={700} resaltar={['formas']} colorResalte={C.azul200} />
      </div>
      <div style={{position: 'absolute', left: 0, right: 0, top: 680}}>
        <Palabras texto="Una sola manera de cobrar." t={t} t0={m.manera} tam={70} peso={700} resaltar={['cobrar']} colorResalte={C.carmesi400} />
      </div>
      <div style={{position: 'absolute', left: 0, right: 0, top: 790, display: 'flex', justifyContent: 'center', gap: 26, fontFamily: F.display, fontWeight: 800, fontSize: 54}}>
        <span style={{opacity: prog(t, m.codi, 0.3), transform: `scale(${0.7 + 0.3 * prog(t, m.codi, 0.4, resorte)})`, display: 'inline-block', color: C.blanco}}>Cobra con CoDi</span>
        <span style={{opacity: prog(t, m.pey - 0.1, 0.3), color: C.tenue}}>·</span>
        <span style={{opacity: prog(t, m.pey, 0.3), transform: `scale(${0.7 + 0.3 * prog(t, m.pey, 0.4, resorte)})`, display: 'inline-block', color: C.azul400,
          textShadow: `0 0 40px ${C.azul400}88`}}>cobra con pey</span>
      </div>
      <div style={{position: 'absolute', left: 0, right: 0, bottom: 60, display: 'flex', justifyContent: 'space-between', padding: '0 96px',
        fontFamily: F.texto, fontSize: 26, color: C.tenue, opacity: prog(t, m.pey + 0.5, 0.5)}}>
        <span>mistique-frentefrio.online</span>
        <span>Hackatón México 2026 · hecho en Rust</span>
      </div>
      <AbsoluteFill style={{background: '#000', opacity: negro}} />
    </AbsoluteFill>
  );
};
