import React, {createContext, useContext} from 'react';
import {useCurrentFrame} from 'remotion';
import {FPS} from './marca';

export type Escena = {
  id: string; titulo: string; ini: number; fin: number; dur: number;
  narrIni: number; narrFin: number; origIni: number; origFin: number;
};
export type Subtitulo = {ini: number; fin: number; texto: string; palabras: {w: string; ini: number; fin: number}[]};
export type Linea = {
  fps: number; total_s: number; frames: number;
  escenas: Escena[];
  subtitulos: Subtitulo[];
  momentos: Record<string, Record<string, number>>;
  sfx: {tipo: string; t: number; g: number}[];
  musica: Record<string, number>;
  medios: {escena05Real: string | null; temas: string[]; duraciones?: Record<string, number>};
};

export const LineaCtx = createContext<Linea | null>(null);
export const useLinea = (): Linea => {
  const l = useContext(LineaCtx);
  if (!l) throw new Error('Sin linea.json');
  return l;
};

/**
 * Datos de una escena con tiempos LOCALES (segundos desde el inicio de la escena):
 * t = ahora, m = momentos anclados a palabras, dur = largo, voz = [inicio, fin] de la narración.
 */
export function useEscena(id: string) {
  const L = useLinea();
  const e = L.escenas.find((x) => x.id === id)!;
  const f = useCurrentFrame();
  const m: Record<string, number> = {};
  for (const [k, v] of Object.entries(L.momentos[id] ?? {})) m[k] = v - e.ini;
  return {L, e, t: f / FPS, f, m, dur: e.dur, voz: [e.narrIni - e.ini, e.narrFin - e.ini] as [number, number]};
}

export const Prov = LineaCtx.Provider;
export const h = React.createElement;
