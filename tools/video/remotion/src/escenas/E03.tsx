// Escena 03 · Crea tu Mistique: revelación de marca, la mascota cambia de forma, y el asistente
// /crear en una laptop 3D con preguntas y plugins flotando.
import {ThreeCanvas} from '@remotion/three';
import React, {useMemo} from 'react';
import {AbsoluteFill, Sequence, useCurrentFrame} from 'remotion';
import {Fondo} from '../comp/efectos';
import {Chispas, Mascota} from '../comp/Mascota';
import {Chip, Kicker, Palabras} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, F, FPS, GRAD, forma, lerp, prog, resorte, sale, ventana} from '../marca';
import {Camara, Estudio, FuenteClip, Laptop, useLienzo} from '../three/kit';
import {TOMAS} from '../tomas';

export const Emblema: React.FC<{tam?: number; estilo?: React.CSSProperties}> = ({tam = 120, estilo}) => (
  <div style={{width: tam, height: tam, borderRadius: tam * 0.26, background: GRAD, display: 'flex', alignItems: 'center', justifyContent: 'center',
    boxShadow: `0 0 ${tam * 0.5}px ${C.azul400}66, inset 0 2px 0 rgba(255,255,255,.25)`, ...estilo}}>
    <svg width={tam * 0.62} height={tam * 0.62} viewBox="0 0 100 100">
      <path d="M14 82 V22 L50 58 L86 22 V82" fill="none" stroke={C.blanco} strokeWidth={13} strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  </div>
);

const Laptop3D: React.FC<{t0: number; dur: number; m: Record<string, number>}> = ({t0, dur, m}) => {
  const lienzo = useLienzo(1920, 1080);
  const destinos = useMemo(() => [{lienzo}], [lienzo]);
  const c = TOMAS.crear;
  const a = 0;
  const pl = m.plugins - t0 - 0.5;
  const fin = dur - t0;
  return (
    <>
      <Camara claves={[
        {t: 0, pos: [-0.6, 3.6, 9.5], mira: [-0.9, 1.0, 0], fov: 34},
        {t: 2.6, pos: [-2.0, 2.4, 6.2], mira: [-0.75, 1.15, 0], fov: 34},
        {t: pl, pos: [0.6, 2.1, 5.2], mira: [-0.65, 1.2, 0], fov: 34},
        {t: fin, pos: [-0.2, 1.8, 4.6], mira: [-0.6, 1.22, 0], fov: 34},
      ]} />
      <Estudio />
      <FuenteClip src={c.src} tramos={[{desde: a, hasta: pl, srcIni: c.ini, srcFin: 21.0}, {desde: pl, hasta: fin, srcIni: 21.0, srcFin: c.fin}]} destinos={destinos} />
      <Laptop tex={lienzo.tex} position={[0, 0, -0.6]} apertura={prog(useCurrentFrame() / FPS, 0.1, 1.3)} />
    </>
  );
};

export const E03: React.FC = () => {
  const {t, m, dur} = useEscena('03');
  const t3d = m.preguntas - 0.6;
  const salidaLogo = prog(t, t3d - 0.2, 0.6, forma);
  const ciclo = m.forma;
  const preguntas = ['¿Agendas citas?', '¿Cobras mensualidades?', '¿Vas a domicilio?'];
  const pasoP = Math.max(0.7, (m.plugins - m.preguntas) / 3.4);
  const plugins = ['Agenda', 'Mapa de solicitudes', 'Caja CoDi', 'Cuentas por cobrar', 'Comprobantes'];
  return (
    <AbsoluteFill>
      <Fondo intensidad={1} />
      {/* Revelación de marca */}
      {salidaLogo < 1 && (
        <AbsoluteFill style={{opacity: 1 - salidaLogo, transform: `scale(${1 + salidaLogo * 0.3})`}}>
          <Chispas t={t} t0={0.05} x={960} y={420} n={50} radio={600} tam={16} />
          <div style={{position: 'absolute', left: 0, right: 0, top: 250, display: 'flex', justifyContent: 'center', alignItems: 'center', gap: 40}}>
            <Emblema tam={170} estilo={{transform: `scale(${prog(t, 0.05, 0.6, resorte)}) rotate(${(1 - prog(t, 0.05, 0.8)) * -90}deg)`}} />
            <div style={{fontFamily: F.display, fontWeight: 800, fontSize: 200, letterSpacing: -6, lineHeight: 1,
              background: `linear-gradient(100deg, ${C.blanco} 30%, ${C.azul200} 60%, ${C.carmesi400})`, WebkitBackgroundClip: 'text', WebkitTextFillColor: 'transparent',
              clipPath: `inset(0 ${(1 - prog(t, 0.25, 0.9)) * 100}% 0 0)`}}>Mistique</div>
          </div>
          <div style={{position: 'absolute', left: 0, right: 0, top: 500, display: 'flex', justifyContent: 'center'}}>
            <Palabras texto="Una plataforma de cobro con CoDi" t={t} t0={m.hicimos + 0.9} tam={58} peso={600} fuente={F.texto} color={C.tenue} resaltar={['codi']} />
          </div>
          <div style={{position: 'absolute', left: 0, right: 0, top: 600, display: 'flex', justifyContent: 'center'}}>
            <Chip texto="CoDi · la red de pagos del Banco de México" t={t} t0={m.codi} color={C.azul400} tam={28} />
          </div>
          <div style={{position: 'absolute', left: 0, right: 0, top: 700, textAlign: 'center', fontFamily: F.display, fontWeight: 700, fontSize: 64,
            color: C.blanco, opacity: prog(t, ciclo, 0.4)}}>
            que <span style={{color: C.carmesi400}}>cambia de forma</span> según tu negocio
          </div>
          <Mascota t={t} tam={9} x={960} y={880} opacidad={prog(t, ciclo - 0.2, 0.3)}
            claves={[{t: 0, forma: 'blob'}, {t: ciclo, forma: 'cruz'}, {t: ciclo + 0.6, forma: 'birrete'}, {t: ciclo + 1.2, forma: 'plato'}, {t: ciclo + 1.8, forma: 'camioneta'}, {t: ciclo + 2.4, forma: 'blob'}]} dur={0.45} />
        </AbsoluteFill>
      )}

      {/* Asistente /crear en 3D */}
      <Sequence from={Math.round(t3d * FPS)} layout="none">
        <AbsoluteFill style={{opacity: prog(t, t3d, 0.5)}}>
          <ThreeCanvas width={1920} height={1080} gl={{antialias: true}} camera={{fov: 34, near: 0.1, far: 80}}>
            <color attach="background" args={['#05070f']} />
            <fog attach="fog" args={['#05070f', 10, 28]} />
            <Laptop3D t0={t3d} dur={dur} m={m} />
          </ThreeCanvas>
          <AbsoluteFill style={{background: 'radial-gradient(ellipse at 50% 45%, transparent 50%, rgba(0,0,0,.6) 100%)'}} />
        </AbsoluteFill>
      </Sequence>
      {t > t3d && (
        <>
          <div style={{position: 'absolute', left: 96, top: 84}}>
            <Kicker texto="Crea tu Mistique · /crear" t={t} t0={t3d + 0.3} />
          </div>
          <div style={{position: 'absolute', left: 96, top: 170, display: 'flex', flexDirection: 'column', gap: 18, alignItems: 'flex-start'}}>
            {preguntas.map((q, i) => (
              <Chip key={q} texto={q} t={t} t0={m.preguntas + 0.3 + i * pasoP} t1={m.plugins - 0.2} color={i === 2 ? C.carmesi400 : C.azul400} tam={32} />
            ))}
          </div>
          <div style={{position: 'absolute', left: 96, top: 170, display: 'flex', flexDirection: 'column', gap: 14, alignItems: 'flex-start'}}>
            {plugins.map((p, i) => (
              <Chip key={p} texto={p} icono="✓" t={t} t0={m.plugins + i * 0.22} t1={dur - 0.2} color={C.ok} tam={28} />
            ))}
          </div>
          {t > m.porque - 0.1 && (
            <div style={{position: 'absolute', left: 96, top: 520, opacity: ventana(t, m.porque, dur, 0.4, 0.3)}}>
              <Chip texto="…y te explica por qué" t={t} t0={m.porque} color={C.aviso} tam={28} />
            </div>
          )}
        </>
      )}
    </AbsoluteFill>
  );
};
