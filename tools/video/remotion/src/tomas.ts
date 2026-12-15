// Qué parte de cada toma de pantalla (tools/video/salida/*.mp4) usa cada escena.
// Tiempos en segundos DE LA TOMA. Si se vuelven a grabar las tomas (p. ej. tras el nuevo tema de la
// interfaz), revisa estos números: es el único lugar donde viven. `npm run hoja:tomas` saca una hoja
// de contacto de cada toma con marcas de tiempo para ubicarlos rápido.

export const TOMAS = {
  // 02 · problema: escuela (colegiaturas vencidas), hospital (comparador de comisiones), restaurante (mesas)
  problema: {src: 'media/02-problema.mp4', escuela: [0.3, 5.6], hospital: [6.6, 14.2], restaurante: [15.9, 18.7]},
  // 03 · asistente /crear → recomendación → revelación con plugins
  // ini→plugins: preguntas · plugins→crear: recomendación con plugins · listo→fin: «ya tiene su Mistique»
  // (entre crear y listo la app funde a negro: se salta). recorte: zona con contenido de la toma (16:9).
  crear: {src: 'media/03-crear.mp4', ini: 6.8, plugins: 27.6, crear: 35.2, listo: 40.0, fin: 46.4, recorte: {x: 160, y: 150, w: 1600, h: 900}},
  // 04 · hospital: tablero → agenda → cita → por pagar
  hospital: {src: 'media/04-hospital.mp4', ini: 0.0, modal: 6.6, apartada: 18.0, fin: 23.4},
  // 05 · pago. Dos partes que NO se mezclan:
  //  · `real`: GRABACIÓN REAL en producción (13 dic 2026). Derivados de tools/video/real05.sh (sin audio; la
  //    pantalla del celular va recortada y con cajas opacas sobre los datos personales). El pago se RECHAZA.
  //  · lo demás: RECREACIÓN etiquetada. Toma de Mistique a pantalla completa en la instancia local
  //    (05-pago.mp4): el aviso de pago lo firmamos nosotros. Marcas «⏱» de grabar.mjs 05:
  //    qr = página del cobro con el QR en espera · webhook = llega el aviso → «¡PAGADO!» y comprobante ·
  //    cita = la cita ya confirmada · bitacora = tablero con la bitácora en vivo.
  pago: {
    src: 'media/05-pago.mp4',
    qr: [8.0, 13.1], webhook: [13.1, 18.4], cita: [19.3, 22.5], bitacora: [23.3, 27.0],
    comprobante: {folio: 'HVA-000001', concepto: 'Consulta pediatría', paciente: 'Valentina C.', total: '$850.00'},
    citaTarjeta: {nombre: 'Valentina Castro Peña', detalle: 'Pediatría · 10:00 · Consultorio 2'},
    real: {
      fecha: '13 dic 2026', negocio: 'La Frontera Cocina', monto: '$120,000.00', folio: '351d200d5f',
      // cámara: teclea el monto → `qr` aparece el QR en el monitor → `escaneo` lo apunta con el celular.
      camara: {src: 'media/05-real-camara.mp4', w: 1024, h: 576, dur: 12.7, qr: 4.8, escaneo: 7.7, fin: 10.3},
      // celular (392×850): tarjeta «Realizar pago» (monto, negocio, folio) → rechazo (motivo «esta muy caro»,
      // confirmación) → «¡Rechazo exitoso!». `filaFolio`: recorte de la fila «Folio» para ampliarla.
      celular: {src: 'media/05-real-celular.mp4', w: 392, h: 850, dur: 8.56, tarjeta: [0.0, 2.0], rechazo: [2.07, 7.2], exitoso: [7.2, 8.4],
        filaFolio: {x: 18, y: 514, w: 356, h: 54}},
    },
  },
  // 06 · escuela (con la metamorfosis hexagonal de la app al inicio) y restaurante
  escuela: {src: 'media/06-escuela-restaurante.mp4', ini: 0.0, fin: 24.6},
  restaurante: {src: 'media/06-escuela-restaurante.mp4', ini: 27.2, fin: 53.4},
  // 07 · mapa de solicitudes, ruta, cobro en la puerta
  domicilio: {src: 'media/07-domicilio.mp4', ini: 0.0, ruta: 6.6, puerta: 13.2, pagado: 20.0, fin: 26.4},
  // 08 · conectores: catálogo, CLABE, REP, comparador
  conectores: {src: 'media/08-conectores.mp4', ini: 0.0, clabe: 11.4, rep: 19.4, fin: 29.0},
  // 09 · tablero de impacto
  impacto: {src: 'media/09-impacto.mp4', ini: 0.0, fin: 14.2},
  // 00 · presentación pública (/ sin sesión). heroe: el objeto 3D recorre cruz → birrete → campana → mancuerna;
  // donde: recorrido «Personaliza todo» → «En la nube, en tu PC o en una Raspberry Pi» (termina sobre «Descargar»).
  presentacion: {src: 'media/00-landing.mp4', heroe: [0.6, 9.4], donde: [20.4, 27.6]},
  // 11 · /descargas: Windows, Linux, Raspberry Pi/ARM → Android y PWA
  descargas: {src: 'media/11-descargas.mp4', ini: 0.3, fin: 9.0},
  // 06t · motor de estilo REAL (grabar.mjs 06t imprime las marcas «⏱» de cada paso). Cada corte es un tramo
  // de la toma; el montaje los reparte en el tiempo que haya (se aceleran parejo). `--temas=carpeta` los sustituye.
  temas: {
    src: 'media/06t-temas.mp4',
    cortes: [
      {ini: 2.3, fin: 4.3, nombre: 'Diva Digital', nota: 'un clic en /estilo y cambia todo', color: '#39C5BB'},
      {ini: 5.0, fin: 6.8, nombre: 'Fósforo', nota: 'terminal verde · marcos ASCII', color: '#33FF66'},
      {ini: 7.4, fin: 9.3, nombre: 'Gran Travesía', nota: 'pergamino · carteles de «Se busca»', color: '#E9C46A'},
      {ini: 9.9, fin: 11.5, nombre: 'Riso', nota: 'tintas fluorescentes · fichas chuecas', color: '#FF4FA3'},
      {ini: 12.1, fin: 13.8, nombre: 'Papel', nota: 'claro, de oficina', color: '#A9BDFF'},
      {ini: 17.9, fin: 21.4, nombre: 'Tu tablero', nota: 'KPIs · tail -f codi.log · ficha neofetch', color: '#39C5BB'},
      {ini: 23.2, fin: 26.6, nombre: 'Ctrl + K', nota: 'paleta de comandos: cambia de estilo', color: '#E9C46A'},
      {ini: 35.6, fin: 39.6, nombre: 'Acomoda tus fichas', nota: 'arrastra y suelta', color: '#33FF66'},
    ],
  },
} as const;
