// Escena 05 · El pago con CoDi y pey. Dos partes que nunca se mezclan en pantalla:
//
//  1. GRABACIÓN REAL (producción, 13 dic 2026), con la etiqueta verde «Grabación real · producción · 13 dic 2026»:
//     cámara (Mistique crea el cobro, sale el QR de pey, se escanea con la app del banco) → pantalla del
//     celular en el teléfono 3D (monto, negocio y folio) junto a la comparación «Folio en el banco = ID en
//     Mistique» → el pago se RECHAZA («está muy caro»). No hubo pago ni webhook real de pago: no se afirma.
//     La pantalla del celular es un derivado recortado y con cajas opacas (tools/video/real05.sh).
//  1b. GRÁFICO (no es grabación; etiqueta azul «Interfaz de Mistique · vigencia 10 min»): sin aviso de pago, al
//     terminar la vigencia Mistique cierra el cobro como «Venció sin pago» y deja «Cobrar de nuevo» (función
//     desplegada el 15 dic, por eso NO va bajo la etiqueta de la grabación del 13 dic). pey no avisa rechazos:
//     no se dice que Mistique se enteró del rechazo.
//  2. RECREACIÓN, con la etiqueta ámbar «Recreación · aviso de pago firmado por nosotros en una instancia
//     local» durante TODO el tramo: qué pasa cuando el cliente sí paga (webhook → firma verificada →
//     pago registrado → comprobante → la cita gira a «Confirmada»). Sin maqueta de celular.
import {Billboard, Line, RoundedBox} from '@react-three/drei';
import {ThreeCanvas} from '@remotion/three';
import React, {useMemo} from 'react';
import {AbsoluteFill, Sequence} from 'remotion';
import * as THREE from 'three';
import {Clip2D} from '../comp/Clip';
import {Chip, Kicker, Palabras, Procedencia} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, F, FPS, azar, forma, lerp, prog, resorte, sale, ventana} from '../marca';
import {Camara, ClaveCam, Estudio, FuenteClip, Monitor, Tarjeta3D, Telefono, Tramo, redondeado, useHalo, useLienzo, useTexturaTexto} from '../three/kit';
import {TOMAS} from '../tomas';

const P = TOMAS.pago;
const R = P.real;
const MON: [number, number, number] = [0, 0, 0];
const PEY: [number, number, number] = [5.4, 2.2, -2.2];
const BANCO: [number, number, number] = [9.0, 2.1, -2.4];

// ═════════════════════════ 1 · Grabación real ═════════════════════════

/** Toma de cámara: el monitor con Mistique en producción, el QR y el celular que lo escanea. */
const CamaraReal: React.FC<{t: number; m: Record<string, number>; fin: number}> = ({t, m, fin}) => {
  const K = R.camara;
  const v = 1 - prog(t, fin - 0.15, 0.4, forma);
  if (v <= 0) return null;
  const tQr = Math.max(0.6, m.qr - 0.4);
  const mapa: [number, number][] = [[0, Math.max(0, K.qr - tQr)], [tQr, K.qr], [Math.max(tQr + 0.5, m.escaneo), K.escaneo], [fin + 0.3, K.fin]];
  const W = 1408;
  const H = (W * K.h) / K.w;
  const zoom = lerp(1, 1.1, prog(t, 0, fin, (x) => x));
  return (
    <div style={{position: 'absolute', left: (1920 - W) / 2, top: 118, width: W, height: H, opacity: v, borderRadius: 26, overflow: 'hidden',
      border: `3px solid ${C.ok}`, boxShadow: `0 30px 90px rgba(0,0,0,.7), 0 0 70px ${C.ok}22`, background: C.negro,
      transform: `scale(${0.96 + 0.04 * prog(t, 0, 0.7)})`}}>
      <div style={{position: 'absolute', inset: 0, transform: `scale(${zoom})`, transformOrigin: '32% 42%'}}>
        <Clip2D src={K.src} mapa={mapa} />
      </div>
      <div style={{position: 'absolute', inset: 0, background: 'linear-gradient(180deg, transparent 55%, rgba(4,5,10,.72) 100%)'}} />
      <div style={{position: 'absolute', left: 34, bottom: 30, display: 'flex', flexDirection: 'column', gap: 14, alignItems: 'flex-start'}}>
        <Chip texto="Mistique le pide el cobro a pey" icono="→" t={t} t0={m.pide} tam={32} />
        <Chip texto={`QR CoDi real · ${R.monto} · ${R.negocio}`} icono="▦" t={t} t0={m.qr} tam={32} color={C.ok} />
        <Chip texto="Lo escaneo con la app de mi banco" icono="◉" t={t} t0={m.escaneo} tam={32} color={C.carmesi400} />
      </div>
    </div>
  );
};

/** Teléfono 3D con la pantalla real (derivado con los datos personales tapados). Tiempos locales de su secuencia. */
const MundoTelefono: React.FC<{tramos: Tramo[]; dur: number}> = ({tramos, dur}) => {
  const K = R.celular;
  const l = useLienzo(K.w * 2, K.h * 2, '#eef1f4');
  const destinos = useMemo(() => [{lienzo: l}], [l]);
  const claves: ClaveCam[] = [
    {t: 0, pos: [2.5, 1.7, 5.9], mira: [1.42, 1.2, 0], fov: 34},
    {t: 1.3, pos: [1.9, 1.5, 4.55], mira: [1.6, 1.37, 0], fov: 34},
    {t: dur, pos: [1.75, 1.48, 4.4], mira: [1.6, 1.37, 0], fov: 34},
  ];
  return (
    <>
      <Camara claves={claves} deriva={0.025} />
      <Estudio acento={C.ok} />
      <FuenteClip src={K.src} tramos={tramos} destinos={destinos} />
      <Telefono tex={l.tex} aspecto={K.w / K.h} alto={2.2} position={[0, 1.27, 0]} rotation={[0, 0.16, 0]} />
    </>
  );
};

/** Comparación en texto nítido: lo que muestra el banco contra lo que creó Mistique. */
const Comparacion: React.FC<{t: number; m: Record<string, number>; fin: number}> = ({t, m, fin}) => {
  const v = ventana(t, m.ahi - 0.1, fin, 0.45, 0.3);
  if (v <= 0) return null;
  const filas: [string, string, number, boolean][] = [
    ['Negocio', R.negocio, m.ahi + 0.45, false],
    ['Monto', R.monto, m.monto, false],
    ['Folio en la app del banco', R.folio, m.folio, true],
    ['ID de pey guardado en Mistique', R.folio, m.folio + 0.4, true],
  ];
  const igual = prog(t, m.folio + 0.75, 0.5, resorte);
  return (
    <div style={{position: 'absolute', left: 870, top: 128, width: 950, opacity: v, transform: `translateX(${(1 - v) * 50}px)`,
      background: 'rgba(6,9,20,.9)', border: `2px solid ${C.borde}`, borderRadius: 22, padding: '22px 30px 24px', boxShadow: '0 24px 70px rgba(0,0,0,.55)'}}>
      <div style={{fontFamily: F.texto, fontWeight: 700, fontSize: 23, letterSpacing: 4, textTransform: 'uppercase', color: C.azul200, marginBottom: 8}}>
        Lo que ve el banco · lo que creó Mistique
      </div>
      {filas.map(([a, b, t0, mono], i) => {
        const k = prog(t, t0, 0.45, sale);
        return (
          <div key={i} style={{display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 20, padding: '11px 0', borderTop: i ? `1px solid ${C.borde}` : undefined,
            opacity: k, transform: `translateY(${(1 - k) * 14}px)`}}>
            <span style={{fontFamily: F.texto, fontWeight: 600, fontSize: 28, color: C.tenue}}>{a}</span>
            <span style={{fontFamily: mono ? F.mono : F.display, fontWeight: 700, fontSize: mono ? 44 : 38, color: mono ? C.ok : C.blanco,
              textShadow: mono ? `0 0 ${18 * igual}px ${C.ok}` : undefined}}>{b}{!mono && <span style={{color: C.ok}}> ✓</span>}</span>
          </div>
        );
      })}
      <div style={{marginTop: 14, padding: '14px 22px', borderRadius: 16, background: `${C.ok}22`, border: `2px solid ${C.ok}`, opacity: Math.min(1, igual * 1.4),
        transform: `scale(${0.92 + 0.08 * igual})`, transformOrigin: 'left', fontFamily: F.display, fontWeight: 800, fontSize: 40, color: C.blanco, textAlign: 'center'}}>
        Folio en el banco <span style={{color: C.ok}}>=</span> ID en Mistique <span style={{color: C.ok}}>✓</span>
      </div>
    </div>
  );
};

/** Fila «Folio» de la app del banco, ampliada (recorte de la grabación real). */
const LupaFolio: React.FC<{t: number; t0: number; t1: number}> = ({t, t0, t1}) => {
  const v = ventana(t, t0, t1, 0.4, 0.3);
  if (v <= 0) return null;
  const K = R.celular;
  const f = K.filaFolio;
  const esc = 2.3;
  return (
    <div style={{position: 'absolute', left: 870, top: 640, opacity: v, transform: `translateY(${(1 - v) * 24}px)`}}>
      <div style={{position: 'relative', width: f.w * esc, height: f.h * esc, borderRadius: 16, overflow: 'hidden', border: `3px solid ${C.ok}`, boxShadow: `0 16px 50px rgba(0,0,0,.6), 0 0 40px ${C.ok}33`}}>
        <div style={{position: 'absolute', left: -f.x * esc, top: -f.y * esc, width: K.w * esc, height: K.h * esc}}>
          <Clip2D src={K.src} mapa={[[0, 1.5], [1, 1.5]]} />
        </div>
      </div>
      <div style={{marginTop: 10, fontFamily: F.texto, fontWeight: 600, fontSize: 24, color: C.tenue}}>Así sale en la app del banco (fila ampliada de la grabación)</div>
    </div>
  );
};

/** El rechazo: opción, motivo y sello. */
const Rechazo: React.FC<{t: number; m: Record<string, number>; sello: number; fin: number}> = ({t, m, sello, fin}) => {
  if (t < m.nadie - 0.4 || t > fin + 0.2) return null;
  const k = prog(t, sello, 0.45, resorte);
  return (
    <div style={{position: 'absolute', left: 870, top: 640, width: 950, display: 'flex', flexDirection: 'column', gap: 16, alignItems: 'flex-start',
      opacity: 1 - prog(t, fin - 0.25, 0.25, forma)}}>
      <div style={{display: 'flex', gap: 16}}>
        <Chip texto="Rechazar pago" icono="✕" t={t} t0={m.nadie} color={C.carmesi400} tam={32} />
        <Chip texto="Motivo: «está muy caro»" t={t} t0={m.nadie + 1.3} color={C.aviso} tam={32} />
      </div>
      {k > 0 && (
        <div style={{padding: '14px 28px 16px', borderRadius: 18, border: `4px solid ${C.carmesi400}`, background: 'rgba(60,6,18,.92)', opacity: Math.min(1, k * 1.5),
          marginTop: 20,
          transform: `scale(${1.15 - 0.15 * k}) rotate(${-1.2 * k}deg)`, transformOrigin: 'left top', boxShadow: `0 0 50px ${C.carmesi}66`}}>
          <div style={{fontFamily: F.display, fontWeight: 800, fontSize: 62, letterSpacing: 1, color: C.carmesi200, lineHeight: 1.05}}>PAGO RECHAZADO</div>
          <div style={{fontFamily: F.texto, fontWeight: 650, fontSize: 28, color: C.blanco, marginTop: 4}}>«¡Rechazo exitoso!» en el banco · no se cobró nada</div>
        </div>
      )}
    </div>
  );
};

// ═════════════════════════ 1b · Venció sin pago (gráfico) ═════════════════════════

/** Gráfico de la página del cobro en Mistique cuando termina la vigencia sin pago. Textos tal como salen en la app. */
const Vencido: React.FC<{t: number; m: Record<string, number>; t0: number}> = ({t, m, t0}) => {
  const k = prog(t, t0, 0.45, sale);
  const venc = prog(t, m.vence - 0.15, 0.45, resorte);
  const boton = prog(t, m.denuevo - 0.2, 0.45, resorte);
  const pasos: [string, number][] = [['No llega ningún aviso de pago', t0 + 0.35], ['Termina la vigencia del cobro', m.vence - 0.5], ['Mistique lo cierra: vencido, sin pago', m.vence]];
  return (
    <AbsoluteFill>
      <div style={{position: 'absolute', left: 96, top: 310, width: 640, display: 'flex', flexDirection: 'column', gap: 30}}>
        {pasos.map(([txt, tt], i) => {
          const p = prog(t, tt, 0.4, sale);
          return (
            <div key={i} style={{display: 'flex', alignItems: 'center', gap: 18, opacity: p, transform: `translateX(${(1 - p) * -30}px)`, fontFamily: F.texto, fontWeight: 650, fontSize: 36, color: C.blanco}}>
              <div style={{width: 50, height: 50, borderRadius: 25, border: `3px solid ${C.azul400}`, color: C.azul200, display: 'flex', alignItems: 'center', justifyContent: 'center', fontFamily: F.display, fontWeight: 800, fontSize: 28, flex: 'none'}}>{i + 1}</div>
              {txt}
            </div>
          );
        })}
        <div style={{marginTop: 10, opacity: prog(t, m.vence + 0.5, 0.4), fontFamily: F.display, fontWeight: 800, fontSize: 46, lineHeight: 1.15, color: C.blanco}}>
          Mistique no da nada <span style={{color: C.aviso}}>por pagado</span>.
        </div>
      </div>
      <div style={{position: 'absolute', left: 780, top: 270, width: 1044, opacity: k, transform: `translateY(${(1 - k) * 30}px)`, background: 'rgba(8,12,28,.96)', border: `2px solid ${C.azul400}`,
        borderRadius: 24, padding: '30px 38px 32px', boxShadow: '0 30px 90px rgba(0,0,0,.6)'}}>
        <div style={{fontFamily: F.mono, fontSize: 24, color: C.azul200}}>~/mistique $ ./cobro --detalle</div>
        <div style={{display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', marginTop: 8}}>
          <div style={{fontFamily: F.display, fontWeight: 800, fontSize: 96, color: C.blanco}}>{R.monto}</div>
          <div style={{fontFamily: F.texto, fontWeight: 600, fontSize: 32, color: C.tenue}}>{R.negocio}</div>
        </div>
        <div style={{display: 'flex', alignItems: 'center', gap: 22, marginTop: 14, minHeight: 84}}>
          <div style={{padding: '12px 26px', borderRadius: 999, fontFamily: F.texto, fontWeight: 750, fontSize: 40, border: `3px solid ${C.aviso}`,
            color: C.aviso, background: 'rgba(60,40,0,.6)', opacity: 1 - Math.min(1, venc * 2), position: 'absolute'}}>◔ Esperando el pago…</div>
          <div style={{padding: '12px 26px', borderRadius: 999, fontFamily: F.texto, fontWeight: 750, fontSize: 40, border: `3px solid ${C.carmesi400}`,
            color: C.carmesi200, background: 'rgba(60,6,18,.7)', opacity: Math.min(1, venc * 1.5), transform: `scale(${0.85 + 0.15 * venc})`, transformOrigin: 'left'}}>⌛ Venció sin pago</div>
          <div style={{padding: '12px 28px', borderRadius: 14, fontFamily: F.texto, fontWeight: 750, fontSize: 38, background: C.azul400, color: C.negro,
            opacity: Math.min(1, boton * 1.5), transform: `scale(${0.85 + 0.15 * boton})`, boxShadow: `0 0 ${30 * boton}px ${C.azul400}88`}}>⌁ Cobrar de nuevo</div>
        </div>
        <div style={{marginTop: 26, paddingTop: 18, borderTop: `1px solid ${C.borde}`, opacity: prog(t, m.vence + 0.3, 0.4)}}>
          <div style={{fontFamily: F.texto, fontWeight: 700, fontSize: 22, letterSpacing: 3, textTransform: 'uppercase', color: C.tenue, marginBottom: 8}}>Bitácora</div>
          <div style={{fontFamily: F.mono, fontSize: 24, color: C.blanco, whiteSpace: 'nowrap'}}>⌛ Cobro CoDi vencido sin pago: {R.monto} · {R.negocio}</div>
        </div>
      </div>
    </AbsoluteFill>
  );
};

// ═════════════════════════ 2 · Recreación ═════════════════════════

type Tiempos = {paga: number; vuelta0: number; vuelta1: number; firma: number; registra: number; comprobante: number; confirma: number; dur: number};
/** Tiempos de la recreación desplazados `o` segundos (o = 0: tiempos de la escena; o = inicio de la secuencia 3D: locales). */
function tiempos(m: Record<string, number>, dur: number, o: number): Tiempos {
  return {
    paga: m.paga - o,
    vuelta0: m.webhook - 0.1 - o, vuelta1: Math.min(m.firma - 0.1, m.webhook + 2.4) - o,
    firma: m.firma - o, registra: m.registra - o, comprobante: m.comprobante - o, confirma: m.confirma - o, dur: dur - o,
  };
}

const Nodo: React.FC<{pos: [number, number, number]; titulo: string; sub: string; activo: number; color: string}> = ({pos, titulo, sub, activo, color}) => (
  <group position={pos}>
    <RoundedBox args={[2.5, 1.3, 0.22]} radius={0.12} smoothness={4}>
      <meshPhysicalMaterial color="#0b1022" metalness={0.5} roughness={0.25} clearcoat={1} emissive={color} emissiveIntensity={0.08 + activo * 0.6} />
    </RoundedBox>
    <Tarjeta3D position={[0, 0, 0.125]} ancho={2.36} pxAncho={1024} pxAlto={530} borde={color} fondo="rgba(6,9,20,0.92)"
      lineas={[{texto: titulo, tam: 120, color: C.blanco}, {texto: sub, tam: 54, color: C.azul200, peso: 600, fuente: F.texto}]} />
    <pointLight intensity={activo * 30} color={color} distance={5} position={[0, 0, 1]} />
  </group>
);

const Paquete: React.FC<{curva: THREE.CatmullRomCurve3; u: number; color: string; visible: boolean}> = ({curva, u, color, visible}) => {
  const halo = useHalo();
  if (!visible) return null;
  const p = curva.getPointAt(Math.min(1, Math.max(0, u)));
  return (
    <group>
      {Array.from({length: 18}, (_, i) => {
        const uu = Math.max(0, u - i * 0.012);
        const q = curva.getPointAt(uu);
        const s = (1 - i / 18) * 0.11;
        return (
          <mesh key={i} position={q}>
            <sphereGeometry args={[s, 12, 12]} />
            <meshBasicMaterial color={color} transparent opacity={(1 - i / 18) * 0.8} toneMapped={false} />
          </mesh>
        );
      })}
      <mesh position={p}>
        <sphereGeometry args={[0.16, 24, 24]} />
        <meshBasicMaterial color="#ffffff" toneMapped={false} />
      </mesh>
      <Billboard position={p}>
        <mesh>
          <planeGeometry args={[1.6, 1.6]} />
          <meshBasicMaterial map={halo} color={color} transparent blending={THREE.AdditiveBlending} depthWrite={false} toneMapped={false} />
        </mesh>
      </Billboard>
      <pointLight position={p} color={color} intensity={25} distance={4} />
    </group>
  );
};

/** Comprobante que sale de la impresora (datos de la toma local: ver TOMAS.pago.comprobante). */
const Comprobante: React.FC<{k: number}> = ({k}) => {
  const D = P.comprobante;
  const tex = useTexturaTexto((ctx, w, h) => {
    ctx.fillStyle = '#F7F8FC';
    ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = '#0A1240';
    ctx.textAlign = 'center';
    ctx.font = `800 64px ${F.display}`;
    ctx.fillText('Mistique', w / 2, 100);
    ctx.font = `600 34px ${F.texto}`;
    ctx.fillStyle = '#56679E';
    ctx.fillText('Hospital Valle Alto', w / 2, 150);
    ctx.strokeStyle = '#C9D0E6';
    ctx.setLineDash([10, 10]);
    ctx.lineWidth = 3;
    ctx.beginPath(); ctx.moveTo(40, 190); ctx.lineTo(w - 40, 190); ctx.stroke();
    ctx.setLineDash([]);
    ctx.font = `800 54px ${F.display}`;
    ctx.fillStyle = '#0A1240';
    ctx.fillText('COMPROBANTE DE PAGO', w / 2, 270);
    ctx.font = `700 40px ${F.mono}`;
    ctx.fillText(D.folio, w / 2, 330);
    const filas = [['Concepto', D.concepto], ['Paciente', D.paciente], ['Total', D.total], ['Webhook', 'firma verificada']];
    ctx.font = `500 34px ${F.texto}`;
    filas.forEach(([a, b], i) => {
      ctx.textAlign = 'left'; ctx.fillStyle = '#56679E'; ctx.fillText(a, 50, 420 + i * 62);
      ctx.textAlign = 'right'; ctx.fillStyle = '#0A1240'; ctx.fillText(b, w - 50, 420 + i * 62);
    });
    ctx.textAlign = 'center';
    redondeado(ctx, 110, 690, w - 220, 110, 55);
    ctx.fillStyle = '#2EDB8F';
    ctx.fill();
    ctx.fillStyle = '#04050A';
    ctx.font = `800 58px ${F.display}`;
    ctx.fillText('✓ PAGADO', w / 2, 765);
    ctx.font = `600 30px ${F.texto}`;
    ctx.fillStyle = '#8A5A00';
    ctx.fillText('RECREACIÓN · instancia local', w / 2, 850);
    // código de barras decorativo
    for (let i = 0; i < 70; i++) {
      ctx.fillStyle = '#0A1240';
      ctx.fillRect(60 + i * 9.6, 885, azar(i) > 0.5 ? 6 : 3, 70);
    }
  }, 768, 1000);
  const alto = 1.55 * k;
  tex.repeat.set(1, Math.max(0.001, k));
  tex.offset.set(0, 1 - Math.max(0.001, k));
  return (
    <group position={[2.95, 0.42, 1.3]} rotation={[-0.12, -0.35, 0]}>
      <RoundedBox args={[1.5, 0.42, 0.55]} radius={0.08} position={[0, -0.21, 0]}>
        <meshPhysicalMaterial color="#e8ebf3" roughness={0.35} metalness={0.1} clearcoat={0.6} />
      </RoundedBox>
      <mesh position={[0, 0.002, 0.05]}>
        <boxGeometry args={[1.25, 0.01, 0.06]} />
        <meshBasicMaterial color="#111" />
      </mesh>
      {k > 0.001 && (
        <mesh position={[0, alto / 2, 0.05]}>
          <planeGeometry args={[1.16, alto]} />
          <meshStandardMaterial map={tex} roughness={0.8} side={THREE.DoubleSide} />
        </mesh>
      )}
    </group>
  );
};

/** Tarjeta de la cita que gira de «Por pagar» a «Confirmada». */
const Cita: React.FC<{giro: number; aparece: number}> = ({giro, aparece}) => {
  if (aparece <= 0) return null;
  const linea = (estado: string, color: string) => [
    {texto: P.citaTarjeta.nombre, tam: 92, color: C.blanco},
    {texto: P.citaTarjeta.detalle, tam: 52, color: C.tenue, peso: 500, fuente: F.texto},
    {texto: estado, tam: 96, color},
  ];
  return (
    <group position={[-2.35, 1.05, 1.9]} rotation={[0, 0.3 + Math.PI * giro, 0]} scale={0.6 + 0.4 * aparece}>
      <Tarjeta3D position={[0, 0, 0.01]} ancho={2.3} pxAncho={1024} pxAlto={520} borde={C.aviso} lineas={linea('◔ Por pagar', C.aviso)} />
      <Tarjeta3D position={[0, 0, -0.01]} rotation={[0, Math.PI, 0]} ancho={2.3} pxAncho={1024} pxAlto={520} borde={C.ok} lineas={linea('✓ Confirmada', C.ok)} />
    </group>
  );
};

/** Mundo 3D de la recreación. `T` y `t` en tiempo LOCAL de su secuencia. */
const MundoRecreacion: React.FC<{T: Tiempos; t: number}> = ({T, t}) => {
  const lMon = useLienzo(1920, 1080);
  const destinos = useMemo(() => [{lienzo: lMon}], [lMon]);
  const durWeb = (P.webhook[1] - P.webhook[0]) / 1.15;
  const cita0 = Math.max(T.vuelta1 + durWeb, T.confirma - 0.5);
  const tramos: Tramo[] = [
    {desde: 0, hasta: T.vuelta1, srcIni: P.qr[0], srcFin: P.qr[1]},
    {desde: T.vuelta1, hasta: T.vuelta1 + durWeb, srcIni: P.webhook[0], srcFin: P.webhook[1]},
    {desde: cita0, hasta: cita0 + 2.3, srcIni: P.cita[0], srcFin: P.cita[1]},
    {desde: cita0 + 2.35, hasta: Math.max(cita0 + 3.4, T.dur), srcIni: P.bitacora[0], srcFin: P.bitacora[1]},
  ];

  // El aviso de pago: banco del cliente → pey → Mistique.
  const vuelta = useMemo(() => new THREE.CatmullRomCurve3([
    new THREE.Vector3(BANCO[0], BANCO[1] - 0.2, BANCO[2] + 0.45), new THREE.Vector3(7.3, 2.75, -1.9), new THREE.Vector3(PEY[0], PEY[1] - 0.2, PEY[2] + 0.45),
    new THREE.Vector3(3.7, 2.95, -0.9), new THREE.Vector3(2.15, 2.3, 0.35),
  ]), []);
  const uVuelta = prog(t, T.vuelta0, T.vuelta1 - T.vuelta0, forma);
  const enVuelo = t > T.vuelta0 && t < T.vuelta1 + 0.25;
  const activoBanco = Math.max(ventana(t, T.paga, T.vuelta0 + 0.5, 0.4, 0.4), enVuelo ? Math.exp(-((uVuelta - 0.03) ** 2) / 0.004) : 0);
  const activoPey = enVuelo ? Math.exp(-((uVuelta - 0.5) ** 2) / 0.004) : 0;

  const claves: ClaveCam[] = [
    {t: 0, pos: [4.3, 3.6, 10.8], mira: [4.2, 1.9, -0.8], fov: 46},
    {t: T.vuelta0, pos: [4.6, 3.5, 10.3], mira: [4.4, 1.9, -0.8], fov: 46},
    {t: T.vuelta1, pos: [2.6, 3.2, 8.2], mira: [1.5, 2.3, 0.0], fov: 38},
    {t: T.firma + 0.6, pos: [1.1, 2.6, 6.7], mira: [0.5, 2.1, 0.2], fov: 38},
    {t: T.comprobante - 0.2, pos: [3.1, 1.7, 5.6], mira: [2.5, 1.15, 0.9], fov: 38},
    {t: T.confirma - 0.3, pos: [-0.7, 2.1, 7.1], mira: [-0.9, 1.7, 0.6], fov: 38},
    {t: T.dur, pos: [-0.4, 2.4, 7.9], mira: [-0.6, 1.9, 0.3], fov: 38},
  ];

  const tarjetaWebhook = uVuelta > 0.08 && uVuelta < 0.86; // viaja bajo el paquete; al llegar, lo cuentan el panel de código y los pasos
  const pPaq = vuelta.getPointAt(Math.min(1, uVuelta)).add(new THREE.Vector3(0, -0.95, 0));
  const pW = pPaq;

  return (
    <>
      <Camara claves={claves} deriva={0.04} />
      <Estudio piso={0} acento={C.aviso} />
      <FuenteClip src={P.src} tramos={tramos} destinos={destinos} />

      <Monitor tex={lMon.tex} aspecto={16 / 9} ancho={4.2} position={MON} />
      <Tarjeta3D position={[0, 3.52, 0]} ancho={2.5} pxAncho={1200} pxAlto={230} borde={C.aviso}
        lineas={[{texto: 'Mistique · instancia local', tam: 86, color: C.blanco}]} opacidad={1 - prog(t, T.firma + 0.3, 0.5)} />

      <Nodo pos={PEY} titulo="pey" sub="API de cobros CoDi" activo={activoPey} color={C.azul400} />
      <Nodo pos={BANCO} titulo="Banco del cliente" sub="CoDi · red de Banxico" activo={activoBanco} color={C.carmesi400} />
      <Billboard position={[BANCO[0], BANCO[1] + 1.25, BANCO[2]]}>
        <Tarjeta3D ancho={2.5} pxAncho={1100} pxAlto={220} borde={C.ok} fondo="rgba(4,30,20,0.92)"
          lineas={[{texto: 'El cliente sí paga', tam: 96, color: C.ok}]} opacidad={ventana(t, T.paga + 0.1, T.vuelta0 + 1.0, 0.4, 0.4)} />
      </Billboard>

      <Line points={vuelta.getPoints(120)} color={C.ok} lineWidth={2.2} dashed dashSize={0.25} gapSize={0.15} transparent opacity={0.3 + 0.4 * (t > T.vuelta0 ? 1 : 0)} />
      <Paquete curva={vuelta} u={uVuelta} color={C.ok} visible={enVuelo} />

      {tarjetaWebhook && (
        <Billboard position={[pW.x, pW.y, pW.z]}>
          <group>
            <Tarjeta3D ancho={2.6} pxAncho={1100} pxAlto={300} borde={C.azul400}
              lineas={[{texto: 'webhook firmado', tam: 92, color: C.blanco}, {texto: 'codi.qr.payment_received', tam: 56, color: C.azul200, peso: 600, fuente: F.mono}]} />
          </group>
        </Billboard>
      )}

      <Comprobante k={prog(t, T.comprobante - 0.2, 1.2, sale)} />
      <Cita aparece={prog(t, T.confirma - 1.1, 0.6, resorte)} giro={prog(t, T.confirma, 0.7, resorte)} />
    </>
  );
};

/** Tarjeta de código con las cabeceras de Standard Webhooks (ilustrativas; el aviso de la recreación lo firmamos nosotros). */
const Codigo: React.FC<{t: number; T: Tiempos}> = ({t, T}) => {
  const v = ventana(t, T.vuelta0 + 0.3, T.comprobante + 0.2, 0.5, 0.4);
  if (v <= 0) return null;
  const lineas: [string, string][] = [
    ['POST', ' /webhooks/pey'],
    ['webhook-id:', ' msg_2q8Yh3…'],
    ['webhook-timestamp:', ' 1765530841'],
    ['webhook-signature:', ' v1,K7d0Qm9x…='],
    ['', ''],
    ['{"type":', ' "codi.qr.payment_received", …}'],
  ];
  const n = Math.floor(prog(t, T.vuelta0 + 0.4, 1.4, (x) => x) * lineas.length);
  const ok = prog(t, T.firma, 0.4);
  return (
    <div style={{position: 'absolute', right: 72, top: 134, width: 660, opacity: v, transform: `translateY(${(1 - v) * 30}px)`,
      background: 'rgba(6,9,20,.88)', border: `1px solid ${C.borde}`, borderRadius: 18, padding: '22px 28px', fontFamily: F.mono, fontSize: 25, lineHeight: 1.55,
      boxShadow: '0 20px 60px rgba(0,0,0,.5)'}}>
      <div style={{display: 'flex', gap: 10, marginBottom: 12, alignItems: 'center'}}>
        {[C.carmesi400, C.aviso, C.ok].map((c) => <div key={c} style={{width: 14, height: 14, borderRadius: 7, background: c}} />)}
        <span style={{marginLeft: 12, color: C.aviso, fontSize: 21}}>aviso de prueba → Mistique local · Standard Webhooks</span>
      </div>
      {lineas.slice(0, n).map(([a, b], i) => (
        <div key={i} style={{whiteSpace: 'nowrap'}}><span style={{color: C.azul400}}>{a}</span><span style={{color: C.blanco}}>{b}</span></div>
      ))}
      <div style={{marginTop: 10, color: C.ok, fontWeight: 700, opacity: ok, transform: `scale(${0.9 + 0.1 * ok})`, transformOrigin: 'left'}}>
        ✓ HMAC-SHA256(secreto, id.timestamp.cuerpo) = firma
      </div>
    </div>
  );
};

const Pasos: React.FC<{t: number; T: Tiempos}> = ({t, T}) => {
  const pasos: [string, number][] = [['Firma verificada', T.firma], ['Pago registrado', T.registra], ['Comprobante emitido', T.comprobante], ['Cita confirmada', T.confirma]];
  return (
    <div style={{position: 'absolute', left: 80, top: 126, display: 'flex', flexDirection: 'column', gap: 14, padding: '16px 24px 18px 16px', borderRadius: 18,
      background: 'rgba(6,9,20,.86)', border: `1px solid ${C.borde}`, opacity: prog(t, T.firma, 0.3)}}>
      {pasos.map(([txt, tt], i) => {
        const k = prog(t, tt, 0.5, resorte);
        if (k <= 0) return null;
        return (
          <div key={i} style={{display: 'flex', alignItems: 'center', gap: 16, opacity: Math.min(1, k * 1.5), transform: `translateX(${(1 - k) * -40}px)`,
            fontFamily: F.texto, fontWeight: 650, fontSize: 34, color: C.blanco, textShadow: '0 2px 12px rgba(0,0,0,.8)'}}>
            <div style={{width: 44, height: 44, borderRadius: 22, background: C.ok, color: C.negro, display: 'flex', alignItems: 'center', justifyContent: 'center', fontWeight: 900, fontSize: 27,
              boxShadow: `0 0 24px ${C.ok}88`}}>✓</div>
            {txt}
          </div>
        );
      })}
    </div>
  );
};

// ═════════════════════════ Escena ═════════════════════════

export const E05: React.FC = () => {
  const {t, m, dur} = useEscena('05');
  const K = R.celular;
  // Cortes: cámara → celular (tA) → gráfico «venció sin pago» (tV) → recreación (tS).
  const tA = m.ahi - 0.35;
  const tV = m.nada + 0.35;
  const tS = m.paga - 0.15;
  const iniTel = Math.max(0, tA - 0.5); // inicio de la secuencia 3D del celular
  const iniRec = tS - 0.35; // inicio de la secuencia 3D de la recreación (y de su etiqueta)
  const T = tiempos(m, dur, 0);

  // Pantalla del celular (tiempos locales de su secuencia): tarjeta → rechazo → «¡Rechazo exitoso!».
  const a0 = tA - 0.2 - iniTel;
  const r1 = m.rechazo - 0.35 - iniTel;
  const r0 = Math.min(r1 - 2.2, Math.max(a0 + 2.05, m.nadie - 0.7 - iniTel));
  const tramosTel: Tramo[] = [
    {desde: a0, hasta: Math.min(a0 + 2.0, r0 - 0.05), srcIni: K.tarjeta[0], srcFin: K.tarjeta[1]},
    {desde: r0, hasta: r1, srcIni: K.rechazo[0], srcFin: K.rechazo[1]},
    {desde: r1, hasta: r1 + (K.exitoso[1] - K.exitoso[0]), srcIni: K.exitoso[0], srcFin: K.exitoso[1]},
  ];
  const real = 1 - prog(t, tV - 0.3, 0.3, forma); // opacidad de todo lo «real»
  const venc = ventana(t, tV - 0.05, iniRec + 0.3, 0.3, 0.3); // opacidad del gráfico «venció sin pago»
  const rec = prog(t, iniRec, 0.3); // opacidad de la recreación

  return (
    <AbsoluteFill style={{background: '#05070f'}}>
      {/* ───── 1 · Grabación real ───── */}
      {t < tV + 0.1 && (
        <AbsoluteFill style={{opacity: real}}>
          <Sequence from={Math.round(iniTel * FPS)} durationInFrames={Math.max(1, Math.round((tV + 0.2 - iniTel) * FPS))} layout="none">
            <AbsoluteFill style={{opacity: prog(t, tA - 0.3, 0.45)}}>
              <ThreeCanvas width={1920} height={1080} gl={{antialias: true, alpha: false}} camera={{fov: 34, near: 0.1, far: 80}}>
                <color attach="background" args={['#05070f']} />
                <fog attach="fog" args={['#05070f', 10, 28]} />
                <MundoTelefono tramos={tramosTel} dur={tV + 0.2 - iniTel} />
              </ThreeCanvas>
              <AbsoluteFill style={{background: 'radial-gradient(ellipse at 50% 45%, transparent 52%, rgba(0,0,0,.6) 100%)'}} />
            </AbsoluteFill>
          </Sequence>
          <CamaraReal t={t} m={m} fin={tA} />
          <Comparacion t={t} m={m} fin={tV + 0.1} />
          <LupaFolio t={t} t0={m.folio - 0.2} t1={m.nadie - 0.35} />
          <Rechazo t={t} m={m} sello={m.rechazo - 0.3} fin={tV + 0.1} />
          <div style={{position: 'absolute', left: 96, top: 38}}>
            <Procedencia tipo="real" texto="Grabación real" sub={`producción · ${R.fecha}`} estilo={{opacity: prog(t, 0.15, 0.4), transform: `translateX(${(1 - prog(t, 0.15, 0.5)) * -30}px)`}} />
          </div>
          <div style={{position: 'absolute', right: 96, top: 56}}>
            <Kicker texto="El cobro · CoDi con pey" t={t} t0={Math.max(0.2, m.bueno - 0.2)} />
          </div>
        </AbsoluteFill>
      )}

      {/* ───── 1b · Gráfico: el cobro vence sin pago (NO es grabación) ───── */}
      {venc > 0 && (
        <AbsoluteFill style={{opacity: venc}}>
          <Vencido t={t} m={m} t0={tV} />
          <div style={{position: 'absolute', left: 96, top: 38}}>
            <Procedencia tipo="interfaz" texto="Interfaz de Mistique" sub="gráfico · vigencia del cobro: 10 min" />
          </div>
        </AbsoluteFill>
      )}

      {/* ───── 2 · Recreación (etiquetada de principio a fin) ───── */}
      {t >= iniRec && (
        <AbsoluteFill style={{opacity: rec}}>
          <Sequence from={Math.round(iniRec * FPS)} layout="none">
            <ThreeCanvas width={1920} height={1080} gl={{antialias: true, alpha: false}} camera={{fov: 38, near: 0.1, far: 120}}>
              <color attach="background" args={['#05070f']} />
              <fog attach="fog" args={['#05070f', 14, 34]} />
              <MundoRecreacion T={tiempos(m, dur, iniRec)} t={t - iniRec} />
            </ThreeCanvas>
          </Sequence>
          <AbsoluteFill style={{background: 'radial-gradient(ellipse at 50% 45%, transparent 50%, rgba(0,0,0,.55) 100%)'}} />
          <Codigo t={t} T={T} />
          <Pasos t={t} T={T} />
          {t > T.confirma + 1.2 && (
            <div style={{position: 'absolute', left: 640, right: 80, top: 150}}>
              <Palabras texto="Sin que nadie concilie a mano." t={t} t0={T.confirma + 1.3} tam={58} alinear="left" resaltar={['mano']} colorResalte={C.ok} />
            </div>
          )}
          <div style={{position: 'absolute', left: 96, top: 38}}>
            <Procedencia tipo="recreacion" texto="Recreación" sub="aviso de pago firmado por nosotros en una instancia local" />
          </div>
        </AbsoluteFill>
      )}
    </AbsoluteFill>
  );
};
