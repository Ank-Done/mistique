// Escena 06 · Escuela y restaurante: «drop» musical con explosión de pixeles, montaje de temas
// («Personaliza todo»), y luego una laptop (escuela) y una terminal punto de venta (restaurante) en 3D.
import {ThreeCanvas} from '@remotion/three';
import React, {useMemo} from 'react';
import {AbsoluteFill, Sequence} from 'remotion';
import {Fondo} from '../comp/efectos';
import {Chispas, Mascota} from '../comp/Mascota';
import {Chip, Ficticio, Tercio} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, FPS, forma, prog} from '../marca';
import {Camara, Estudio, FuenteClip, Laptop, Tableta, useLienzo} from '../three/kit';
import {TOMAS} from '../tomas';
import {MontajeTemas} from './Temas';

const Mundo: React.FC<{t0: number; m: Record<string, number>; dur: number}> = ({t0, m, dur}) => {
  const lE = useLienzo(1920, 1080);
  const lR = useLienzo(1920, 1080);
  const dE = useMemo(() => [{lienzo: lE}], [lE]);
  const dR = useMemo(() => [{lienzo: lR}], [lR]);
  const e = TOMAS.escuela;
  const r = TOMAS.restaurante;
  const tr = m.restaurante - t0 - 0.3;
  const fin = dur - t0;
  return (
    <>
      <Camara claves={[
        {t: 0, pos: [-2.6, 2.7, 7.2], mira: [-4.0, 1.1, 0], fov: 34},
        {t: tr - 0.6, pos: [-3.4, 2.0, 5.6], mira: [-4.05, 1.15, 0], fov: 34},
        {t: tr + 0.7, pos: [3.4, 2.7, 6.6], mira: [2.2, 1.5, 0], fov: 34},
        {t: fin, pos: [2.7, 2.3, 5.9], mira: [2.25, 1.55, 0], fov: 34},
      ]} />
      <Estudio />
      <FuenteClip src={e.src} tramos={[{desde: 0, hasta: tr, srcIni: e.ini, srcFin: e.fin}]} destinos={dE} />
      <FuenteClip src={r.src} tramos={[{desde: tr, hasta: fin, srcIni: r.ini, srcFin: r.fin}]} destinos={dR} />
      <Laptop tex={lE.tex} position={[-3.2, 0, -0.3]} rotation={[0, 0.18, 0]} />
      <Tableta tex={lR.tex} position={[3.2, 0, 0]} rotation={[0, -0.2, 0]} ancho={3.3} />
    </>
  );
};

export const E06: React.FC = () => {
  const {t, m, dur, L} = useEscena('06');
  const drop = 0.25;
  const finTemas = Math.max(drop + 2.2, m.escuela - 0.45);
  const t3d = finTemas - 0.6; // la escena 3D entra por debajo del montaje antes de que éste salga
  const flash = Math.max(0, 1 - Math.abs(t - drop) / 0.18);
  return (
    <AbsoluteFill>
      <Fondo />
      {/* drop: la mascota estalla */}
      {t < drop + 0.6 && (
        <AbsoluteFill>
          <Mascota t={t} tam={20} x={960} y={520} claves={[{t: 0, forma: 'plato'}]} opacidad={1 - prog(t, drop - 0.05, 0.1)} />
          <Chispas t={t} t0={drop} x={960} y={520} n={90} radio={1100} tam={22} dur={0.8} />
        </AbsoluteFill>
      )}
      <MontajeTemas t={t} t0={drop + 0.1} dur={finTemas - drop - 0.1} tomas={L.medios?.temas ?? []} duraciones={L.medios?.duraciones} />
      <Sequence from={Math.round(t3d * FPS)} layout="none">
        <AbsoluteFill style={{opacity: prog(t, t3d, 0.35)}}>
          <ThreeCanvas width={1920} height={1080} gl={{antialias: true}} camera={{fov: 34, near: 0.1, far: 80}}>
            <color attach="background" args={['#05070f']} />
            <fog attach="fog" args={['#05070f', 10, 28]} />
            <Mundo t0={t3d} m={m} dur={dur} />
          </ThreeCanvas>
          <AbsoluteFill style={{background: 'radial-gradient(ellipse at 50% 45%, transparent 52%, rgba(0,0,0,.6) 100%)'}} />
        </AbsoluteFill>
      </Sequence>
      {t > t3d && (
        <>
          <Tercio titulo="Escuela · colegiaturas" sub="Cada tutor recibe su cobro CoDi en el celular" t={t} t0={m.escuela} t1={m.restaurante - 0.2} acento={C.aviso} />
          <div style={{position: 'absolute', left: 96, top: 250}}>
            <Chip texto="Sin comisión de tarjeta" icono="✓" t={t} t0={m.comision} t1={m.restaurante - 0.2} color={C.ok} />
          </div>
          <Tercio titulo="Restaurante" sub="La cuenta sale con su QR CoDi" t={t} t0={m.restaurante} t1={dur - 0.1} acento={C.carmesi400} />
          <div style={{position: 'absolute', left: 96, top: 250, display: 'flex', flexDirection: 'column', gap: 14, alignItems: 'flex-start'}}>
            <Chip texto="El inventario baja solo" icono="↓" t={t} t0={m.inventario} t1={dur - 0.1} color={C.azul400} />
            <Chip texto="Mesa libre al pagar" icono="✓" t={t} t0={m.mesa} t1={dur - 0.1} color={C.ok} />
          </div>
          <Ficticio opacidad={prog(t, t3d + 0.3, 0.4)} estilo={{right: 170}} />
          <Mascota t={t} tam={6} x={1830} y={130} opacidad={prog(t, t3d + 0.2, 0.4)}
            claves={[{t: 0, forma: 'birrete'}, {t: m.restaurante - 0.2, forma: 'plato'}]} />
        </>
      )}
      {/* destello del drop: azul de marca y tenue (antes era blanco y se leía como un cuadro quemado) */}
      {flash > 0 && <AbsoluteFill style={{background: C.azul400, opacity: flash * 0.3, mixBlendMode: 'screen'}} />}
    </AbsoluteFill>
  );
};
