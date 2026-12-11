// AudioWorklet del estudio de voz: copia el canal 1 del micrófono en bloques de 2048 muestras
// (≈ 43 ms a 48 kHz) y los manda al hilo principal, que mide el nivel y arma el WAV.
class GrabadoraMistique extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buf = new Float32Array(2048);
    this.n = 0;
  }

  process(inputs) {
    const canal = inputs[0] && inputs[0][0];
    if (canal) {
      for (let i = 0; i < canal.length; i++) {
        this.buf[this.n++] = canal[i];
        if (this.n === this.buf.length) {
          this.port.postMessage(this.buf, [this.buf.buffer]);
          this.buf = new Float32Array(2048);
          this.n = 0;
        }
      }
    }
    return true;
  }
}

registerProcessor('grabadora-mistique', GrabadoraMistique);
