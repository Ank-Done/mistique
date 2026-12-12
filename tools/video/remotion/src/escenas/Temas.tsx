// Montaje «Personaliza todo»: el motor de estilo REAL de Mistique (/o/{org}/estilo), grabado por
// `grabar.mjs 06t` → `06t-temas.mp4`: presets en vivo (Diva Digital, Fósforo, Gran Travesía, Riso,
// Papel), tablero con barra de estado y ficha neofetch, paleta Ctrl+K y una ficha arrastrada.
// Los tramos de esa toma viven en `TOMAS.temas` (src/tomas.ts). Si se pasan otras tomas con
// `npm run render -- --temas=C:/carpeta` (una por tema, orden alfabético; mp4 o png), se usan ésas.
// También es una composición suelta («Temas») para revisarla aparte.
import React from 'react';
import {AbsoluteFill, Img, staticFile, useCurrentFrame} from 'remotion';
import {Clip2D} from '../comp/Clip';
import {Palabras} from '../comp/Texto';
import {C, F, FPS, forma, prog, resorte} from '../marca';
import {TOMAS} from '../tomas';

type Corte = {src: string; ini: number; fin: number; nombre: string; nota: string; color: string};

const titulo = (archivo: string) =>
  archivo.replace(/^.*\//, '').replace(/\.[a-z0-9]+$/i, '').replace(/^\d+[-_ ]*/, '').replace(/[-_]+/g, ' ').replace(/^./, (c) => c.toUpperCase());

export type PropsTemas = {tomas: string[]; dur: number};

/** Montaje de temas. `t0` = cuándo empieza, `dur` = cuánto dura (s locales del padre). */
export const MontajeTemas: React.FC<{t: number; t0: number; dur: number; tomas?: string[]; duraciones?: Record<string, number>}> = ({t, t0, dur, tomas = [], duraciones = {}}) => {
  const tl = t - t0;
  if (tl < 0 || tl > dur) return null;
  const cortes: Corte[] = tomas.length
    ? tomas.map((f) => ({src: f, ini: 0.2, fin: Math.min(2.6, (duraciones[f] ?? 2.6) - 0.1), nombre: titulo(f), nota: 'tu estilo', color: C.azul400}))
    : TOMAS.temas.cortes.map((c) => ({src: TOMAS.temas.src, ...c}));
  // Cada tramo ocupa una parte del montaje proporcional a su largo (se acelera o frena parejo).
  const total = cortes.reduce((a, c) => a + (c.fin - c.ini), 0);
  let acc = 0;
  let i = 0;
  for (; i < cortes.length - 1; i++) {
    const d = ((cortes[i].fin - cortes[i].ini) / total) * dur;
    if (tl < acc + d) break;
    acc += d;
  }
  const c = cortes[i];
  const d = ((c.fin - c.ini) / total) * dur;
  const k = prog(tl, 0, 0.3);
  const fuera = prog(tl, dur - 0.25, 0.25, forma);
  const kc = prog(tl, acc, 0.28, resorte);
  const esImagen = /\.(png|jpe?g)$/i.test(c.src);
  const W = 1490;
  const H = 838;
  return (
    <AbsoluteFill style={{opacity: Math.min(k, 1 - fuera)}}>
      <div style={{position: 'absolute', left: (1920 - W) / 2, top: 34, width: W, height: H, borderRadius: 18, overflow: 'hidden', background: '#05070f',
        border: `3px solid ${c.color}`, boxShadow: `0 30px 90px rgba(0,0,0,.7), 0 0 70px ${c.color}44`, transform: `scale(${0.96 + 0.04 * k})`}}>
        {esImagen
          ? <Img src={staticFile(c.src)} style={{width: '100%', height: '100%', objectFit: 'cover'}} />
          : <Clip2D key={`${c.src}-${i}`} src={c.src} mapa={[[t0 + acc, c.ini], [t0 + acc + d, c.fin]]} />}
      </div>
      {/* rótulo del tramo: debajo de la ventana y por encima de la zona de subtítulos */}
      <div style={{position: 'absolute', left: 0, right: 0, top: 882, display: 'flex', justifyContent: 'center', alignItems: 'center', gap: 16,
        opacity: Math.min(1, kc * 1.4), transform: `translateY(${(1 - kc) * 10}px)`}}>
        <div style={{padding: '5px 20px', borderRadius: 999, background: c.color, color: '#04050A', fontFamily: F.display, fontWeight: 800, fontSize: 30}}>{c.nombre}</div>
        <div style={{fontFamily: F.mono, fontSize: 26, color: C.tenue}}>{c.nota}</div>
      </div>
      {/* titular de entrada */}
      {tl < 1.7 && (
        <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', opacity: 1 - prog(tl, 1.3, 0.4, forma)}}>
          <div style={{padding: '22px 52px', background: 'rgba(4,5,10,.82)', borderRadius: 26, border: `2px solid ${C.azul400}`, boxShadow: `0 0 80px ${C.azul400}55`, marginTop: -120}}>
            <Palabras texto="Personaliza todo." t={tl} t0={0.05} tam={110} color={C.blanco} resaltar={['todo']} colorResalte={C.carmesi400} />
          </div>
        </AbsoluteFill>
      )}
    </AbsoluteFill>
  );
};

/** Composición suelta del montaje (para revisar/alimentar con tomas nuevas). */
export const Temas: React.FC<PropsTemas> = ({tomas, dur}) => {
  const t = useCurrentFrame() / FPS;
  return <AbsoluteFill style={{background: '#04050A'}}><MontajeTemas t={t} t0={0} dur={dur} tomas={tomas} /></AbsoluteFill>;
};

export const NOMBRES_TEMAS = TOMAS.temas.cortes.map((x) => x.nombre);
