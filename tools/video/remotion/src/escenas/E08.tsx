// Escena 08 · Más allá de CoDi: monitor 3D con los conectores de pago; las herramientas salen
// de la pantalla como tarjetas (CLABE, referencias, CEP de Banxico, complemento de pago SAT).
import React from 'react';
import {AbsoluteFill} from 'remotion';
import {Fondo} from '../comp/efectos';
import {Chip, Kicker} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, F, forma, prog, resorte} from '../marca';
import {EscenaDispositivo} from '../three/Escenario';
import {TOMAS} from '../tomas';

const Herramienta: React.FC<{t: number; t0: number; i: number; titulo: string; sub: string; mono?: string; color: string}> = ({t, t0, i, titulo, sub, mono, color}) => {
  const k = prog(t, t0, 0.7, resorte);
  if (k <= 0) return null;
  return (
    <div style={{width: 640, padding: '20px 26px', borderRadius: 18, background: 'rgba(10,14,28,.9)', border: `2px solid ${color}`,
      boxShadow: `0 20px 50px rgba(0,0,0,.55), 0 0 40px ${color}33`, transform: `translate3d(${(1 - k) * 700}px, 0, ${(1 - k) * -600}px) rotateY(${(1 - k) * -70 + 10}deg)`,
      opacity: Math.min(1, k * 1.5)}}>
      <div style={{display: 'flex', alignItems: 'center', gap: 14}}>
        <div style={{width: 40, height: 40, borderRadius: 10, background: `${color}33`, border: `2px solid ${color}`, color, fontFamily: F.display, fontWeight: 800, fontSize: 22,
          display: 'flex', alignItems: 'center', justifyContent: 'center'}}>{i + 1}</div>
        <div style={{fontFamily: F.display, fontWeight: 700, fontSize: 38, color: C.blanco}}>{titulo}</div>
      </div>
      <div style={{fontFamily: F.texto, fontSize: 25, color: C.tenue, marginTop: 8}}>{sub}</div>
      {mono && <div style={{fontFamily: F.mono, fontSize: 24, color, marginTop: 8}}>{mono}</div>}
    </div>
  );
};

export const E08: React.FC = () => {
  const {t, m, dur} = useEscena('08');
  const c = TOMAS.conectores;
  return (
    <AbsoluteFill>
      <Fondo />
      <EscenaDispositivo tipo="monitor" src={c.src} opacidad={prog(t, 0, 0.4)}
        tramos={[
          {desde: 0, hasta: m.clabe, srcIni: c.ini, srcFin: c.clabe},
          {desde: m.clabe, hasta: m.fuente, srcIni: c.clabe, srcFin: c.rep},
          {desde: m.fuente, hasta: dur, srcIni: c.rep, srcFin: c.fin},
        ]}
        claves={[
          {t: 0, pos: [-3.6, 2.6, 8.6], mira: [-2.0, 1.9, 0], fov: 32},
          {t: m.clabe, pos: [-2.4, 2.3, 8.2], mira: [-2.1, 1.9, 0], fov: 32},
          {t: dur, pos: [-1.2, 2.1, 7.7], mira: [-2.15, 1.9, 0], fov: 32},
        ]} />
      <div style={{position: 'absolute', left: 96, top: 84}}>
        <Kicker texto="Más allá de CoDi · conectores de pago" t={t} t0={0.2} />
      </div>
      <AbsoluteFill style={{perspective: 1600}}>
        <div style={{position: 'absolute', left: 96, top: 150, display: 'flex', flexDirection: 'column', gap: 18, transformStyle: 'preserve-3d'}}>
          <Herramienta t={t} t0={m.clabe} i={0} titulo="Validador de CLABE" sub="18 dígitos, banco, plaza y dígito verificador" color={C.azul400} />
          <Herramienta t={t} t0={m.referencias} i={1} titulo="Referencias bancarias" sub="Para depósitos y transferencias identificables" color={C.azul200} />
          <Herramienta t={t} t0={m.cep} i={2} titulo="CEP de Banxico" sub="Comprobante Electrónico de Pago (SPEI)" color={C.carmesi400} />
          <Herramienta t={t} t0={m.sat} i={3} titulo="Complemento de pago" sub="Borrador del REP 2.0 para el SAT" color={C.aviso} />
        </div>
      </AbsoluteFill>
      <div style={{position: 'absolute', left: 96, top: 850 - 18, opacity: 1 - prog(t, dur - 0.3, 0.3, forma)}}>
        <Chip texto="Cada herramienta con su fuente oficial" icono="§" t={t} t0={m.fuente} color={C.ok} tam={28} />
      </div>
    </AbsoluteFill>
  );
};
