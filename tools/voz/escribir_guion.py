#!/usr/bin/env python3
"""Reescribe el guion base del video para que suene como habla el dueño.

Toma `estilo.json` (de analizar_estilo.py) y `guion_base.md`, y escribe `guion.md` con el mismo
formato (escenas, tiempos y notas de pantalla intactos).

Dos modos:
  · LLM (por omisión): Ollama local (http://localhost:11434, modelo llama3.2:3b) reescribe cada
    escena con tu perfil: velocidad, muletillas, frases favoritas, largo de oración. Cada respuesta
    se valida (nombres protegidos, largo que quepa en el tiempo de la escena); si falla, esa escena
    cae al modo determinista.
  · --sin-llm: sólo sustituciones deterministas: inserta tus muletillas "narrables" en las
    posiciones donde tú las usas (inicio, a media frase, al cerrar) con la densidad medida, y
    ajusta el largo de las oraciones hacia el tuyo.

Sólo usa la biblioteca estándar: corre igual en el host que en Docker.

Uso:
  python escribir_guion.py --estilo salida/estilo.json --base guion_base.md --salida salida/guion.md
  python escribir_guion.py ... --sin-llm --intensidad 0.6
  python escribir_guion.py ... --ollama http://host.docker.internal:11434 --modelo qwen2.5:7b
"""

from __future__ import annotations

import argparse
import json
import random
import re
import sys
import urllib.error
import urllib.request
from datetime import datetime
from pathlib import Path

import comun

# Nombres y términos que el guion no puede perder ni deformar.
PROTEGIDOS = ["Mistique", "CoDi", "pey", "QR", "CLABE", "webhook", "Banco de México", "SPEI"]

# Muletillas que se pueden insertar y cómo se escriben. posición: inicio | medio | final
FORMAS = {
    "pues": ("Pues", "inicio"), "bueno": ("Bueno", "inicio"), "mira": ("Mira", "inicio"), "fíjate": ("Fíjate", "inicio"),
    "oye": ("Oye", "inicio"), "a ver": ("A ver", "inicio"), "la verdad": ("La verdad", "inicio"), "entonces": ("Entonces", "inicio"),
    "igual": ("Igual", "inicio"), "la neta": ("La neta", "inicio"), "neta": ("Neta", "inicio"), "de hecho": ("De hecho", "inicio"),
    "o sea": ("o sea", "medio"), "o sea que": ("o sea que", "medio"), "como que": ("como que", "medio"), "digamos": ("digamos", "medio"),
    "este": ("este", "medio"), "básicamente": ("básicamente", "medio"),
    "¿no?": ("¿no?", "final"), "¿verdad?": ("¿verdad?", "final"), "¿sabes?": ("¿sabes?", "final"), "¿va?": ("¿va?", "final"),
    "ya sabes": ("ya sabes", "final"), "sale": ("sale", "final"),
    "qué padre": ("¡Qué padre!", "inicio"), "está cañón": ("Está cañón:", "inicio"), "órale": ("¡Órale!", "inicio"), "ándale": ("Ándale:", "inicio"),
}
# Oraciones con frases de marca: no se les mete nada.
INTOCABLES = ("cambia de forma", "cobra con codi", "cobra con pey", "un negocio, muchas formas")
POR_OMISION = [  # si no hay estilo.json o no se detectaron muletillas
    {"muletilla": "o sea", "por_100_palabras": 0.8, "posicion_preferida": "medio"},
    {"muletilla": "¿no?", "por_100_palabras": 0.6, "posicion_preferida": "final"},
    {"muletilla": "pues", "por_100_palabras": 0.5, "posicion_preferida": "inicio"},
]
ORACION = re.compile(r"[^.?!…]+(?:[.?!…]+[\"'»)]*|$)")


def oraciones(parrafo: str) -> list[str]:
    return [o.strip() for o in ORACION.findall(parrafo) if o.strip()]


def minuscula_inicial(s: str) -> str:
    """Pasa a minúscula la primera letra salvo nombres propios, siglas o «Mistique»."""
    m = re.match(r"([¿¡]*)(\S+)(.*)", s, re.S)
    if not m:
        return s
    pre, w, resto = m.groups()
    limpio = re.sub(r"\W", "", w)
    sigla = len(limpio) > 1 and (limpio.isupper() or limpio[1:2].isupper())
    if any(limpio.startswith(p) for p in PROTEGIDOS) or sigla or limpio in {"México", "Banco"}:
        return s
    return pre + w[:1].lower() + w[1:] + resto


def insertar(oracion: str, forma: str, posicion: str) -> str | None:
    """Inserta la muletilla en la oración; None si no hay buen lugar."""
    if any(x in oracion.lower() for x in INTOCABLES):
        return None
    if posicion == "inicio":
        forma = forma[:1].upper() + forma[1:] if not forma.startswith(("¿", "¡")) else forma
        if oracion.lower().startswith(forma.lower().strip("¡!:")) or oracion.startswith(("¿", "¡")):
            return None
        sep = " " if forma.endswith((":", "!", " que")) else ", "
        cuerpo = oracion if forma.endswith("!") else minuscula_inicial(oracion)
        return f"{forma}{sep}{cuerpo}"
    if posicion == "final":
        if not oracion.endswith(".") or "?" in oracion or len(comun.palabras(oracion)) < 5:
            return None
        return f"{oracion[:-1]}, {forma}"
    # medio: después de la primera coma (o de los dos puntos) que no esté al final.
    m = re.search(r"[,:] (?=\S)", oracion)
    if not m or m.end() > len(oracion) - 12 or len(comun.palabras(oracion[:m.start()])) < 4:
        return None
    forma = forma.rstrip(":!").lstrip("¡")
    sep = " " if forma.endswith(" que") else ", "
    return f"{oracion[:m.start()]}, {forma[:1].lower() + forma[1:]}{sep}{minuscula_inicial(oracion[m.end():])}"


def ajustar_largo(parrafo: str, objetivo: float | None, rng: random.Random) -> str:
    """Une oraciones cortas o parte las largas para acercarse a tu largo típico."""
    if not objetivo:
        return parrafo
    ors = oraciones(parrafo)
    if not ors:
        return parrafo
    largos = [len(comun.palabras(o)) for o in ors]
    actual = sorted(largos)[len(largos) // 2]
    if objetivo > actual * 1.5:
        out = [ors[0]]
        for o in ors[1:]:
            prev = out[-1]
            if (prev.endswith(".") and not o.startswith(("¿", "¡")) and len(comun.palabras(prev)) + len(comun.palabras(o)) <= objetivo * 1.2
                    and rng.random() < 0.6):
                out[-1] = f"{prev[:-1]}, {minuscula_inicial(o)}"
            else:
                out.append(o)
        return " ".join(out)
    if objetivo < actual * 0.67:
        out = []
        for o in ors:
            if len(comun.palabras(o)) > objetivo * 1.6:
                o = re.sub(r"[:;] (\w)", lambda m: ". " + m.group(1).upper(), o, count=1)
                o = re.sub(r", (y|pero) (\w)", lambda m: ". " + m.group(1).capitalize() + " " + m.group(2), o, count=1)
            out.append(o)
        return " ".join(out)
    return parrafo


def determinista(escenas: list[comun.Escena], estilo: dict, intensidad: float, intactas: set[str], semilla: int) -> list[str]:
    rng = random.Random(semilla)
    rec = estilo.get("recomendaciones", {})
    lista = [m for m in rec.get("muletillas_para_guion", []) if m["muletilla"] in FORMAS] or POR_OMISION
    objetivo_oracion = rec.get("palabras_por_oracion")
    if objetivo_oracion:
        objetivo_oracion = min(22, max(8, objetivo_oracion))  # narración: ni telegrama ni choro
    total = sum(e.palabras for e in escenas if e.num not in intactas)
    densidad = sum(m["por_100_palabras"] for m in lista)
    meta = min(total / 25, total * densidad / 100 * intensidad)  # tope: 1 cada 25 palabras
    cupo = {m["muletilla"]: m["por_100_palabras"] / max(densidad, 1e-9) * meta for m in lista}
    log = []

    # Lugares candidatos: (escena, párrafo, oración).
    for e in escenas:
        if e.num in intactas:
            continue
        e.parrafos = [ajustar_largo(p, objetivo_oracion, rng) for p in e.parrafos]
    lugares = [(i, j, k) for i, e in enumerate(escenas) if e.num not in intactas
               for j, p in enumerate(e.parrafos) for k, _ in enumerate(oraciones(p))]
    rng.shuffle(lugares)
    usados = set()
    por_escena = set()  # (escena, muletilla): no repetir la misma muletilla en una escena
    for m in sorted(lista, key=lambda m: -m["por_100_palabras"]):
        nombre = m["muletilla"]
        forma, pos_def = FORMAS[nombre]
        pos = m.get("posicion_preferida") or pos_def
        # Las preguntas coletilla («¿no?») y exclamaciones van siempre donde les corresponde.
        if pos not in ("inicio", "medio", "final") or pos_def == "final" or forma.startswith(("¿", "¡")):
            pos = pos_def
        n = int(cupo[nombre] + rng.random())  # redondeo estocástico, reproducible con la semilla
        for (i, j, k) in lugares:
            if n <= 0:
                break
            if (i, j, k) in usados or (i, j, k - 1) in usados or (i, j, k + 1) in usados or (i, nombre) in por_escena:
                continue
            ors = oraciones(escenas[i].parrafos[j])
            if k >= len(ors):
                continue
            nueva = insertar(ors[k], forma, pos) or insertar(ors[k], forma, pos_def)
            if not nueva:
                continue
            ors[k] = nueva
            escenas[i].parrafos[j] = " ".join(ors)
            usados.add((i, j, k))
            por_escena.add((i, nombre))
            log.append(f"escena {escenas[i].num}: «{forma}» ({pos})")
            n -= 1
    return log


# ------------------------------------------------------------------------------------------
# LLM (Ollama)
# ------------------------------------------------------------------------------------------

SISTEMA = """Eres guionista de videos de producto en español de México. Reescribes la narración de un video
para que suene EXACTAMENTE como habla una persona concreta, según su perfil medido de sus grabaciones.
Reglas estrictas:
- Conserva todos los hechos, el orden y los nombres propios tal cual: {protegidos}.
- Escribe «pey» siempre en minúsculas y «CoDi» con esa capitalización.
- No inventes funciones, cifras ni promesas que no estén en el texto original.
- Usa como máximo {max_muletillas} muletillas en TODA la escena, en las posiciones donde esa persona las usa.
- Conserva literalmente estas frases si aparecen: «Mistique cambia de forma», «Cobra con CoDi, cobra con pey».
- Empieza cada oración con mayúscula.
- Es una narración en off para un jurado: natural y cercana, pero clara. Sin groserías.
- Máximo {max_palabras} palabras en total para esta escena (debe caber en {segundos} segundos).
- Devuelve SÓLO el texto narrado, en párrafos separados por una línea en blanco. Sin títulos, sin comillas, sin explicaciones."""


# Groserías y jerga que nunca entran a la narración (el video es para un jurado).
GROSERIAS = re.compile(
    r"\b(?:verga|vergas|pinche|pinches|chinga\w*|mierda|madre|madres|güey|guey|wey|cabr[oó]n\w*|pendej\w*|culero|puta|puto|"
    r"joder|inga|chale|carajo|broski)\b", re.IGNORECASE)


def perfil_texto(estilo: dict) -> str:
    rec = estilo.get("recomendaciones", {})
    mul = rec.get("muletillas_para_guion") or POR_OMISION
    fav = [f["frase"] for f in estilo.get("frases_favoritas", []) if not GROSERIAS.search(f["frase"])][:10]
    lineas = [
        f"- Habla a unas {rec.get('ppm_narracion', 150)} palabras por minuto.",
        f"- Oraciones de unas {rec.get('palabras_por_oracion') or 14} palabras; frases de ~{rec.get('palabras_por_unidad_respiracion') or 8} palabras entre respiros.",
        "- Muletillas (veces por cada 100 palabras · dónde): " + "; ".join(
            f"«{m['muletilla']}» {m['por_100_palabras']} · {m.get('posicion_preferida', '')}" for m in mul),
    ]
    if rec.get("evitar_en_narracion"):
        lineas.append("- NO uses: " + ", ".join(f"«{x}»" for x in rec["evitar_en_narracion"]))
    if fav:
        lineas.append("- Expresiones suyas (úsalas sólo si encajan): " + ", ".join(f"«{f}»" for f in fav))
    if rec.get("aperturas"):
        lineas.append("- Suele arrancar frases con: " + ", ".join(f"«{a}»" for a in rec["aperturas"][:5]))
    return "\n".join(lineas)


def ollama(url: str, modelo: str, sistema: str, usuario: str, semilla: int, timeout: int = 300) -> str:
    cuerpo = json.dumps({
        "model": modelo, "stream": False,
        "options": {"temperature": 0.6, "num_ctx": 4096, "seed": semilla},
        "messages": [{"role": "system", "content": sistema}, {"role": "user", "content": usuario}],
    }).encode()
    req = urllib.request.Request(url.rstrip("/") + "/api/chat", data=cuerpo, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read())["message"]["content"]


ALTERNATIVAS = ["qwen2.5:7b", "llama3.1:8b", "qwen2.5:14b", "gemma2:9b", "qwen2.5:3b", "llama3.2:3b"]


def elegir_modelo(url: str, pedido: str) -> str:
    """Usa el modelo pedido si está instalado; si no, uno instalado de la lista (sin descargar nada)."""
    try:
        with urllib.request.urlopen(url.rstrip("/") + "/api/tags", timeout=10) as r:
            nombres = [m["name"] for m in json.loads(r.read()).get("models", [])]
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as ex:
        raise SystemExit(f"No pude hablar con Ollama en {url} ({ex}). ¿Está corriendo? O usa --sin-llm.") from ex
    if pedido in nombres or f"{pedido}:latest" in nombres:
        return pedido
    for alt in ALTERNATIVAS:
        if alt in nombres:
            comun.aviso(f"«{pedido}» no está instalado en Ollama; uso «{alt}». (Para el otro: ollama pull {pedido})")
            return alt
    raise SystemExit(f"«{pedido}» no está en Ollama. Corre `ollama pull {pedido}` o usa --sin-llm.")


def limpiar_respuesta(t: str) -> list[str]:
    t = re.sub(r"```.*?```", lambda m: m.group(0).strip("`"), t, flags=re.S)
    lineas = [x for x in t.strip().splitlines()]
    if lineas and lineas[0].rstrip().endswith(":") and len(lineas[0]) < 90:
        lineas = lineas[1:]  # "Aquí está la versión reescrita:"
    t = "\n".join(lineas)
    pars = [comun.limpiar_markdown(p.strip().strip('"“”«»')) for p in re.split(r"\n\s*\n", t)]
    return [p for p in pars if p and not p.startswith("#")]


def contar_muletillas(texto: str) -> int:
    n = len(re.findall(r"¿\s*(?:no|verdad|sabes|va)\s*\?", texto, re.I))  # coletillas
    t = " " + comun.norm(texto) + " "
    claves = sorted({comun.norm(k) for k in FORMAS if not k.startswith("¿")}, key=len, reverse=True)
    for k in claves:
        patron = re.compile(rf"(?<=\s){re.escape(k)}(?=\s)")
        n += len(patron.findall(t))
        t = patron.sub(" _ ", t)
    return n


def capitalizar(p: str) -> str:
    """Mayúscula al inicio de cada oración (salvo «pey»)."""
    def may(m):
        pre, w = m.group(1), m.group(2)
        return pre + (w if w.startswith("pey") else w[:1].upper() + w[1:])
    return re.sub(r"((?:^|[.?!…]\s+)[¿¡«\"]*)(\w+)", may, p)


def validar(original: str, nuevo: list[str], max_palabras: int, max_mul: int) -> str | None:
    texto = " ".join(nuevo)
    if m := GROSERIAS.search(texto):
        return f"contiene una grosería («{m.group(0)}»)"
    for p in PROTEGIDOS:
        if p in original and p not in texto:
            return f"falta «{p}»"
    if re.search(r"\b(?:Pey|PEY|codi|Codi|CODI)\b", texto):
        return "escribe «pey» en minúsculas y «CoDi» así"
    for x in INTOCABLES:
        if x in original.lower() and x not in texto.lower():
            return f"se perdió la frase «{x}»"
    n_mul = contar_muletillas(texto) - contar_muletillas(original)
    if n_mul > max_mul:
        return f"demasiadas muletillas ({n_mul}; máximo {max_mul})"
    n = comun.contar_palabras(texto)
    if n > max_palabras * 1.1:
        return f"demasiado largo ({n} > {max_palabras} palabras)"
    if n < comun.contar_palabras(original) * 0.55:
        return f"demasiado corto ({n} palabras)"
    return None


def con_llm(escenas, estilo, a, intactas) -> list[str]:
    a.modelo = elegir_modelo(a.ollama, a.modelo)
    ppm = estilo.get("recomendaciones", {}).get("ppm_narracion", 150)
    perfil = perfil_texto(estilo)
    mul = estilo.get("recomendaciones", {}).get("muletillas_para_guion") or POR_OMISION
    densidad = sum(m["por_100_palabras"] for m in mul)
    log = []
    respaldo = []
    for e in escenas:
        if e.num in intactas or not e.parrafos:
            continue
        seg = e.duracion or e.palabras / ppm * 60
        max_pal = max(int(seg * ppm / 60 * 0.95), int(e.palabras * 0.9))
        max_mul = max(1, min(e.palabras // 25 + 1, round(e.palabras * densidad / 100 * a.intensidad)))
        sistema = SISTEMA.format(protegidos=", ".join(PROTEGIDOS), max_palabras=max_pal, segundos=round(seg), max_muletillas=max_mul)
        notas = " ".join(comun.limpiar_markdown(n) for n in e.notas)
        usuario = (f"PERFIL DE LA PERSONA:\n{perfil}\n\nESCENA {e.num} · {e.titulo} ({round(seg)} s). "
                   f"Lo que se ve en pantalla: {notas or '—'}\n\nTEXTO ORIGINAL:\n{e.texto}\n\n"
                   "Reescríbelo con su forma de hablar.")
        error = None
        for intento in range(3):
            try:
                pars = limpiar_respuesta(ollama(a.ollama, a.modelo, sistema, usuario + (f"\n\nOJO: el intento anterior falló: {error}." if error else ""),
                                                a.semilla + intento))
            except (urllib.error.URLError, TimeoutError, KeyError, json.JSONDecodeError) as ex:
                raise SystemExit(f"No pude hablar con Ollama en {a.ollama} ({ex}). ¿Está corriendo? "
                                 f"Prueba `ollama pull {a.modelo}` o usa --sin-llm.") from ex
            pars = [capitalizar(p) for p in pars]
            error = validar(e.texto, pars, max_pal, max_mul)
            if not error:
                e.parrafos = pars
                log.append(f"escena {e.num}: reescrita por {a.modelo} ({comun.contar_palabras(e.texto)} palabras)")
                break
        else:
            log.append(f"escena {e.num}: el LLM falló ({error}); se usa el modo determinista")
            respaldo.append(e)
    if respaldo:
        log += determinista(respaldo, estilo, a.intensidad, set(), a.semilla)
    return log


# ------------------------------------------------------------------------------------------

def informe(escenas: list[comun.Escena], ppm: float, pausa: float) -> tuple[str, float]:
    filas = ["", "Escena                              Palabras  Estimado  Tiempo   ", "-" * 68]
    total = 0.0
    for e in escenas:
        est = e.palabras / ppm * 60 + pausa * max(0, len(e.parrafos) - 1)
        total += est
        slot = e.duracion
        marca = "" if not slot else ("  ⚠ no cabe" if est > slot * 1.1 else "  · sobra aire" if est < slot * 0.7 else "  ✓")
        filas.append(f"{(e.num + ' ' + e.titulo)[:36]:36} {e.palabras:8d}  {est:6.1f} s  {f'{slot:.0f} s' if slot else '—':>6}{marca}")
    filas.append(f"{'TOTAL':36} {sum(e.palabras for e in escenas):8d}  {total:6.1f} s  (a {ppm:.0f} palabras/min)")
    return "\n".join(filas), total


def main() -> None:
    comun.consola_utf8()
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--estilo", type=Path, default=Path("salida/estilo.json"))
    ap.add_argument("--base", type=Path, default=Path(__file__).with_name("guion_base.md"))
    ap.add_argument("--salida", type=Path, default=Path("salida/guion.md"))
    ap.add_argument("--sin-llm", action="store_true", help="sólo sustituciones deterministas (sin Ollama)")
    ap.add_argument("--ollama", default="http://localhost:11434", help="URL de Ollama")
    ap.add_argument("--modelo", default="llama3.2:3b", help="modelo de Ollama")
    ap.add_argument("--intensidad", type=float, default=0.5,
                    help="0–1: qué tanto de tu densidad de muletillas se lleva al guion (1 = igual que al platicar)")
    ap.add_argument("--intactas", default="09", help="escenas que no se tocan, separadas por coma (por omisión el cierre)")
    ap.add_argument("--semilla", type=int, default=7)
    a = ap.parse_args()

    if a.estilo.exists():
        estilo = json.loads(a.estilo.read_text("utf-8"))
    else:
        comun.aviso(f"No existe {a.estilo}: se usa un perfil genérico. Corre antes analizar_estilo.py.")
        estilo = {}
    preambulo, escenas = comun.leer_guion(a.base.read_text("utf-8"))
    if not escenas:
        raise SystemExit(f"{a.base} no tiene escenas (`## 01 · Título [0:00–0:10]`).")
    intactas = {x.strip().zfill(2) for x in a.intactas.split(",") if x.strip()}
    rec = estilo.get("recomendaciones", {})
    ppm = rec.get("ppm_narracion") or 150
    pausa = rec.get("pausa_entre_parrafos_s") or 0.6

    antes, t_antes = informe(escenas, ppm, pausa)
    if a.sin_llm:
        log = determinista(escenas, estilo, a.intensidad, intactas, a.semilla)
        modo = f"determinista (intensidad {a.intensidad})"
    else:
        log = con_llm(escenas, estilo, a, intactas)
        modo = f"LLM {a.modelo} vía {a.ollama}"
    despues, t_despues = informe(escenas, ppm, pausa)

    cab = (f"<!--\nGenerado por escribir_guion.py el {datetime.now():%Y-%m-%d %H:%M} desde {a.base.name}.\n"
           f"Modo: {modo}. Ritmo objetivo: {ppm} palabras/min. Duración estimada: {t_despues:.0f} s.\n"
           "Edítalo a mano con confianza: clonar_voz.py lee este mismo formato.\n-->")
    titulo = next((x for x in preambulo.splitlines() if x.startswith("# ")), "# Guion · Video demo de Mistique")
    a.salida.parent.mkdir(parents=True, exist_ok=True)
    a.salida.write_text(comun.escribir_guion(f"{titulo.replace('Guion base', 'Guion')}\n\n{cab}", escenas), "utf-8")

    print("Antes:" + antes)
    print("\nDespués:" + despues)
    print("\nCambios:\n  " + ("\n  ".join(log) if log else "(ninguno)"))
    print(f"\n✓ {a.salida}  ·  {t_antes:.0f} s → {t_despues:.0f} s")
    if t_despues > 165 * 1.08:
        comun.aviso("El guion se pasa de 2:45. Recorta a mano, baja --intensidad o sube la velocidad en clonar_voz.py.")


if __name__ == "__main__":
    sys.exit(main())
