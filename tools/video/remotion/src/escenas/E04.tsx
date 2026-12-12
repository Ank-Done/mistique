// Escena 04 · Hospital: la mascota toma forma de cruz; monitor 3D con el tablero y la agenda;
// se agenda la cita y queda «por pagar».
import React from 'react';
import {AbsoluteFill} from 'remotion';
import {Fondo} from '../comp/efectos';
import {Mascota} from '../comp/Mascota';
import {Chip, Palabras, Tercio} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, forma, prog} from '../marca';
import {EscenaDispositivo} from '../three/Escenario';
import {TOMAS} from '../tomas';

export const E04: React.FC = () => {
  const {t, m, dur} = useEscena('04');
  const c = TOMAS.hospital;
  const intro = 1.3;
  const fueraIntro = prog(t, intro - 0.2, 0.5, forma);
  const pulso = 0.5 + 0.5 * Math.sin((t - m.falta) * 7);
  return (
    <AbsoluteFill>
      <Fondo />
      <EscenaDispositivo tipo="monitor" src={c.src} opacidad={prog(t, intro - 0.4, 0.6)}
        tramos={[
          {desde: 0, hasta: m.agendo, srcIni: c.ini, srcFin: c.modal},
          {desde: m.agendo, hasta: m.falta, srcIni: c.modal, srcFin: c.apartada},
          {desde: m.falta, hasta: dur, srcIni: c.apartada, srcFin: c.fin},
        ]}
        claves={[
          {t: 0, pos: [2.2, 3.1, 8.8], mira: [-0.8, 1.9, 0], fov: 32},
          {t: m.agendo, pos: [0.8, 2.6, 7.6], mira: [-1.0, 1.95, 0], fov: 32},
          {t: m.falta, pos: [-0.6, 2.2, 6.9], mira: [-1.05, 1.9, 0], fov: 32},
          {t: dur, pos: [-1.0, 2.1, 6.6], mira: [-1.05, 1.88, 0], fov: 32},
        ]} />
      {fueraIntro < 1 && (
        <AbsoluteFill style={{opacity: 1 - fueraIntro, justifyContent: 'center', alignItems: 'center'}}>
          <Mascota t={t} tam={16} x={960} y={420} claves={[{t: 0, forma: 'blob'}, {t: 0.1, forma: 'cruz'}]} dur={0.6} />
          <div style={{position: 'absolute', top: 620}}>
            <Palabras texto="Hoy es un hospital." t={t} t0={0.25} tam={110} resaltar={['hospital']} colorResalte={C.carmesi400} />
          </div>
        </AbsoluteFill>
      )}
      <Tercio titulo="Hospital Valle Alto" sub="Agenda de citas · consultorios · cobro de consultas" t={t} t0={intro + 0.2} t1={m.agendo + 1.6} />
      <div style={{position: 'absolute', left: 96, top: 230, display: 'flex', flexDirection: 'column', gap: 16, alignItems: 'flex-start'}}>
        <Chip texto="Nueva cita · mañana 10:00" icono="＋" t={t} t0={m.agendo} t1={dur - 0.1} color={C.azul400} />
        <Chip texto="Cita apartada" icono="✓" t={t} t0={m.agendo + 1.4} t1={dur - 0.1} color={C.ok} />
      </div>
      {t > m.falta - 0.1 && (
        <div style={{position: 'absolute', left: 96, top: 380, transform: `scale(${1 + 0.04 * pulso})`, transformOrigin: 'left center'}}>
          <Chip texto="Por pagar" icono="◔" t={t} t0={m.falta} color={C.aviso} tam={40} estilo={{boxShadow: `0 0 ${30 + 30 * pulso}px ${C.aviso}66`}} />
        </div>
      )}
    </AbsoluteFill>
  );
};
