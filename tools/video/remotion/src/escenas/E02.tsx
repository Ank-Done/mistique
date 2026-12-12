// Escena 02 · El problema: tres pantallas flotantes (hospital, escuela, restaurante) con tomas
// reales; luego una lluvia de tickets y el sello «a mano».
import React from 'react';
import {AbsoluteFill} from 'remotion';
import {Clip2D} from '../comp/Clip';
import {Fondo} from '../comp/efectos';
import {Mascota} from '../comp/Mascota';
import {Kicker, Palabras} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, F, FPS, azar, forma, lerp, prog, resorte, sale} from '../marca';
import {TOMAS} from '../tomas';

const T = TOMAS.problema;

type Panel = {id: string; t0: number; seg: readonly [number, number]; titulo: string; dolor: string; forma: 'cruz' | 'birrete' | 'plato'; color: string};

const Pantalla: React.FC<{p: Panel; t: number; idx: number; siguientes: number[]; mano: number}> = ({p, t, idx, siguientes, mano}) => {
  const k = prog(t, p.t0 - 0.35, 0.7, sale);
  if (k <= 0) return null;
  // posición: activa al centro; al pasar a la siguiente se va a un costado, inclinada y atrás
  const atras = siguientes.reduce((a, t1) => a + prog(t, t1 - 0.35, 0.75, forma), 0);
  const lado = idx % 2 === 0 ? -1 : 1;
  const x = lerp(0, lado * 620, Math.min(1, atras)) + (1 - k) * 700;
  const y = lerp(-40, -170 - atras * 30, Math.min(1, atras));
  const z = lerp(0, -650 - atras * 200, Math.min(1, atras));
  const ry = lerp((1 - k) * -35, -lado * 32, Math.min(1, atras));
  const fuera = prog(t, mano, 0.8, forma);
  const w = 1120;
  const h = 630;
  const rate = Math.max(0.6, (p.seg[1] - p.seg[0]) / 4.2);
  return (
    <div style={{position: 'absolute', left: 960 - w / 2, top: 470 - h / 2, width: w, height: h,
      transform: `translate3d(${x}px, ${y + fuera * -120}px, ${z - fuera * 900}px) rotateY(${ry}deg) rotateX(${4 + fuera * 10}deg)`,
      opacity: k * (1 - fuera * 0.85), filter: atras > 0.01 ? `brightness(${1 - 0.4 * Math.min(1, atras)})` : undefined}}>
      <div style={{position: 'absolute', inset: -14, borderRadius: 26, background: '#0b0f1c', border: '1px solid #2a345a', boxShadow: `0 50px 120px rgba(0,0,0,.65), 0 0 70px ${p.color}2e`}} />
      <div style={{position: 'absolute', inset: 0, borderRadius: 14, overflow: 'hidden', background: '#000'}}>
        <Clip2D src={T.src} mapa={[[p.t0 - 0.35, p.seg[0]], [p.t0 - 0.35 + (p.seg[1] - p.seg[0]) / rate, p.seg[1]]]} />
        <div style={{position: 'absolute', inset: 0, background: 'linear-gradient(120deg, rgba(255,255,255,.08), transparent 35%)'}} />
      </div>
      {/* rótulo */}
      <div style={{position: 'absolute', left: -14, bottom: -118, display: 'flex', alignItems: 'center', gap: 22, opacity: prog(t, p.t0, 0.5) * (1 - Math.min(1, atras * 2))}}>
        <div style={{width: 76, height: 76, position: 'relative'}}>
          <Mascota t={t} claves={[{t: 0, forma: p.forma}]} tam={4.6} x={38} y={38} rebote={false} brillo={false} />
        </div>
        <div>
          <div style={{fontFamily: F.display, fontWeight: 700, fontSize: 46, color: C.blanco}}>{p.titulo}</div>
          <div style={{fontFamily: F.texto, fontSize: 28, color: p.color, fontWeight: 600}}>{p.dolor}</div>
        </div>
      </div>
    </div>
  );
};

const Tickets: React.FC<{t: number; t0: number}> = ({t, t0}) => {
  if (t < t0) return null;
  return (
    <>
      {Array.from({length: 26}, (_, i) => {
        const d = t0 + i * 0.07;
        const k = prog(t, d, 0.9, sale);
        if (k <= 0) return null;
        const x = 380 + azar(i) * 1160;
        const yFin = 640 + azar(i * 3) * 160 - (i % 5) * 14;
        const rot = (azar(i * 7) - 0.5) * 60;
        return (
          <div key={i} style={{position: 'absolute', zIndex: 1, left: x, top: lerp(-300, yFin, k), width: 150, height: 210, background: '#F2F4FA', borderRadius: 6,
            transform: `rotate(${rot * (1 - k * 0.5)}deg) rotateX(${(1 - k) * 60}deg)`, boxShadow: '0 12px 24px rgba(0,0,0,.45)', padding: 14,
            fontFamily: F.mono, fontSize: 13, color: '#56679E', overflow: 'hidden'}}>
            <div style={{fontWeight: 800, color: '#0A1240', fontSize: 15}}>TICKET #{1000 + i * 37}</div>
            {Array.from({length: 7}, (_, j) => <div key={j} style={{height: 6, width: `${40 + azar(i * 11 + j) * 55}%`, background: '#C9D0E6', margin: '9px 0', borderRadius: 3}} />)}
            <div style={{fontWeight: 800, color: '#0A1240'}}>${(azar(i * 5) * 2000 + 100).toFixed(2)}</div>
          </div>
        );
      })}
    </>
  );
};

export const E02: React.FC = () => {
  const {t, m, dur} = useEscena('02');
  const paneles: Panel[] = [
    {id: 'h', t0: m.hospital, seg: T.hospital, titulo: 'Hospital', dolor: 'Comisión en cada consulta', forma: 'cruz', color: C.carmesi400},
    {id: 'e', t0: m.escuela, seg: T.escuela, titulo: 'Escuela', dolor: 'Colegiaturas vencidas y recargos', forma: 'birrete', color: C.aviso},
    {id: 'r', t0: m.restaurante, seg: T.restaurante, titulo: 'Restaurante', dolor: 'Filas para pagar', forma: 'plato', color: C.azul400},
  ];
  const sello = prog(t, m.mano + 1.0, 0.45, resorte);
  return (
    <AbsoluteFill>
      <Fondo tono="carmesi" intensidad={0.8} />
      <div style={{position: 'absolute', left: 96, top: 72}}>
        <Kicker texto="El problema" t={t} t0={0.1} color={C.carmesi200} />
      </div>
      <AbsoluteFill style={{perspective: 1800, perspectiveOrigin: '50% 40%'}}>
        {paneles.map((p, i) => <Pantalla key={p.id} p={p} t={t} idx={i} siguientes={paneles.slice(i + 1).map((q) => q.t0)} mano={m.mano - 0.2} />)}
      </AbsoluteFill>
      <Tickets t={t} t0={m.mano - 0.1} />
      <div style={{position: 'absolute', zIndex: 5, left: 0, right: 0, top: 230, opacity: prog(t, m.mano + 0.2, 0.4) * (1 - prog(t, dur - 0.4, 0.3))}}>
        <Palabras texto="Y al final del día… conciliar todo" t={t} t0={m.mano + 0.2} tam={84} />
      </div>
      {sello > 0 && (
        <div style={{position: 'absolute', zIndex: 6, left: 960, top: 470, transform: `translate(-50%, -50%) rotate(-9deg) scale(${2.4 - 1.4 * sello})`, opacity: Math.min(1, sello * 1.5),
          border: `10px solid ${C.carmesi}`, borderRadius: 20, padding: '6px 40px', fontFamily: F.display, fontWeight: 900, fontSize: 150, letterSpacing: 10,
          color: C.carmesi, textShadow: `0 0 30px ${C.carmesi}66`, background: 'rgba(4,5,10,.55)'}}>
          A MANO
        </div>
      )}
      <Mascota t={t} claves={[{t: 0, forma: 'blob'}]} tam={8} x={1690} y={860} opacidad={prog(t, m.mano + 0.6, 0.4)} />
      {/* gotas de sudor de la mascota */}
      {[0, 1].map((i) => {
        const k = ((t - m.mano - 0.8 - i * 0.5) % 1.0 + 1) % 1.0;
        return t > m.mano + 0.8 ? <div key={i} style={{position: 'absolute', left: 1770 + i * 18, top: 770 + k * 50, width: 10, height: 14, borderRadius: '50% 50% 50% 50% / 60% 60% 40% 40%',
          background: C.azul200, opacity: 1 - k}} /> : null;
      })}
    </AbsoluteFill>
  );
};
