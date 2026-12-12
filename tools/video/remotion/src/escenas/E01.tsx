// Escena 01 · Gancho: la mascota se arma de pixeles; «¿Cuánto te cuesta cobrar?»;
// una tarjeta genérica gira y aparece el «2–4 %» gigante que se rompe en esquirlas.
import React from 'react';
import {AbsoluteFill} from 'remotion';
import {Fondo} from '../comp/efectos';
import {Chispas, Mascota} from '../comp/Mascota';
import {Palabras, Rompible} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, F, GRAD, forma, lerp, prog, resorte, sale} from '../marca';

/** Tarjeta de crédito genérica (sin marca) en CSS 3D. */
const Tarjeta: React.FC<{t: number; t0: number; sale1: number}> = ({t, t0, sale1}) => {
  const k = prog(t, t0, 0.9, sale);
  const s = prog(t, sale1, 0.5, forma);
  if (k <= 0 || s >= 1) return null;
  const giro = lerp(-160, -18, k) + Math.sin(t * 1.4) * 6;
  return (
    <div style={{position: 'absolute', left: 1180, top: 250, perspective: 1600, opacity: 1 - s}}>
      <div style={{width: 560, height: 352, borderRadius: 28, transform: `translateY(${(1 - k) * 300 + s * -200}px) rotateY(${giro}deg) rotateX(14deg) rotateZ(-8deg)`,
        background: `linear-gradient(135deg, #1b2240, #0b0f1f 60%), ${GRAD}`, border: '1px solid rgba(169,189,255,.25)',
        boxShadow: `0 40px 80px rgba(0,0,0,.6), 0 0 60px ${C.azul400}33`, position: 'relative', overflow: 'hidden', fontFamily: F.mono, color: C.tenue}}>
        <div style={{position: 'absolute', inset: 0, background: `linear-gradient(115deg, transparent 30%, rgba(255,255,255,.14) 45%, transparent 60%)`,
          transform: `translateX(${(t * 160) % 1200 - 600}px)`}} />
        <div style={{position: 'absolute', left: 40, top: 70, width: 74, height: 56, borderRadius: 10, background: 'linear-gradient(135deg,#e9d38a,#a98b3a)'}} />
        <div style={{position: 'absolute', left: 40, top: 170, fontSize: 36, letterSpacing: 6, color: C.blanco}}>•••• •••• •••• 2026</div>
        <div style={{position: 'absolute', left: 40, bottom: 34, fontSize: 22, letterSpacing: 3}}>TARJETA</div>
        <div style={{position: 'absolute', right: 34, bottom: 26, fontSize: 64, fontWeight: 800, fontFamily: F.display, color: C.carmesi400}}>%</div>
      </div>
    </div>
  );
};

export const E01: React.FC = () => {
  const {t, m, dur} = useEscena('01');
  const rompe = dur - 0.6;
  // La mascota aparece en el centro y luego se va a una esquina a «mirar» la pregunta.
  const aMesa = prog(t, m.pregunta - 0.25, 0.8, forma);
  const mx = lerp(960, 250, aMesa);
  const my = lerp(520, 830, aMesa);
  const tam = lerp(22, 11, aMesa);
  const apareceM = prog(t, 0.15, 0.5, resorte);
  const fuera = prog(t, rompe - 0.1, 0.35, forma);
  return (
    <AbsoluteFill>
      <Fondo intensidad={prog(t, 0.1, 1.4)} />
      <Chispas t={t} t0={0.15} x={960} y={520} n={40} radio={420} tam={14} />
      <Mascota t={t} claves={[{t: 0, forma: 'blob'}, {t: m.tarjeta - 0.2, forma: 'moneda'}, {t: m.numero + 0.2, forma: 'blob'}]} tam={tam} x={mx} y={my}
        opacidad={apareceM * (1 - fuera)} estilo={{transform: `scale(${0.3 + 0.7 * apareceM})`}} />

      {/* Pregunta */}
      <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', opacity: 1 - prog(t, m.tarjeta - 0.4, 0.4, forma)}}>
        <div style={{transform: `translateY(${-60 - prog(t, m.vender - 0.2, 0.5) * 90}px)`}}>
          <Palabras texto="¿Cuánto te cuesta cobrar?" t={t} t0={m.pregunta} tam={132} resaltar={['cobrar']} />
        </div>
        <div style={{position: 'absolute', top: 600, display: 'flex', gap: 40, alignItems: 'baseline', fontFamily: F.display, fontWeight: 700, fontSize: 92}}>
          <span style={{position: 'relative', color: C.tenue, opacity: prog(t, m.vender, 0.4)}}>
            No vender
            <span style={{position: 'absolute', left: -8, right: -8, top: '54%', height: 10, background: C.carmesi, transform: `scaleX(${prog(t, m.vender + 0.45, 0.35)})`, transformOrigin: 'left'}} />
          </span>
          <span style={{color: C.azul400, opacity: prog(t, m.vender + 0.65, 0.3), transform: `scale(${0.6 + 0.4 * prog(t, m.vender + 0.65, 0.4, resorte)})`, display: 'inline-block',
            textShadow: `0 0 40px ${C.azul400}88`}}>cobrar.</span>
        </div>
      </AbsoluteFill>

      {/* Tarjeta + número */}
      <Tarjeta t={t} t0={m.tarjeta - 0.3} sale1={rompe} />
      <div style={{position: 'absolute', left: 130, top: 230, opacity: prog(t, m.tarjeta, 0.4) * (1 - prog(t, rompe, 0.3))}}>
        <Palabras texto="Cada pago con tarjeta se lleva" t={t} t0={m.tarjeta} tam={54} peso={600} color={C.tenue} alinear="left" fuente={F.texto} />
      </div>
      <div style={{position: 'absolute', left: 120, top: 300}}>
        <Rompible texto="2–4 %" t={t} t0={m.numero} rompe={rompe} tam={330} fondo={`linear-gradient(100deg, ${C.blanco} 20%, ${C.carmesi400} 95%)`} />
      </div>
      <div style={{position: 'absolute', left: 140, top: 660, fontFamily: F.texto, fontWeight: 600, fontSize: 44, color: C.carmesi200,
        opacity: prog(t, m.numero + 0.5, 0.4) * (1 - prog(t, rompe, 0.25))}}>
        de comisión. En cada cobro.
      </div>
      <Chispas t={t} t0={rompe} x={600} y={480} n={60} radio={900} tam={18} dur={1.0} colores={[C.carmesi400, C.blanco, C.azul400]} />
    </AbsoluteFill>
  );
};
