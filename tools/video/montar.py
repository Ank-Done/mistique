#!/usr/bin/env python3
"""Monta el video final: clips de `salida/` + narración de `../voz/salida/` + subtítulos quemados.

    python montar.py                 # → salida/mistique-demo.mp4 (1080p30, ≤ 3:00)
    python montar.py --sin-subtitulos
    python montar.py --escena05 05-pago-sin-telefono.mp4   # cuando ya tengas la toma real del celular

Cada clip se ajusta al hueco de su escena en la narración (`tiempos.json`): si sobra video se
acelera (como máximo ×2.4), si falta se ralentiza un poco (hasta ×0.85) y luego se congela el
último cuadro. La escena 06 son dos flujos (escuela y restaurante), cada uno pegado a su párrafo.
Todo el procesamiento corre en Docker (`mistique-video-ffmpeg:2`); sólo usa la biblioteca estándar.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
from pathlib import Path

AQUI = Path(__file__).resolve().parent
VOZ = AQUI.parent / "voz" / "salida"
CLIPS = {
    "01": "01-gancho.mp4", "02": "02-problema.mp4", "03": "03-crear.mp4", "04": "04-hospital.mp4",
    "05": "05b-pago-celular.mp4", "06": "06-escuela-restaurante.mp4", "07": "07-domicilio.mp4",
    "08": "08-conectores.mp4", "09": "09-impacto.mp4", "10": "10-cierre.mp4",
}
# Segundos extra de video (sin voz) para escenas con mucha acción en pantalla. Total ≤ 3:00.
EXTRA = {"03": 5.0, "06": 5.0, "08": 2.0}
# La escena 06 tiene dos flujos en un clip: (inicio, fin) en el clip para cada párrafo.
TRAMOS_06 = [(0.0, 18.0), (20.0, None)]
COLA = 1.2  # aire al final del video


def duracion(ruta: Path) -> float:
    r = docker(["-v", f"{AQUI}:/w"], "ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", f"/w/{ruta.relative_to(AQUI).as_posix()}"], capturar=True)
    return float(r.strip())


def negros(ruta: Path) -> list[tuple[float, float]]:
    """Tramos negros (cambios de página durante la grabación) que se recortan del montaje."""
    r = subprocess.run(["docker", "run", "--rm", "-v", f"{AQUI}:/w", "mistique-video-ffmpeg:2", "-hide_banner",
                        "-i", f"/w/salida/{ruta.name}", "-vf", "blackdetect=d=0.15:pix_th=0.06:pic_th=0.97", "-an", "-f", "null", "-"],
                       capture_output=True, text=True, env=dict(os.environ, MSYS_NO_PATHCONV="1"))
    import re
    return [(float(a), float(b)) for a, b in re.findall(r"black_start:([0-9.]+) black_end:([0-9.]+)", r.stderr)]


def docker(montajes: list[str], programa: str, args: list[str], capturar: bool = False) -> str:
    cmd = ["docker", "run", "--rm", *montajes, "--entrypoint", programa, "mistique-video-ffmpeg:2", *args]
    env = dict(os.environ, MSYS_NO_PATHCONV="1")
    if capturar:
        return subprocess.run(cmd, check=True, capture_output=True, text=True, env=env).stdout
    subprocess.run(cmd, check=True, env=env)
    return ""


def ajustar(entrada: str, ini: float, fin: float | None, largo_clip: float, objetivo: float, etiqueta: str,
            sin: list[tuple[float, float]] = ()) -> tuple[str, str]:
    """Filtro que recorta [ini, fin] de una entrada (sin los tramos negros) y lo deja de `objetivo` segundos exactos."""
    fin = largo_clip if fin is None else min(fin, largo_clip)
    quitar = [(max(a, ini), min(b, fin)) for a, b in sin if b > ini and a < fin]
    largo = fin - ini - sum(b - a for a, b in quitar)
    factor = largo / objetivo
    if factor > 2.4:
        print(f"  ⚠ {etiqueta}: harían falta ×{factor:.2f}; se acelera ×2.4 y se recorta el final")
        factor = 2.4
    velocidad = max(factor, 0.85)
    resto = max(0.0, objetivo - largo / velocidad)
    corte = "".join(f"-between(t,{a:.3f},{b:.3f})" for a, b in quitar)
    sel = f"select='between(t,{ini:.3f},{fin:.3f}){corte}',setpts=N/30/TB," if quitar else f"trim={ini:.3f}:{fin:.3f},setpts=PTS-STARTPTS,"
    f = (f"[{entrada}]fps=30,{sel}setpts=PTS/{velocidad:.4f},fps=30,"
         f"tpad=stop_mode=clone:stop_duration={resto + 0.1:.3f},trim=duration={objetivo:.3f},setpts=PTS-STARTPTS[{etiqueta}]")
    print(f"  {etiqueta}: {largo:5.1f} s de clip → {objetivo:5.1f} s (×{velocidad:.2f}{f', +{resto:.1f} s congelado' if resto > 0.05 else ''})")
    return f, etiqueta


def tiempo_ass(s: float) -> str:
    h, r = divmod(max(s, 0.0), 3600)
    m, r = divmod(r, 60)
    return f"{int(h)}:{int(m):02d}:{r:05.2f}"


def partir(texto: str, max_car: int = 58) -> list[str]:
    """Parte un párrafo en renglones/frases cortas para subtítulos de 2 líneas como máximo."""
    palabras, lineas, actual = texto.split(), [], ""
    for p in palabras:
        if len(actual) + len(p) + 1 > max_car and actual:
            lineas.append(actual)
            actual = p
        else:
            actual = f"{actual} {p}".strip()
    if actual:
        lineas.append(actual)
    return lineas


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--salida", default="mistique-demo.mp4")
    ap.add_argument("--escena05", default=None, help="otro clip para la escena 05 (p. ej. con la toma real)")
    ap.add_argument("--sin-subtitulos", action="store_true")
    a = ap.parse_args()
    if a.escena05:
        CLIPS["05"] = a.escena05

    tiempos = json.loads((VOZ / "tiempos.json").read_text("utf-8"))
    esc = tiempos["escenas"]
    trabajo = AQUI / "salida" / "montaje"
    trabajo.mkdir(parents=True, exist_ok=True)

    # 1) Huecos de cada escena en la línea de tiempo final.
    plan, t = [], 0.0
    for i, e in enumerate(esc):
        hueco = (esc[i + 1]["inicio_s"] - e["inicio_s"]) if i + 1 < len(esc) else e["duracion_s"] + COLA
        hueco += EXTRA.get(e["escena"], 0.0)
        crudo = json.loads((VOZ / "escenas" / "crudo" / f"{e['escena']}.json").read_text("utf-8"))["segmentos"]
        plan.append({"num": e["escena"], "inicio": t, "hueco": hueco, "audio": VOZ / e["archivo"], "segmentos": crudo})
        t += hueco
    total = t
    print(f"Duración final: {int(total // 60)}:{total % 60:04.1f}")
    if total > 180:
        raise SystemExit("Se pasa de 3:00: baja EXTRA o recorta el guion.")

    # 2) Filtros de video y audio, y desfase del 2º párrafo de la 06 (empieza con el restaurante).
    entradas, filtros, vids, auds, subs = [], [], [], [], []
    for i, p in enumerate(plan):
        clip = AQUI / "salida" / CLIPS[p["num"]]
        largo = duracion(clip)
        tramos_negros = negros(clip)
        entradas += ["-i", f"/w/salida/{clip.name}"]
        vi = len(entradas) // 2 - 1
        entradas += ["-i", f"/voz/{p['audio'].relative_to(VOZ).as_posix()}"]
        ai = len(entradas) // 2 - 1
        if p["num"] == "06":
            # El párrafo de restaurante arranca donde arranca su flujo en pantalla.
            ini2 = p["segmentos"][1][0]
            hueco_a = round(ini2 + (p["hueco"] - p["segmentos"][1][1]) * 0.45, 3)
            hueco_b = round(p["hueco"] - hueco_a, 3)
            fa, la = ajustar(f"{vi}:v", *TRAMOS_06[0], largo, hueco_a, f"v{i}a", tramos_negros)
            fb, lb = ajustar(f"{vi}:v", *TRAMOS_06[1], largo, hueco_b, f"v{i}b", tramos_negros)
            filtros += [f"[{vi}:v]split=2[s{i}a][s{i}b]", fa.replace(f"[{vi}:v]", f"[s{i}a]"), fb.replace(f"[{vi}:v]", f"[s{i}b]"),
                        f"[{la}][{lb}]concat=n=2:v=1:a=0[v{i}]"]
            corrimiento = hueco_a - ini2
            a1 = p["segmentos"][0][1]
            filtros.append(f"[{ai}:a]asplit=2[x{i}a][x{i}b];[x{i}a]atrim=0:{a1 + 0.3:.3f},asetpts=PTS-STARTPTS,apad=whole_dur={hueco_a:.3f}[y{i}a];"
                           f"[x{i}b]atrim={ini2 - 0.05:.3f},asetpts=PTS-STARTPTS,apad=whole_dur={hueco_b:.3f}[y{i}b];"
                           f"[y{i}a][y{i}b]concat=n=2:v=0:a=1[a{i}]")
            p["segmentos"] = [p["segmentos"][0], [ini2 + corrimiento + 0.05, p["segmentos"][1][1] + corrimiento + 0.05, p["segmentos"][1][2]]]
        else:
            f, _ = ajustar(f"{vi}:v", 0.0, None, largo, p["hueco"], f"v{i}", tramos_negros)
            filtros.append(f)
            filtros.append(f"[{ai}:a]aresample=48000,apad=whole_dur={p['hueco']:.3f},atrim=0:{p['hueco']:.3f}[a{i}]")
        vids.append(f"[v{i}]")
        auds.append(f"[a{i}]")
        for ini, fin, texto in p["segmentos"]:
            lineas = partir(texto)
            # Un subtítulo por cada 2 renglones, repartiendo el tiempo del párrafo por caracteres.
            bloques = ["\\N".join(lineas[k:k + 2]) for k in range(0, len(lineas), 2)]
            pesos = [len(b) for b in bloques]
            cur = p["inicio"] + ini
            for b, w in zip(bloques, pesos):
                d = (fin - ini) * w / sum(pesos)
                subs.append((cur, cur + d, b))
                cur += d

    n = len(plan)
    filtros.append(f"{''.join(vids)}concat=n={n}:v=1:a=0,format=yuv420p[vcat]")
    filtros.append(f"{''.join(auds)}concat=n={n}:v=0:a=1,loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000[aout]")

    ultimo = "[vcat]"
    if not a.sin_subtitulos:
        ass = trabajo / "subtitulos.ass"
        cab = """[Script Info]
ScriptType: v4.00+
PlayResX: 1920
PlayResY: 1080
WrapStyle: 2

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Voz,DejaVu Sans,40,&H00FFFFFF,&H00FFFFFF,&H00180A04,&HB0180A04,0,0,0,0,100,100,0,0,4,14,0,2,160,160,54,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""
        with open(ass, "w", encoding="utf-8") as f:
            f.write(cab)
            for ini, fin, texto in subs:
                f.write(f"Dialogue: 0,{tiempo_ass(ini)},{tiempo_ass(fin)},Voz,,0,0,0,,{texto}\n")
        filtros.append("[vcat]subtitles=/w/salida/montaje/subtitulos.ass[vout]")
        ultimo = "[vout]"
        # También un .srt aparte, por si la plataforma prefiere subtítulos activables.
        with open(AQUI / "salida" / "mistique-demo.srt", "w", encoding="utf-8") as f:
            for k, (ini, fin, texto) in enumerate(subs, 1):
                hh = lambda s: f"{int(s // 3600):02d}:{int(s % 3600 // 60):02d}:{s % 60:06.3f}".replace(".", ",")  # noqa: E731
                f.write(f"{k}\n{hh(ini)} --> {hh(fin)}\n{texto.replace(chr(92) + 'N', chr(10))}\n\n")

    (trabajo / "filtro.txt").write_text(";\n".join(filtros), "utf-8")
    args = ["-hide_banner", "-loglevel", "warning", "-stats", "-y", *entradas,
            "-/filter_complex", "/w/salida/montaje/filtro.txt",
            "-map", ultimo, "-map", "[aout]",
            "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-r", "30", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", f"/w/salida/{a.salida}"]
    docker(["-v", f"{AQUI}:/w", "-v", f"{VOZ}:/voz:ro"], "ffmpeg", args)
    print(f"✓ salida/{a.salida}  ({int(total // 60)}:{total % 60:04.1f})")


if __name__ == "__main__":
    main()
