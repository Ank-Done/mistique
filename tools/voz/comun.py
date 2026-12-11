"""Utilidades compartidas del narrador de Mistique.

- Manifiesto de grabaciones (`data/voz/manifiesto.json`, lo escribe la app en cada toma).
- Guion en Markdown (`## 01 · Título [0:00–0:12]`, comentarios `<!-- -->` y notas `>` no se narran).
- Audio (numpy/soundfile; se importan dentro de las funciones para que `escribir_guion.py`
  funcione sólo con la biblioteca estándar).
"""

from __future__ import annotations

import json
import re
import sys
import unicodedata
from dataclasses import dataclass, field
from pathlib import Path

TIPOS = ("fonetica", "guion", "espontanea", "emocion")
_TIPO_POR_PREFIJO = {"f": "fonetica", "g": "guion", "e": "espontanea", "m": "emocion"}
PALABRA = re.compile(r"[0-9A-Za-zÁÉÍÓÚÜÑáéíóúüñ]+(?:[-'][0-9A-Za-zÁÉÍÓÚÜÑáéíóúüñ]+)*")


def consola_utf8() -> None:
    """La consola de Windows no siempre es UTF-8: evita errores al imprimir acentos."""
    for f in (sys.stdout, sys.stderr):
        try:
            f.reconfigure(encoding="utf-8")
        except (AttributeError, ValueError):
            pass


def aviso(msg: str) -> None:
    print(f"⚠  {msg}", file=sys.stderr)


# ------------------------------------------------------------------------------------------
# Manifiesto
# ------------------------------------------------------------------------------------------

def cargar_manifiesto(voz_dir: Path) -> dict:
    """Lee el manifiesto y resuelve la ruta de cada WAV. Si no hay manifiesto, escanea los WAV."""
    voz_dir = Path(voz_dir)
    if not voz_dir.is_dir():
        raise SystemExit(f"No existe la carpeta de grabaciones: {voz_dir}")
    p = voz_dir / "manifiesto.json"
    if p.exists():
        m = json.loads(p.read_text("utf-8"))
    else:
        aviso(f"No hay {p.name}; se infieren frases por el nombre de archivo (descárgalo desde /voz para tener los textos).")
        m = {"muestras": []}
        for w in sorted(voz_dir.glob("*.wav")):
            fid = w.stem.split("-")[0]
            m["muestras"].append({"frase_id": fid, "tipo": _TIPO_POR_PREFIJO.get(fid[:1], "otro"), "texto": "",
                                  "archivo": w.name, "recortes": 0})
    muestras = []
    for x in m.get("muestras", []):
        nombre = Path(str(x.get("archivo", ""))).name  # nunca rutas: sólo el nombre
        ruta = voz_dir / nombre
        if not nombre.endswith(".wav") or not ruta.exists():
            aviso(f"Falta el archivo {nombre!r} de la frase {x.get('frase_id')}; se omite.")
            continue
        x["ruta"] = ruta
        muestras.append(x)
    if not muestras:
        raise SystemExit(f"No hay grabaciones en {voz_dir}. Graba primero en /voz.")
    m["muestras"] = muestras
    return m


# ------------------------------------------------------------------------------------------
# Texto
# ------------------------------------------------------------------------------------------

def palabras(texto: str) -> list[str]:
    return PALABRA.findall(texto)


def contar_palabras(texto: str) -> int:
    return len(palabras(texto))


def sin_acentos(s: str) -> str:
    return "".join(c for c in unicodedata.normalize("NFD", s) if unicodedata.category(c) != "Mn" or c == "̃")


def norm(s: str) -> str:
    """Minúsculas, sin signos; conserva la ñ."""
    s = s.lower().replace("ü", "u")
    s = unicodedata.normalize("NFC", s)
    s = "".join(c for c in unicodedata.normalize("NFD", s) if unicodedata.category(c) != "Mn" or c == "̃")
    s = unicodedata.normalize("NFC", s)
    return re.sub(r"[^0-9a-zñ' ]+", "", s).strip()


def a_tiempo(s: str) -> float:
    m, _, seg = s.strip().partition(":")
    return int(m) * 60 + float(seg or 0)


def fmt_tiempo(t: float) -> str:
    t = max(0.0, t)
    return f"{int(t // 60)}:{t % 60:04.1f}"


# ------------------------------------------------------------------------------------------
# Guion
# ------------------------------------------------------------------------------------------

ENCABEZADO_ESCENA = re.compile(r"^##\s+(\d+)\s*[·.\-]\s*(.+?)\s*(?:\[(\d+:\d{2})\s*[–\-]\s*(\d+:\d{2})\])?\s*$")
COMENTARIO = re.compile(r"<!--.*?-->", re.S)


@dataclass
class Escena:
    num: str
    titulo: str
    inicio: float | None = None
    fin: float | None = None
    notas: list[str] = field(default_factory=list)
    parrafos: list[str] = field(default_factory=list)

    @property
    def slug(self) -> str:
        t = re.sub(r"[^a-z0-9]+", "-", sin_acentos(self.titulo.lower())).strip("-")
        return f"{self.num}-{t[:40] or 'escena'}"

    @property
    def duracion(self) -> float | None:
        if self.inicio is None or self.fin is None:
            return None
        return self.fin - self.inicio

    @property
    def texto(self) -> str:
        return "\n\n".join(self.parrafos)

    @property
    def palabras(self) -> int:
        return contar_palabras(self.texto)


def leer_guion(texto: str) -> tuple[str, list[Escena]]:
    """Devuelve (preámbulo, escenas). Comentarios `<!-- -->` y líneas `>` son notas (no se narran)."""
    preambulo: list[str] = []
    escenas: list[Escena] = []
    actual: Escena | None = None
    bloque: list[str] = []
    en_comentario: list[str] | None = None

    def cerrar_parrafo():
        nonlocal bloque
        if actual is not None and bloque:
            p = limpiar_markdown(" ".join(x.strip() for x in bloque))
            if p:
                actual.parrafos.append(p)
        bloque = []

    for linea in texto.splitlines():
        if en_comentario is not None:
            en_comentario.append(linea)
            if "-->" in linea:
                (actual.notas if actual else preambulo).append("\n".join(en_comentario))
                en_comentario = None
            continue
        m = ENCABEZADO_ESCENA.match(linea)
        if m:
            cerrar_parrafo()
            actual = Escena(num=m.group(1).zfill(2), titulo=m.group(2).strip(),
                            inicio=a_tiempo(m.group(3)) if m.group(3) else None,
                            fin=a_tiempo(m.group(4)) if m.group(4) else None)
            escenas.append(actual)
            continue
        if actual is None:
            preambulo.append(linea)
            continue
        s = linea.strip()
        if s.startswith("<!--"):
            cerrar_parrafo()
            if "-->" in s:
                actual.notas.append(s)
            else:
                en_comentario = [linea]
        elif s.startswith(">"):
            cerrar_parrafo()
            actual.notas.append(s)
        elif not s:
            cerrar_parrafo()
        elif s.startswith("#"):
            cerrar_parrafo()
            actual.notas.append(s)
        else:
            bloque.append(s)
    cerrar_parrafo()
    return "\n".join(preambulo).strip(), escenas


def limpiar_markdown(s: str) -> str:
    s = COMENTARIO.sub("", s)
    s = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", s)
    s = re.sub(r"[*_`]+", "", s)
    return re.sub(r"\s+", " ", s).strip()


def escribir_guion(preambulo: str, escenas: list[Escena]) -> str:
    partes = [preambulo.strip(), ""] if preambulo.strip() else []
    for e in escenas:
        rango = f" [{_mmss(e.inicio)}–{_mmss(e.fin)}]" if e.inicio is not None and e.fin is not None else ""
        partes.append(f"## {e.num} · {e.titulo}{rango}")
        partes.extend(e.notas)
        partes.append("")
        for p in e.parrafos:
            partes.extend([p, ""])
    return "\n".join(partes).rstrip() + "\n"


def _mmss(t: float | None) -> str:
    t = t or 0
    return f"{int(t // 60)}:{int(round(t % 60)):02d}"


# ------------------------------------------------------------------------------------------
# Audio (numpy)
# ------------------------------------------------------------------------------------------

def leer_audio(ruta: Path):
    """WAV → (mono float32, frecuencia)."""
    import numpy as np
    import soundfile as sf

    x, sr = sf.read(str(ruta), dtype="float32", always_2d=True)
    return np.ascontiguousarray(x[:, 0]), int(sr)


def guardar_audio(ruta: Path, x, sr: int) -> None:
    import numpy as np
    import soundfile as sf

    Path(ruta).parent.mkdir(parents=True, exist_ok=True)
    sf.write(str(ruta), np.clip(x, -1.0, 1.0), sr, subtype="PCM_16")


def energia_db(x, sr: int, ventana: float = 0.03):
    """Nivel por cuadro (dBFS) con cuadros de `ventana` segundos, sin traslape."""
    import numpy as np

    n = max(1, int(sr * ventana))
    k = len(x) // n
    if k == 0:
        return np.array([-120.0])
    c = x[: k * n].reshape(k, n)
    rms = np.sqrt(np.mean(c.astype(np.float64) ** 2, axis=1))
    return 20 * np.log10(np.maximum(rms, 1e-6))


def recortar_silencio(x, sr: int, umbral_db: float = -45.0, margen: float = 0.05):
    """Quita silencio al inicio y al final (deja `margen` segundos)."""
    db = energia_db(x, sr, 0.01)
    voz = (db > umbral_db).nonzero()[0]
    if len(voz) == 0:
        return x[:0]
    n = int(sr * 0.01)
    ini = max(0, voz[0] * n - int(margen * sr))
    fin = min(len(x), (voz[-1] + 1) * n + int(margen * sr))
    return x[ini:fin]


def remuestrear(x, de: int, a: int):
    import numpy as np

    if de == a:
        return x
    try:
        from math import gcd

        from scipy.signal import resample_poly

        g = gcd(de, a)
        return resample_poly(x, a // g, de // g).astype(np.float32)
    except ImportError:
        t = np.arange(int(len(x) * a / de)) * (de / a)
        return np.interp(t, np.arange(len(x)), x).astype(np.float32)
