// Genera el paquete de sprites ORIGINAL de Mistique (pixel art 16×16) a partir de mapas ASCII.
//   node tools/estilo-sprites/generar.mjs
// Salida: crates/mistique/static/sprites/rice-sprites.svg (símbolos <symbol id="sp-…">, se tiñen con
// las variables del tema: --sp-a acento, --sp-ao acento oscuro, --sp-b acento 2, --sp-c acento 3)
// y cursores independientes (colores fijos, porque un cursor no hereda CSS).
// Todo el arte es propio: una masa que cambia de forma («Mimí»), una onda de voz con audífonos,
// gaviota, timón, bandera pirata genérica, notas musicales, etc. Sin personajes ni marcas de terceros.
import { writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const aqui = dirname(fileURLToPath(import.meta.url));
const destino = join(aqui, '..', '..', 'crates', 'mistique', 'static', 'sprites');

// Clase CSS por carácter del mapa ('.' = transparente).
const PALETA = {
  k: '#0B0B14', a: 'var(--sp-a,#4D7CFF)', A: 'var(--sp-ao,#1E3A99)', b: 'var(--sp-b,#D4163C)', c: 'var(--sp-c,#2346E8)',
  w: '#F7F7FF', n: '#9AA3B5', s: '#F1DFB0', g: '#F2C14E', G: '#B07A1E', r: '#8B5A2B', R: '#5A3A1A',
  v: '#3DBE5A', V: '#22803A', u: '#2E8BE0', U: '#1B4F8A',
};
const FIJA = { ...PALETA, a: '#4D7CFF', A: '#1E3A99', b: '#D4163C', c: '#2346E8' };

const S = {};
const vacio = '................';

S['mimi-0'] = [vacio, vacio,
  '.....kkkkkk.....', '...kkaaaaaakk...', '..kaawwaaaaaak..', '..kawwaaaaaaak..', '.kaaaaaaaaaaaak.',
  '.kaakwaaaakwaak.', '.kaakkaaaakkaak.', '.kaaaaaaaaaaaak.', '.kabbaaaaaabbak.', '.kaaaaakkaaaaak.',
  '.kAaaaaaaaaaaAk.', '..kAAaaaaaaAAk..', '...kkkkkkkkkk...', vacio];
S['mimi-1'] = [vacio, vacio, vacio,
  '.....kkkkkk.....', '..kkkaaaaaakkk..', '.kaawwaaaaaaaak.', '.kawwaaaaaaaaak.', 'kaaakwaaaakwaaak',
  'kaaakkaaaakkaaak', 'kaaaaaaaaaaaaaak', 'kabbaaaaaaaabbak', 'kaaaaaakkaaaaaak', 'kAaaaaaaaaaaaaAk',
  '.kAAAaaaaaaAAAk.', '..kkkkkkkkkkkk..', vacio];
S['mimi-parpadeo'] = S['mimi-0'].map((f, i) => (i === 7 ? '.kaaaaaaaaaaaak.' : i === 8 ? '.kaakkaaaakkaak.' : f));
S['mimi-paso-0'] = [...S['mimi-0'].slice(0, 15), '....kA.....kA...'];
S['mimi-paso-1'] = [...S['mimi-0'].slice(0, 15), '.....kA...kA....'];
S['mimi-hex'] = [vacio,
  '......kkkk......', '....kkaaaakk....', '..kkaawwaaaakk..', '.kaaawwaaaaaaak.', '.kaaaaaaaaaaaak.',
  '.kaakwaaaakwaak.', '.kaakkaaaakkaak.', '.kaaaaaaaaaaaak.', '.kabbaaaaaabbak.', '.kaaaaakkaaaaak.',
  '.kAaaaaaaaaaaAk.', '..kkAAaaaaAAkk..', '....kkAAAAkk....', '......kkkk......', vacio];
S['mimi-estrella'] = [
  '.......kk.......', '......kaak......', '......kaak......', '.....kaaaak.....', 'kkkkkaaaaaakkkkk',
  'kaaaaaaaaaaaaaak', '.kaaakwaakwaaak.', '..kaakkaakkaak..', '...kaaabbaaak...', '...kaaaaaaaak...',
  '..kaaaakkaaaak..', '..kaaak..kaaak..', '.kaaak....kaaak.', '.kaak......kaak.', '.kkk........kkk.', vacio];

// Onda: un personaje-onda de voz con audífonos (original). La boca es un ecualizador.
const ondaCuerpo = (b10, b11, b12) => [
  '....kkkkkkkk....', '...k........k...', '..k.kkkkkkkk.k..', '.kkkaaaaaaaakkk.', '.kckawwaaaaakck.',
  '.kckaaaaaaaakck.', '.kckakwaakwakck.', '.kckakkaakkakck.', '.kkkaaaaaaaakkk.', '...kaaaaaaaak...',
  `...k${b10}k...`, `...k${b11}k...`, `...k${b12}k...`, '...kaaaaaaaak...', '....kkkkkkkk....', '.....kk..kk.....'];
S['onda-0'] = ondaCuerpo('abaabaaa', 'bbbbbbbb', 'ababbaba');
S['onda-1'] = ondaCuerpo('baaaabaa', 'bbbbbbbb', 'babaabab');
S['onda-2'] = ondaCuerpo('aabaaaba', 'bbbbbbbb', 'bbbababb');
S['onda-parpadeo'] = S['onda-0'].map((f, i) => (i === 6 ? '.kckaaaaaaaakck.' : f));

S['gaviota-0'] = [vacio, vacio, vacio,
  '.........kkk....', '........kwwwk...', '........kwkwgg..', '........kwwwk...', '...kkkkkkwwk....',
  '..knnnnnwwwwk...', '.knnnnnwwwwwk...', 'kkkknnwwwwwk....', '....kkwwwwk.....', '......kkkk......',
  '.......g.g......', '.......g.g......', '......gg.gg.....'];
S['gaviota-1'] = S['gaviota-0'].map((f, i) => (i === 5 ? '........kwkwg...' : i === 6 ? '........kwwwkg..' : f));
S['gaviota-vuelo-0'] = [vacio,
  '....k...........', '....kn..........', '....knn.........', '.....knn........', '.....knnk.......',
  '......knnkkk....', '..kkkkkwwwwwk...', '.kwwwwwwwwkwgg..', '..kkkwwwwwwwk...', '.....kkkkkkk....',
  vacio, vacio, vacio, vacio, vacio];
S['gaviota-vuelo-1'] = [vacio, vacio, vacio, vacio, vacio, vacio, vacio,
  '..kkkkkwwwwwk...', '.kwwwwwwwwkwgg..', '..kkkwnnnwwwk...', '.....knnkkkk....', '.....knnk.......',
  '....knnk........', '....knk.........', '....kk..........', vacio];

// Estrella dorada con carita (la misma silueta en la que se convierte Mimí).
S['estrella'] = S['mimi-estrella'].map((f) => f.replace(/[aAb]/g, 'g'));
S['corazon'] = [vacio,
  '..kkkk....kkkk..', '.kbbbbk..kbbbbk.', 'kbbwwbbkkbbbbbbk', 'kbwwbbbbbbbbbbbk', 'kbbbbbbbbbbbbbbk',
  '.kbbbbbbbbbbbbk.', '..kbbbbbbbbbbk..', '...kbbbbbbbbk...', '....kbbbbbbk....', '.....kbbbbk.....',
  '......kbbk......', '.......kk.......', vacio, vacio, vacio];
S['rayo'] = [
  '........kkkk....', '.......kgggk....', '......kgggk.....', '.....kgggk......', '....kggggkkkk...',
  '...kgggggggk....', '...kkkkkgggk....', '.......kggk.....', '......kggk......', '.....kggk.......',
  '....kgk.........', '....kk..........', vacio, vacio, vacio, vacio];
S['moneda'] = [vacio,
  '.....kkkkkk.....', '...kkggggggkk...', '..kggggggggggk..', '.kgggggGggggggk.', '.kggggGGGGgggwk.',
  'kggggGgGgggggwgk', 'kgggggGGGggggggk', 'kggggggGgGgggggk', '.kgggGGGGgggggk.', '.kgggggGggggggk.',
  '..kGggggggggGk..', '...kkGGGGGGkk...', '.....kkkkkk.....', vacio, vacio];
S['qr'] = [
  'wwwwwwwwwwwwwwww', 'wkkkkkwkwwkkkkkw', 'wkwwwkwwkwkwwwkw', 'wkwkwkwkkwkwkwkw', 'wkwwwkwwkwkwwwkw',
  'wkkkkkwkwwkkkkkw', 'wwwwwwwkwkwwwwww', 'wkwkkwkkwkkwkwkw', 'wwkwwkwwkkwkwkkw', 'wkkwkwkwwkwwkwkw',
  'wwwwwwwkkwkkwkww', 'wkkkkkwwkwwkwwkw', 'wkwwwkwkkwkkwkkw', 'wkwkwkwwkwwwkwkw', 'wkwwwkwkwkkwkkww', 'wkkkkkwwkwwkwkww'];
S['nota'] = [
  '........kkk.....', '........kaakk...', '........ka.aak..', '........ka..kak.', '........ka...kk.',
  '........ka......', '........ka......', '........ka......', '.....kkkka......', '....kaaaaa......',
  '...kaawaaa......', '...kaaaaak......', '....kaaak.......', '.....kkk........', vacio, vacio];
S['nota2'] = [
  '....kkkkkkkkk...', '....kbbbbbbbk...', '....kbkkkkkbk...', '....kbk...kbk...', '....kbk...kbk...',
  '....kbk...kbk...', '....kbk...kbk...', '.kkkkbk.kkkkbk..', 'kbbbbbkkbbbbbk..', 'kbwbbbkkbwbbbk..',
  'kbbbbk.kbbbbk...', '.kkkk...kkkk....', vacio, vacio, vacio, vacio];
S['sinte'] = [vacio,
  '.....kkkkkk.....', '...kkbbbbbbkk...', '..kbbbbbbbbbbk..', '.kbbbbbbbbbbbbk.', '.kbbbbbbbbbbbbk.',
  'kggggggggggggggk', vacio, 'kggggggggggggggk', vacio, '.kaaaaaaaaaaaak.', vacio, '..kaaaaaaaaaak..', vacio,
  'cccccccccccccccc', 'c.c.c.c.c.c.c.c.'];
S['ola'] = [vacio, vacio,
  '......kkkk......', '....kkuuuukk....', '...kuuwwwuuuk...', '..kuuwkkkwuuuk..', '..kuwk...kuuuk..',
  '.kuuwk....kuuuk.', '.kuuk.....kuuukk', 'kuuuk...kkuuuuuu', 'kuuuukkkkuuuuuuu', 'kuuuuuuuuuuuuuuu',
  'kUuuuuuuUuuuuuUu', 'kUUUUUUUUUUUUUUU', 'kkkkkkkkkkkkkkkk', vacio];
S['timon'] = [
  '.......kk.......', '.......rk.......', '..kr..kkkk..rk..', '..rrkkrrrrkkrr..', '....kr.rr.rk....',
  '...kr..rr..rk...', '...kkr.rr.rkk...', 'krrrrrrggrrrrrrk', 'krrrrrrggrrrrrrk', '...kkr.rr.rkk...',
  '...kr..rr..rk...', '....kr.rr.rk....', '..rrkkrrrrkkrr..', '..kr..kkkk..rk..', '.......rk.......', '.......kk.......'];
S['bandera'] = [
  '.r..............', '.rkkkkkkkkkkkk..', '.rkkkkwwwwkkkk..', '.rkkkwwwwwwkkk..', '.rkkkwkwwkwkkk..',
  '.rkkkwwwwwwkkk..', '.rkkkkwkkwkkkk..', '.rkwkkkkkkkkwk..', '.rkkwwkkkkwwkk..', '.rkkkkwwwwkkkk..',
  '.rkkwwkkkkwwkk..', '.rkwkkkkkkkkwk..', '.rkkkkkkkkkkkk..', '.r..............', '.r..............', 'rrr.............'];
S['brujula'] = [vacio,
  '....kkkkkkk.....', '..kksssbssskk...', '.ksssssbsssssk..', '.kssssbbbssssk..', 'ksssssbbbsssssk.',
  'kssssssbssssssk.', 'ksssssskssssssk.', 'kssssssnssssssk.', 'ksssssnnnsssssk.', '.kssssnnnssssk..',
  '.ksssssnsssssk..', '..kksssnssskk...', '....kkkkkkk.....', vacio, vacio];
S['cofre'] = [vacio, vacio,
  '...kkkkkkkkkk...', '..krrrrrrrrrrk..', '.krrrrrrrrrrrrk.', '.kRRRRRRRRRRRRk.', '.kggggggggggggk.',
  '.kkkkkkGGkkkkkk.', '.krrrrkgGkrrrrk.', '.krrrrrkkrrrrrk.', '.krrrrrrrrrrrrk.', '.kRRRRRRRRRRRRk.',
  '.kggggggggggggk.', '.kkkkkkkkkkkkkk.', vacio, vacio];
S['nopal'] = [
  '......kk........', '.....kbbk.......', '.....kbbk.......', '....kkvvkk......', '...kvvvvvvk.....',
  '..kvvkvvkvvk....', '..kvvvvvvvvk.kk.', '..kvkvvvvkvkkvvk', '..kvvvvvvvvkvvvk', '...kvvkvvvkkvkvk',
  '...kvvvvvvkvvvk.', '....kvvvvVkvvk..', '.....kVVVkkkk...', '......kVVk......', '......kVVk......', '....kkkkkkkk....'];
S['chispa'] = [
  '.......k........', '.......k........', '......kak.......', '......kak.......', '.....kawak......',
  '...kkaawaakk....', 'kkkaaawwwaaakkk.', '...kkaawaakk....', '.....kawak......', '......kak.......',
  '......kak.......', '.......k........', '.......k........', vacio, vacio, vacio];
S['calavera'] = [vacio,
  '....kkkkkkkk....', '...kwwwbbwwwk...', '..kwwwbwwbwwwk..', '..kwwwwbbwwwwk..', '..kwkkkwwkkkwk..',
  '..kwkckwwkckwk..', '..kwkkkwwkkkwk..', '..kbwwwkkwwwbk..', '...kwwwkkwwwk...', '....kwwwwwwk....',
  '....kwkwkwkk....', '....kwwwwwwk....', '.....kkkkkk.....', vacio, vacio];

const CURSOR = [
  'k...............', 'kk..............', 'kwk.............', 'kwwk............', 'kwwwk...........',
  'kwwwwk..........', 'kwwwwwk.........', 'kwwwwwwk........', 'kwwwwwwwk.......', 'kwwwwwkkkk......',
  'kwwkwwk.........', 'kwk.kwwk........', 'kk..kwwk........', 'k....kwwk.......', '.....kwwk.......', '......kk........'];

function trazos(mapa, nombre) {
  if (mapa.length !== 16) throw new Error(`${nombre}: ${mapa.length} filas`);
  const porColor = {};
  mapa.forEach((fila, y) => {
    if (fila.length !== 16) throw new Error(`${nombre} fila ${y}: ${fila.length} columnas «${fila}»`);
    for (let x = 0; x < 16;) {
      const ch = fila[x];
      if (ch === '.') { x++; continue; }
      if (!PALETA[ch]) throw new Error(`${nombre}: color desconocido «${ch}»`);
      let n = 1;
      while (x + n < 16 && fila[x + n] === ch) n++;
      (porColor[ch] ||= []).push(`M${x} ${y}h${n}v1h-${n}z`);
      x += n;
    }
  });
  return porColor;
}

const clase = (ch) => `sp-${ch === ch.toUpperCase() && ch !== ch.toLowerCase() ? ch.toLowerCase() + '2' : ch}`;
let simbolos = '';
for (const [nombre, mapa] of Object.entries(S)) {
  const p = trazos(mapa, nombre);
  simbolos += `<symbol id="sp-${nombre}" viewBox="0 0 16 16">` +
    Object.entries(p).map(([ch, d]) => `<path class="${clase(ch)}" d="${d.join('')}"/>`).join('') + '</symbol>\n';
}
const estilos = Object.entries(PALETA).map(([ch, c]) => `.${clase(ch)}{fill:${c}}`).join('');
const hoja = `<svg xmlns="http://www.w3.org/2000/svg" aria-hidden="true" style="position:absolute;width:0;height:0;overflow:hidden" shape-rendering="crispEdges">
<!-- Mistique · paquete de sprites original (pixel art 16×16). Generado por tools/estilo-sprites/generar.mjs -->
<style>${estilos}</style>
${simbolos}</svg>
`;

function suelto(mapa, nombre, px = 32) {
  const p = trazos(mapa, nombre);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${px}" height="${px}" viewBox="0 0 16 16" shape-rendering="crispEdges">` +
    Object.entries(p).map(([ch, d]) => `<path fill="${FIJA[ch]}" d="${d.join('')}"/>`).join('') + '</svg>\n';
}

mkdirSync(destino, { recursive: true });
writeFileSync(join(destino, 'rice-sprites.svg'), hoja);
writeFileSync(join(destino, 'cursor-pixel.svg'), suelto(CURSOR, 'cursor', 32));
writeFileSync(join(destino, 'cursor-timon.svg'), suelto(S.timon, 'timon', 32));
console.log(`${Object.keys(S).length} sprites → ${destino}`);
