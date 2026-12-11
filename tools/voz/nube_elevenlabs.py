#!/usr/bin/env python3
"""Ruta opcional en la nube: clonación instantánea de voz con ElevenLabs.

Úsala si no quieres gastar disco/CPU en XTTS o si necesitas un uso comercial (según el plan
de ElevenLabs que tengas). Tu voz SALE de tu máquina: sube las referencias que eligió
`clonar_voz.py --solo-referencias` a tu cuenta de ElevenLabs.

- La llave se lee SÓLO de la variable de entorno ELEVENLABS_API_KEY (nunca se escribe en disco).
- La clonación instantánea requiere un plan de pago de ElevenLabs.
- Hay que confirmar con --acepto-subir-mi-voz.

Salidas: salida/elevenlabs/NN-<titulo>.mp3 (una por escena), narracion.mp3 (todas unidas),
         salida/elevenlabs/voz.json (voice_id, para no volver a clonar).

Uso:
  ELEVENLABS_API_KEY=... python nube_elevenlabs.py --acepto-subir-mi-voz
  ELEVENLABS_API_KEY=... python nube_elevenlabs.py --voice-id <id> --velocidad 1.05
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

import comun

API = "https://api.elevenlabs.io/v1"


def main() -> None:
    comun.consola_utf8()
    import requests

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--salida", type=Path, default=Path("salida"))
    ap.add_argument("--guion", type=Path, default=None)
    ap.add_argument("--voice-id", default=None, help="reusar una voz ya clonada")
    ap.add_argument("--nombre", default="Narrador Mistique")
    ap.add_argument("--modelo", default="eleven_multilingual_v2")
    ap.add_argument("--velocidad", type=float, default=1.0, help="0.7–1.2")
    ap.add_argument("--estabilidad", type=float, default=0.45)
    ap.add_argument("--similitud", type=float, default=0.85)
    ap.add_argument("--estilo", type=float, default=0.25)
    ap.add_argument("--acepto-subir-mi-voz", action="store_true")
    a = ap.parse_args()

    llave = os.environ.get("ELEVENLABS_API_KEY", "").strip()
    if not llave:
        raise SystemExit("Falta ELEVENLABS_API_KEY en el entorno (no la escribas en archivos del repo).")
    h = {"xi-api-key": llave}
    dest = a.salida / "elevenlabs"
    dest.mkdir(parents=True, exist_ok=True)
    ruta_voz = dest / "voz.json"
    voice_id = a.voice_id or (json.loads(ruta_voz.read_text("utf-8"))["voice_id"] if ruta_voz.exists() else None)

    if not voice_id:
        if not a.acepto_subir_mi_voz:
            raise SystemExit("Esto sube grabaciones de tu voz a ElevenLabs. Si estás de acuerdo, agrega --acepto-subir-mi-voz.")
        refs_json = a.salida / "referencias" / "referencias.json"
        if not refs_json.exists():
            raise SystemExit("Primero elige referencias: ./run.sh referencias (o clonar_voz.py --solo-referencias).")
        refs = json.loads(refs_json.read_text("utf-8"))["referencias"]
        archivos = [("files", (r["archivo"], open(a.salida / "referencias" / r["archivo"], "rb"), "audio/wav")) for r in refs]
        try:
            r = requests.post(f"{API}/voices/add", headers=h, timeout=300, files=archivos, data={
                "name": a.nombre, "description": "Voz del dueño para el video demo de Mistique (español de México).",
                "remove_background_noise": "false"})
        finally:
            for _, (_, f, _) in archivos:
                f.close()
        if r.status_code >= 300:
            raise SystemExit(f"ElevenLabs rechazó la clonación ({r.status_code}): {r.text[:300]}")
        voice_id = r.json()["voice_id"]
        ruta_voz.write_text(json.dumps({"voice_id": voice_id, "nombre": a.nombre}, indent=1), "utf-8")
        print(f"✓ Voz clonada: {voice_id}")

    ruta_guion = a.guion or (a.salida / "guion.md" if (a.salida / "guion.md").exists() else Path(__file__).with_name("guion_base.md"))
    _pre, escenas = comun.leer_guion(ruta_guion.read_text("utf-8"))
    unidos = bytearray()
    textos = [e.texto for e in escenas]
    for i, e in enumerate(escenas):
        cuerpo = {
            "text": e.texto.replace("\n\n", " "),
            "model_id": a.modelo,
            "previous_text": textos[i - 1] if i else None,
            "next_text": textos[i + 1] if i + 1 < len(textos) else None,
            "voice_settings": {"stability": a.estabilidad, "similarity_boost": a.similitud, "style": a.estilo,
                               "use_speaker_boost": True, "speed": a.velocidad},
        }
        r = requests.post(f"{API}/text-to-speech/{voice_id}", params={"output_format": "mp3_44100_128"},
                          headers={**h, "Accept": "audio/mpeg"}, json={k: v for k, v in cuerpo.items() if v is not None}, timeout=300)
        if r.status_code >= 300:
            raise SystemExit(f"Error en la escena {e.num} ({r.status_code}): {r.text[:300]}")
        (dest / f"{e.slug}.mp3").write_bytes(r.content)
        unidos += r.content
        print(f"  {e.num} {e.titulo}: {len(r.content) // 1024} KB")
    (dest / "narracion.mp3").write_bytes(bytes(unidos))
    print(f"✓ {dest}  (para WAV: ffmpeg -i narracion.mp3 -ar 48000 -ac 1 narracion.wav)")


if __name__ == "__main__":
    sys.exit(main())
