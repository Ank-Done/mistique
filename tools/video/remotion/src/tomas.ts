// Qué parte de cada toma de pantalla (tools/video/salida/*.mp4) usa cada escena.
// Tiempos en segundos DE LA TOMA. Si se vuelven a grabar las tomas (p. ej. tras el nuevo tema de la
// interfaz), revisa estos números: es el único lugar donde viven. `npm run hoja:tomas` saca una hoja
// de contacto de cada toma con marcas de tiempo para ubicarlos rápido.

export const TOMAS = {
  // 02 · problema: escuela (colegiaturas vencidas), hospital (comparador de comisiones), restaurante (mesas)
  problema: {src: 'media/02-problema.mp4', escuela: [0.3, 5.4], hospital: [5.9, 12.4], restaurante: [13.0, 17.7]},
  // 03 · asistente /crear → recomendación → revelación con plugins
  // ini→plugins: preguntas · plugins→crear: recomendación con plugins · listo→fin: «ya tiene su Mistique»
  // (entre crear y listo la app funde a negro: se salta). recorte: zona con contenido de la toma (16:9).
  crear: {src: 'media/03-crear.mp4', ini: 5.0, plugins: 19.6, crear: 28.6, listo: 33.4, fin: 38.6, recorte: {x: 300, y: 96, w: 1320, h: 742}},
  // 04 · hospital: tablero → agenda → cita → por pagar
  hospital: {src: 'media/04-hospital.mp4', ini: 0.0, modal: 4.4, apartada: 17.2, fin: 24.0},
  // 05 · pago (composición Mistique + celular simulado). Mistique ocupa x 0–1300; la pantalla del celular:
  pago: {
    src: 'media/05b-pago-celular.mp4',
    mistique: {x: 0, y: 40, w: 1300, h: 1000},
    celular: {x: 1420, y: 134, w: 384, h: 844},
    // A: cobro (modal → «Celular») · B: notificación → autorizar → «Pago enviado» · C: Mistique confirma
    a: [0.0, 12.15], b: [12.15, 19.95], c: [19.95, 23.3],
  },
  // 06 · escuela (con la metamorfosis hexagonal de la app al inicio) y restaurante
  escuela: {src: 'media/06-escuela-restaurante.mp4', ini: 0.0, fin: 18.8},
  restaurante: {src: 'media/06-escuela-restaurante.mp4', ini: 20.3, fin: 44.3},
  // 07 · mapa de solicitudes, ruta, cobro en la puerta
  domicilio: {src: 'media/07-domicilio.mp4', ini: 0.0, ruta: 8.6, puerta: 15.2, pagado: 21.4, fin: 28.0},
  // 08 · conectores: catálogo, CLABE, REP, comparador
  conectores: {src: 'media/08-conectores.mp4', ini: 0.0, clabe: 13.4, rep: 21.4, fin: 31.0},
  // 09 · tablero de impacto
  impacto: {src: 'media/09-impacto.mp4', ini: 0.0, fin: 14.2},
  // 00 · presentación pública (/ sin sesión). heroe: el objeto 3D recorre cruz → birrete → campana → mancuerna;
  // donde: recorrido «Personaliza todo» → «En la nube, en tu PC o en una Raspberry Pi» (termina sobre «Descargar»).
  presentacion: {src: 'media/00-landing.mp4', heroe: [0.6, 9.4], donde: [21.6, 30.4]},
  // 11 · /descargas: Windows, Linux, Raspberry Pi/ARM → Android y PWA
  descargas: {src: 'media/11-descargas.mp4', ini: 0.3, fin: 9.0},
  // 06t · motor de estilo REAL (grabar.mjs 06t imprime las marcas «⏱» de cada paso). Cada corte es un tramo
  // de la toma; el montaje los reparte en el tiempo que haya (se aceleran parejo). `--temas=carpeta` los sustituye.
  temas: {
    src: 'media/06t-temas.mp4',
    cortes: [
      {ini: 1.6, fin: 4.6, nombre: 'Diva Digital', nota: 'un clic en /estilo y cambia todo', color: '#39C5BB'},
      {ini: 5.6, fin: 7.3, nombre: 'Fósforo', nota: 'terminal verde · marcos ASCII', color: '#33FF66'},
      {ini: 7.7, fin: 9.9, nombre: 'Gran Travesía', nota: 'pergamino · carteles de «Se busca»', color: '#E9C46A'},
      {ini: 10.4, fin: 12.2, nombre: 'Riso', nota: 'tintas fluorescentes · fichas chuecas', color: '#FF4FA3'},
      {ini: 12.6, fin: 14.4, nombre: 'Papel', nota: 'claro, de oficina', color: '#A9BDFF'},
      {ini: 18.2, fin: 21.6, nombre: 'Tu tablero', nota: 'barra de estado · ficha neofetch', color: '#39C5BB'},
      {ini: 25.0, fin: 27.8, nombre: 'Ctrl + K', nota: 'paleta de comandos: cambia de estilo', color: '#E9C46A'},
      {ini: 36.6, fin: 40.6, nombre: 'Acomoda tus fichas', nota: 'arrastra y suelta', color: '#33FF66'},
    ],
  },
} as const;
