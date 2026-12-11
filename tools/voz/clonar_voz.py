#!/usr/bin/env python3
"""Narra el guion con la voz clonada del dueño usando Coqui XTTS-v2 en CPU.

1. Elige las mejores referencias: tramos limpios de 6–12 s (sin saturación, buen nivel, buena
   relación señal/ruido), uno por toma, priorizando las líneas del guion y la de «jurado».
   Las tomas largas (espontáneas) se parten en los silencios.
2. Calcula los latentes de la voz una sola vez con esas referencias.
3. Calibra la velocidad: sintetiza el primer párrafo, mide sus palabras/min y ajusta `speed`
   para igualar tu ritmo (estilo.json) — la misma velocidad para todo el video.
4. Sintetiza párrafo por párrafo, recorta silencios, agrega pausas a tu medida, normaliza.

Salidas (en --salida):
  referencias/ref_NN_<frase>.wav + referencias.json   (sirven también para F5-TTS o ElevenLabs)
  escenas/NN-<titulo>.wav                             (una por escena, para el editor de video)
  narracion.wav                                       (todo junto, 48 kHz mono 16 bits)
  narracion.srt, tiempos.json                         (subtítulos y tiempos reales por escena)

Licencia: XTTS-v2 se distribuye con la Coqui Public Model License (sólo uso NO comercial).
Hay que aceptarla explícitamente: variable COQUI_TOS_AGREED=1 (run.sh lo hace con --acepto-cpml).

Uso:
  python clonar_voz.py --solo-referencias            # sólo elige referencias (no necesita torch)
  COQUI_TOS_AGREED=1 python clonar_voz.py            # narración completa
  python clonar_voz.py --escenas 01,05 --ppm 140     # sólo algunas escenas, ritmo manual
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

MODELO_XTTS = "tts_models/multilingual/multi-dataset/xtts_v2"
SR_XTTS = 24_000
BONO_TIPO = {"guion": 2.0, "emocion": 1.0, "fonetica": 1.0, "espontanea": 0.0}
BONO_FRASE = {"m03": 2.0, "g10": 0.5}  # «presentando ante jurado» es el tono del video

# Sólo para la síntesis: cómo se deben leer algunas siglas y marcas. Agrega las tuyas con
# --pronunciacion mis_palabras.json (p. ej. {"\\bMistique\\b": "Mistík"} si así lo dices).
PRONUNCIACION = {
    r"\bQR\b": "cu erre",
    r"\bCoDi\b": "Codi",
    r"\bpey\b": "pei",
    r"\bCLABE\b": "clabe",
    r"\bSPEI\b": "spei",
    r"\bwebhook\b": "uebjuk",
}


# ------------------------------------------------------------------------------------------
# Referencias
# ------------------------------------------------------------------------------------------

def tramos_de_voz(x: np.ndarray, sr: int, min_s: float = 6.0, max_s: float = 12.0) -> list[tuple[int, int]]:
    """Parte el audio en tramos de min_s–max_s segundos cortando en silencios (≥ 250 ms)."""
    db = comun.energia_db(x, sr, 0.01)
    if len(db) < 50:
        return []
    piso, voz = np.percentile(db, 10), np.percentile(db, 90)
    umbral = piso + 0.35 * (voz - piso)
    activo = db > umbral
    # Silencios de ≥ 25 cuadros (250 ms): sus centros son puntos de corte.
    cortes, n = [0], 0
    for i, a in enumerate(activo):
        if not a:
            n += 1
        else:
            if n >= 25:
                cortes.append(i - n // 2)
            n = 0
    cortes.append(len(activo))
    # Codicioso: desde cada corte, el tramo más largo que no pase de max_s (y llegue a min_s).
    tramos, i = [], 0
    while i < len(cortes) - 1:
        mejor, j = None, i + 1
        while j < len(cortes) and (cortes[j] - cortes[i]) / 100 <= max_s:
            if (cortes[j] - cortes[i]) / 100 >= min_s:
                mejor = j
            j += 1
        if mejor is None:
            i += 1
        else:
            tramos.append((cortes[i], cortes[mejor]))
            i = mejor
    h = int(sr * 0.01)
    return [(a * h, b * h) for a, b in tramos]


def puntuar(seg: np.ndarray, sr: int, piso_db: float) -> dict:
    db = comun.energia_db(seg, sr, 0.03)
    habla = db[db > piso_db + 12]
    rms = float(20 * np.log10(max(np.sqrt(np.mean(seg.astype(np.float64) ** 2)), 1e-6)))
    snr = float(np.percentile(db, 90) - piso_db)
    dur = len(seg) / sr
    ratio_habla = len(habla) / max(len(db), 1)
    p = 0.0
    p += min(snr, 45) / 9                                     # hasta 5 puntos por SNR
    p -= max(0.0, -26 - rms) / 3 + max(0.0, rms + 12) / 2     # nivel ideal −26 a −12 dBFS
    p += 2.0 if 6 <= dur <= 12 else 0.0
    p += 2.0 * min(1.0, ratio_habla / 0.75)                   # poco silencio dentro
    return {"snr_db": round(snr, 1), "rms_dbfs": round(rms, 1), "duracion_s": round(dur, 2),
            "habla": round(ratio_habla, 2), "puntuacion": round(p, 2)}


def texto_de_tramo(trans: dict, archivo: str, ini: float, fin: float) -> str | None:
    t = trans.get(archivo)
    if not t:
        return None
    pals = [p["w"] for s in t["segmentos"] for p in s["palabras"] if p["ini"] >= ini - 0.05 and p["fin"] <= fin + 0.05]
    return " ".join(pals).strip() or None


def elegir_referencias(man: dict, salida: Path, n: int, max_total: float, trans: dict) -> list[dict]:
    cand = []
    for m in man["muestras"]:
        if m.get("recortes", 0) > 0:
            continue
        x, sr = comun.leer_audio(m["ruta"])
        if np.max(np.abs(x)) >= 0.999:
            continue
        db = comun.energia_db(x, sr, 0.03)
        piso = float(np.percentile(db, 5))
        dur = len(x) / sr
        if dur <= 13:
            y = comun.recortar_silencio(x, sr, umbral_db=max(piso + 10, -55), margen=0.12)
            tramos = [(0, len(y))] if len(y) / sr >= 3 else []
            fuente = y
            desfase = (len(x) - len(y)) / sr / 2  # aproximado, sólo para el texto
        else:
            tramos = tramos_de_voz(x, sr)
            fuente, desfase = x, 0.0
        for a, b in tramos:
            seg = fuente[a:b]
            info = puntuar(seg, sr, piso)
            info["puntuacion"] = round(info["puntuacion"] + BONO_TIPO.get(m.get("tipo"), 0) + BONO_FRASE.get(m["frase_id"], 0), 2)
            completo = len(tramos) == 1 and dur <= 13
            texto = m.get("texto") if completo and m.get("tipo") != "espontanea" else None
            texto = texto or texto_de_tramo(trans, Path(m["ruta"]).name, a / sr + desfase, b / sr + desfase)
            cand.append({**info, "frase_id": m["frase_id"], "tipo": m.get("tipo"), "origen": Path(m["ruta"]).name,
                         "inicio_s": round(a / sr, 2), "fin_s": round(b / sr, 2), "texto": texto, "_audio": seg, "_sr": sr})
    if not cand:
        raise SystemExit("No hay tramos limpios para usar como referencia (¿todas las tomas saturadas o muy cortas?).")
    cand.sort(key=lambda c: -c["puntuacion"])
    elegidas, usadas, total = [], set(), 0.0
    for c in cand:
        if c["origen"] in usadas or total + c["duracion_s"] > max_total:
            continue
        elegidas.append(c)
        usadas.add(c["origen"])
        total += c["duracion_s"]
        if len(elegidas) >= n:
            break
    carpeta = salida / "referencias"
    carpeta.mkdir(parents=True, exist_ok=True)
    for f in carpeta.glob("ref_*.wav"):
        f.unlink()
    for i, c in enumerate(elegidas, 1):
        seg = c.pop("_audio")
        sr = c.pop("_sr")
        seg = seg * (10 ** ((-20 - c["rms_dbfs"]) / 20))  # mismo nivel en todas (−20 dBFS RMS)
        seg = seg / max(1.0, float(np.max(np.abs(seg))) / 0.95)
        fade = min(len(seg) // 4, int(sr * 0.02))
        if fade:
            seg[:fade] *= np.linspace(0, 1, fade)
            seg[-fade:] *= np.linspace(1, 0, fade)
        c["archivo"] = f"ref_{i:02d}_{c['frase_id']}.wav"
        comun.guardar_audio(carpeta / c["archivo"], seg, sr)
    for c in cand:
        c.pop("_audio", None)
        c.pop("_sr", None)
    (carpeta / "referencias.json").write_text(json.dumps({"referencias": elegidas, "candidatos": len(cand)},
                                                         ensure_ascii=False, indent=1), "utf-8")
    print(f"Referencias: {len(elegidas)} tramos, {total:.1f} s (de {len(cand)} candidatos):")
    for c in elegidas:
        print(f"  {c['archivo']:24} {c['duracion_s']:5.1f} s  SNR {c['snr_db']:4.1f} dB  RMS {c['rms_dbfs']:5.1f} dBFS  "
              f"puntos {c['puntuacion']:5.2f}  {c['tipo']}")
    if total < 20:
        comun.aviso("Menos de 20 s de referencia: la voz clonada puede salir genérica. Graba más frases limpias.")
    return elegidas


# ------------------------------------------------------------------------------------------
# Síntesis
# ------------------------------------------------------------------------------------------

def para_tts(texto: str, extra: dict[str, str]) -> str:
    for patron, rep in {**PRONUNCIACION, **extra}.items():
        texto = re.sub(patron, rep, texto)
    texto = texto.replace("…", "...").replace("«", "").replace("»", "").replace("—", ", ")
    return re.sub(r"\s+", " ", texto).strip()


class Narrador:
    def __init__(self, refs: list[Path], hilos: int, temperatura: float, semilla: int):
        if os.environ.get("COQUI_TOS_AGREED") != "1":
            raise SystemExit("XTTS-v2 usa la Coqui Public Model License (sólo uso no comercial). Léela en "
                             "https://coqui.ai/cpml y, si la aceptas, corre con COQUI_TOS_AGREED=1 "
                             "(./run.sh clonar --acepto-cpml).")
        import torch
        from TTS.api import TTS

        torch.set_num_threads(hilos)
        self.torch = torch
        print("Cargando XTTS-v2 (CPU)… la primera vez descarga ~1.9 GB al volumen de modelos.")
        t0 = time.time()
        self.modelo = TTS(MODELO_XTTS, progress_bar=True).to("cpu").synthesizer.tts_model
        print(f"  listo en {time.time() - t0:.0f} s. Calculando latentes de tu voz…")
        self.lat, self.emb = self.modelo.get_conditioning_latents(
            audio_path=[str(p) for p in refs], gpt_cond_len=30, gpt_cond_chunk_len=6, max_ref_length=30)
        self.temperatura = temperatura
        self.semilla = semilla

    def decir(self, texto: str, velocidad: float, i: int = 0) -> np.ndarray:
        self.torch.manual_seed(self.semilla + i)
        out = self.modelo.inference(
            texto, "es", self.lat, self.emb, temperature=self.temperatura, length_penalty=1.0,
            repetition_penalty=5.0, top_k=50, top_p=0.85, speed=velocidad, enable_text_splitting=True)
        return np.asarray(out["wav"], dtype=np.float32)


def ppm_de(audio: np.ndarray, sr: int, texto: str) -> float:
    voz = comun.recortar_silencio(audio, sr, -45, 0.0)
    return comun.contar_palabras(texto) / max(len(voz) / sr, 0.1) * 60


def normalizar(x: np.ndarray, sr: int, objetivo_db: float = -20.0, techo: float = 0.89) -> np.ndarray:
    db = comun.energia_db(x, sr, 0.03)
    habla = db[db > np.percentile(db, 95) - 25]
    nivel = float(np.mean(habla)) if len(habla) else -30.0
    y = x * (10 ** ((objetivo_db - nivel) / 20))
    pico = float(np.max(np.abs(y))) if len(y) else 0.0
    return y * (techo / pico) if pico > techo else y


def srt_tiempo(t: float) -> str:
    ms = int(round(t * 1000))
    return f"{ms // 3600000:02d}:{ms // 60000 % 60:02d}:{ms // 1000 % 60:02d},{ms % 1000:03d}"


def main() -> None:
    comun.consola_utf8()
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--voz", type=Path, default=Path("../../data/voz"))
    ap.add_argument("--salida", type=Path, default=Path("salida"))
    ap.add_argument("--guion", type=Path, default=None, help="por omisión salida/guion.md o, si no existe, guion_base.md")
    ap.add_argument("--estilo", type=Path, default=None, help="por omisión salida/estilo.json")
    ap.add_argument("--refs", type=int, default=5, help="número de tramos de referencia")
    ap.add_argument("--max-ref-s", type=float, default=60.0, help="segundos máximos de referencia en total")
    ap.add_argument("--solo-referencias", action="store_true")
    ap.add_argument("--escenas", default="", help="sólo estas escenas, p. ej. 01,05")
    ap.add_argument("--ppm", type=float, default=None, help="palabras/min objetivo (por omisión, de estilo.json)")
    ap.add_argument("--velocidad", type=float, default=None, help="fija `speed` de XTTS y se salta la calibración")
    ap.add_argument("--temperatura", type=float, default=0.65)
    ap.add_argument("--semilla", type=int, default=1234)
    ap.add_argument("--frecuencia", type=int, default=48_000, help="frecuencia de salida (48000 para video)")
    ap.add_argument("--pronunciacion", type=Path, default=None, help='JSON {"regex": "reemplazo"} adicional')
    ap.add_argument("--hilos", type=int, default=os.cpu_count() or 4)
    a = ap.parse_args()

    a.salida.mkdir(parents=True, exist_ok=True)
    man = comun.cargar_manifiesto(a.voz)
    ruta_t = a.salida / "transcripciones.json"
    trans = {t["archivo"]: t for t in json.loads(ruta_t.read_text("utf-8"))["muestras"]} if ruta_t.exists() else {}
    refs = elegir_referencias(man, a.salida, a.refs, a.max_ref_s, trans)
    if a.solo_referencias:
        print(f"✓ {a.salida / 'referencias'}")
        return

    ruta_estilo = a.estilo or a.salida / "estilo.json"
    estilo = json.loads(ruta_estilo.read_text("utf-8")) if ruta_estilo.exists() else {}
    rec = estilo.get("recomendaciones", {})
    ppm_obj = a.ppm or rec.get("ppm_narracion") or 150.0
    pausa_frase = rec.get("pausa_entre_parrafos_s") or 0.6
    pausa_escena = max(0.9, pausa_frase * 1.6)
    ruta_guion = a.guion or (a.salida / "guion.md" if (a.salida / "guion.md").exists() else Path(__file__).with_name("guion_base.md"))
    _pre, escenas = comun.leer_guion(ruta_guion.read_text("utf-8"))
    if a.escenas:
        quiero = {x.strip().zfill(2) for x in a.escenas.split(",")}
        escenas = [e for e in escenas if e.num in quiero]
    if not escenas:
        raise SystemExit(f"No hay escenas que narrar en {ruta_guion}.")
    extra = json.loads(a.pronunciacion.read_text("utf-8")) if a.pronunciacion else {}
    print(f"Guion: {ruta_guion} · {len(escenas)} escenas · objetivo {ppm_obj:.0f} palabras/min")

    nar = Narrador([a.salida / "referencias" / r["archivo"] for r in refs], a.hilos, a.temperatura, a.semilla)
    t0 = time.time()
    crudo = a.salida / "escenas" / "crudo"
    crudo.mkdir(parents=True, exist_ok=True)
    previo = a.salida / "tiempos.json"
    primero = escenas[0].parrafos[0]
    if a.velocidad:
        vel = a.velocidad
    elif a.escenas and previo.exists():
        # Rehacer escenas sueltas con la MISMA velocidad que el resto del video.
        vel = float(json.loads(previo.read_text("utf-8"))["velocidad_xtts"])
        print(f"Velocidad del resto de la narración: speed={vel:.2f}")
    else:
        prueba = nar.decir(para_tts(primero, extra), 1.0)
        medido = ppm_de(prueba, SR_XTTS, primero)
        vel = float(min(1.3, max(0.8, ppm_obj / medido)))
        print(f"Calibración: XTTS habla a {medido:.0f} ppm con speed=1.0 → speed={vel:.2f}")

    silencio = lambda s: np.zeros(int(SR_XTTS * s), dtype=np.float32)  # noqa: E731
    for ie, e in enumerate(escenas):
        partes, segs = [], []
        for ip, p in enumerate(e.parrafos):
            # XTTS a veces alucina (repite, balbucea o se corta): se detecta por el ritmo y se reintenta.
            for intento in range(4):
                t1 = time.time()
                wav = comun.recortar_silencio(nar.decir(para_tts(p, extra), vel, ie * 100 + ip + intento * 7919), SR_XTTS, -45, 0.04)
                ppm = ppm_de(wav, SR_XTTS, p)
                ok = 0.72 * ppm_obj <= ppm <= 1.35 * ppm_obj
                print(f"  {e.num}.{ip + 1}: {len(wav) / SR_XTTS:5.1f} s de audio en {time.time() - t1:5.1f} s · {ppm:.0f} ppm"
                      + ("" if ok else f"  ✗ fuera de ritmo, reintento {intento + 1}"))
                if ok:
                    break
            if partes:
                partes.append(silencio(pausa_frase))
            ini = sum(len(x) for x in partes) / SR_XTTS
            partes.append(wav)
            segs.append([round(ini, 3), round(ini + len(wav) / SR_XTTS, 3), p])
        escena = np.concatenate(partes) if partes else silencio(0.1)
        comun.guardar_audio(crudo / f"{e.num}.wav", escena, SR_XTTS)
        (crudo / f"{e.num}.json").write_text(json.dumps({"slug": e.slug, "segmentos": segs}, ensure_ascii=False), "utf-8")

    # Montaje: SIEMPRE con todas las escenas del guion que ya tengan audio (las rehechas y las de antes).
    _pre, todas = comun.leer_guion(ruta_guion.read_text("utf-8"))
    total, piezas, subt, tiempos, cursor, n_sub, faltan = [], [], [], [], 0.0, 0, []
    for e in todas:
        f = crudo / f"{e.num}.wav"
        if not f.exists():
            faltan.append(e.num)
            continue
        escena, sr = comun.leer_audio(f)
        escena = comun.remuestrear(escena, sr, SR_XTTS) if sr != SR_XTTS else escena
        if total:
            total.append(silencio(pausa_escena))
            cursor += pausa_escena
        for ini, fin, texto in json.loads((crudo / f"{e.num}.json").read_text("utf-8"))["segmentos"]:
            n_sub += 1
            subt.append((n_sub, cursor + ini, cursor + fin, texto))
        dur_e = len(escena) / SR_XTTS
        tiempos.append({"escena": e.num, "titulo": e.titulo, "inicio_s": round(cursor, 2), "fin_s": round(cursor + dur_e, 2),
                        "duracion_s": round(dur_e, 2), "planeado_s": e.duracion, "palabras": e.palabras,
                        "archivo": f"escenas/{e.slug}.wav"})
        piezas.append((e, escena))
        total.append(escena)
        cursor += dur_e
    if faltan:
        comun.aviso(f"Faltan escenas sin audio: {', '.join(faltan)} (narra todo una vez sin --escenas).")

    mezcla = normalizar(np.concatenate(total), SR_XTTS)
    ganancia = float(np.max(np.abs(mezcla))) / max(float(np.max(np.abs(np.concatenate(total)))), 1e-9)
    comun.guardar_audio(a.salida / "narracion.wav", comun.remuestrear(mezcla, SR_XTTS, a.frecuencia), a.frecuencia)
    for f in (a.salida / "escenas").glob("*.wav"):
        f.unlink()
    for e, escena in piezas:
        comun.guardar_audio(a.salida / "escenas" / f"{e.slug}.wav", comun.remuestrear(escena * ganancia, SR_XTTS, a.frecuencia), a.frecuencia)
    with open(a.salida / "narracion.srt", "w", encoding="utf-8") as f:
        for n, ini, fin, texto in subt:
            f.write(f"{n}\n{srt_tiempo(ini)} --> {srt_tiempo(fin)}\n{texto}\n\n")
    (a.salida / "tiempos.json").write_text(json.dumps({
        "guion": str(ruta_guion), "velocidad_xtts": round(vel, 3), "ppm_objetivo": ppm_obj, "duracion_s": round(cursor, 2),
        "frecuencia": a.frecuencia, "referencias": [r["archivo"] for r in refs], "escenas": tiempos,
    }, ensure_ascii=False, indent=1), "utf-8")

    print(f"\n✓ {a.salida / 'narracion.wav'}: {comun.fmt_tiempo(cursor)} (síntesis en {time.time() - t0:.0f} s)")
    for t in tiempos:
        plan = t["planeado_s"]
        marca = "" if not plan else ("  ⚠ se pasa" if t["duracion_s"] > plan * 1.1 else "  ✓")
        print(f"  {t['escena']} {t['titulo'][:32]:32} {t['duracion_s']:5.1f} s" + (f" / {plan:.0f} s" if plan else "") + marca)
    if cursor > 170:
        comun.aviso("La narración dura más de 2:50. Recorta el guion o usa --ppm más alto.")


if __name__ == "__main__":
    main()
