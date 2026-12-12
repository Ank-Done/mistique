#!/usr/bin/env python3
"""Narra el guion con ACENTO MEXICANO y TU timbre: TTS mexicano nativo + conversión de voz (CPU).

Por qué: XTTS-v2 en «es» tiene un acento castellano (su español de entrenamiento es de España).
Aquí la voz base ya es mexicana (Piper es_MX) y sólo se cambia el timbre a tu voz con un
convertidor «zero-shot». La conversión conserva la pronunciación y la prosodia de la fuente, así que
el acento se queda mexicano.

  1. Voz base: Piper (VITS) con una voz es_MX de rhasspy/piper-voices:
       claude  es_MX-claude-high  (dataset de HirCoir, Apache-2.0) — por omisión (articula más claro)
       ald     es_MX-ald-medium   (dataset «Ald Mexican Spanish», Unlicense)
     Cada oración se sintetiza sola, se recortan sus silencios y se unen con pausas cortas a tu medida.
     La velocidad (`length_scale`) se calibra sobre TODO el guion para dar --ppm palabras/min.
  2. Timbre: conversión de voz a tu timbre, con todas tus grabaciones limpias como objetivo:
       knnvc      kNN-VC (MIT, bshall/knn-vc; WavLM-Large + HiFi-GAN, 16 kHz) — por omisión: con tus ~11 min
                  de grabaciones es el que más se parece a ti (ECAPA 0.68–0.74, igual que XTTS).
       openvoice  OpenVoice V2 ToneColorConverter (MIT, myshell-ai/OpenVoiceV2): más rápido, se parece menos (0.4).
       ninguno    sólo la voz base (para comparar)
  3. Montaje y master: pausas entre párrafos y escenas, filtro pasa-altos, de-esser suave,
     −16 LUFS integrados y limitador a −1.5 dBFS (sin recortes). Cola extra al final (que no se corte «pey»).

Salidas (mismo contrato que clonar_voz.py, lo usa tools/video/montar.py):
  narracion.wav (48 kHz mono 16 bits), escenas/NN-<titulo>.wav, escenas/crudo/NN.wav + NN.json,
  narracion.srt, tiempos.json.
Con --prueba DIR sólo escribe las escenas pedidas en DIR (para comparar A/B sin tocar lo demás).

Uso (vía run.sh):
  ./run.sh convertir                                  # claude + knnvc, 172 ppm
  ./run.sh convertir --base ald --vc openvoice        # otra combinación
  ./run.sh convertir --escenas 05 --prueba /salida/ab/prueba --similitud
"""

from __future__ import annotations

import argparse
import json
import os
import re
import time
from pathlib import Path

import numpy as np

import comun

PIPER_REPO, PIPER_REV = "rhasspy/piper-voices", "5e5cbfd83ff2692b1220d72e3effc4a4a62c6dd7"
VOCES = {
    "ald": "es/es_MX/ald/medium/es_MX-ald-medium.onnx",
    "claude": "es/es_MX/claude/high/es_MX-claude-high.onnx",
}
OV_REPO, OV_REV = "myshell-ai/OpenVoiceV2", "f36e7edfe1684461a8343844af60babc2efbb727"
KNN_REPO = "bshall/knn-vc:c616845c4e309e24d5927f15adbdf277a3d65358"
ECAPA = "speechbrain/spkrec-ecapa-voxceleb"
SR_OUT = 48_000

# Sólo para la síntesis (el texto de subtítulos/tiempos queda igual que en el guion).
# Piper usa espeak-ng «es-419»; se reescribe como se pronuncia en México.
PRONUNCIACION = {
    r"\bMistique\b": "Mis tík",
    r"\bpey\b": "péi",
    r"\bCoDi\b": "Códi",
    r"\bQR\b": "cu erre",
    r"\bCLABE\b": "clábe",
    r"\bSAT\b": "sat",
    r"\bBanxico\b": "Bansjíco",
    r"\bSPEI\b": "spéi",
    r"\bwebhook\b": "uébjuk",
    r"\bplugins\b": "plóguins",
}


# ------------------------------------------------------------------------------------------
# Texto y utilidades
# ------------------------------------------------------------------------------------------

def para_tts(texto: str, extra: dict[str, str]) -> str:
    for patron, rep in {**PRONUNCIACION, **extra}.items():
        texto = re.sub(patron, rep, texto)
    texto = texto.replace("…", "...").replace("«", "").replace("»", "").replace("—", ", ")
    return re.sub(r"\s+", " ", texto).strip()


def ppm_de(audio: np.ndarray, sr: int, texto: str) -> float:
    voz = comun.recortar_silencio(audio, sr, -45, 0.0)
    return comun.contar_palabras(texto) / max(len(voz) / sr, 0.1) * 60


def silencio(sr: int, s: float) -> np.ndarray:
    return np.zeros(int(round(sr * s)), dtype=np.float32)


def descargar(repo: str, archivo: str, rev: str) -> str:
    from huggingface_hub import hf_hub_download

    return hf_hub_download(repo, archivo, revision=rev)


def muestras_usuario(voz_dir: Path) -> list[tuple[np.ndarray, int, str]]:
    """Todas tus tomas limpias (sin recortes), sin silencios en los extremos."""
    man = comun.cargar_manifiesto(voz_dir)
    out = []
    for m in man["muestras"]:
        if m.get("recortes", 0) > 0:
            continue
        x, sr = comun.leer_audio(m["ruta"])
        if np.max(np.abs(x)) >= 0.999:
            continue
        piso = float(np.percentile(comun.energia_db(x, sr, 0.03), 5))
        y = comun.recortar_silencio(x, sr, umbral_db=max(piso + 10, -55), margen=0.1)
        if len(y) / sr >= 2:
            out.append((y, sr, m["frase_id"]))
    if not out:
        raise SystemExit("No hay tomas limpias tuyas para el timbre.")
    print(f"Tu voz: {len(out)} tomas limpias, {sum(len(y) / sr for y, sr, _ in out) / 60:.1f} min")
    return out


# ------------------------------------------------------------------------------------------
# Voz base mexicana (Piper)
# ------------------------------------------------------------------------------------------

class Base:
    def __init__(self, nombre: str, ruido: float | None, ruido_w: float | None):
        from piper_tts import PiperVoice

        onnx = descargar(PIPER_REPO, VOCES[nombre], PIPER_REV)
        descargar(PIPER_REPO, VOCES[nombre] + ".json", PIPER_REV)
        self.voz = PiperVoice.load(onnx)
        self.sr = self.voz.config.sample_rate
        self.nombre, self.ruido, self.ruido_w = nombre, ruido, ruido_w

    def parrafo(self, texto: str, escala: float, pausa: float) -> np.ndarray:
        from piper_tts import SynthesisConfig

        cfg = SynthesisConfig(length_scale=escala, noise_scale=self.ruido, noise_w_scale=self.ruido_w)
        partes = []
        for ch in self.voz.synthesize(texto, syn_config=cfg):
            y = comun.recortar_silencio(ch.audio_float_array.astype(np.float32), self.sr, -45, 0.06)
            if len(y):
                if partes:
                    partes.append(silencio(self.sr, pausa))
                partes.append(y)
        return np.concatenate(partes) if partes else silencio(self.sr, 0.1)

    def fonemas(self, texto: str) -> str:
        return " | ".join("".join(f) for f in self.voz.phonemize(texto))


# ------------------------------------------------------------------------------------------
# Conversión de timbre
# ------------------------------------------------------------------------------------------

class OpenVoice:
    """OpenVoice V2 ToneColorConverter (sin marca de agua; el código de api.py, sin sus dependencias de texto)."""

    def __init__(self, tau: float):
        import torch
        from openvoice import utils
        from openvoice.models import SynthesizerTrn

        cfg = descargar(OV_REPO, "converter/config.json", OV_REV)
        ckpt = descargar(OV_REPO, "converter/checkpoint.pth", OV_REV)
        self.hps = utils.get_hparams_from_file(cfg)
        self.modelo = SynthesizerTrn(len(getattr(self.hps, "symbols", [])), self.hps.data.filter_length // 2 + 1,
                                     n_speakers=self.hps.data.n_speakers, **self.hps.model).eval()
        self.modelo.load_state_dict(torch.load(ckpt, map_location="cpu", weights_only=False)["model"], strict=False)
        self.sr = self.hps.data.sampling_rate
        self.torch, self.tau = torch, tau
        self.destino = self.origen = None

    def _espectro(self, y: np.ndarray):
        from openvoice.mel_processing import spectrogram_torch

        d = self.hps.data
        return spectrogram_torch(self.torch.from_numpy(y).float().unsqueeze(0), d.filter_length, d.sampling_rate,
                                 d.hop_length, d.win_length, center=False)

    def se(self, audios: list[np.ndarray]):
        with self.torch.no_grad():
            gs = [self.modelo.ref_enc(self._espectro(y).transpose(1, 2)).unsqueeze(-1) for y in audios]
        return self.torch.stack(gs).mean(0)

    def preparar(self, usuario: list[tuple[np.ndarray, int, str]], base_audios: list[np.ndarray]) -> None:
        self.destino = self.se([comun.remuestrear(y, sr, self.sr) for y, sr, _ in usuario])
        self.origen = self.se(base_audios)

    def convertir(self, y: np.ndarray) -> np.ndarray:
        with self.torch.no_grad():
            spec = self._espectro(y)
            out = self.modelo.voice_conversion(spec, self.torch.LongTensor([spec.size(-1)]), sid_src=self.origen,
                                               sid_tgt=self.destino, tau=self.tau)[0][0, 0]
        return out.cpu().float().numpy()


class KnnVC:
    def __init__(self, topk: int, mezcla: float):
        import torch

        self.torch, self.mezcla = torch, mezcla
        self.modelo = torch.hub.load(KNN_REPO, "knn_vc", prematched=True, trust_repo=True, pretrained=True,
                                     device="cpu", skip_validation=True)
        self.sr, self.topk, self.conjunto = 16_000, topk, None

    def preparar(self, usuario: list[tuple[np.ndarray, int, str]], cache: Path) -> None:
        if cache.exists():
            self.conjunto = self.torch.load(cache)
            return
        wavs = [self.torch.from_numpy(comun.remuestrear(y, sr, self.sr)).float().unsqueeze(0) for y, sr, _ in usuario]
        t0 = time.time()
        self.conjunto = self.modelo.get_matching_set(wavs)
        cache.parent.mkdir(parents=True, exist_ok=True)
        self.torch.save(self.conjunto, cache)
        print(f"  kNN-VC: conjunto de {self.conjunto.shape[0]} cuadros en {time.time() - t0:.0f} s")

    def convertir(self, y: np.ndarray) -> np.ndarray:
        # kNN-VC: cada cuadro WavLM de la fuente se cambia por el promedio de sus k vecinos en TU voz.
        # --mezcla < 1 deja un poco de la fuente (más articulación, un poco menos de tu timbre).
        F = self.torch.nn.functional
        with self.torch.inference_mode():
            q = self.modelo.get_features(self.torch.from_numpy(y).float().unsqueeze(0))
            sim = F.normalize(q, dim=-1) @ F.normalize(self.conjunto, dim=-1).T
            vecinos = self.conjunto[sim.topk(self.topk, dim=-1).indices].mean(1)
            feats = self.mezcla * vecinos + (1 - self.mezcla) * q
            out = self.modelo.vocode(feats[None]).cpu().squeeze()
            import torchaudio  # mismo nivel por párrafo (−18 LUFS) antes de recortar silencios
            out = torchaudio.functional.gain(out, -18 - torchaudio.functional.loudness(out[None], self.sr))
        return out.numpy().astype(np.float32)


# ------------------------------------------------------------------------------------------
# Master: pasa-altos, de-esser, −16 LUFS, limitador
# ------------------------------------------------------------------------------------------

def deesser(x: np.ndarray, sr: int, max_db: float = 6.0) -> np.ndarray:
    from scipy.ndimage import uniform_filter1d
    from scipy.signal import butter, sosfiltfilt

    banda = sosfiltfilt(butter(4, [4500, min(10000, sr / 2 - 500)], "bandpass", fs=sr, output="sos"), x)
    n = int(sr * 0.005)
    eb = np.sqrt(uniform_filter1d(banda ** 2, n) + 1e-12)
    ex = np.sqrt(uniform_filter1d(x ** 2, n) + 1e-12)
    exceso = 20 * np.log10(eb / ex) + 6.0           # sibilante: la banda alta domina (> −6 dB del total)
    red = np.clip(exceso, 0, max_db)
    g = 10 ** (-uniform_filter1d(red, int(sr * 0.01)) / 20)
    return (x - banda + banda * g).astype(np.float32)


def limitador(x: np.ndarray, sr: int, techo: float) -> np.ndarray:
    from scipy.ndimage import minimum_filter1d, uniform_filter1d

    w = int(sr * 0.008)
    g = np.minimum(1.0, techo / np.maximum(np.abs(x), 1e-9))
    g = uniform_filter1d(minimum_filter1d(g, 2 * w + 1), w)  # cada promedio ≤ g en su centro: nunca rebasa
    return (x * g).astype(np.float32)


def master(x: np.ndarray, sr: int, lufs: float, techo_db: float) -> tuple[np.ndarray, float, float]:
    import pyloudnorm as pyln
    from scipy.signal import butter, sosfilt

    x = sosfilt(butter(2, 70, "highpass", fs=sr, output="sos"), x).astype(np.float32)
    x = deesser(x, sr)
    med = pyln.Meter(sr)
    techo = 10 ** (techo_db / 20)
    for _ in range(4):
        x = x * 10 ** ((lufs - med.integrated_loudness(x)) / 20)
        x = limitador(x, sr, techo)
    final = med.integrated_loudness(x)
    return np.clip(x, -techo, techo).astype(np.float32), final, 20 * np.log10(float(np.max(np.abs(x))))


def srt_tiempo(t: float) -> str:
    ms = int(round(t * 1000))
    return f"{ms // 3600000:02d}:{ms // 60000 % 60:02d}:{ms // 1000 % 60:02d},{ms % 1000:03d}"


# ------------------------------------------------------------------------------------------
# Programa
# ------------------------------------------------------------------------------------------

def main() -> None:
    comun.consola_utf8()
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--voz", type=Path, default=Path("/datos/voz"))
    ap.add_argument("--salida", type=Path, default=Path("/salida"))
    ap.add_argument("--guion", type=Path, default=None)
    ap.add_argument("--base", choices=sorted(VOCES), default="claude")
    ap.add_argument("--vc", choices=["openvoice", "knnvc", "ninguno"], default="knnvc")
    ap.add_argument("--ppm", type=float, default=172.0, help="palabras/min objetivo (con las pausas internas)")
    ap.add_argument("--escala", type=float, default=None, help="fija length_scale de Piper (sin calibrar)")
    ap.add_argument("--ruido", type=float, default=None, help="noise_scale de Piper (por omisión, el de la voz)")
    ap.add_argument("--ruido-w", type=float, default=None, help="noise_w de Piper (variación de ritmo)")
    ap.add_argument("--tau", type=float, default=0.3, help="OpenVoice: tau")
    ap.add_argument("--topk", type=int, default=4, help="kNN-VC: vecinos")
    ap.add_argument("--mezcla", type=float, default=1.0, help="kNN-VC: 1 = sólo tu voz; 0.7 = 70 %% tú + 30 %% fuente")
    ap.add_argument("--pausa-oracion", type=float, default=0.3)
    ap.add_argument("--pausa-parrafo", type=float, default=0.4)
    ap.add_argument("--pausa-escena", type=float, default=0.6)
    ap.add_argument("--cola-final", type=float, default=0.8, help="silencio al final de la última escena")
    ap.add_argument("--lufs", type=float, default=-16.0)
    ap.add_argument("--techo-db", type=float, default=-1.5)
    ap.add_argument("--intentos", type=int, default=4, help="tomas por párrafo; se queda la que Whisper entiende mejor")
    ap.add_argument("--umbral", type=float, default=0.95, help="nota Whisper que basta para no buscar otra toma")
    ap.add_argument("--vocabulario", default="Mistique, CoDi, pey, CLABE, Banxico, SAT, webhook, QR.",
                    help="pista de marcas para Whisper al elegir tomas")
    ap.add_argument("--escenas", default="", help="sólo estas escenas, p. ej. 01,05")
    ap.add_argument("--prueba", type=Path, default=None, help="escribe sólo las escenas pedidas en esta carpeta")
    ap.add_argument("--pronunciacion", type=Path, default=None, help='JSON {"regex": "reemplazo"} adicional')
    ap.add_argument("--fonemas", action="store_true", help="imprime los fonemas de cada párrafo y sale")
    ap.add_argument("--similitud", action="store_true", help="mide la similitud de hablante (ECAPA) contra ti")
    ap.add_argument("--hilos", type=int, default=os.cpu_count() or 4)
    a = ap.parse_args()

    import torch

    torch.set_num_threads(a.hilos)
    ruta_guion = a.guion or a.salida / "guion.md"
    _pre, todas = comun.leer_guion(ruta_guion.read_text("utf-8"))
    escenas = todas
    if a.escenas:
        quiero = {x.strip().zfill(2) for x in a.escenas.split(",")}
        escenas = [e for e in todas if e.num in quiero]
    extra = json.loads(a.pronunciacion.read_text("utf-8")) if a.pronunciacion else {}
    t0 = time.time()
    base = Base(a.base, a.ruido, a.ruido_w)

    if a.fonemas:
        for e in escenas:
            for p in e.parrafos:
                print(f"{e.num}: {para_tts(p, extra)}\n    {base.fonemas(para_tts(p, extra))}")
        return

    # 1. Velocidad: una sola length_scale para todo el video, calibrada sobre el guion completo.
    if a.escala:
        escala = a.escala
    else:
        textos = [(para_tts(p, extra), comun.contar_palabras(p)) for e in todas for p in e.parrafos]
        pals = sum(n for _, n in textos)

        def ritmo(esc: float) -> float:  # palabras/min dentro de los párrafos (con las pausas entre oraciones)
            return pals / sum(len(base.parrafo(t, esc, a.pausa_oracion)) / base.sr for t, _ in textos) * 60

        escala, ppm1 = 1.0, ritmo(1.0)
        medido = ppm1
        for _ in range(3):  # las pausas no escalan con length_scale: se itera hasta dar el ritmo pedido
            escala = float(np.clip(escala * medido / a.ppm, 0.6, 1.4))
            medido = ritmo(escala)
        print(f"Calibración: {a.base} habla a {ppm1:.0f} ppm con length_scale=1 → length_scale={escala:.3f} "
              f"da {medido:.0f} ppm (objetivo {a.ppm:.0f})")

    # 2. Voz base, párrafo por párrafo.
    crudos: dict[str, list[tuple[str, np.ndarray]]] = {}
    for e in escenas:
        crudos[e.num] = [(p, base.parrafo(para_tts(p, extra), escala, a.pausa_oracion)) for p in e.parrafos]
    print(f"Voz base lista en {time.time() - t0:.0f} s")

    # 3. Timbre.
    if a.vc == "ninguno":
        conv, sr_vc = None, base.sr
    else:
        usuario = muestras_usuario(a.voz)
        if a.vc == "openvoice":
            conv = OpenVoice(a.tau)
            conv.preparar(usuario, [comun.remuestrear(y, base.sr, conv.sr) for ps in crudos.values() for _, y in ps])
        else:
            conv = KnnVC(a.topk, a.mezcla)
            conv.preparar(usuario, a.salida / "vc" / "knnvc_conjunto.pt")
        sr_vc = conv.sr
    juez = Juez(a.vocabulario) if a.intentos > 1 else None
    escenas_audio: dict[str, tuple[np.ndarray, list]] = {}
    for e in escenas:
        partes, segs = [], []
        for ip, (p, y0) in enumerate(crudos[e.num]):
            # Varias «tomas» (Piper es estocástico): se queda la que Whisper entiende mejor.
            mejor, nota = None, -1.0
            for intento in range(max(1, a.intentos)):
                t1 = time.time()
                y = y0 if intento == 0 else base.parrafo(para_tts(p, extra), escala, a.pausa_oracion)
                if conv is not None:
                    pad = silencio(base.sr, 0.15)
                    y = conv.convertir(comun.remuestrear(np.concatenate([pad, y, pad]), base.sr, sr_vc))
                y = comun.recortar_silencio(y, sr_vc, -45, 0.04)
                n = juez.nota(y, sr_vc, p) if juez else 1.0
                print(f"  {e.num}.{ip + 1}: {len(y) / sr_vc:5.1f} s · {ppm_de(y, sr_vc, p):3.0f} ppm · Whisper {n * 100:3.0f} % "
                      f"({time.time() - t1:4.1f} s)" + ("" if intento == 0 else f"  [toma {intento + 1}]"))
                if n > nota:
                    mejor, nota = y, n
                if nota >= a.umbral:
                    break
            y = mejor
            if partes:
                partes.append(silencio(sr_vc, a.pausa_parrafo))
            ini = sum(len(x) for x in partes) / sr_vc
            partes.append(y)
            segs.append([round(ini, 3), round(ini + len(y) / sr_vc, 3), p])
        if e.num == todas[-1].num:
            partes.append(silencio(sr_vc, a.cola_final))  # que no se corte la última palabra («pey»)
        escenas_audio[e.num] = (np.concatenate(partes), segs)

    if a.prueba:
        a.prueba.mkdir(parents=True, exist_ok=True)
        for num, (y, _s) in escenas_audio.items():
            z = comun.remuestrear(y, sr_vc, SR_OUT)
            z, lu, pk = master(z, SR_OUT, a.lufs, a.techo_db)
            comun.guardar_audio(a.prueba / f"{num}.wav", z, SR_OUT)
            print(f"✓ {a.prueba / f'{num}.wav'}  {lu:.1f} LUFS, pico {pk:.1f} dBFS")
        if a.similitud:
            similitud(a, list(a.prueba.glob("*.wav")))
        return

    # 4. Crudos (para rehacer escenas sueltas) y montaje con TODAS las escenas que tengan audio.
    crudo_dir = a.salida / "escenas" / "crudo"
    crudo_dir.mkdir(parents=True, exist_ok=True)
    for e in escenas:
        y, segs = escenas_audio[e.num]
        comun.guardar_audio(crudo_dir / f"{e.num}.wav", y, sr_vc)
        (crudo_dir / f"{e.num}.json").write_text(json.dumps({"slug": e.slug, "segmentos": segs}, ensure_ascii=False), "utf-8")
    linea, tiempos, subt, cursor, faltan = [], [], [], 0, []
    for e in todas:
        f = crudo_dir / f"{e.num}.wav"
        if not f.exists():
            faltan.append(e.num)
            continue
        y, sr = comun.leer_audio(f)
        y = comun.remuestrear(y, sr, SR_OUT)
        if linea:
            linea.append(silencio(SR_OUT, a.pausa_escena))
            cursor += len(linea[-1])
        segs = json.loads((crudo_dir / f"{e.num}.json").read_text("utf-8"))["segmentos"]
        t_ini = cursor / SR_OUT
        for ini, fin, texto in segs:
            subt.append((t_ini + ini, t_ini + fin, texto))
        tiempos.append({"escena": e.num, "titulo": e.titulo, "inicio_s": round(t_ini, 3),
                        "fin_s": round(t_ini + len(y) / SR_OUT, 3), "duracion_s": round(len(y) / SR_OUT, 3),
                        "planeado_s": e.duracion, "palabras": e.palabras, "archivo": f"escenas/{e.slug}.wav",
                        "segmentos": [[round(t_ini + s[0], 3), round(t_ini + s[1], 3)] for s in segs],
                        "_muestras": (cursor, cursor + len(y))})
        linea.append(y)
        cursor += len(y)
    if faltan:
        comun.aviso(f"Faltan escenas sin audio: {', '.join(faltan)} (narra todo una vez sin --escenas).")
    total = np.concatenate(linea)
    total, lu, pk = master(total, SR_OUT, a.lufs, a.techo_db)
    comun.guardar_audio(a.salida / "narracion.wav", total, SR_OUT)
    for f in (a.salida / "escenas").glob("*.wav"):
        f.unlink()
    for t in tiempos:
        i0, i1 = t.pop("_muestras")
        comun.guardar_audio(a.salida / t["archivo"], total[i0:i1], SR_OUT)
    with open(a.salida / "narracion.srt", "w", encoding="utf-8") as f:
        for n, (ini, fin, texto) in enumerate(subt, 1):
            f.write(f"{n}\n{srt_tiempo(ini)} --> {srt_tiempo(fin)}\n{texto}\n\n")
    dur = len(total) / SR_OUT
    palabras = sum(e.palabras for e in todas)
    (a.salida / "tiempos.json").write_text(json.dumps({
        "guion": str(ruta_guion), "motor": f"piper:{a.base}+{a.vc}", "voz_base": VOCES[a.base],
        "conversion": a.vc, "length_scale": round(escala, 4), "ppm_objetivo": a.ppm,
        "ppm_real": round(palabras / dur * 60, 1), "duracion_s": round(dur, 2), "frecuencia": SR_OUT,
        "lufs": round(lu, 2), "pico_dbfs": round(pk, 2),
        "pausas_s": {"oracion": a.pausa_oracion, "parrafo": a.pausa_parrafo, "escena": a.pausa_escena, "cola_final": a.cola_final},
        "escenas": tiempos,
    }, ensure_ascii=False, indent=1), "utf-8")
    print(f"\n✓ {a.salida / 'narracion.wav'}: {comun.fmt_tiempo(dur)} · {palabras / dur * 60:.0f} ppm (con pausas) · "
          f"{lu:.1f} LUFS · pico {pk:.1f} dBFS · {time.time() - t0:.0f} s")
    for t in tiempos:
        print(f"  {t['escena']} {t['titulo'][:30]:30} inicio {t['inicio_s']:6.2f} s  dura {t['duracion_s']:5.2f} s")
    if a.similitud:
        similitud(a, [a.salida / t["archivo"] for t in tiempos])


class Juez:
    """Whisper (faster-whisper small, CPU) para elegir la mejor toma de cada párrafo."""

    def __init__(self, vocabulario: str):
        from faster_whisper import WhisperModel

        from verificar_narracion import normal

        self.w, self.normal, self.vocab = WhisperModel("small", device="cpu", compute_type="int8"), normal, vocabulario

    def nota(self, y: np.ndarray, sr: int, texto: str) -> float:
        import difflib

        segs, _ = self.w.transcribe(comun.remuestrear(y, sr, 16_000), language="es", beam_size=5,
                                    initial_prompt=self.vocab or None)
        oido = " ".join(s.text.strip() for s in segs)
        return difflib.SequenceMatcher(a=self.normal(texto), b=self.normal(oido), autojunk=False).ratio()


def similitud(a, archivos: list[Path]) -> None:
    """Coseno ECAPA (speechbrain) entre cada archivo y tu voz (promedio de tus tomas). ≥ 0.6 suele ser «misma persona»."""
    import torch
    from speechbrain.inference.speaker import EncoderClassifier

    enc = EncoderClassifier.from_hparams(ECAPA, savedir="/modelos/speechbrain/ecapa", run_opts={"device": "cpu"})

    def emb(y, sr):
        z = torch.from_numpy(comun.remuestrear(y, sr, 16_000)).float().unsqueeze(0)
        return torch.nn.functional.normalize(enc.encode_batch(z).squeeze(), dim=0)

    yo = torch.nn.functional.normalize(torch.stack([emb(y, sr) for y, sr, _ in muestras_usuario(a.voz)]).mean(0), dim=0)
    for f in sorted(archivos):
        y, sr = comun.leer_audio(f)
        print(f"  similitud con tu voz  {float(emb(y, sr) @ yo):.3f}  {f}")


if __name__ == "__main__":
    main()
