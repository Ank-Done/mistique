// Montaje «Personaliza todo»: la interfaz salta entre temas al estilo escritorio Linux tuneado
// (ventanas en mosaico, barra de estado, neofetch). Por ahora simula los temas con filtros CSS sobre
// las tomas existentes; cuando existan grabaciones reales de cada tema, pásalas con
// `npm run render -- --temas=C:/carpeta/con/tomas` (una por tema, en orden alfabético) y se usan tal cual.
// También es una composición suelta («Temas») para revisarla aparte.
import React from 'react';
import {AbsoluteFill, Img, OffthreadVideo, Freeze, staticFile, useCurrentFrame} from 'remotion';
import {Clip2D} from '../comp/Clip';
import {FORMAS, Mascota} from '../comp/Mascota';
import {Palabras} from '../comp/Texto';
import {C, F, FPS, azar, prog} from '../marca';
import {TOMAS} from '../tomas';

type Tema = {
  nombre: string; filtro: string; borde: string; acento: string; fondo: string; texto: string; fuente: string;
  extra?: 'diva' | 'travesia' | 'crt' | 'vapor';
};
const TEMAS: Tema[] = [
  {nombre: 'Medianoche', filtro: 'none', borde: C.azul400, acento: C.carmesi400, fondo: `radial-gradient(circle at 30% 20%, ${C.azul700}, ${C.negro} 70%)`, texto: C.blanco, fuente: F.mono},
  {nombre: 'Diva Digital', filtro: 'hue-rotate(-48deg) saturate(1.5) brightness(1.05)', borde: '#39C5BB', acento: '#FF4FA3', fondo: 'linear-gradient(160deg, #0b2b2e, #10161f 55%, #3a0f2c)', texto: '#E6FFFC', fuente: F.mono, extra: 'diva'},
  {nombre: 'Terminal verde', filtro: 'grayscale(1) sepia(1) hue-rotate(70deg) saturate(3.2) brightness(.95)', borde: '#3BFF7A', acento: '#3BFF7A', fondo: '#020a04', texto: '#9DFFB7', fuente: F.mono, extra: 'crt'},
  {nombre: 'Gran Travesía', filtro: 'invert(1) hue-rotate(180deg) sepia(.75) saturate(.9) contrast(.95)', borde: '#1C2E5A', acento: '#B5462E', fondo: 'linear-gradient(170deg, #efe2bf, #d9c393)', texto: '#1C2E5A', fuente: '"Georgia", serif', extra: 'travesia'},
  {nombre: 'Neón carmesí', filtro: 'hue-rotate(135deg) saturate(1.7)', borde: C.carmesi400, acento: C.azul200, fondo: `radial-gradient(circle at 70% 30%, ${C.carmesi800}, #07030a 70%)`, texto: '#FFE3E8', fuente: F.mono},
  {nombre: 'Nieve', filtro: 'invert(1) hue-rotate(180deg) brightness(1.02)', borde: '#7C8CC4', acento: C.azul, fondo: 'linear-gradient(160deg, #f4f6fd, #dfe5f6)', texto: '#1a2244', fuente: F.texto},
  {nombre: 'Ámbar CRT', filtro: 'grayscale(1) sepia(1) saturate(3) hue-rotate(-12deg) brightness(.95)', borde: '#FFB000', acento: '#FFB000', fondo: '#0d0700', texto: '#FFCC66', fuente: F.mono, extra: 'crt'},
  {nombre: 'Atardecer', filtro: 'hue-rotate(-95deg) saturate(1.4)', borde: '#FF7AD9', acento: '#FFD36E', fondo: 'linear-gradient(180deg, #2a0d4a, #7a1f6b 55%, #ff9a5a)', texto: '#FFE9FA', fuente: F.mono, extra: 'vapor'},
];

const Notas: React.FC<{t: number; color: string}> = ({t, color}) => (
  <>
    {Array.from({length: 7}, (_, i) => {
      const k = ((t * 0.6 + azar(i)) % 1);
      return (
        <svg key={i} width={36} height={48} viewBox="0 0 6 8" shapeRendering="crispEdges"
          style={{position: 'absolute', left: 80 + azar(i * 3) * 1700, top: 980 - k * 900, opacity: Math.sin(Math.PI * k) * 0.9}}>
          <path d="M2 0h4v2h-2v4h-1v1h-2v1h-1v-2h1v-1h1z" fill={i % 2 ? color : '#39C5BB'} />
        </svg>
      );
    })}
  </>
);

const Ecualizador: React.FC<{t: number}> = ({t}) => (
  <div style={{display: 'flex', alignItems: 'flex-end', gap: 8, height: 150, padding: 18}}>
    {Array.from({length: 18}, (_, i) => {
      const h = 0.25 + 0.75 * Math.abs(Math.sin(t * (4 + azar(i) * 6) + i));
      return <div key={i} style={{width: 18, height: `${h * 100}%`, background: `linear-gradient(#FF4FA3, #39C5BB)`, borderRadius: 3}} />;
    })}
  </div>
);

const Cartel: React.FC<{t: number}> = ({t}) => (
  <div style={{width: 300, padding: '18px 20px', background: '#f1dfb0', border: '4px solid #6b4a24', boxShadow: '6px 8px 0 rgba(60,35,10,.4)',
    fontFamily: '"Georgia", serif', color: '#3b2611', textAlign: 'center', transform: 'rotate(-3deg)'}}>
    <div style={{fontSize: 54, fontWeight: 900, letterSpacing: 4}}>SE BUSCA</div>
    <div style={{height: 150, margin: '8px 0', background: '#e2cb93', border: '2px solid #6b4a24', position: 'relative'}}>
      <Mascota t={t} claves={[{t: 0, forma: 'blob'}]} tam={8} x={130} y={75} brillo={false} />
    </div>
    <div style={{fontSize: 22, fontWeight: 700}}>LA COMISIÓN DE TARJETA</div>
    <div style={{fontSize: 18, marginTop: 4}}>vista por última vez en tu terminal</div>
  </div>
);

const Olas: React.FC<{t: number}> = ({t}) => (
  <div style={{position: 'absolute', left: -100, right: -100, bottom: 0, height: 90,
    backgroundImage: 'radial-gradient(circle at 50% 100%, transparent 36px, #1C2E5A 38px, #1C2E5A 44px, transparent 46px)',
    backgroundSize: '90px 60px', backgroundPosition: `${(t * 60) % 90}px 30px`, opacity: 0.7}} />
);

const Neofetch: React.FC<{tema: Tema; t: number}> = ({tema, t}) => (
  <div style={{display: 'flex', gap: 26, padding: 22, fontFamily: tema.fuente, fontSize: 22, lineHeight: 1.45, color: tema.texto}}>
    <div style={{width: 170, height: 170, position: 'relative', flex: 'none'}}>
      <Mascota t={t} claves={[{t: 0, forma: 'blob'}]} tam={10} x={85} y={85} brillo={false} rebote={false} />
    </div>
    <div>
      <div style={{color: tema.borde, fontWeight: 700}}>tu@mistique</div>
      <div style={{opacity: 0.5}}>-----------------</div>
      {[['SO', 'Mistique (Rust)'], ['Forma', 'Hospital'], ['Tema', tema.nombre], ['Cobro', 'CoDi · pey'], ['Shell', 'mistique-sh']].map(([a, b]) => (
        <div key={a}><span style={{color: tema.acento, fontWeight: 700}}>{a}</span>: {b}</div>
      ))}
      <div style={{display: 'flex', gap: 4, marginTop: 8}}>
        {[tema.borde, tema.acento, C.azul400, C.carmesi, C.ok, C.aviso].map((c, i) => <div key={i} style={{width: 26, height: 18, background: c}} />)}
      </div>
    </div>
  </div>
);

const Ventana: React.FC<{tema: Tema; titulo: string; estilo: React.CSSProperties; children: React.ReactNode}> = ({tema, titulo, estilo, children}) => (
  <div style={{position: 'absolute', border: `3px solid ${tema.borde}`, borderRadius: tema.extra === 'crt' ? 0 : 10, overflow: 'hidden',
    background: tema.extra === 'travesia' ? 'rgba(241,223,176,.92)' : 'rgba(6,8,16,.86)', boxShadow: `0 0 24px ${tema.borde}44`, ...estilo}}>
    <div style={{height: 30, display: 'flex', alignItems: 'center', gap: 8, padding: '0 12px', fontFamily: tema.fuente, fontSize: 17, color: tema.texto,
      background: `${tema.borde}22`, borderBottom: `1px solid ${tema.borde}66`}}>
      <span style={{color: tema.acento}}>■</span>{titulo}
    </div>
    <div style={{position: 'absolute', top: 30, left: 0, right: 0, bottom: 0}}>{children}</div>
  </div>
);

export type PropsTemas = {tomas: string[]; dur: number};

/** Montaje de temas. `t0` = cuándo empieza, `dur` = cuánto dura (s locales del padre). */
export const MontajeTemas: React.FC<{t: number; t0: number; dur: number; tomas?: string[]}> = ({t, t0, dur, tomas = []}) => {
  const tl = t - t0;
  if (tl < 0 || tl > dur) return null;
  // primer tema un poco más largo, luego cada vez más rápido
  const paso = (i: number) => (i === 0 ? 0.45 : Math.max(0.16, 0.3 - i * 0.012));
  let i = 0;
  let acc = 0;
  while (acc + paso(i) <= tl) { acc += paso(i); i++; }
  const tema = TEMAS[i % TEMAS.length];
  const toma = TOMAS.temas[i % TOMAS.temas.length];
  const real = tomas.length ? tomas[i % tomas.length] : null;
  const k = prog(tl, 0, 0.25);
  const hora = '10:00';
  return (
    <AbsoluteFill style={{background: tema.fondo, opacity: Math.min(k, 1 - prog(tl, dur - 0.2, 0.2))}}>
      {tema.extra === 'vapor' && <div style={{position: 'absolute', left: 560, top: 520, width: 800, height: 400, borderRadius: '400px 400px 0 0',
        background: 'repeating-linear-gradient(#FFD36E 0 26px, transparent 26px 34px)', opacity: 0.6}} />}
      {tema.extra === 'travesia' && (
        <svg width="1920" height="1080" style={{position: 'absolute', inset: 0, opacity: 0.5}}>
          <path d="M120 900 C 400 700, 600 980, 900 760 S 1500 620, 1780 820" fill="none" stroke="#B5462E" strokeWidth="6" strokeDasharray="18 16" />
          <text x="1760" y="840" fontSize="80" fill="#B5462E" fontFamily="Georgia" fontWeight="900">✕</text>
        </svg>
      )}
      {/* barra de estado */}
      <div style={{position: 'absolute', left: 14, right: 14, top: 12, height: 40, display: 'flex', alignItems: 'center', gap: 14, padding: '0 16px',
        fontFamily: tema.fuente, fontSize: 20, color: tema.texto, background: tema.extra === 'travesia' ? 'rgba(28,46,90,.12)' : 'rgba(0,0,0,.45)',
        border: `2px solid ${tema.borde}`, borderRadius: tema.extra === 'crt' ? 0 : 8}}>
        {[1, 2, 3, 4, 5].map((n) => <span key={n} style={{padding: '0 8px', background: n === 2 ? tema.borde : 'transparent', color: n === 2 ? '#000' : tema.texto}}>{n}</span>)}
        <span style={{marginLeft: 12, color: tema.acento}}>mistique ▸ tema: {tema.nombre}</span>
        <span style={{marginLeft: 'auto'}}>CoDi ● en línea</span>
        <span>{hora}</span>
      </div>
      {/* ventana principal: la app */}
      <Ventana tema={tema} titulo="mistique — panel" estilo={{left: 14, top: 66, width: 1236, height: 1000}}>
        <div style={{position: 'absolute', inset: 0, filter: real ? undefined : tema.filtro}}>
          {real ? (/\.(png|jpe?g)$/i.test(real) ? <Img src={staticFile(real)} style={{width: '100%', height: '100%', objectFit: 'cover'}} />
            : <Freeze frame={Math.round(Math.min(2, tl - acc) * FPS)}><OffthreadVideo src={staticFile(real)} muted style={{width: '100%', height: '100%', objectFit: 'cover'}} /></Freeze>)
            : <Clip2D src={toma.src} mapa={[[0, toma.t], [100, toma.t + 100]]} estilo={{objectPosition: 'left top'}} />}
        </div>
        {tema.extra === 'crt' && <div style={{position: 'absolute', inset: 0, background: 'repeating-linear-gradient(rgba(0,0,0,.28) 0 2px, transparent 2px 4px)'}} />}
      </Ventana>
      <Ventana tema={tema} titulo="~ neofetch" estilo={{left: 1264, top: 66, width: 642, height: 330}}>
        <Neofetch tema={tema} t={t} />
      </Ventana>
      <Ventana tema={tema} titulo={tema.extra === 'diva' ? '♪ ecualizador' : tema.extra === 'travesia' ? 'bitácora de a bordo' : '~ htop'} estilo={{left: 1264, top: 410, width: 642, height: 656}}>
        {tema.extra === 'diva' ? <Ecualizador t={t} /> : tema.extra === 'travesia' ? (
          <div style={{display: 'flex', justifyContent: 'center', paddingTop: 30}}><Cartel t={t} /></div>
        ) : (
          <div style={{padding: 18, fontFamily: tema.fuente, fontSize: 19, color: tema.texto, lineHeight: 1.6}}>
            {['webhooks', 'cobros-codi', 'comprobantes', 'agenda', 'mapa'].map((n, j) => (
              <div key={n} style={{display: 'flex', gap: 12, alignItems: 'center'}}>
                <span style={{width: 150}}>{n}</span>
                <div style={{flex: 1, height: 14, background: `${tema.borde}33`}}>
                  <div style={{width: `${30 + 60 * Math.abs(Math.sin(t * 2 + j))}%`, height: '100%', background: tema.borde}} />
                </div>
              </div>
            ))}
          </div>
        )}
        {tema.extra === 'travesia' && <Olas t={t} />}
      </Ventana>
      {tema.extra === 'diva' && <Notas t={t} color="#FF4FA3" />}
      {/* rótulo */}
      <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center'}}>
        <div style={{padding: '26px 56px', background: 'rgba(4,5,10,.72)', borderRadius: 26, border: `2px solid ${tema.borde}`,
          transform: `scale(${0.9 + 0.1 * k})`, boxShadow: `0 0 80px ${tema.borde}55`}}>
          {tl < dur * 0.5
            ? <Palabras texto="Personaliza todo." t={tl} t0={0.05} tam={110} color={C.blanco} resaltar={['todo']} colorResalte={tema.extra === 'travesia' ? '#F2C14E' : tema.borde} />
            : <Palabras texto="Tu estilo. Tu forma." t={tl} t0={dur * 0.5} tam={110} color={C.blanco} resaltar={['estilo', 'forma']} colorResalte={tema.extra === 'travesia' ? '#F2C14E' : tema.borde} />}
        </div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};

/** Composición suelta del montaje (para revisar/alimentar con tomas nuevas). */
export const Temas: React.FC<PropsTemas> = ({tomas, dur}) => {
  const t = useCurrentFrame() / FPS;
  return <AbsoluteFill style={{background: '#000'}}><MontajeTemas t={t} t0={0} dur={dur} tomas={tomas} /></AbsoluteFill>;
};

export const NOMBRES_TEMAS = TEMAS.map((x) => x.nombre);
export const _formas = FORMAS;
