// Kit 3D: texturas de video (tomas reales), dispositivos procedurales, estudio de luz y cámara.
// Modelos propios (cajas redondeadas, biseles, brillo de pantalla); sin modelos de terceros.
import {useFrame, useThree} from '@react-three/fiber';
import {ContactShadows, Environment, Lightformer, RoundedBox} from '@react-three/drei';
import {Video} from '@remotion/media';
import React, {useCallback, useContext, useMemo, useRef, useState} from 'react';
import {LineaCtx} from '../datos';
import {Freeze, staticFile, useCurrentFrame} from 'remotion';
import * as THREE from 'three';
import {C, F, FPS, forma, lerp} from '../marca';

// ───────────── texturas ─────────────
export type Lienzo = {canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D; tex: THREE.CanvasTexture};
export function useLienzo(w: number, h: number, fondo = C.negro): Lienzo {
  const [l] = useState(() => {
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d')!;
    ctx.fillStyle = fondo;
    ctx.fillRect(0, 0, w, h);
    const tex = new THREE.CanvasTexture(canvas);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = 8;
    return {canvas, ctx, tex};
  });
  return l;
}

export type Recorte = {x: number; y: number; w: number; h: number};
export type Destino = {lienzo: Lienzo; recorte?: Recorte; cubrir?: boolean};
/** Tramo de una toma: en [desde, hasta) (s locales de la escena) muestra [srcIni, srcFin] de la toma. */
export type Tramo = {desde: number; hasta: number; srcIni: number; srcFin: number};

/**
 * Reproduce una toma (o varios tramos de ella) y copia cada cuadro, recortado, a uno o más lienzos.
 * Va dentro de <ThreeCanvas>.
 */
export const FuenteClip: React.FC<{src: string; tramos: Tramo[]; destinos: Destino[]}> = ({src, tramos, destinos}) => {
  const {advance} = useThree();
  const L = useContext(LineaCtx);
  const f = useCurrentFrame();
  const alCuadro = useCallback(
    (img: CanvasImageSource) => {
      const iw = (img as any).displayWidth ?? (img as any).videoWidth ?? (img as any).width ?? 1920;
      const ih = (img as any).displayHeight ?? (img as any).videoHeight ?? (img as any).height ?? 1080;
      for (const d of destinos) {
        const r = d.recorte ?? {x: 0, y: 0, w: iw, h: ih};
        const {canvas, ctx, tex} = d.lienzo;
        if (d.cubrir) {
          const s = Math.max(canvas.width / r.w, canvas.height / r.h);
          const sw = canvas.width / s;
          const sh = canvas.height / s;
          ctx.drawImage(img, r.x + (r.w - sw) / 2, r.y + (r.h - sh) / 2, sw, sh, 0, 0, canvas.width, canvas.height);
        } else {
          ctx.drawImage(img, r.x, r.y, r.w, r.h, 0, 0, canvas.width, canvas.height);
        }
        tex.needsUpdate = true;
      }
      advance(performance.now());
    },
    [destinos, advance],
  );
  // Remapeo de tiempo: el instante de la toma para este cuadro (congela antes/después de los tramos).
  const t = f / FPS;
  const ord = [...tramos].sort((a, b) => a.desde - b.desde);
  let s = ord[0].srcIni;
  for (const tr of ord) {
    if (t >= tr.desde) s = t >= tr.hasta ? tr.srcFin : tr.srcIni + ((t - tr.desde) / Math.max(1e-6, tr.hasta - tr.desde)) * (tr.srcFin - tr.srcIni);
  }
  const max = (L?.medios?.duraciones?.[src] ?? 9999) - 0.07;
  s = Math.max(0, Math.min(max, s));
  return (
    <Freeze frame={Math.floor(s * FPS)}>
      <Video src={staticFile(src)} onVideoFrame={alCuadro} muted headless />
    </Freeze>
  );
};

/** Textura con texto (etiquetas 3D). Se dibuja una vez. */
export function useTexturaTexto(dibujar: (ctx: CanvasRenderingContext2D, w: number, h: number) => void, w = 1024, h = 512, deps: any[] = []) {
  return useMemo(() => {
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    const ctx = c.getContext('2d')!;
    dibujar(ctx, w, h);
    const tex = new THREE.CanvasTexture(c);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = 8;
    return tex;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
}

export function redondeado(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

/** Plano con una tarjeta de texto (fondo de vidrio oscuro, borde de color). */
export const Tarjeta3D: React.FC<{
  lineas: {texto: string; tam: number; color?: string; peso?: number; fuente?: string}[];
  ancho?: number; borde?: string; fondo?: string; pxAncho?: number; pxAlto?: number; opacidad?: number;
} & React.JSX.IntrinsicElements['group']> = ({lineas, ancho = 2, borde = C.azul400, fondo = 'rgba(10,14,28,0.88)', pxAncho = 1024, pxAlto = 400, opacidad = 1, ...g}) => {
  const tex = useTexturaTexto((ctx, w, h) => {
    redondeado(ctx, 6, 6, w - 12, h - 12, 44);
    ctx.fillStyle = fondo;
    ctx.fill();
    ctx.lineWidth = 8;
    ctx.strokeStyle = borde;
    ctx.stroke();
    const total = lineas.reduce((a, l) => a + l.tam * 1.25, 0);
    let y = (h - total) / 2;
    for (const l of lineas) {
      ctx.font = `${l.peso ?? 700} ${l.tam}px ${l.fuente ?? F.display}`;
      ctx.fillStyle = l.color ?? C.blanco;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'top';
      ctx.fillText(l.texto, w / 2, y + l.tam * 0.1);
      y += l.tam * 1.25;
    }
  }, pxAncho, pxAlto, [JSON.stringify(lineas), borde, fondo]);
  return (
    <group {...g}>
      <mesh>
        <planeGeometry args={[ancho, (ancho * pxAlto) / pxAncho]} />
        <meshBasicMaterial map={tex} transparent opacity={opacidad} toneMapped={false} depthWrite={false} side={THREE.DoubleSide} />
      </mesh>
    </group>
  );
};

// ───────────── materiales ─────────────
const METAL = {color: '#1b2030', metalness: 0.85, roughness: 0.28, clearcoat: 1, clearcoatRoughness: 0.15} as const;

/** Pantalla: imagen emisiva + reflejo de vidrio sutil. */
const Pantalla: React.FC<{tex: THREE.Texture; w: number; h: number; brillo?: number}> = ({tex, w, h, brillo = 1.14}) => {
  const reflejo = useTexturaTexto((ctx, W, H) => {
    const g = ctx.createLinearGradient(0, 0, W, H);
    g.addColorStop(0, 'rgba(255,255,255,0)');
    g.addColorStop(0.42, 'rgba(255,255,255,0)');
    g.addColorStop(0.5, 'rgba(255,255,255,0.55)');
    g.addColorStop(0.62, 'rgba(255,255,255,0)');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, W, H);
  }, 256, 256);
  return (
    <group>
      <mesh>
        <planeGeometry args={[w, h]} />
        <meshBasicMaterial map={tex} toneMapped={false} color={new THREE.Color(brillo, brillo, brillo)} />
      </mesh>
      <mesh position={[0, 0, 0.002]}>
        <planeGeometry args={[w, h]} />
        <meshBasicMaterial map={reflejo} transparent opacity={0.06} blending={THREE.AdditiveBlending} depthWrite={false} />
      </mesh>
    </group>
  );
};

// ───────────── dispositivos ─────────────
type G = React.JSX.IntrinsicElements['group'];

/** Laptop abierta. `aspecto` = ancho/alto de la imagen de pantalla. */
export const Laptop: React.FC<{tex: THREE.Texture; aspecto?: number; apertura?: number} & G> = ({tex, aspecto = 16 / 9, apertura = 1, ...g}) => {
  const sw = 3.3;
  const sh = sw / aspecto;
  const lw = sw + 0.16;
  const lh = sh + 0.22;
  const ang = lerp(Math.PI / 2, -0.24, apertura); // 0 = cerrada
  return (
    <group {...g}>
      <RoundedBox args={[lw, 0.09, lh * 0.95]} radius={0.04} position={[0, 0.045, lh * 0.475]}>
        <meshPhysicalMaterial {...METAL} />
      </RoundedBox>
      <mesh position={[0, 0.092, lh * 0.36]} rotation={[-Math.PI / 2, 0, 0]}>
        <planeGeometry args={[lw * 0.88, lh * 0.42]} />
        <meshStandardMaterial color="#0c0f18" roughness={0.6} metalness={0.2} />
      </mesh>
      {Array.from({length: 5}, (_, r) => (
        <mesh key={r} position={[0, 0.094, lh * 0.19 + r * lh * 0.075]} rotation={[-Math.PI / 2, 0, 0]}>
          <planeGeometry args={[lw * 0.84, lh * 0.055]} />
          <meshStandardMaterial color="#151a28" roughness={0.5} />
        </mesh>
      ))}
      <mesh position={[0, 0.092, lh * 0.78]} rotation={[-Math.PI / 2, 0, 0]}>
        <planeGeometry args={[lw * 0.3, lh * 0.22]} />
        <meshStandardMaterial color="#232a3d" roughness={0.35} metalness={0.5} />
      </mesh>
      <group position={[0, 0.09, 0]} rotation={[ang, 0, 0]}>
        <RoundedBox args={[lw, lh, 0.06]} radius={0.03} position={[0, lh / 2, -0.03]}>
          <meshPhysicalMaterial {...METAL} />
        </RoundedBox>
        <mesh position={[0, lh / 2, 0.001]}>
          <planeGeometry args={[lw - 0.04, lh - 0.04]} />
          <meshStandardMaterial color="#030407" roughness={0.15} metalness={0.3} />
        </mesh>
        <group position={[0, lh / 2 + 0.03, 0.004]}>
          <Pantalla tex={tex} w={sw} h={sh} />
        </group>
      </group>
    </group>
  );
};

/** Monitor de escritorio con pie. */
export const Monitor: React.FC<{tex: THREE.Texture; aspecto?: number; ancho?: number} & G> = ({tex, aspecto = 16 / 9, ancho = 4.2, ...g}) => {
  const sw = ancho;
  const sh = sw / aspecto;
  return (
    <group {...g}>
      <RoundedBox args={[sw + 0.14, sh + 0.14, 0.12]} radius={0.05} position={[0, sh / 2 + 0.75, -0.06]}>
        <meshPhysicalMaterial {...METAL} />
      </RoundedBox>
      <mesh position={[0, sh / 2 + 0.75, 0.001]}>
        <planeGeometry args={[sw + 0.1, sh + 0.1]} />
        <meshStandardMaterial color="#020306" roughness={0.1} />
      </mesh>
      <group position={[0, sh / 2 + 0.75, 0.004]}>
        <Pantalla tex={tex} w={sw} h={sh} />
      </group>
      <RoundedBox args={[0.32, 1.0, 0.12]} radius={0.04} position={[0, 0.5, -0.32]} rotation={[-0.12, 0, 0]}>
        <meshPhysicalMaterial {...METAL} />
      </RoundedBox>
      <RoundedBox args={[1.5, 0.06, 0.9]} radius={0.03} position={[0, 0.03, -0.25]}>
        <meshPhysicalMaterial {...METAL} />
      </RoundedBox>
    </group>
  );
};

/** Celular. `aspecto` de la pantalla (ancho/alto). */
export const Telefono: React.FC<{tex: THREE.Texture; aspecto?: number; alto?: number} & G> = ({tex, aspecto = 0.457, alto = 1.62, ...g}) => {
  const sh = alto;
  const sw = sh * aspecto;
  return (
    <group {...g}>
      <RoundedBox args={[sw + 0.09, sh + 0.1, 0.085]} radius={0.04} smoothness={6} position={[0, 0, -0.045]}>
        <meshPhysicalMaterial color="#0d1020" metalness={0.9} roughness={0.22} clearcoat={1} />
      </RoundedBox>
      <mesh position={[0, 0, 0.0005]}>
        <planeGeometry args={[sw + 0.05, sh + 0.06]} />
        <meshStandardMaterial color="#010103" roughness={0.1} />
      </mesh>
      <group position={[0, 0, 0.002]}>
        <Pantalla tex={tex} w={sw} h={sh} />
      </group>
      <RoundedBox args={[sw * 0.3, 0.055, 0.01]} radius={0.027} position={[0, sh / 2 - 0.07, 0.008]}>
        <meshBasicMaterial color="#000" />
      </RoundedBox>
    </group>
  );
};

/** Terminal punto de venta (tableta horizontal sobre base). */
export const Tableta: React.FC<{tex: THREE.Texture; aspecto?: number; ancho?: number} & G> = ({tex, aspecto = 16 / 9, ancho = 3.4, ...g}) => {
  const sw = ancho;
  const sh = sw / aspecto;
  return (
    <group {...g}>
      <group position={[0, sh / 2 + 0.55, 0]} rotation={[-0.18, 0, 0]}>
        <RoundedBox args={[sw + 0.22, sh + 0.22, 0.1]} radius={0.08} smoothness={5} position={[0, 0, -0.05]}>
          <meshPhysicalMaterial color="#e9ecf5" metalness={0.2} roughness={0.35} clearcoat={0.8} />
        </RoundedBox>
        <mesh position={[0, 0, 0.001]}>
          <planeGeometry args={[sw + 0.06, sh + 0.06]} />
          <meshStandardMaterial color="#020306" roughness={0.1} />
        </mesh>
        <group position={[0, 0, 0.004]}>
          <Pantalla tex={tex} w={sw} h={sh} />
        </group>
      </group>
      <mesh position={[0, 0.3, -0.25]} rotation={[0.25, 0, 0]}>
        <cylinderGeometry args={[0.1, 0.14, 0.62, 24]} />
        <meshPhysicalMaterial color="#d9dde8" metalness={0.5} roughness={0.3} />
      </mesh>
      <mesh position={[0, 0.03, -0.2]}>
        <cylinderGeometry args={[0.55, 0.6, 0.06, 48]} />
        <meshPhysicalMaterial color="#d9dde8" metalness={0.5} roughness={0.3} />
      </mesh>
    </group>
  );
};

// ───────────── estudio y cámara ─────────────
/** Luz de estudio (entorno con paneles de luz, sin HDR externos) + sombras de contacto. */
export const Estudio: React.FC<{sombras?: boolean; piso?: number; acento?: string}> = ({sombras = true, piso = 0, acento = C.azul400}) => (
  <>
    <Environment resolution={256} frames={1}>
      <Lightformer form="rect" intensity={3} position={[0, 5, 2]} scale={[10, 3, 1]} rotation-x={Math.PI / 2} />
      <Lightformer form="rect" intensity={1.6} color={acento} position={[-6, 1.5, 1]} scale={[3, 6, 1]} rotation-y={Math.PI / 2} />
      <Lightformer form="rect" intensity={1.3} color={C.carmesi400} position={[6, 1.5, -1]} scale={[3, 6, 1]} rotation-y={-Math.PI / 2} />
    </Environment>
    <ambientLight intensity={0.4} />
    <directionalLight position={[3, 6, 4]} intensity={1.2} />
    <pointLight position={[-4, 2, 3]} intensity={18} color={acento} distance={14} />
    <pointLight position={[5, 2.5, -2]} intensity={14} color={C.carmesi} distance={14} />
    {sombras && <ContactShadows position={[0, piso + 0.001, 0]} opacity={0.65} scale={30} blur={2.6} far={6} resolution={512} color="#000" frames={1} />}
    <mesh rotation={[-Math.PI / 2, 0, 0]} position={[0, piso, 0]}>
      <circleGeometry args={[30, 64]} />
      <meshPhysicalMaterial color="#070a14" metalness={0.35} roughness={0.55} clearcoat={0.3} clearcoatRoughness={0.4} />
    </mesh>
  </>
);

export type ClaveCam = {t: number; pos: [number, number, number]; mira: [number, number, number]; fov?: number};

/** Cámara por claves (posición + punto de mira), con curva suave entre claves y deriva sutil. */
export const Camara: React.FC<{claves: ClaveCam[]; deriva?: number}> = ({claves, deriva = 0.05}) => {
  const f = useCurrentFrame();
  const ref = useRef(f);
  ref.current = f;
  const {camera} = useThree();
  const calc = () => {
    const t = ref.current / FPS;
    let i = 0;
    while (i < claves.length - 1 && t >= claves[i + 1].t) i++;
    const a = claves[i];
    const b = claves[Math.min(i + 1, claves.length - 1)];
    const k = b === a ? 0 : forma(Math.min(1, Math.max(0, (t - a.t) / (b.t - a.t))));
    const pos = a.pos.map((v, j) => lerp(v, b.pos[j], k));
    const mira = a.mira.map((v, j) => lerp(v, b.mira[j], k));
    pos[0] += Math.sin(t * 0.5) * deriva;
    pos[1] += Math.sin(t * 0.37 + 1) * deriva * 0.6;
    camera.position.set(pos[0], pos[1], pos[2]);
    camera.lookAt(mira[0], mira[1], mira[2]);
    const cam = camera as THREE.PerspectiveCamera;
    const fov = lerp(a.fov ?? 35, b.fov ?? a.fov ?? 35, k);
    if (cam.fov !== fov) {
      cam.fov = fov;
      cam.updateProjectionMatrix();
    }
  };
  useFrame(calc, -1);
  calc();
  return null;
};

/** Halo aditivo (sprite) para brillos. */
export function useHalo() {
  return useTexturaTexto((ctx, w, h) => {
    const g = ctx.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, w / 2);
    g.addColorStop(0, 'rgba(255,255,255,1)');
    g.addColorStop(0.25, 'rgba(255,255,255,0.45)');
    g.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, w, h);
  }, 128, 128);
}
