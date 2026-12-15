// Escena 09 · Impacto: el tablero real en una pantalla inclinada + tipografía cinética con
// afirmaciones honestas (directo a la CLABE, en tiempo real, conciliado, sin comisión de tarjeta).
import React from 'react';
import {AbsoluteFill} from 'remotion';
import {Clip2D} from '../comp/Clip';
import {Fondo} from '../comp/efectos';
import {Mascota} from '../comp/Mascota';
import {Ficticio, Palabras} from '../comp/Texto';
import {useEscena} from '../datos';
import {Chip} from '../comp/Texto';
import {C, F, forma, lerp, prog, resorte, ventana} from '../marca';
import {TOMAS} from '../tomas';

const Linea: React.FC<{t: number; t0: number; signo: string; texto: string; color: string}> = ({t, t0, signo, texto, color}) => {
  const k = prog(t, t0, 0.5, resorte);
  if (k <= 0) return null;
  return (
    <div style={{display: 'flex', alignItems: 'center', gap: 22, opacity: Math.min(1, k * 1.4), transform: `translateX(${(1 - k) * -60}px)`}}>
      <div style={{width: 74, fontFamily: F.display, fontWeight: 800, fontSize: 76, color, textAlign: 'center', textShadow: `0 0 30px ${color}88`}}>{signo}</div>
      <div style={{fontFamily: F.display, fontWeight: 700, fontSize: 60, color: C.blanco}}>{texto}</div>
    </div>
  );
};

export const E09: React.FC = () => {
  const {t, m, dur, voz} = useEscena('09');
  const c = TOMAS.impacto;
  // Antes de la voz: «Córrelo donde quieras» (presentación pública → /descargas). Si el respiro se
  // encoge (narración más larga), el tramo se acorta solo y, si no cabe, desaparece.
  const v0 = voz[0];
  const hayDonde = v0 > 2.2;
  const p = TOMAS.presentacion;
  const d = TOMAS.descargas;
  const corte = v0 * 0.36;
  const enImpacto = prog(t, v0 - 0.35, 0.5, forma);
  const k = prog(t, 0, 0.9);
  const giro = lerp(-24, -14, prog(t, 0, dur, (x) => x));
  return (
    <AbsoluteFill>
      <Fondo tono="azul" />
      <AbsoluteFill style={{perspective: 1700}}>
        <div style={{position: 'absolute', left: 860, top: 150, width: 1000, height: 562, transform: `translateX(${(1 - k) * 400}px) rotateY(${giro}deg) rotateX(4deg)`,
          borderRadius: 16, overflow: 'hidden', border: '10px solid #121827', boxShadow: `0 60px 120px rgba(0,0,0,.7), 0 0 90px ${C.azul400}33`, opacity: k}}>
          <Clip2D src={c.src} mapa={[[hayDonde ? v0 - 0.4 : 0, c.ini], [dur, c.fin]]} />
          {hayDonde && enImpacto < 1 && (
            <AbsoluteFill style={{opacity: 1 - enImpacto}}>
              {t < corte
                ? <Clip2D key="p" src={p.src} mapa={[[0, p.donde[0]], [corte, p.donde[1]]]} />
                : <Clip2D key="d" src={d.src} mapa={[[corte, d.ini], [v0, d.fin]]} />}
            </AbsoluteFill>
          )}
          <div style={{position: 'absolute', inset: 0, background: 'linear-gradient(120deg, rgba(255,255,255,.1), transparent 35%)'}} />
        </div>
      </AbsoluteFill>
      {hayDonde && t < v0 + 0.2 && (
        <div style={{position: 'absolute', left: 96, top: 150, width: 760, opacity: ventana(t, 0.1, v0 - 0.1, 0.4, 0.35)}}>
          <div style={{fontFamily: F.mono, fontSize: 26, color: C.azul200, marginBottom: 14}}>$ ./mistique  # un solo binario en Rust</div>
          <Palabras texto="Córrelo donde quieras." t={t} t0={0.25} tam={92} alinear="left" resaltar={['donde', 'quieras']} colorResalte={C.carmesi400} />
          <div style={{display: 'flex', flexWrap: 'wrap', gap: 14, marginTop: 34}}>
            {[['Windows', C.azul400], ['Linux', C.azul200], ['Raspberry Pi · ARM', C.carmesi400], ['Celular · PWA', C.ok], ['Nube', C.aviso]].map(([txt, col], i) => (
              <Chip key={txt} texto={txt} icono="↓" t={t} t0={0.7 + i * 0.28} color={col} tam={32} />
            ))}
          </div>
        </div>
      )}
      <div style={{position: 'absolute', left: 96, top: 120, width: 760}}>
        <Palabras texto="Cada peso llega directo a la CLABE del negocio." t={t} t0={m.peso} tam={60} alinear="left" resaltar={['clabe']} />
      </div>
      <div style={{position: 'absolute', left: 96, top: 360, display: 'flex', gap: 16, opacity: prog(t, m.tiempo, 0.4)}}>
        {['En tiempo real', 'Ya conciliado'].map((s, i) => (
          <div key={s} style={{padding: '10px 22px', borderRadius: 999, border: `2px solid ${C.ok}`, background: `${C.ok}1f`, color: C.blanco, fontFamily: F.texto,
            fontWeight: 650, fontSize: 30, transform: `scale(${0.7 + 0.3 * prog(t, m.tiempo + i * 0.3, 0.4, resorte)})`}}>✓ {s}</div>
        ))}
      </div>
      <div style={{position: 'absolute', left: 96, top: 490, display: 'flex', flexDirection: 'column', gap: 10}}>
        <Linea t={t} t0={m.menos} signo="−" texto="comisiones" color={C.carmesi400} />
        <Linea t={t} t0={m.menos + 0.5} signo="−" texto="filas" color={C.carmesi400} />
        <Linea t={t} t0={m.cero} signo="0" texto="cuentas por perseguir" color={C.ok} />
      </div>
      <Ficticio opacidad={prog(t, hayDonde ? v0 : 0.4, 0.4)} estilo={{top: 96}} />
      <Mascota t={t} tam={7} x={1780} y={830} opacidad={prog(t, m.cero, 0.4)} claves={[{t: 0, forma: 'moneda'}, {t: m.cero + 0.1, forma: 'escudo'}]} />
      <AbsoluteFill style={{pointerEvents: 'none', opacity: 1 - prog(t, dur - 0.25, 0.25, forma)}} />
    </AbsoluteFill>
  );
};
