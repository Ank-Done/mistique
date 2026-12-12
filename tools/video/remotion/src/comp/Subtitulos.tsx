// Subtítulos animados (español) desde linea.json: frase corta a la vez, palabra actual resaltada.
// Zona segura: centrados, 56 px sobre el borde inferior; los dispositivos se encuadran arriba.
import React from 'react';
import {AbsoluteFill, useCurrentFrame} from 'remotion';
import {useLinea} from '../datos';
import {C, F, FPS, prog} from '../marca';

export const Subtitulos: React.FC = () => {
  const L = useLinea();
  const t = useCurrentFrame() / FPS;
  // En el cierre el texto en pantalla ya dice lo mismo que la voz: no se duplica.
  const cierre = L.momentos?.['10']?.formas;
  if (cierre != null && t >= cierre - 0.4) return null;
  const s = L.subtitulos.find((x) => t >= x.ini - 0.05 && t < x.fin + 0.02);
  if (!s) return null;
  const k = prog(t, s.ini - 0.05, 0.18);
  return (
    <AbsoluteFill style={{justifyContent: 'flex-end', alignItems: 'center', paddingBottom: 54, pointerEvents: 'none'}}>
      <div style={{maxWidth: 1500, padding: '12px 30px 14px', borderRadius: 18, background: 'rgba(4,5,10,.8)',
        border: '1px solid rgba(169,189,255,.14)', boxShadow: '0 10px 40px rgba(0,0,0,.5)', opacity: k, transform: `translateY(${(1 - k) * 14}px)`,
        fontFamily: F.texto, fontWeight: 600, fontSize: 42, lineHeight: 1.25, textAlign: 'center', color: C.blanco}}>
        {s.palabras.map((p, i) => {
          const activa = t >= p.ini && t < p.fin + 0.08;
          const dicha = t >= p.fin;
          return (
            <span key={i} style={{color: activa ? C.azul200 : dicha ? C.blanco : 'rgba(245,247,255,.62)',
              textShadow: activa ? `0 0 18px ${C.azul400}` : undefined}}>{p.w}{i < s.palabras.length - 1 ? ' ' : ''}</span>
          );
        })}
      </div>
    </AbsoluteFill>
  );
};
