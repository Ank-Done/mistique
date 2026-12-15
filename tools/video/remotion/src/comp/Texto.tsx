// Tipografía cinética y piezas gráficas 2D.
import React from 'react';
import {C, F, GRAD_H, azar, prog, resorte, sale, forma} from '../marca';

/** Palabras que suben desde una máscara, escalonadas. `t` local, aparecen desde t0. */
export const Palabras: React.FC<{
  texto: string; t: number; t0: number; tam?: number; color?: string; peso?: number; paso?: number; sale1?: number;
  resaltar?: string[]; colorResalte?: string; estilo?: React.CSSProperties; fuente?: string; alinear?: 'left' | 'center';
}> = ({texto, t, t0, tam = 96, color = C.blanco, peso = 700, paso = 0.07, sale1, resaltar = [], colorResalte = C.azul400, estilo, fuente = F.display, alinear = 'center'}) => {
  const ws = texto.split(' ');
  const salida = sale1 != null ? prog(t, sale1, 0.35, forma) : 0;
  return (
    <div style={{display: 'flex', flexWrap: 'wrap', justifyContent: alinear === 'center' ? 'center' : 'flex-start', gap: `0 ${tam * 0.26}px`,
      fontFamily: fuente, fontSize: tam, fontWeight: peso, lineHeight: 1.08, letterSpacing: -tam * 0.015, color, ...estilo}}>
      {ws.map((w, i) => {
        const k = prog(t, t0 + i * paso, 0.55, sale);
        const limpio = w.replace(/[¿?¡!.,:;]/g, '').toLowerCase();
        const res = resaltar.some((r) => r.toLowerCase() === limpio);
        return (
          <span key={i} style={{display: 'inline-block', overflow: 'hidden', paddingBottom: tam * 0.08}}>
            <span style={{display: 'inline-block', transform: `translateY(${(1 - k) * 105 + salida * -105}%) rotate(${(1 - k) * 6}deg)`,
              color: res ? colorResalte : color, textShadow: res ? `0 0 ${tam * 0.4}px ${colorResalte}66` : undefined}}>{w}</span>
          </span>
        );
      })}
    </div>
  );
};

/** Antetítulo en versalitas con línea de acento. */
export const Kicker: React.FC<{texto: string; t: number; t0: number; color?: string; estilo?: React.CSSProperties}> = ({texto, t, t0, color = C.azul200, estilo}) => {
  const k = prog(t, t0, 0.6);
  return (
    <div style={{display: 'flex', alignItems: 'center', gap: 16, fontFamily: F.texto, fontWeight: 700, fontSize: 24, letterSpacing: 6,
      textTransform: 'uppercase', color, opacity: k, ...estilo}}>
      <div style={{width: 56 * k, height: 3, background: GRAD_H, borderRadius: 2}} />
      <span style={{clipPath: `inset(0 ${(1 - k) * 100}% 0 0)`}}>{texto}</span>
    </div>
  );
};

/** Tercio inferior (arriba a la izquierda, para no chocar con subtítulos). */
export const Tercio: React.FC<{titulo: string; sub?: string; t: number; t0: number; t1: number; x?: number; y?: number; acento?: string}> = ({
  titulo, sub, t, t0, t1, x = 96, y = 84, acento = C.azul400,
}) => {
  const k = prog(t, t0, 0.7);
  const s = 1 - prog(t, t1 - 0.4, 0.4, forma);
  const v = Math.min(k, s);
  if (v <= 0) return null;
  return (
    <div style={{position: 'absolute', left: x, top: y, opacity: v, transform: `translateX(${(1 - k) * -40}px)`}}>
      <div style={{display: 'flex', alignItems: 'stretch', gap: 18}}>
        <div style={{width: 6, borderRadius: 3, background: `linear-gradient(${acento}, ${C.carmesi})`, transform: `scaleY(${k})`, transformOrigin: 'top'}} />
        <div style={{background: 'rgba(8,11,24,.88)', border: `1px solid ${C.borde}`, borderRadius: 14, padding: '14px 24px 16px',
          clipPath: `inset(0 ${(1 - k) * 100}% 0 0 round 14px)`}}>
          <div style={{fontFamily: F.display, fontWeight: 700, fontSize: 40, color: C.blanco, letterSpacing: -0.5}}>{titulo}</div>
          {sub && <div style={{fontFamily: F.texto, fontSize: 24, color: C.tenue, marginTop: 4}}>{sub}</div>}
        </div>
      </div>
    </div>
  );
};

/** Píldora con icono. */
export const Chip: React.FC<{texto: string; t: number; t0: number; t1?: number; color?: string; icono?: string; estilo?: React.CSSProperties; tam?: number}> = ({
  texto, t, t0, t1 = 1e9, color = C.azul400, icono, estilo, tam = 30,
}) => {
  const k = prog(t, t0, 0.5, resorte);
  const s = 1 - prog(t, t1 - 0.3, 0.3, forma);
  const v = Math.min(k, s);
  if (v <= 0) return null;
  return (
    <div style={{display: 'inline-flex', alignItems: 'center', gap: 12, padding: `${tam * 0.38}px ${tam * 0.8}px`, borderRadius: 999,
      background: `linear-gradient(${color}26, ${color}26), rgba(6,9,20,.86)`, border: `2px solid ${color}`, color: C.blanco, fontFamily: F.texto, fontWeight: 650, fontSize: tam,
      boxShadow: `0 0 30px ${color}44, inset 0 0 20px ${color}22`, transform: `scale(${0.6 + 0.4 * v})`, opacity: Math.min(1, v * 1.4), ...estilo}}>
      {icono && <span style={{color}}>{icono}</span>}
      {texto}
    </div>
  );
};

/**
 * Etiqueta de procedencia de lo que se ve (obligatoria en la escena 05): `real` = grabación real;
 * `recreacion` = recreado en una instancia local; `interfaz` = gráfico de la interfaz (ni grabación ni toma). Grande y legible a 720p.
 */
export const Procedencia: React.FC<{tipo: 'real' | 'recreacion' | 'interfaz'; texto: string; sub?: string; estilo?: React.CSSProperties; tam?: number}> = ({tipo, texto, sub, estilo, tam = 30}) => {
  const color = tipo === 'real' ? C.ok : tipo === 'interfaz' ? C.azul400 : C.aviso;
  return (
    <div style={{display: 'inline-flex', alignItems: 'center', gap: 14, padding: `${tam * 0.36}px ${tam * 0.8}px`, borderRadius: 14,
      background: tipo === 'real' ? 'rgba(4,30,20,.92)' : tipo === 'interfaz' ? 'rgba(6,14,40,.92)' : 'rgba(40,28,0,.92)', border: `3px solid ${color}`, color, fontFamily: F.texto, fontWeight: 750,
      fontSize: tam, letterSpacing: 0.4, boxShadow: `0 8px 30px rgba(0,0,0,.55), 0 0 26px ${color}33`, whiteSpace: 'nowrap', ...estilo}}>
      <span style={{width: tam * 0.46, height: tam * 0.46, borderRadius: tam, background: color, boxShadow: `0 0 14px ${color}`, flex: 'none'}} />
      <span style={{textTransform: 'uppercase'}}>{texto}</span>
      {sub && <span style={{color: C.blanco, fontWeight: 600, letterSpacing: 0}}>· {sub}</span>}
    </div>
  );
};

/** Nota discreta: los cobros «pagados» de estas tomas son datos ficticios de una instancia local. */
export const Ficticio: React.FC<{opacidad?: number; estilo?: React.CSSProperties}> = ({opacidad = 1, estilo}) => (
  <div style={{position: 'absolute', right: 96, top: 34, opacity: opacidad * 0.92, padding: '5px 14px', borderRadius: 999, background: 'rgba(6,9,20,.72)',
    border: `1px solid ${C.borde}`, color: C.tenue, fontFamily: F.texto, fontWeight: 600, fontSize: 22, letterSpacing: 0.3, ...estilo}}>
    Datos ficticios · instancia local
  </div>
);

/** Texto gigante que se rompe en esquirlas a partir de `rompe`. */
export const Rompible: React.FC<{texto: string; t: number; t0: number; rompe: number; tam?: number; color?: string; fondo?: string}> = ({
  texto, t, t0, rompe, tam = 360, color = C.blanco, fondo,
}) => {
  const k = prog(t, t0, 0.45, resorte);
  if (k <= 0) return null;
  const r = Math.max(0, t - rompe);
  const piezas = 7 * 5;
  const estiloTexto: React.CSSProperties = {fontFamily: F.display, fontWeight: 800, fontSize: tam, lineHeight: 1, letterSpacing: -tam * 0.03,
    color, background: fondo, WebkitBackgroundClip: fondo ? 'text' : undefined, backgroundClip: fondo ? 'text' : undefined,
    WebkitTextFillColor: fondo ? 'transparent' : undefined, whiteSpace: 'nowrap', textShadow: fondo ? undefined : `0 0 60px ${C.azul400}55`};
  if (r <= 0) {
    return <div style={{...estiloTexto, transform: `scale(${1.6 - 0.6 * k})`, opacity: Math.min(1, k * 2), filter: `blur(${(1 - k) * 12}px)`}}>{texto}</div>;
  }
  return (
    <div style={{position: 'relative'}}>
      <div style={{...estiloTexto, visibility: 'hidden'}}>{texto}</div>
      {Array.from({length: piezas}, (_, i) => {
        const cx = i % 7;
        const cy = Math.floor(i / 7);
        const j = (n: number) => (azar(i * 5 + n) - 0.5) * 8;
        const poly = `polygon(${cx * 14.3 + j(1)}% ${cy * 20 + j(2)}%, ${(cx + 1) * 14.3 + j(3)}% ${cy * 20 + j(4)}%, ${(cx + 1) * 14.3 + j(5)}% ${(cy + 1) * 20 + j(6)}%, ${cx * 14.3 + j(7)}% ${(cy + 1) * 20 + j(8)}%)`;
        const ang = Math.atan2(cy - 2, cx - 3) + (azar(i) - 0.5);
        const v = 900 + azar(i * 3) * 900;
        return (
          <div key={i} style={{...estiloTexto, position: 'absolute', left: 0, top: 0, clipPath: poly,
            transform: `translate(${Math.cos(ang) * v * r}px, ${Math.sin(ang) * v * r + 900 * r * r}px) rotate(${(azar(i * 9) - 0.5) * 720 * r}deg) scale(${1 - r * 0.6})`,
            opacity: Math.max(0, 1 - r * 1.6)}}>{texto}</div>
        );
      })}
    </div>
  );
};
