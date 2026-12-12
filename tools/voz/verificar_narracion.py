#!/usr/bin/env python3
"""Verifica la narración sintetizada: la transcribe con Whisper y la compara, escena por escena,
contra el guion. Así se detectan frases que XTTS se comió, repitió o balbuceó sin tener que oír
los 3 minutos cada vez.

    ./run.sh verificar            # usa Whisper «small» (ya descargado por el análisis)

Salida: tabla por escena con el % de palabras que coinciden y las diferencias; escribe
/salida/verificacion.json. Una escena bajo 85 % merece oírse y, si suena mal, rehacerse con
`./run.sh clonar --acepto-cpml --escenas NN --semilla 99`.
"""
from __future__ import annotations

import argparse
import difflib
import json
import re
import unicodedata
from pathlib import Path

import comun


# Whisper escribe cifras («2 y 4%», «a las 10») y deletrea a su modo las marcas que se leen
# respeladas (mis-TIK, KO-di, KLA-be): son la misma palabra dicha, no un error de la voz.
NUMEROS = {"2": "dos", "4": "cuatro", "10": "diez"}
HOMOFONOS = {
    r"\b(?:mystique|mystic|mistic|mistik|mistyk|mistiq|mistique)\b": "mistique",
    r"\b(?:cody|kodi|kody|codie)\b": "codi",
    r"\bpay\b": "pey",
    r"\bclave\b": "clabe",
    r"\b(?:banjico|bansjico|banxico)\b": "banxico",
}


def normal(t: str) -> list[str]:
    t = unicodedata.normalize("NFKD", t.lower())
    t = "".join(c for c in t if not unicodedata.combining(c))
    t = t.replace("cu erre", "qr").replace("pei", "pey").replace("uebjuk", "webhook")
    t = t.replace("%", " por ciento")
    t = re.sub(r"\b\d+\b", lambda m: NUMEROS.get(m.group(0), m.group(0)), t)
    for patron, rep in HOMOFONOS.items():
        t = re.sub(patron, rep, t)
    return re.findall(r"[a-z0-9ñ]+", t)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--salida", type=Path, default=Path("/salida"))
    ap.add_argument("--modelo", default="small")
    ap.add_argument("--umbral", type=float, default=0.85)
    ap.add_argument("--vocabulario", default="",
                    help='pista para Whisper con las marcas, p. ej. "Mistique, CoDi, pey, CLABE, Banxico, SAT, webhook, QR."')
    a = ap.parse_args()

    from faster_whisper import WhisperModel

    tiempos = json.loads((a.salida / "tiempos.json").read_text("utf-8"))
    _pre, escenas = comun.leer_guion(Path(tiempos["guion"].replace("/salida", str(a.salida))).read_text("utf-8"))
    por_num = {e.num: e for e in escenas}
    w = WhisperModel(a.modelo, device="cpu", compute_type="int8")
    informe, malas = [], []
    for t in tiempos["escenas"]:
        e = por_num[t["escena"]]
        segs, _ = w.transcribe(str(a.salida / t["archivo"]), language="es", beam_size=5, vad_filter=True,
                               initial_prompt=a.vocabulario or None)
        oido = " ".join(s.text.strip() for s in segs)
        esperado = " ".join(e.parrafos)
        x, y = normal(esperado), normal(oido)
        sm = difflib.SequenceMatcher(a=x, b=y, autojunk=False)
        parecido = sm.ratio()
        dif = [f"{op}: «{' '.join(x[i1:i2])}» → «{' '.join(y[j1:j2])}»"
               for op, i1, i2, j1, j2 in sm.get_opcodes() if op != "equal"]
        ok = parecido >= a.umbral
        if not ok:
            malas.append(t["escena"])
        informe.append({"escena": t["escena"], "titulo": t["titulo"], "parecido": round(parecido, 3), "oido": oido, "diferencias": dif})
        print(f"{'✓' if ok else '✗'} {t['escena']} {t['titulo'][:30]:30} {parecido * 100:5.1f} %")
        for d in dif[:6]:
            print(f"      {d}")
    (a.salida / "verificacion.json").write_text(json.dumps(informe, ensure_ascii=False, indent=1), "utf-8")
    print(f"\n{'Todo bien.' if not malas else 'Revisa estas escenas: ' + ', '.join(malas)}  → {a.salida / 'verificacion.json'}")


if __name__ == "__main__":
    main()
