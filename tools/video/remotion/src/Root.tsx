import React from 'react';
import {CalculateMetadataFunction, Composition, staticFile} from 'remotion';
import {Linea} from './datos';
import {FPS} from './marca';
import {Principal, PropsPrincipal} from './Principal';
import {Temas, PropsTemas} from './escenas/Temas';

// La duración sale de public/linea.json (scripts/preparar.mjs), que a su vez sale de la narración.
const conLinea: CalculateMetadataFunction<PropsPrincipal> = async ({props}) => {
  const r = await fetch(staticFile('linea.json'));
  const linea = (await r.json()) as Linea;
  return {durationInFrames: Math.round(linea.total_s * FPS), props: {...props, linea}};
};

const temasConLinea: CalculateMetadataFunction<PropsTemas> = async ({props}) => {
  const r = await fetch(staticFile('linea.json'));
  const linea = (await r.json()) as Linea;
  return {props: {...props, tomas: props.tomas?.length ? props.tomas : linea.medios?.temas ?? []}};
};

export const RemotionRoot: React.FC = () => (
  <>
    <Composition id="Mistique" component={Principal} durationInFrames={5370} fps={FPS} width={1920} height={1080}
      defaultProps={{linea: null, subtitulos: true, audio: true}} calculateMetadata={conLinea} />
    {/* Sección del montaje de temas, suelta (para alimentarla con tomas nuevas y revisarla aparte). */}
    <Composition id="Temas" component={Temas} durationInFrames={Math.round(4.5 * FPS)} fps={FPS} width={1920} height={1080}
      defaultProps={{tomas: [], dur: 4.5}} calculateMetadata={temasConLinea} />
  </>
);
