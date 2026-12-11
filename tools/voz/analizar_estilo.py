#!/usr/bin/env python3
"""Analiza cómo habla el dueño a partir de sus grabaciones del estudio de voz.

Transcribe con faster-whisper (CPU, int8, español, marcas de tiempo por palabra) y calcula:
palabras por minuto, pausas, muletillas, largo de oraciones, frases favoritas, arranques y
cierres típicos, y señales de entonación (F0 por autocorrelación, sin dependencias extra).

Salidas (en --salida):
  transcripciones.json  texto y palabras con tiempos de cada toma
  estilo.json           métricas + recomendaciones para el guion y la síntesis
  estilo.md             resumen legible

Uso:  python analizar_estilo.py --voz ../../data/voz --salida salida --modelo small
"""

from __future__ import annotations

import argparse
import json
import os
import re
import statistics as st
import time
from collections import Counter, defaultdict
from pathlib import Path

import numpy as np

import comun

SR = 16_000

# El prompt inicial "enseña" a Whisper a no limpiar las muletillas ni las vacilaciones.
PROMPT = ("Este... o sea, eh, pues, bueno, la neta, ¿no? Mmm, este, tipo que... ¿sabes? Órale, güey. "
          "Mistique cobra con CoDi y pey: QR, notificación al celular y webhook firmado.")

# (palabras, etiqueta, categoría, posición exigida, apta para narración)
#   posición: "inicio" (al arrancar una frase), "final" (al cerrar), "pausa" (seguida de pausa o coma), None (cualquiera)
MULETILLAS: list[tuple[tuple[str, ...], str, str, str | None, bool]] = [
    (("o", "sea", "que"), "o sea que", "conector", None, True),
    (("o", "sea"), "o sea", "conector", None, True),
    (("osea",), "o sea", "conector", None, True),
    (("la", "neta"), "la neta", "jerga", None, True),
    (("la", "verdad"), "la verdad", "conector", "inicio", True),
    (("de", "hecho"), "de hecho", "conector", None, True),
    (("como", "que"), "como que", "conector", None, True),
    (("en", "plan"), "en plan", "conector", None, False),
    (("ya", "sabes"), "ya sabes", "cierre", None, True),
    (("a", "ver"), "a ver", "apertura", "inicio", True),
    (("no", "manches"), "no manches", "jerga", None, False),
    (("que", "padre"), "qué padre", "jerga", None, True),
    (("esta", "canon"), "está cañón", "jerga", None, True),
    (("esta", "cañon"), "está cañón", "jerga", None, True),
    (("al", "chile"), "al chile", "jerga", None, False),
    (("que", "onda"), "qué onda", "jerga", None, True),
    (("este",), "este", "relleno", "pausa", True),
    (("eh",), "eh / mmm", "vacilación", None, False),
    (("ehh",), "eh / mmm", "vacilación", None, False),
    (("em",), "eh / mmm", "vacilación", None, False),
    (("emm",), "eh / mmm", "vacilación", None, False),
    (("mm",), "eh / mmm", "vacilación", None, False),
    (("mmm",), "eh / mmm", "vacilación", None, False),
    (("hmm",), "eh / mmm", "vacilación", None, False),
    (("pues",), "pues", "apertura", None, True),
    (("bueno",), "bueno", "apertura", "inicio", True),
    (("entonces",), "entonces", "conector", "inicio", True),
    (("mira",), "mira", "apertura", "inicio", True),
    (("fijate",), "fíjate", "apertura", "inicio", True),
    (("oye",), "oye", "apertura", "inicio", True),
    (("igual",), "igual", "conector", "inicio", True),
    (("tipo",), "tipo", "conector", "pausa", False),
    (("digamos",), "digamos", "conector", None, True),
    (("basicamente",), "básicamente", "conector", None, True),
    (("literal",), "literal", "conector", None, False),
    (("neta",), "neta", "jerga", None, True),
    (("guey",), "güey", "jerga", None, False),
    (("wey",), "güey", "jerga", None, False),
    (("orale",), "órale", "jerga", None, True),
    (("andale",), "ándale", "jerga", None, True),
    (("sale",), "sale", "cierre", "final", True),
    (("no",), "¿no?", "cierre", "pregunta", True),
    (("verdad",), "¿verdad?", "cierre", "pregunta", True),
    (("sabes",), "¿sabes?", "cierre", "pregunta", True),
    (("va",), "¿va?", "cierre", "pregunta", True),
]

STOP = set("""a al algo ante antes aqui asi aun bien cada como con contra cual cuando de del desde donde dos e el
ella ellas ellos en entre era eres es esa esas ese eso esos esta estaba estan estar este esto estos fue ha hace
hay he la las le les lo los mas me mi mis muy nada ni no nos o otra otro para pero por porque que se ser si sin
sobre son su sus tambien te tengo tiene todo todos tu un una uno unos y ya yo voy va vas iba lo le les mi""".split())

PAUSA_MIN = 0.15      # s: hueco entre palabras que cuenta como pausa
PAUSA_FRASE = 0.35    # s: pausa que separa "unidades de respiración"


# ------------------------------------------------------------------------------------------
# Transcripción
# ------------------------------------------------------------------------------------------

def transcribir(muestras: list[dict], modelo: str, hilos: int) -> list[dict]:
    from faster_whisper import WhisperModel, decode_audio

    print(f"Cargando Whisper «{modelo}» (CPU, int8)… la primera vez se descarga.")
    w = WhisperModel(modelo, device="cpu", compute_type="int8", cpu_threads=hilos)
    salida = []
    t0 = time.time()
    for i, m in enumerate(muestras, 1):
        audio = decode_audio(str(m["ruta"]), sampling_rate=SR)
        segs, _info = w.transcribe(
            audio, language="es", task="transcribe", beam_size=5, word_timestamps=True,
            initial_prompt=PROMPT, condition_on_previous_text=False,
            vad_filter=True, vad_parameters={"min_silence_duration_ms": 600},
        )
        segmentos = []
        for s in segs:
            pal = [{"w": x.word.strip(), "ini": round(x.start, 3), "fin": round(x.end, 3), "p": round(x.probability, 3)}
                   for x in (s.words or []) if x.word.strip()]
            segmentos.append({"ini": round(s.start, 3), "fin": round(s.end, 3), "texto": s.text.strip(), "palabras": pal})
        texto = " ".join(s["texto"] for s in segmentos).strip()
        print(f"  [{i}/{len(muestras)}] {m['frase_id']} ({len(audio) / SR:.1f} s): {texto[:90]}{'…' if len(texto) > 90 else ''}")
        salida.append({
            "frase_id": m["frase_id"], "tipo": m.get("tipo", "otro"), "archivo": Path(m["ruta"]).name,
            "texto_esperado": m.get("texto", ""), "duracion_s": round(len(audio) / SR, 3),
            "transcripcion": texto, "segmentos": segmentos,
        })
    print(f"Transcripción lista en {time.time() - t0:.0f} s.")
    return salida


# ------------------------------------------------------------------------------------------
# Tokens con tiempo
# ------------------------------------------------------------------------------------------

def tokens_de(t: dict) -> list[dict]:
    """Palabras con tiempo, texto normalizado y la puntuación que las sigue."""
    out = []
    for s in t["segmentos"]:
        for p in s["palabras"]:
            crudo = p["w"]
            partes = comun.norm(crudo).split()
            if not partes:
                continue
            m = re.search(r"[?!.,;:…]+[\"')»]*$", crudo)
            punt = m.group(0) if m else ""
            for j, parte in enumerate(partes):
                out.append({"n": parte, "crudo": crudo, "ini": p["ini"], "fin": p["fin"],
                            "punt": punt if j == len(partes) - 1 else "",
                            "abre": j == 0 and crudo[:1] in "¿¡"})
    for i, tk in enumerate(out):
        tk["pausa_antes"] = tk["ini"] - out[i - 1]["fin"] if i else 1.0
        tk["pausa_despues"] = out[i + 1]["ini"] - tk["fin"] if i + 1 < len(out) else 1.0
    return out


def _cat_de(etiqueta: str) -> str:
    return next((m[2] for m in MULETILLAS if m[1] == etiqueta), "")


def es_inicio(toks, i) -> bool:
    return i == 0 or toks[i]["pausa_antes"] >= 0.3 or bool(toks[i - 1]["punt"]) or toks[i]["abre"]


def es_final(toks, i) -> bool:
    return i == len(toks) - 1 or toks[i]["pausa_despues"] >= 0.3 or bool(toks[i]["punt"])


def buscar_muletillas(toks: list[dict]) -> list[tuple[int, int, str]]:
    """Devuelve (inicio, largo, etiqueta) sin traslapes, prefiriendo las más largas."""
    hallados = []
    usados = set()
    for frase, etiqueta, _cat, pos, _n in sorted(MULETILLAS, key=lambda m: -len(m[0])):
        k = len(frase)
        for i in range(len(toks) - k + 1):
            if any(j in usados for j in range(i, i + k)):
                continue
            if tuple(t["n"] for t in toks[i:i + k]) != frase:
                continue
            fin = i + k - 1
            if pos == "inicio" and not es_inicio(toks, i):
                continue
            if pos == "final" and not es_final(toks, fin):
                continue
            if pos == "pausa" and not (toks[fin]["pausa_despues"] >= 0.25 or toks[fin]["punt"] in (",", "...", "…")
                                       or (fin + 1 < len(toks) and toks[fin + 1]["n"] in {"eh", "em", "mmm", "este"})):
                continue
            if pos == "pregunta" and not ("?" in toks[fin]["punt"] or (toks[i]["abre"] and es_final(toks, fin))):
                continue
            if etiqueta == "tipo" and fin + 1 < len(toks) and toks[fin + 1]["n"] == "de":
                continue
            hallados.append((i, k, etiqueta))
            usados.update(range(i, i + k))
    return sorted(hallados)


# ------------------------------------------------------------------------------------------
# Entonación (F0 por autocorrelación)
# ------------------------------------------------------------------------------------------

def contorno_f0(x: np.ndarray, sr: int = SR, hop: float = 0.01, ventana: float = 0.04,
                fmin: float = 70.0, fmax: float = 400.0) -> tuple[np.ndarray, np.ndarray]:
    """F0 por cuadro (0 = sordo) y nivel en dB. Autocorrelación normalizada vía FFT, por bloques."""
    w = int(sr * ventana)
    h = int(sr * hop)
    if len(x) < w:
        return np.zeros(0), np.zeros(0)
    n = 1 + (len(x) - w) // h
    idx = np.arange(w)[None, :] + h * np.arange(n)[:, None]
    lag_min, lag_max = int(sr / fmax), min(w - 1, int(sr / fmin))
    hann = np.hanning(w).astype(np.float32)
    f0 = np.zeros(n, dtype=np.float32)
    db = np.zeros(n, dtype=np.float32)
    for a in range(0, n, 2048):
        fr = x[idx[a:a + 2048]].astype(np.float32)
        fr = fr - fr.mean(axis=1, keepdims=True)
        rms = np.sqrt((fr ** 2).mean(axis=1))
        db[a:a + len(fr)] = 20 * np.log10(np.maximum(rms, 1e-6))
        spec = np.fft.rfft(fr * hann, n=2 * w, axis=1)
        ac = np.fft.irfft(np.abs(spec) ** 2, axis=1)[:, :w]
        ac = ac / np.maximum(ac[:, :1], 1e-9)
        zona = ac[:, lag_min:lag_max]
        lag = zona.argmax(axis=1) + lag_min
        pico = zona.max(axis=1)
        sonoro = pico > 0.45
        f0[a:a + len(fr)] = np.where(sonoro, sr / lag, 0.0)
    umbral = np.percentile(db, 95) - 35
    f0[db < umbral] = 0
    # Mediana móvil de 5 cuadros para quitar saltos de octava sueltos.
    if n >= 5:
        pad = np.pad(f0, 2, mode="edge")
        f0 = np.median(np.lib.stride_tricks.sliding_window_view(pad, 5), axis=1).astype(np.float32)
    return f0, db


def semitonos(f: np.ndarray, ref: float) -> np.ndarray:
    return 12 * np.log2(np.maximum(f, 1e-3) / ref)


# ------------------------------------------------------------------------------------------
# Análisis
# ------------------------------------------------------------------------------------------

def pct(v, q):
    return float(np.percentile(v, q)) if len(v) else None


def r(x, n=2):
    return None if x is None else round(float(x), n)


def analizar(trans: list[dict], audios: dict[str, np.ndarray]) -> dict:
    por_tipo = defaultdict(lambda: {"palabras": 0, "tiempo_habla": 0.0, "tiempo_articulacion": 0.0, "muestras": 0})
    pausas_todas, pausas_sint, pausas_tit = [], [], []
    cont_mul = Counter()
    pos_mul = defaultdict(Counter)
    ejemplos = defaultdict(list)
    tras_muletilla = []
    oraciones, unidades = [], []
    ngramas = Counter()
    palabras_fav = Counter()
    aperturas, cierres = Counter(), Counter()
    f0_glob, finales = [], []
    tot_pal_esp, tot_min_esp = 0, 0.0
    por_muestra = []

    for t in trans:
        toks = tokens_de(t)
        tipo = t["tipo"]
        if not toks:
            continue
        habla = max(0.01, toks[-1]["fin"] - toks[0]["ini"])
        art = sum(tk["fin"] - tk["ini"] for tk in toks) + sum(min(tk["pausa_despues"], 0.25) for tk in toks[:-1])
        pt = por_tipo[tipo]
        pt["palabras"] += len(toks)
        pt["tiempo_habla"] += habla
        pt["tiempo_articulacion"] += art
        pt["muestras"] += 1
        libre = tipo in ("espontanea", "emocion") or not t.get("texto_esperado")

        # Pausas.
        for i, tk in enumerate(toks[:-1]):
            g = tk["pausa_despues"]
            if g >= PAUSA_MIN:
                pausas_todas.append(g)
                (pausas_sint if tk["punt"] else pausas_tit).append(g)

        # Muletillas (sólo cuentan en habla libre: en lectura serían del texto, no tuyas).
        mul = buscar_muletillas(toks) if libre else []
        for i, k, et in mul:
            cont_mul[et] += 1
            fin = i + k - 1
            etiqueta_final = "?" in toks[fin]["punt"] or _cat_de(et) == "cierre"
            if etiqueta_final and es_final(toks, fin):
                pos = "final"  # «¿no?», «¿verdad?»: aunque abran con «¿», cierran la idea
            else:
                pos = "inicio" if es_inicio(toks, i) else "final" if es_final(toks, fin) else "medio"
            pos_mul[et][pos] += 1
            if len(ejemplos[et]) < 3:
                a, b = max(0, i - 5), min(len(toks), i + k + 5)
                ejemplos[et].append(" ".join(x["crudo"] for x in toks[a:b]))
            tras_muletilla.append(toks[i + k - 1]["pausa_despues"])
        if libre:
            tot_pal_esp += len(toks)
            tot_min_esp += habla / 60

        # Oraciones (por puntuación) y unidades entre pausas.
        n_or = 0
        for i, tk in enumerate(toks):
            n_or += 1
            if any(c in tk["punt"] for c in ".?!…") or i == len(toks) - 1:
                if libre:
                    oraciones.append(n_or)
                n_or = 0
        n_un = 0
        for i, tk in enumerate(toks):
            n_un += 1
            if tk["pausa_despues"] >= PAUSA_FRASE or i == len(toks) - 1:
                if libre:
                    unidades.append(n_un)
                n_un = 0

        # Frases favoritas, arranques y cierres (habla libre, sin palabras de la consigna).
        if libre:
            consigna = set(comun.norm(t.get("texto_esperado", "")).split())
            ns = [tk["n"] for tk in toks]
            for w in ns:
                if w not in STOP and w not in consigna and len(w) > 2:
                    palabras_fav[w] += 1
            for n in (2, 3, 4):
                for i in range(len(ns) - n + 1):
                    g = ns[i:i + n]
                    if all(w in STOP for w in g) or all(w in consigna for w in g):
                        continue
                    if any(toks[i + j]["pausa_despues"] >= PAUSA_FRASE for j in range(n - 1)):
                        continue
                    ngramas[" ".join(g)] += 1
            for i in range(len(toks)):
                if es_inicio(toks, i) and i + 1 < len(toks):
                    aperturas[" ".join(ns[i:i + 2])] += 1
                if any(c in toks[i]["punt"] for c in ".?!…") or i == len(toks) - 1:
                    cierres[" ".join(ns[max(0, i - 1):i + 1])] += 1

        # Entonación.
        x = audios.get(t["archivo"])
        info_f0 = {}
        if x is not None and len(x) > SR // 2:
            f0, _db = contorno_f0(x)
            v = f0[f0 > 0]
            if len(v) > 20:
                f0_glob.append(v)
                ref = float(np.median(v))
                info_f0 = {"f0_mediana_hz": r(ref, 1), "rango_st": r(pct(semitonos(v, ref), 90) - pct(semitonos(v, ref), 10), 1)}
                # Contorno al cerrar cada oración: pendiente (st/s) de los últimos 0.5 s con voz.
                for i, tk in enumerate(toks):
                    if not (any(c in tk["punt"] for c in ".?!…") or i == len(toks) - 1):
                        continue
                    a, b = int(max(0, tk["fin"] - 0.5) * 100), int(tk["fin"] * 100)
                    seg = f0[a:b]
                    sel = seg > 0
                    if sel.sum() < 8:
                        continue
                    y = semitonos(seg[sel], ref)
                    tt = np.arange(len(seg))[sel] / 100
                    pend = float(np.polyfit(tt, y, 1)[0])
                    finales.append({"pend": pend, "pregunta": "?" in tk["punt"]})
        por_muestra.append({
            "frase_id": t["frase_id"], "tipo": tipo, "palabras": len(toks), "habla_s": r(habla),
            "ppm": r(len(toks) / habla * 60, 1), "muletillas": len(mul), **info_f0,
        })

    # --- Agregados ---
    ritmo = {}
    for tipo, d in por_tipo.items():
        ritmo[tipo] = {
            "muestras": d["muestras"], "palabras": d["palabras"],
            "ppm": r(d["palabras"] / max(d["tiempo_habla"], 0.01) * 60, 1),
            "ppm_articulacion": r(d["palabras"] / max(d["tiempo_articulacion"], 0.01) * 60, 1),
        }
    lectura = [ritmo[k]["ppm"] for k in ("guion", "fonetica", "emocion") if k in ritmo]
    libre_ppm = ritmo.get("espontanea", {}).get("ppm")

    def hist(v):
        cortes = [(0.15, 0.3), (0.3, 0.6), (0.6, 1.0), (1.0, 2.0), (2.0, 99)]
        return {f"{a}-{b if b < 99 else '+'}s": sum(1 for x in v if a <= x < b) for a, b in cortes}

    tiempo_total_min = sum(d["tiempo_habla"] for d in por_tipo.values()) / 60
    pausas = {
        "por_minuto": r(len(pausas_todas) / max(tiempo_total_min, 0.01), 1),
        "mediana_s": r(st.median(pausas_todas)) if pausas_todas else None,
        "p75_s": r(pct(pausas_todas, 75)), "p90_s": r(pct(pausas_todas, 90)),
        "mediana_tras_puntuacion_s": r(st.median(pausas_sint)) if pausas_sint else None,
        "mediana_a_media_frase_s": r(st.median(pausas_tit)) if pausas_tit else None,
        "proporcion_a_media_frase": r(len(pausas_tit) / max(len(pausas_todas), 1)),
        "mediana_tras_muletilla_s": r(st.median(tras_muletilla)) if tras_muletilla else None,
        "histograma": hist(pausas_todas),
    }

    info_mul = {}
    for frase, et, cat, _pos, narrable in MULETILLAS:
        if et in info_mul or cont_mul[et] == 0:
            continue
        c = cont_mul[et]
        info_mul[et] = {
            "conteo": c, "por_100_palabras": r(c / max(tot_pal_esp, 1) * 100), "por_minuto": r(c / max(tot_min_esp, 0.01)),
            "categoria": cat, "apta_narracion": narrable, "posiciones": dict(pos_mul[et]), "ejemplos": ejemplos[et],
        }
    info_mul = dict(sorted(info_mul.items(), key=lambda kv: -kv[1]["conteo"]))

    # N-gramas: quita los contenidos en otro más largo con la misma cuenta.
    top = [(g, c) for g, c in ngramas.most_common(400) if c >= 2]
    favoritas = []
    for g, c in sorted(top, key=lambda gc: (-gc[1], -len(gc[0]))):
        if any(g in f and c <= fc for f, fc in favoritas):
            continue
        favoritas.append((g, c))
        if len(favoritas) >= 25:
            break

    ent = {}
    if f0_glob:
        v = np.concatenate(f0_glob)
        ref = float(np.median(v))
        stv = semitonos(v, ref)
        ent = {
            "f0_mediana_hz": r(ref, 1), "f0_p10_hz": r(pct(v, 10), 1), "f0_p90_hz": r(pct(v, 90), 1),
            "rango_st_p10_p90": r(pct(stv, 90) - pct(stv, 10), 1), "variabilidad_st": r(float(np.std(stv)), 2),
        }
        afirm = [f["pend"] for f in finales if not f["pregunta"]]
        preg = [f["pend"] for f in finales if f["pregunta"]]
        if afirm:
            ent["finales_afirmacion"] = {"n": len(afirm), "bajan": r(sum(p < -3 for p in afirm) / len(afirm)),
                                         "suben": r(sum(p > 3 for p in afirm) / len(afirm)), "pendiente_mediana_st_s": r(st.median(afirm), 1)}
        if preg:
            ent["finales_pregunta"] = {"n": len(preg), "suben": r(sum(p > 3 for p in preg) / len(preg)),
                                       "pendiente_mediana_st_s": r(st.median(preg), 1)}

    emociones = {m["frase_id"]: m for m in por_muestra if m["tipo"] == "emocion"}

    # --- Recomendaciones para guion y síntesis ---
    if "guion" in ritmo:
        ppm_narr = ritmo["guion"]["ppm"]
        origen = "tu lectura de las líneas del guion"
    elif lectura:
        ppm_narr = st.median(lectura)
        origen = "tus lecturas"
    elif libre_ppm:
        ppm_narr = libre_ppm * 0.92
        origen = "tu habla espontánea (−8 % para narrar)"
    else:
        ppm_narr, origen = 150.0, "valor por omisión"
    ppm_narr = float(min(190, max(115, ppm_narr)))
    narrables = [(k, v) for k, v in info_mul.items() if v["apta_narracion"] and v["categoria"] != "vacilación"]
    rec = {
        "ppm_narracion": r(ppm_narr, 1), "ppm_origen": origen,
        "pausa_entre_frases_s": r(min(0.9, max(0.3, pausas["mediana_tras_puntuacion_s"] or 0.45))),
        "pausa_entre_parrafos_s": r(min(1.2, max(0.45, (pausas["p75_s"] or 0.6) * 1.2))),
        "palabras_por_oracion": r(st.median(oraciones), 1) if oraciones else None,
        "palabras_por_unidad_respiracion": r(st.median(unidades), 1) if unidades else None,
        "muletillas_para_guion": [
            {"muletilla": k, "por_100_palabras": v["por_100_palabras"], "posicion_preferida": max(v["posiciones"], key=v["posiciones"].get)}
            for k, v in narrables[:6]
        ],
        "evitar_en_narracion": [k for k, v in info_mul.items() if not v["apta_narracion"]],
        "aperturas": [a for a, _ in aperturas.most_common(8)],
        "cierres": [c for c, _ in cierres.most_common(8)],
    }

    return {
        "version": 1,
        "minutos_analizados": r(tiempo_total_min, 2),
        "minutos_habla_libre": r(tot_min_esp, 2),
        "palabras_habla_libre": tot_pal_esp,
        "ritmo": ritmo,
        "pausas": pausas,
        "muletillas": info_mul,
        "muletillas_por_100_palabras": r(sum(cont_mul.values()) / max(tot_pal_esp, 1) * 100),
        "oraciones": {
            "n": len(oraciones), "mediana_palabras": r(st.median(oraciones), 1) if oraciones else None,
            "p90_palabras": r(pct(oraciones, 90), 1), "media_palabras": r(st.mean(oraciones), 1) if oraciones else None,
            "unidad_respiracion_mediana_palabras": r(st.median(unidades), 1) if unidades else None,
        },
        "frases_favoritas": [{"frase": g, "veces": c} for g, c in favoritas],
        "palabras_favoritas": [{"palabra": w, "veces": c} for w, c in palabras_fav.most_common(30) if c >= 2],
        "aperturas": [{"inicio": a, "veces": c} for a, c in aperturas.most_common(12)],
        "cierres": [{"final": a, "veces": c} for a, c in cierres.most_common(12)],
        "entonacion": ent,
        "emociones": emociones,
        "por_muestra": por_muestra,
        "recomendaciones": rec,
    }


# ------------------------------------------------------------------------------------------
# Reporte
# ------------------------------------------------------------------------------------------

NOMBRE_TIPO = {"fonetica": "Lectura fonética", "guion": "Líneas del guion", "espontanea": "Habla espontánea", "emocion": "Emociones"}


def reporte_md(e: dict) -> str:
    L = ["# Tu estilo al hablar", "",
         f"Analizados **{e['minutos_analizados']} min** de habla ({e['minutos_habla_libre']} min de habla libre, "
         f"{e['palabras_habla_libre']} palabras).", ""]
    if (e["minutos_habla_libre"] or 0) < 3:
        L += ["> ⚠ Hay menos de 3 min de habla libre: las muletillas y frases favoritas son poco confiables. "
              "Graba más espontáneas en /voz.", ""]
    L += ["## Ritmo", "", "| Tipo | Tomas | Palabras/min | Articulación (sin pausas largas) |", "|---|---:|---:|---:|"]
    for k, v in e["ritmo"].items():
        L.append(f"| {NOMBRE_TIPO.get(k, k)} | {v['muestras']} | {v['ppm']} | {v['ppm_articulacion']} |")
    p = e["pausas"]
    L += ["", "## Pausas", "",
          f"- {p['por_minuto']} pausas por minuto; mediana {p['mediana_s']} s (p75 {p['p75_s']} s, p90 {p['p90_s']} s).",
          f"- Tras puntuación: {p['mediana_tras_puntuacion_s']} s · a media frase: {p['mediana_a_media_frase_s']} s "
          f"({round((p['proporcion_a_media_frase'] or 0) * 100)} % de tus pausas son a media frase).",
          f"- Después de una muletilla sueles pausar {p['mediana_tras_muletilla_s']} s.",
          "- Histograma: " + ", ".join(f"{k}: {v}" for k, v in p["histograma"].items()), ""]
    L += ["## Muletillas", "", f"En total: **{e['muletillas_por_100_palabras']} por cada 100 palabras** de habla libre.", "",
          "| Muletilla | Veces | /100 palabras | /min | Dónde la usas | ¿Para narrar? | Ejemplo |", "|---|---:|---:|---:|---|---|---|"]
    for k, v in e["muletillas"].items():
        pos = ", ".join(f"{a} {b}" for a, b in sorted(v["posiciones"].items(), key=lambda x: -x[1]))
        ej = (v["ejemplos"][0] if v["ejemplos"] else "").replace("|", "/")
        L.append(f"| {k} | {v['conteo']} | {v['por_100_palabras']} | {v['por_minuto']} | {pos} | {'sí' if v['apta_narracion'] else 'no'} | …{ej}… |")
    o = e["oraciones"]
    L += ["", "## Oraciones", "",
          f"- Mediana de {o['mediana_palabras']} palabras por oración (p90: {o['p90_palabras']}).",
          f"- Entre pausas dices unas {o['unidad_respiracion_mediana_palabras']} palabras seguidas.", "",
          "## Frases y palabras favoritas", ""]
    L += [f"- «{f['frase']}» ×{f['veces']}" for f in e["frases_favoritas"][:15]] or ["- (pocas repeticiones todavía)"]
    if e["palabras_favoritas"]:
        L += ["", "Palabras: " + ", ".join(f"{w['palabra']} ({w['veces']})" for w in e["palabras_favoritas"][:20])]
    L += ["", "Arranques típicos: " + ", ".join(f"«{a['inicio']}»" for a in e["aperturas"][:8]),
          "", "Cierres típicos: " + ", ".join(f"«{c['final']}»" for c in e["cierres"][:8]), ""]
    en = e["entonacion"]
    if en:
        L += ["## Entonación (aproximada)", "",
              f"- Tono medio {en['f0_mediana_hz']} Hz (p10 {en['f0_p10_hz']} – p90 {en['f0_p90_hz']} Hz), "
              f"rango de {en['rango_st_p10_p90']} semitonos; variabilidad {en['variabilidad_st']} st."]
        if "finales_afirmacion" in en:
            fa = en["finales_afirmacion"]
            L.append(f"- Al cerrar una afirmación bajas el tono el {round(fa['bajan'] * 100)} % de las veces "
                     f"y lo subes el {round(fa['suben'] * 100)} %.")
        if "finales_pregunta" in en:
            L.append(f"- En preguntas subes al final el {round(en['finales_pregunta']['suben'] * 100)} % de las veces.")
        L.append("")
    if e["emociones"]:
        L += ["## Energía por emoción", "", "| Toma | Palabras/min | Tono medio (Hz) | Rango (st) |", "|---|---:|---:|---:|"]
        for k, v in e["emociones"].items():
            L.append(f"| {k} | {v['ppm']} | {v.get('f0_mediana_hz', '–')} | {v.get('rango_st', '–')} |")
        L.append("")
    rc = e["recomendaciones"]
    L += ["## Recomendaciones para el narrador", "",
          f"- Velocidad objetivo: **{rc['ppm_narracion']} palabras/min** (según {rc['ppm_origen']}).",
          f"- Pausa entre frases ≈ {rc['pausa_entre_frases_s']} s; entre párrafos ≈ {rc['pausa_entre_parrafos_s']} s.",
          f"- Oraciones de ~{rc['palabras_por_oracion']} palabras; bloques de ~{rc['palabras_por_unidad_respiracion']} palabras entre respiros.",
          "- Muletillas que sí suenan a ti en una narración: " + (", ".join(f"«{m['muletilla']}» ({m['posicion_preferida']})" for m in rc["muletillas_para_guion"]) or "—") + ".",
          "- Mejor no usarlas en el video: " + (", ".join(f"«{m}»" for m in rc["evitar_en_narracion"]) or "—") + ".",
          "", "_Generado por tools/voz/analizar_estilo.py. Las transcripciones completas están en transcripciones.json._", ""]
    return "\n".join(L)


# ------------------------------------------------------------------------------------------

def main() -> None:
    comun.consola_utf8()
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--voz", type=Path, default=Path("../../data/voz"), help="carpeta con los WAV y manifiesto.json")
    ap.add_argument("--salida", type=Path, default=Path("salida"))
    ap.add_argument("--modelo", default="small", help="tiny | base | small | medium (más grande = más preciso y más lento)")
    ap.add_argument("--hilos", type=int, default=os.cpu_count() or 4)
    ap.add_argument("--reusar", action="store_true", help="usa transcripciones.json existente (no vuelve a transcribir)")
    a = ap.parse_args()

    man = comun.cargar_manifiesto(a.voz)
    muestras = man["muestras"]
    a.salida.mkdir(parents=True, exist_ok=True)
    ruta_t = a.salida / "transcripciones.json"
    if a.reusar and ruta_t.exists():
        trans = json.loads(ruta_t.read_text("utf-8"))["muestras"]
        print(f"Reusando {len(trans)} transcripciones de {ruta_t}.")
    else:
        trans = transcribir(muestras, a.modelo, a.hilos)
        ruta_t.write_text(json.dumps({"modelo": a.modelo, "muestras": trans}, ensure_ascii=False, indent=1), "utf-8")

    from faster_whisper import decode_audio

    audios = {Path(m["ruta"]).name: decode_audio(str(m["ruta"]), sampling_rate=SR) for m in muestras}
    estilo = analizar(trans, audios)
    estilo["modelo_whisper"] = a.modelo
    (a.salida / "estilo.json").write_text(json.dumps(estilo, ensure_ascii=False, indent=1), "utf-8")
    (a.salida / "estilo.md").write_text(reporte_md(estilo), "utf-8")
    rc = estilo["recomendaciones"]
    print(f"\n✓ {a.salida / 'estilo.json'} · {a.salida / 'estilo.md'}")
    print(f"  Velocidad para narrar: {rc['ppm_narracion']} ppm · muletillas: "
          + ", ".join(m["muletilla"] for m in rc["muletillas_para_guion"]))


if __name__ == "__main__":
    main()
