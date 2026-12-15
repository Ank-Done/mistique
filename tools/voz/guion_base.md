# Guion base · Video demo de Mistique (2:55)

<!--
Formato (lo leen escribir_guion.py y clonar_voz.py):
- Cada escena empieza con `## NN · Título [m:ss–m:ss]`.
- Los comentarios HTML y las líneas que empiezan con `>` son notas de edición: NO se narran.
- Cada párrafo se sintetiza por separado (pausa corta entre párrafos, más larga entre escenas).
- Trae ~370 palabras (≈ 125 por minuto) para dejar aire a las tomas de la demo; escribir_guion.py
  ajusta el largo a tu ritmo real (estilo.json) y avisa si alguna escena no cabe en su tiempo.
Pronunciación: «pey» se dice «pei»; «CoDi», «có-di»; «QR», «cu erre».
-->

## 01 · Gancho [0:00–0:10]
<!-- En pantalla: negro → logo de Mistique; las escamas azul y carmesí se reacomodan en hospital, escuela, restaurante. -->

¿Cuánto te cuesta cobrar? No vender: cobrar. En México, cada pago con tarjeta se lleva entre dos y cuatro por ciento.

## 02 · El problema [0:10–0:27]
<!-- En pantalla: tomas rápidas: fila en caja, colegiaturas vencidas, ticket de terminal. -->

Un hospital paga comisión en cada consulta. Una escuela persigue colegiaturas mes con mes. Un restaurante tiene a la gente haciendo fila para pagar.

Y al final del día, alguien concilia todo a mano.

## 03 · Crea tu Mistique [0:27–0:50]
<!-- En pantalla: /crear: preguntas en tarjetas; la recomendación con razones; la revelación con los plugins orbitando el motor CoDi. -->

Por eso hicimos Mistique: una plataforma de cobro con CoDi, la red de pagos del Banco de México, que cambia de forma según tu negocio.

Contestas unas preguntas: si agendas citas, si cobras mensualidades, si vas a domicilio. Y Mistique arma tu sistema con los plugins que sí necesitas, y te explica por qué.

## 04 · Hospital [0:50–1:05]
<!-- En pantalla: tablero del hospital; agenda; se crea una cita para mañana a las 10:00. -->

Hoy es un hospital: agenda de citas, consultorios y cobro de consultas. Agendo una consulta para mañana a las diez. La cita queda apartada, pero falta el pago.

## 05 · El pago con CoDi y pey [1:05–1:37]
<!-- En pantalla: GRABACIÓN REAL en producción (13 dic 2026): Mistique crea el cobro, sale el QR de pey, se escanea con la app del banco; mismo folio en el banco y en Mistique; el pago se RECHAZA («está muy caro»). GRÁFICO aparte («Interfaz de Mistique · vigencia 10 min», no es grabación del 13 dic): el cobro queda «Venció sin pago» y se puede «Cobrar de nuevo». Después, RECREACIÓN ETIQUETADA (aviso de pago firmado por nosotros en una instancia local): webhook → firma verificada → comprobante → la cita cambia a «confirmada». No se afirma ningún pago real. -->

Aquí viene lo bueno, y esto es real. Mistique le pide a pey un cobro CoDi y sale el código QR.

Lo escaneo con la app de mi banco: ahí están el negocio, el monto y el mismo folio. Y como nadie paga ciento veinte mil pesos por una cena, lo rechazo.

Mistique no da nada por pagado: el cobro vence solo y lo puedo volver a cobrar.

Cuando el cliente sí paga, pey manda un webhook firmado. Eso lo recreamos en local: Mistique verifica la firma, registra el pago, emite el comprobante, y la cita se confirma sola.

## 06 · Escuela y restaurante [1:33–1:55]
<!-- En pantalla: cambio de forma a escuela (cobro masivo de colegiaturas) → restaurante (mesas, comanda, inventario, QR en la mesa). -->

Con un clic, cambia de forma. En una escuela, cada tutor recibe su colegiatura por CoDi en el celular, sin comisión.

En un restaurante, la cuenta sale con su QR, el inventario baja solo, y la mesa se libera al instante.

## 07 · A domicilio [1:55–2:15]
<!-- En pantalla: mapa de solicitudes en Monterrey; ruta del día del técnico; «Cobrar con CoDi» en la puerta del cliente; el pin rebota al pagarse. -->

¿Y si tu negocio va a la casa del cliente? Mistique te da un mapa de solicitudes: cada visita, su técnico, su ruta del día, y su cobro CoDi en la puerta. Terminas el trabajo, cobras, y el mapa se actualiza solo.

## 08 · Más allá de CoDi [2:15–2:32]
<!-- En pantalla: Conectores de pago: catálogo con fuentes; validador de CLABE; borrador del complemento de pago; comparador de costos. -->

Y para todo lo demás: validador de CLABE, referencias bancarias, el comprobante de Banxico y el complemento de pago para el SAT. Cada herramienta con su fuente oficial.

## 09 · Impacto [2:32–2:45]
<!-- En pantalla: tablero con pagos del día, ahorro contra tarjeta y conciliación en verde. -->

Cada peso llega directo a la cuenta CLABE del negocio, en tiempo real y ya conciliado. Menos comisiones, menos filas, cero cuentas por perseguir.

## 10 · Cierre [2:45–2:55]
<!-- En pantalla: logo de Mistique, «Cobra con CoDi · pey», mistique-frentefrio.online. -->

Mistique. Un negocio, muchas formas, una sola manera de cobrar. Cobra con CoDi, cobra con pey.
