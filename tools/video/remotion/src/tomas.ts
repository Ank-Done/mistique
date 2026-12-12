// Qué parte de cada toma de pantalla (tools/video/salida/*.mp4) usa cada escena.
// Tiempos en segundos DE LA TOMA. Si se vuelven a grabar las tomas (p. ej. tras el nuevo tema de la
// interfaz), revisa estos números: es el único lugar donde viven. `npm run hoja:tomas` saca una hoja
// de contacto de cada toma con marcas de tiempo para ubicarlos rápido.

export const TOMAS = {
  // 02 · problema: escuela (colegiaturas vencidas), hospital (comparador de comisiones), restaurante (mesas)
  problema: {src: 'media/02-problema.mp4', escuela: [0.3, 8.0], hospital: [8.2, 12.2], restaurante: [12.4, 17.7]},
  // 03 · asistente /crear → recomendación → revelación con plugins
  crear: {src: 'media/03-crear.mp4', ini: 3.5, fin: 38.0},
  // 04 · hospital: tablero → agenda → cita → por pagar
  hospital: {src: 'media/04-hospital.mp4', ini: 0.0, fin: 22.0},
  // 05 · pago (composición Mistique + celular simulado). Mistique ocupa x 0–1300; la pantalla del celular:
  pago: {
    src: 'media/05b-pago-celular.mp4',
    mistique: {x: 0, y: 40, w: 1300, h: 1000},
    celular: {x: 1420, y: 134, w: 384, h: 844},
    // A: cobro (modal → «Celular») · B: notificación → autorizar → «Pago enviado» · C: Mistique confirma
    a: [0.0, 10.6], b: [10.6, 18.4], c: [18.4, 22.8],
  },
  // 06 · escuela (con la metamorfosis hexagonal de la app al inicio) y restaurante
  escuela: {src: 'media/06-escuela-restaurante.mp4', ini: 0.0, fin: 18.5},
  restaurante: {src: 'media/06-escuela-restaurante.mp4', ini: 20.0, fin: 43.8},
  // 07 · mapa de solicitudes, ruta, cobro en la puerta
  domicilio: {src: 'media/07-domicilio.mp4', ini: 0.0, fin: 25.5},
  // 08 · conectores: catálogo, CLABE, REP, comparador
  conectores: {src: 'media/08-conectores.mp4', ini: 0.0, fin: 27.9},
  // 09 · tablero de impacto
  impacto: {src: 'media/09-impacto.mp4', ini: 0.0, fin: 13.9},
  // Montaje de temas (si no se dan tomas nuevas con --temas): cuadros de distintas pantallas
  temas: [
    {src: 'media/04-hospital.mp4', t: 6},
    {src: 'media/06-escuela-restaurante.mp4', t: 8},
    {src: 'media/09-impacto.mp4', t: 9},
    {src: 'media/07-domicilio.mp4', t: 10},
    {src: 'media/08-conectores.mp4', t: 2},
    {src: 'media/06-escuela-restaurante.mp4', t: 30},
    {src: 'media/03-crear.mp4', t: 34},
  ],
} as const;
