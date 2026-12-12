// Escena 05 · El pago con CoDi y pey — una sola toma 3D continua:
// Mistique (monitor de recepción) → pey → banco del cliente → celular (notificación, autoriza)
// → paquete de vuelta como webhook con «HMAC-SHA256 ✓ firma verificada» → comprobante impreso
// → la cita gira de «Por pagar» a «Confirmada».
//
// El celular es la SIMULACIÓN etiquetada de tools/video/telefono.html. Para usar la toma real:
// `npm run render -- --escena05Real=C:/ruta/pago-real.mp4` (ver README). Con ella se quitan las
// etiquetas de simulación y la pantalla del celular muestra ese video.
import {Billboard, Line, RoundedBox} from '@react-three/drei';
import {ThreeCanvas} from '@remotion/three';
import React, {useMemo} from 'react';
import {AbsoluteFill} from 'remotion';
import * as THREE from 'three';
import {Clip2D} from '../comp/Clip';
import {Kicker, Palabras, Simulacion, Chip} from '../comp/Texto';
import {useEscena} from '../datos';
import {C, F, azar, forma, lerp, prog, resorte, sale, ventana} from '../marca';
import {Camara, ClaveCam, Estudio, FuenteClip, Monitor, Tarjeta3D, Telefono, redondeado, useHalo, useLienzo, useTexturaTexto} from '../three/kit';
import {TOMAS} from '../tomas';

const P = TOMAS.pago;
const MON: [number, number, number] = [0, 0, 0];
const PEY: [number, number, number] = [5.4, 2.2, -2.2];
const BANCO: [number, number, number] = [9.0, 2.1, -2.4];
const TEL: [number, number, number] = [13.4, 2.05, 0.9];

type Tiempos = ReturnType<typeof tiempos>;
function tiempos(m: Record<string, number>, dur: number) {
  const b0 = m.notif - 0.4;
  const b1 = m.webhook + 0.2;
  return {
    b0, b1,
    ida0: m.celular + 0.5, ida1: m.notif - 0.15,
    vuelta0: m.webhook - 0.1, vuelta1: Math.min(m.firma - 0.1, m.webhook + 2.4),
    firma: m.firma, registra: m.registra, comprobante: m.comprobante, confirma: m.confirma, dur,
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

/** Comprobante que sale de la impresora. */
const Comprobante: React.FC<{k: number}> = ({k}) => {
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
    ctx.fillText('HVA-000002', w / 2, 330);
    const filas = [['Concepto', 'Consulta cardiología'], ['Paciente', 'Regina F.'], ['Medio', 'CoDi · pey'], ['Webhook', 'firma verificada']];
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
    // código de barras decorativo
    for (let i = 0; i < 70; i++) {
      ctx.fillStyle = '#0A1240';
      ctx.fillRect(60 + i * 9.6, 850, azar(i) > 0.5 ? 6 : 3, 90);
    }
  }, 768, 1000);
  const alto = 1.55 * k;
  tex.repeat.set(1, Math.max(0.001, k));
  tex.offset.set(0, 1 - Math.max(0.001, k));
  return (
    <group position={[2.55, 0.42, 1.2]} rotation={[-0.12, -0.35, 0]}>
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
    {texto: 'Regina Fuentes Lara', tam: 92, color: C.blanco},
    {texto: 'Cardiología · 12:00 · Consultorio 2', tam: 52, color: C.tenue, peso: 500, fuente: F.texto},
    {texto: estado, tam: 96, color},
  ];
  return (
    <group position={[-1.95, 1.05, 1.9]} rotation={[0, 0.3 + Math.PI * giro, 0]} scale={0.6 + 0.4 * aparece}>
      <Tarjeta3D position={[0, 0, 0.01]} ancho={2.3} pxAncho={1024} pxAlto={520} borde={C.aviso} lineas={linea('◔ Por pagar', C.aviso)} />
      <Tarjeta3D position={[0, 0, -0.01]} rotation={[0, Math.PI, 0]} ancho={2.3} pxAncho={1024} pxAlto={520} borde={C.ok} lineas={linea('✓ Confirmada', C.ok)} />
    </group>
  );
};

const Mundo: React.FC<{T: Tiempos; t: number; real: string | null; realDur: number}> = ({T, t, real, realDur}) => {
  const lMon = useLienzo(1300, 1000);
  const lTel = useLienzo(384, 844, '#ffffff');
  const lReal = useLienzo(432, 950, '#000000');
  const destinos = useMemo(() => (real ? [{lienzo: lMon, recorte: P.mistique}] : [{lienzo: lMon, recorte: P.mistique}, {lienzo: lTel, recorte: P.celular}]), [real, lMon, lTel]);
  const tramos = [
    {desde: 0, hasta: T.b0, srcIni: P.a[0], srcFin: P.a[1]},
    {desde: T.b0, hasta: T.b1, srcIni: P.b[0], srcFin: P.b[1]},
    {desde: T.b1, hasta: T.b1 + (P.c[1] - P.c[0]) / 0.8, srcIni: P.c[0], srcFin: P.c[1]},
  ];

  const ida = useMemo(() => new THREE.CatmullRomCurve3([
    new THREE.Vector3(1.6, 2.4, 0.3), new THREE.Vector3(3.4, 3.2, -1.2), new THREE.Vector3(PEY[0], PEY[1], PEY[2] + 0.2),
    new THREE.Vector3(7.7, 2.9, -2.0), new THREE.Vector3(BANCO[0], BANCO[1], BANCO[2] + 0.2), new THREE.Vector3(12.0, 2.6, 0.0), new THREE.Vector3(TEL[0], TEL[1], TEL[2] + 0.1),
  ]), []);
  const vuelta = useMemo(() => new THREE.CatmullRomCurve3([...ida.points].reverse().map((p) => p.clone().add(new THREE.Vector3(0, -0.35, 0.25)))), [ida]);

  const uIda = prog(t, T.ida0, T.ida1 - T.ida0, forma);
  const uVuelta = prog(t, T.vuelta0, T.vuelta1 - T.vuelta0, forma);
  const activoPey = Math.max(Math.exp(-((uIda - 0.36) ** 2) / 0.004) * (t < T.ida1 + 0.3 ? 1 : 0), Math.exp(-((uVuelta - 0.64) ** 2) / 0.004) * (t > T.vuelta0 ? 1 : 0));
  const activoBanco = Math.max(Math.exp(-((uIda - 0.7) ** 2) / 0.004) * (t < T.ida1 + 0.3 ? 1 : 0), Math.exp(-((uVuelta - 0.3) ** 2) / 0.004) * (t > T.vuelta0 ? 1 : 0));
  const firmaK = prog(t, T.firma, 0.5, resorte);
  const enTel = t > T.ida1 + 0.35 && t < T.b1 - 0.1;

  const claves: ClaveCam[] = [
    {t: 0, pos: [0.9, 2.9, 7.4], mira: [0, 2.15, 0], fov: 36},
    {t: T.ida0 - 1.6, pos: [0.15, 2.2, 4.25], mira: [0, 2.12, 0], fov: 36},
    {t: T.ida0 - 0.2, pos: [0.1, 2.2, 4.05], mira: [0, 2.12, 0], fov: 36},
    {t: lerp(T.ida0, T.ida1, 0.5), pos: [5.5, 4.2, 8.6], mira: [7.2, 2.0, -1.0], fov: 40},
    {t: T.ida1 + 0.1, pos: [14.05, 2.3, 6.3], mira: [13.75, 2.25, 0.9], fov: 34},
    {t: T.b1 - 0.4, pos: [13.9, 2.28, 5.9], mira: [13.72, 2.25, 0.9], fov: 34},
    {t: lerp(T.vuelta0, T.vuelta1, 0.55), pos: [7.5, 3.9, 8.8], mira: [5.4, 2.0, -1.0], fov: 40},
    {t: T.firma + 0.4, pos: [1.9, 3.0, 7.6], mira: [1.15, 2.55, 0.3], fov: 38},
    {t: T.comprobante - 0.2, pos: [1.9, 1.55, 5.4], mira: [1.4, 1.05, 0.9], fov: 38},
    {t: T.confirma - 0.3, pos: [-0.3, 2.1, 6.9], mira: [-0.5, 1.7, 0.6], fov: 38},
    {t: T.dur, pos: [-0.1, 2.4, 7.6], mira: [-0.3, 1.9, 0.3], fov: 38},
  ];

  const tarjetaWebhook = uVuelta > 0.14 && t < T.comprobante - 0.25;
  const pPaq = vuelta.getPointAt(Math.min(1, uVuelta)).add(new THREE.Vector3(0, 0.75, 0));
  const parque = new THREE.Vector3(0.7, 3.8, 1.0);
  const pW = pPaq.lerp(parque, prog(t, T.vuelta1 - 0.3, 0.7, forma));

  return (
    <>
      <Camara claves={claves} deriva={0.04} />
      <Estudio piso={0} />
      <FuenteClip src={P.src} tramos={tramos} destinos={destinos} />
      {real && <FuenteClip src={real} tramos={[{desde: T.b0, hasta: T.b0 + realDur, srcIni: 0, srcFin: realDur}]} destinos={[{lienzo: lReal, cubrir: true}]} />}

      <Monitor tex={lMon.tex} aspecto={1.3} ancho={3.6} position={MON} />
      <Tarjeta3D position={[0, 4.55, 0]} ancho={1.9} pxAncho={1024} pxAlto={260} borde={C.azul400}
        lineas={[{texto: 'Mistique · recepción', tam: 92, color: C.blanco}]} opacidad={prog(t, T.ida0 - 0.4, 0.6) * (1 - prog(t, T.firma + 0.5, 0.5))} />

      <group visible={!enTel}>
        <Nodo pos={PEY} titulo="pey" sub="API de cobros CoDi" activo={activoPey} color={C.azul400} />
        <Nodo pos={BANCO} titulo="Banco del cliente" sub="CoDi · red de Banxico" activo={activoBanco} color={C.carmesi400} />
      </group>

      <Line points={ida.getPoints(120)} color={C.azul400} lineWidth={2.2} dashed dashSize={0.25} gapSize={0.15} transparent opacity={0.55} />
      <Line points={vuelta.getPoints(120)} color={C.ok} lineWidth={2.2} dashed dashSize={0.25} gapSize={0.15} transparent opacity={0.25 + 0.4 * (t > T.vuelta0 ? 1 : 0)} />

      <Paquete curva={ida} u={uIda} color={C.azul400} visible={t > T.ida0 && t < T.ida1 + 0.25} />
      <Paquete curva={vuelta} u={uVuelta} color={C.ok} visible={t > T.vuelta0 && t < T.vuelta1 + 0.25} />

      <Telefono tex={real ? lReal.tex : lTel.tex} aspecto={real ? 432 / 950 : 384 / 844} alto={2.2} position={TEL} rotation={[0, -0.12, 0]} />
      {!real && (
        <Tarjeta3D position={[TEL[0] - 0.05, TEL[1] + 1.38, TEL[2]]} rotation={[0, -0.12, 0]} ancho={1.25} pxAncho={1024} pxAlto={200} borde={C.aviso} fondo="rgba(40,28,0,0.92)"
          lineas={[{texto: '● SIMULACIÓN · DEMO', tam: 96, color: C.aviso}]} />
      )}

      {tarjetaWebhook && (
        <Billboard position={[pW.x, pW.y, pW.z]}>
          <group scale={0.9 + 0.1 * firmaK}>
            {firmaK < 0.5 ? (
              <Tarjeta3D ancho={2.6} pxAncho={1100} pxAlto={300} borde={C.azul400}
                lineas={[{texto: 'webhook firmado', tam: 92, color: C.blanco}, {texto: 'codi.pn.payment_received', tam: 56, color: C.azul200, peso: 600, fuente: F.mono}]} />
            ) : (
              <Tarjeta3D ancho={2.6} pxAncho={1100} pxAlto={300} borde={C.ok} fondo="rgba(4,30,20,0.92)"
                lineas={[{texto: 'HMAC-SHA256 ✓', tam: 100, color: C.ok}, {texto: 'firma verificada', tam: 66, color: C.blanco, peso: 600, fuente: F.texto}]} />
            )}
          </group>
        </Billboard>
      )}

      <Comprobante k={prog(t, T.comprobante - 0.2, 1.2, sale)} />
      <Cita aparece={prog(t, T.confirma - 1.1, 0.6, resorte)} giro={prog(t, T.confirma, 0.7, resorte)} />
    </>
  );
};

/** Tarjeta de código con las cabeceras de Standard Webhooks (ilustrativas). */
const Codigo: React.FC<{t: number; T: Tiempos}> = ({t, T}) => {
  const v = ventana(t, T.vuelta0 + 0.3, T.comprobante + 0.2, 0.5, 0.4);
  if (v <= 0) return null;
  const lineas: [string, string][] = [
    ['POST', ' /webhooks/pey'],
    ['webhook-id:', ' msg_2q8Yh3…'],
    ['webhook-timestamp:', ' 1765530841'],
    ['webhook-signature:', ' v1,K7d0Qm9x…='],
    ['', ''],
    ['{"type":', ' "codi.pn.payment_received", …}'],
  ];
  const n = Math.floor(prog(t, T.vuelta0 + 0.4, 1.4, (x) => x) * lineas.length);
  const ok = prog(t, T.firma, 0.4);
  return (
    <div style={{position: 'absolute', right: 72, top: 150, width: 640, opacity: v, transform: `translateY(${(1 - v) * 30}px)`,
      background: 'rgba(6,9,20,.86)', border: `1px solid ${C.borde}`, borderRadius: 18, padding: '22px 28px', fontFamily: F.mono, fontSize: 25, lineHeight: 1.55,
      boxShadow: '0 20px 60px rgba(0,0,0,.5)'}}>
      <div style={{display: 'flex', gap: 10, marginBottom: 12}}>
        {[C.carmesi400, C.aviso, C.ok].map((c) => <div key={c} style={{width: 14, height: 14, borderRadius: 7, background: c}} />)}
        <span style={{marginLeft: 12, color: C.tenue, fontSize: 20}}>pey → Mistique · Standard Webhooks</span>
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

/** Recuadro con la página real del cobro por QR: espera con anillo orbital → «¡PAGADO!» con ticket. */
const CobroQr: React.FC<{t: number; q0: number; q1: number}> = ({t, q0, q1}) => {
  const v = ventana(t, q0, q1, 0.35, 0.35);
  if (v <= 0) return null;
  const Q = TOMAS.cobroQr;
  const ancho = 720;
  const esc = ancho / Q.recorte.w;
  const medio = q0 + (q1 - q0) * 0.42;
  return (
    <div style={{position: 'absolute', right: 84, top: 236, opacity: v, transform: `translateY(${(1 - v) * 36}px) rotate(1.2deg)`}}>
      <div style={{position: 'relative', width: ancho, height: Q.recorte.h * esc, borderRadius: 24, overflow: 'hidden', border: `3px solid ${C.azul400}`,
        boxShadow: `0 30px 80px rgba(0,0,0,.65), 0 0 60px ${C.azul400}33`, background: C.negro}}>
        <div style={{position: 'absolute', left: -Q.recorte.x * esc, top: -Q.recorte.y * esc, width: 1920 * esc, height: 1080 * esc}}>
          <Clip2D src={Q.src} mapa={[[q0, Q.espera[0]], [medio, Q.espera[1]], [medio + 0.001, Q.pagado[0]], [q1, Q.pagado[1]]]} />
        </div>
      </div>
      <div style={{marginTop: 14, fontFamily: F.mono, fontSize: 22, color: C.tenue, textAlign: 'right'}}>cobro con código QR · página real de Mistique</div>
    </div>
  );
};

const Pasos: React.FC<{t: number; T: Tiempos}> = ({t, T}) => {
  const pasos: [string, number][] = [['Firma verificada', T.firma], ['Pago registrado', T.registra], ['Comprobante emitido', T.comprobante], ['Cita confirmada', T.confirma]];
  return (
    <div style={{position: 'absolute', left: 96, top: 120, display: 'flex', flexDirection: 'column', gap: 14}}>
      {pasos.map(([txt, tt], i) => {
        const k = prog(t, tt, 0.5, resorte);
        if (k <= 0) return null;
        return (
          <div key={i} style={{display: 'flex', alignItems: 'center', gap: 16, opacity: Math.min(1, k * 1.5), transform: `translateX(${(1 - k) * -40}px)`,
            fontFamily: F.texto, fontWeight: 650, fontSize: 32, color: C.blanco}}>
            <div style={{width: 42, height: 42, borderRadius: 21, background: C.ok, color: C.negro, display: 'flex', alignItems: 'center', justifyContent: 'center', fontWeight: 900, fontSize: 26,
              boxShadow: `0 0 24px ${C.ok}88`}}>✓</div>
            {txt}
          </div>
        );
      })}
    </div>
  );
};

export const E05: React.FC = () => {
  const {t, m, dur, L} = useEscena('05');
  const T = tiempos(m, dur);
  const real = L.medios?.escena05Real ?? null;
  const enTel = t > T.ida1 - 0.2 && t < T.b1 + 0.2;
  return (
    <AbsoluteFill style={{background: C.negro}}>
      <ThreeCanvas width={1920} height={1080} gl={{antialias: true, alpha: false}} camera={{fov: 36, near: 0.1, far: 120}}>
        <color attach="background" args={['#05070f']} />
        <fog attach="fog" args={['#05070f', 14, 34]} />
        <Mundo T={T} t={t} real={real} realDur={real ? (L.medios.duraciones?.[real] ?? 10) : 0} />
      </ThreeCanvas>
      <AbsoluteFill style={{background: 'radial-gradient(ellipse at 50% 45%, transparent 50%, rgba(0,0,0,.55) 100%)'}} />

      {/* rótulos 2D */}
      <div style={{position: 'absolute', left: 96, top: 84, opacity: 1 - prog(t, T.ida0, 0.4)}}>
        <Kicker texto="El cobro · CoDi con pey" t={t} t0={m.bueno - 0.2} />
      </div>
      <div style={{position: 'absolute', left: 96, top: 150, display: 'flex', gap: 18, opacity: 1 - prog(t, T.ida0 + 0.2, 0.4)}}>
        <Chip texto="Código QR" icono="▦" t={t} t0={m.qr} />
        <Chip texto="Notificación al celular" icono="◉" t={t} t0={m.celular} color={C.carmesi400} />
      </div>
      {enTel && !real && (
        <div style={{position: 'absolute', left: 96, top: 96, opacity: ventana(t, T.ida1 - 0.2, T.b1 + 0.2, 0.4, 0.3)}}>
          <Simulacion texto="Celular simulado · demo" />
          <div style={{marginTop: 12, fontFamily: F.texto, fontSize: 24, color: C.tenue, maxWidth: 520}}>
            Maqueta de una app bancaria genérica. Lo que pasa en Mistique es la app real.
          </div>
        </div>
      )}
      {enTel && (
        <div style={{position: 'absolute', right: 96, top: 110, display: 'flex', flexDirection: 'column', gap: 16, alignItems: 'flex-end'}}>
          <Chip texto="Notificación de su banco" t={t} t0={m.notif} t1={T.b1 + 0.2} color={C.azul400} />
          <Chip texto="Revisa el monto y autoriza" t={t} t0={m.autoriza} t1={T.b1 + 0.2} color={C.ok} />
        </div>
      )}
      <CobroQr t={t} q0={m.qr - 0.1} q1={Math.max(m.qr + 2.6, Math.min(m.notif - 0.9, m.qr + 4.2))} />
      <Codigo t={t} T={T} />
      <Pasos t={t} T={T} />
      {t > T.confirma + 1.2 && (
        <div style={{position: 'absolute', left: 560, right: 80, top: 96}}>
          <Palabras texto="Sin que nadie concilie a mano." t={t} t0={T.confirma + 1.3} tam={58} alinear="left" resaltar={['mano']} colorResalte={C.ok} />
        </div>
      )}
    </AbsoluteFill>
  );
};
