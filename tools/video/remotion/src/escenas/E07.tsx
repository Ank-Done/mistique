// Escena 07 · A domicilio: la mascota se vuelve camioneta y cruza la pantalla; laptop 3D con el
// mapa de solicitudes, ruta del día y cobro CoDi en la puerta; pines de pixel alrededor.
import React from 'react';
import {AbsoluteFill} from 'remotion';
import {Fondo} from '../comp/efectos';
import {Mascota} from '../comp/Mascota';
import {Chip, Ficticio, Palabras, Tercio} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, azar, forma, lerp, prog, resorte} from '../marca';
import {EscenaDispositivo} from '../three/Escenario';
import {TOMAS} from '../tomas';

const Pin: React.FC<{x: number; y: number; t: number; t0: number; color: string; tam?: number}> = ({x, y, t, t0, color, tam = 7}) => {
  const k = prog(t, t0, 0.5, resorte);
  if (k <= 0) return null;
  const g = ['..xxxx..', '.xxxxxx.', 'xxx..xxx', 'xxx..xxx', '.xxxxxx.', '..xxxx..', '...xx...', '...xx...'];
  return (
    <svg width={8 * tam} height={8 * tam} shapeRendering="crispEdges" style={{position: 'absolute', left: x, top: y - (1 - k) * 60 + Math.sin(t * 2 + x) * 6, opacity: k,
      filter: `drop-shadow(0 0 10px ${color})`}}>
      {g.flatMap((f, j) => [...f].map((ch, i) => (ch === 'x' ? <rect key={`${i}-${j}`} x={i * tam} y={j * tam} width={tam} height={tam} fill={color} /> : null)))}
    </svg>
  );
};

export const E07: React.FC = () => {
  const {t, m, dur} = useEscena('07');
  const c = TOMAS.domicilio;
  const cruza = prog(t, 0, 1.4, forma);
  const t3 = 0.9;
  return (
    <AbsoluteFill>
      <Fondo tono="azul" />
      <EscenaDispositivo tipo="laptop" src={c.src} opacidad={prog(t, t3, 0.5)}
        tramos={[
          {desde: 0, hasta: m.ruta, srcIni: c.ini, srcFin: c.ruta},
          {desde: m.ruta, hasta: m.puerta, srcIni: c.ruta, srcFin: c.puerta},
          {desde: m.puerta, hasta: m.actualiza, srcIni: c.puerta, srcFin: c.pagado},
          {desde: m.actualiza, hasta: dur, srcIni: c.pagado, srcFin: c.fin},
        ]}
        claves={[
          {t: 0, pos: [2.4, 1.2, 7.4], mira: [-0.5, 1.0, 0], fov: 34},
          {t: m.ruta, pos: [0.4, 2.4, 5.9], mira: [-0.75, 1.1, 0], fov: 34},
          {t: m.puerta, pos: [-1.4, 2.0, 5.2], mira: [-0.75, 1.12, 0], fov: 34},
          {t: dur, pos: [-0.6, 2.4, 5.4], mira: [-0.75, 1.1, 0], fov: 34},
        ]} />
      {/* La camioneta cruza */}
      {cruza < 1 && (
        <>
          <Mascota t={t} tam={12} x={lerp(-200, 2150, cruza)} y={560} claves={[{t: 0, forma: 'blob'}, {t: 0.05, forma: 'camioneta'}]} dur={0.35} rebote={false} />
          {Array.from({length: 10}, (_, i) => (
            <div key={i} style={{position: 'absolute', left: lerp(-200, 2150, cruza) - 160 - i * 46, top: 600 + (azar(i) - 0.5) * 30, width: 22 - i * 1.6, height: 22 - i * 1.6,
              background: i % 2 ? C.azul200 : C.azul400, opacity: 1 - i / 10}} />
          ))}
          <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', opacity: 1 - prog(t, t3, 0.4)}}>
            <div style={{marginTop: -320}}>
              <Palabras texto="¿Y si vas a casa del cliente?" t={t} t0={0.05} tam={84} resaltar={['casa']} />
            </div>
          </AbsoluteFill>
        </>
      )}
      <Ficticio opacidad={prog(t, t3 + 0.3, 0.4)} estilo={{right: 170}} />
      <Tercio titulo="Servicios a domicilio" sub="Mapa de solicitudes · técnico · ruta del día" t={t} t0={m.mapa - 0.2} t1={m.puerta} />
      <div style={{position: 'absolute', left: 96, top: 250, display: 'flex', flexDirection: 'column', gap: 16, alignItems: 'flex-start'}}>
        <Chip texto="Ruta del día" icono="↝" t={t} t0={m.ruta} t1={dur - 0.1} color={C.azul400} />
        <Chip texto="Cobro CoDi en la puerta" icono="◉" t={t} t0={m.puerta} t1={dur - 0.1} color={C.carmesi400} />
        <Chip texto="El mapa se actualiza solo" icono="✓" t={t} t0={m.actualiza} t1={dur - 0.1} color={C.ok} />
      </div>
      {[[1790, 120, 0], [1830, 330, 1], [1800, 560, 2], [120, 560, 3], [250, 720, 4]].map(([x, y, i]) => (
        <Pin key={i} x={x} y={y} t={t} t0={m.mapa + i * 0.25} color={i === 4 ? C.ok : i % 2 ? C.carmesi400 : C.azul400} />
      ))}
    </AbsoluteFill>
  );
};
