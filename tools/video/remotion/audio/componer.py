#!/usr/bin/env python3
"""Música original + efectos de sonido + mezcla final del video de Mistique.

    python audio/componer.py                # lee public/linea.json y public/voz/narracion.wav
    python audio/componer.py --solo-musica  # sin narración (para escuchar la pista)

Todo es síntesis propia con numpy/scipy (sin muestras ni música de terceros), así que la pista es
100 % original y se puede usar en el producto. Escribe:

    public/audio/mezcla.wav   narración + música (con ducking) + SFX, -15 LUFS, pico real ≤ -1.2 dBTP
    public/audio/musica.wav   la música sola (sin ducking), para revisarla
    public/audio/mezcla.json  mediciones (LUFS integrados, pico real)

La estructura sigue a linea.json: intro oscura (01-02) → pulso (03-04) → tensión que crece en el
pago CoDi (05) → «drop» exacto en el cambio de forma (06) → groove (07-09) → resolución en mayor (10).
Tempo 104 BPM; la rejilla se alinea para que el drop caiga en el primer tiempo de un compás.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np
from scipy import signal
from scipy.io import wavfile

SR = 48000
AQUI = Path(__file__).resolve().parent.parent
PUB = AQUI / "public"
rng = np.random.default_rng(20261215)


# ───────────────────────── utilidades ─────────────────────────
def db(x: float) -> float:
    return 10 ** (x / 20)


def mtof(m: float) -> float:
    return 440.0 * 2 ** ((m - 69) / 12)


def env_adsr(n: int, a: float, d: float, s: float, r: float, sus_len: float | None = None) -> np.ndarray:
    """Envolvente ADSR de n muestras (a, d, r en segundos; s nivel). La parte sostenida llena hasta n-r."""
    A, D, R = int(a * SR), int(d * SR), int(r * SR)
    S = max(0, n - A - D - R)
    e = np.concatenate([
        np.linspace(0, 1, max(A, 1), endpoint=False),
        np.linspace(1, s, max(D, 1), endpoint=False),
        np.full(S, s),
        np.linspace(s, 0, max(R, 1)),
    ])
    return e[:n] if len(e) >= n else np.pad(e, (0, n - len(e)))


def saw(freq: float, n: int, phase0: float = 0.0) -> np.ndarray:
    """Diente de sierra con polyBLEP (poco aliasing)."""
    dt = freq / SR
    ph = (phase0 + dt * np.arange(n)) % 1.0
    y = 2 * ph - 1
    # polyBLEP
    m1 = ph < dt
    t1 = ph[m1] / dt
    y[m1] -= t1 + t1 - t1 * t1 - 1
    m2 = ph > 1 - dt
    t2 = (ph[m2] - 1) / dt
    y[m2] -= t2 * t2 + t2 + t2 + 1
    return y


def sine(freq, n, phase0=0.0):
    return np.sin(2 * np.pi * (phase0 + np.cumsum(np.broadcast_to(freq, (n,)) / SR)))


def lp(x: np.ndarray, fc: float, order: int = 2) -> np.ndarray:
    fc = min(max(fc, 20), SR * 0.45)
    sos = signal.butter(order, fc, "low", fs=SR, output="sos")
    return signal.sosfilt(sos, x, axis=0)


def hp(x: np.ndarray, fc: float, order: int = 2) -> np.ndarray:
    sos = signal.butter(order, min(fc, SR * 0.45), "high", fs=SR, output="sos")
    return signal.sosfilt(sos, x, axis=0)


def bp(x, f1, f2, order=2):
    sos = signal.butter(order, [f1, min(f2, SR * 0.45)], "band", fs=SR, output="sos")
    return signal.sosfilt(sos, x, axis=0)


def lp_barrido(x: np.ndarray, f_ini: float, f_fin: float, bloque: int = 256) -> np.ndarray:
    """Pasa-bajos con corte variable (exponencial) por bloques, conservando estado."""
    out = np.zeros_like(x)
    nb = int(np.ceil(len(x) / bloque))
    zi = None
    for i in range(nb):
        f = f_ini * (f_fin / f_ini) ** (i / max(1, nb - 1))
        b, a = signal.butter(2, min(max(f, 30), SR * 0.45), "low", fs=SR)
        seg = x[i * bloque:(i + 1) * bloque]
        if zi is None:
            zi = signal.lfilter_zi(b, a) * 0
        y, zi = signal.lfilter(b, a, seg, zi=zi)
        out[i * bloque:i * bloque + len(seg)] = y
    return out


def estereo(x: np.ndarray, pan: float = 0.0) -> np.ndarray:
    """Mono → estéreo con paneo de potencia constante (pan -1..1)."""
    ang = (pan + 1) * np.pi / 4
    return np.stack([x * np.cos(ang), x * np.sin(ang)], axis=1) * np.sqrt(2)


def pegar(bus: np.ndarray, x: np.ndarray, t: float, g: float = 1.0) -> None:
    i = int(round(t * SR))
    if x.ndim == 1:
        x = estereo(x)
    if i < 0:
        x = x[-i:]
        i = 0
    j = min(len(bus), i + len(x))
    if j > i:
        bus[i:j] += x[: j - i] * g


def ruido(n):
    return rng.standard_normal(n)


# ───────────────────────── instrumentos ─────────────────────────
def kick(g=1.0):
    n = int(0.45 * SR)
    t = np.arange(n) / SR
    f = 45 + 110 * np.exp(-t * 28)
    y = np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t * 6.5)
    y += 0.25 * hp(ruido(n), 2000) * np.exp(-t * 180)
    return np.tanh(y * 1.6) * g


def clap(g=1.0):
    n = int(0.35 * SR)
    t = np.arange(n) / SR
    e = np.zeros(n)
    for k, d in enumerate([0, 0.011, 0.022]):
        i = int(d * SR)
        e[i:] += np.exp(-(t[: n - i]) * (120 if k < 2 else 18))
    y = bp(ruido(n), 900, 5000) * e
    return y * g * 0.6


def hat(g=1.0, abierto=False):
    n = int((0.22 if abierto else 0.06) * SR)
    t = np.arange(n) / SR
    y = hp(ruido(n), 7000, 4) * np.exp(-t * (14 if abierto else 70))
    return y * g * 0.5


def snare(g=1.0):
    n = int(0.25 * SR)
    t = np.arange(n) / SR
    y = 0.5 * np.sin(2 * np.pi * 190 * t) * np.exp(-t * 30) + bp(ruido(n), 1200, 8000) * np.exp(-t * 22)
    return y * g * 0.5


def pad_nota(m, dur, brillo=1200.0, voces=3, ataque=0.35, rel=0.9):
    n = int((dur + rel) * SR)
    L = np.zeros(n)
    R = np.zeros(n)
    f = mtof(m)
    for v in range(voces):
        det = (v - (voces - 1) / 2) * 0.09  # semitonos
        ph = rng.random()
        s = saw(f * 2 ** (det / 12), n, ph)
        if v % 2:
            L += s
        else:
            R += s
        if v == (voces - 1) // 2:
            L += 0.5 * s
            R += 0.5 * s
    e = env_adsr(n, ataque, 0.3, 0.8, rel)
    st = np.stack([lp(L, brillo), lp(R, brillo)], axis=1) * e[:, None] / voces
    return st


def pluck(m, dur=0.22, brillo=2600.0):
    n = int((dur + 0.15) * SR)
    t = np.arange(n) / SR
    f = mtof(m)
    y = 0.6 * saw(f, n, rng.random()) + 0.4 * np.sign(np.sin(2 * np.pi * f * t))
    y = lp(y, brillo) * np.exp(-t * 11)
    return y * 0.5


def bajo(m, dur, brillo=380.0):
    n = int((dur + 0.05) * SR)
    t = np.arange(n) / SR
    f = mtof(m)
    y = saw(f, n) * 0.7 + np.sin(2 * np.pi * f * t) * 0.6
    y = lp(y, brillo) * env_adsr(n, 0.005, 0.12, 0.7, 0.05)
    return np.tanh(y * 1.4) * 0.6


def sub(m, dur):
    n = int((dur + 0.3) * SR)
    t = np.arange(n) / SR
    return np.sin(2 * np.pi * mtof(m) * t) * env_adsr(n, 0.25, 0.2, 0.9, 0.3) * 0.5


def supersaw(m, dur, brillo=4200.0):
    n = int((dur + 0.25) * SR)
    f = mtof(m)
    L = np.zeros(n)
    R = np.zeros(n)
    for v, det in enumerate([-0.18, -0.11, -0.05, 0, 0.05, 0.11, 0.18]):
        s = saw(f * 2 ** (det / 12), n, rng.random())
        (L if v % 2 else R)[:] += s
        if det == 0:
            L += s * 0.5
            R += s * 0.5
    e = env_adsr(n, 0.01, 0.2, 0.75, 0.22)
    return np.stack([lp(L, brillo), lp(R, brillo)], axis=1) * e[:, None] * 0.16


def campana(m, dur=2.5, g=1.0):
    n = int(dur * SR)
    t = np.arange(n) / SR
    f = mtof(m)
    mod = np.sin(2 * np.pi * f * 3.5 * t) * 2.2 * np.exp(-t * 3)
    y = np.sin(2 * np.pi * f * t + mod) * np.exp(-t * 2.2)
    y += 0.3 * np.sin(2 * np.pi * f * 2 * t) * np.exp(-t * 4)
    return y * 0.35 * g


# ───────────────────────── efectos de sonido ─────────────────────────
def sfx(tipo: str, dur: float = 1.0) -> np.ndarray:
    if tipo == "whoosh":
        n = int(0.7 * SR)
        t = np.arange(n) / SR
        e = np.sin(np.pi * np.clip(t / 0.7, 0, 1)) ** 2.2
        x = lp_barrido(ruido(n), 400, 6000)
        x = hp(x, 250) * e
        pan = np.linspace(-0.8, 0.8, n)
        return np.stack([x * np.cos((pan + 1) * np.pi / 4), x * np.sin((pan + 1) * np.pi / 4)], axis=1) * 0.9
    if tipo == "riser":
        n = int(dur * SR)
        t = np.arange(n) / SR
        e = (t / dur) ** 2
        x = lp_barrido(ruido(n), 300, 9000) * e
        f = 200 * 2 ** (3 * t / dur)
        x += 0.25 * np.sin(2 * np.pi * np.cumsum(f) / SR) * e
        return estereo(hp(x, 150) * 0.7)
    if tipo == "impacto":
        n = int(1.6 * SR)
        t = np.arange(n) / SR
        x = np.sin(2 * np.pi * np.cumsum(38 + 60 * np.exp(-t * 9)) / SR) * np.exp(-t * 2.6)
        x += 0.5 * lp(ruido(n), 1800) * np.exp(-t * 14)
        return estereo(np.tanh(x * 1.3) * 0.9)
    if tipo == "boom":
        n = int(2.6 * SR)
        t = np.arange(n) / SR
        x = np.sin(2 * np.pi * np.cumsum(32 + 90 * np.exp(-t * 6)) / SR) * np.exp(-t * 1.4)
        x += 0.6 * lp(ruido(n), 3000) * np.exp(-t * 7)
        return estereo(np.tanh(x * 1.5))
    if tipo == "blip":
        n = int(0.12 * SR)
        t = np.arange(n) / SR
        x = np.sin(2 * np.pi * (1320 + 600 * t / 0.12) * t) * np.exp(-t * 40)
        return estereo(x * 0.5)
    if tipo == "click":
        n = int(0.05 * SR)
        t = np.arange(n) / SR
        x = hp(ruido(n), 2500) * np.exp(-t * 260) + 0.4 * np.sin(2 * np.pi * 2400 * t) * np.exp(-t * 200)
        return estereo(x * 0.8)
    if tipo == "ding":  # notificación del banco (simulada, genérica)
        y = campana(88, 1.6)
        b = campana(93, 1.4)
        i = int(0.11 * SR)
        y[i:i + len(b)] += 0.7 * b[: len(y) - i]
        return estereo(y * 1.2)
    if tipo == "chime":  # confirmación / cobro: arpegio brillante
        out = np.zeros(int(2.0 * SR))
        for k, m in enumerate([84, 88, 91, 96]):
            c = campana(m, 1.6, 0.9)
            i = int(k * 0.07 * SR)
            out[i:i + len(c)] += c[: len(out) - i]
        return estereo(out)
    if tipo == "pixel":  # arpegio 8-bit para la mascota
        out = []
        for m in [72, 76, 79, 84, 88]:
            n = int(0.045 * SR)
            t = np.arange(n) / SR
            out.append(np.sign(np.sin(2 * np.pi * mtof(m) * t)) * 0.25 * np.exp(-t * 20))
        return estereo(np.concatenate(out))
    if tipo == "glitch":
        n = int(0.35 * SR)
        x = ruido(n)
        x = np.round(x * 3) / 3  # bitcrush
        x = np.repeat(x[::12], 12)[:n]
        g = (np.floor(np.arange(n) / (0.03 * SR)) % 2)
        return estereo(bp(x, 300, 6000) * g * 0.5)
    if tipo == "shatter":
        n = int(1.2 * SR)
        out = np.zeros(n)
        for _ in range(26):
            i = int(rng.random() * 0.5 * SR)
            c = campana(96 + rng.integers(-5, 8), 0.4, 0.25)
            out[i:i + len(c)] += c[: n - i]
        out += hp(ruido(n), 3000) * np.exp(-np.arange(n) / SR * 9) * 0.4
        return estereo(out)
    if tipo == "papel":  # impresora de comprobante
        n = int(0.9 * SR)
        t = np.arange(n) / SR
        x = bp(ruido(n), 1500, 6000) * (0.5 + 0.5 * np.sign(np.sin(2 * np.pi * 38 * t))) * 0.35
        return estereo(x * np.minimum(1, (0.9 - t) * 8))
    if tipo == "envio":  # paquete que sale: barrido ascendente
        n = int(0.5 * SR)
        t = np.arange(n) / SR
        f = 500 * 2 ** (2.5 * t / 0.5)
        x = np.sin(2 * np.pi * np.cumsum(f) / SR) * np.sin(np.pi * t / 0.5) * 0.3
        return estereo(x)
    if tipo == "firma":  # sello de firma verificada: dos tonos + clic
        a = campana(91, 0.8, 0.8)
        b = np.zeros_like(a)
        c2 = campana(98, 0.8, 0.8)
        b[int(0.09 * SR):] = c2[: len(a) - int(0.09 * SR)]
        y = a + b
        c = sfx("click")[:, 0]
        y[: len(c)] += c
        return estereo(y)
    raise ValueError(tipo)


# ───────────────────────── música ─────────────────────────
ACORDES = {  # (notas del pad, raíz del bajo)
    "Am": ([57, 60, 64, 69], 33),
    "F": ([53, 57, 60, 65], 29),
    "C": ([55, 60, 64, 67], 36),
    "G": ([55, 59, 62, 67], 31),
    "Dm": ([57, 62, 65, 69], 38),
}
PROG = ["Am", "F", "C", "G"]
# Gancho del drop (corcheas; None = silencio), un compás por acorde.
GANCHO = [
    [76, None, 74, 72, None, 72, 74, None],
    [69, None, 72, None, 77, None, 76, None],
    [79, None, 76, 74, None, 72, 74, None],
    [71, None, 74, None, 79, None, 76, None],
]


def componer_musica(lin: dict, total: float) -> np.ndarray:
    mu = lin["musica"]
    bpm = mu["bpm"]
    beat = 60 / bpm
    bar = 4 * beat
    drop = mu["drop"]
    origen = drop - np.ceil(drop / bar) * bar  # el drop cae en un primer tiempo
    nbar = int(np.ceil((total - origen) / bar)) + 1

    def barra(t):
        return int(np.round((t - origen) / bar))

    b_calma, b_tension, b_drop = barra(mu["calma"]), barra(mu["tension"]), barra(drop)
    b_outro = barra(mu["outro"])
    b_final = int(np.floor((mu["final"] - origen) / bar))

    n = int((total + 4) * SR)
    seco = np.zeros((n, 2))
    humedo = np.zeros((n, 2))  # envío a reverb
    bombeo = np.ones(n)  # sidechain del kick (sólo en el groove)

    for b in range(nbar):
        t0 = origen + b * bar
        if t0 > total + 1:
            break
        acorde = PROG[b % 4]
        if b >= b_outro:
            k = b - b_outro
            acorde = ["F", "G", "C", "C", "C", "C"][min(k, 5)]
        notas, raiz = ACORDES[acorde]
        seccion = ("intro" if b < b_calma else "calma" if b < b_tension else "tension" if b < b_drop
                   else "groove" if b < b_outro else "outro")
        prog_tension = (b - b_tension) / max(1, b_drop - b_tension)

        # PAD
        brillo = {"intro": 650, "calma": 1000, "tension": 900 + 2200 * prog_tension, "groove": 2400, "outro": 2000}[seccion]
        gpad = {"intro": 0.5, "calma": 0.45, "tension": 0.45, "groove": 0.42, "outro": 0.6}[seccion]
        if seccion == "outro" and b >= b_final:
            if b == b_final:  # acorde final largo en Do mayor
                for m in [48, 55, 60, 64, 67, 72]:
                    p = pad_nota(m, 4.5, 2600, 3, 0.02, 3.0)
                    pegar(seco, p, t0, gpad * 0.7)
                    pegar(humedo, p, t0, gpad * 0.5)
                for m in [84, 88, 91]:
                    pegar(humedo, campana(m, 3.5), t0, 0.5)
            continue
        for m in notas:
            p = pad_nota(m, bar, brillo)
            pegar(seco, p, t0, gpad)
            pegar(humedo, p, t0, gpad * 0.6)

        # SUB / BAJO
        if seccion in ("intro", "calma"):
            pegar(seco, estereo(sub(raiz + 12, bar)), t0, 0.55 if seccion == "intro" else 0.5)
        if seccion in ("calma", "tension"):
            pasos = 2 if seccion == "calma" else 8
            for i in range(pasos):
                pegar(seco, estereo(bajo(raiz + 12, bar / pasos * 0.9, 300 + 500 * max(0, prog_tension))), t0 + i * bar / pasos,
                      0.32 if seccion == "calma" else 0.32 + 0.12 * prog_tension)
        if seccion in ("groove", "outro"):
            for i in range(8):  # bajo en corcheas a contratiempo, con bombeo
                pegar(seco, estereo(bajo(raiz + 12 + (12 if i % 4 == 3 else 0), beat / 2 * 0.85, 520)), t0 + i * beat / 2,
                      0.46 if seccion == "groove" else 0.3)

        # ARPEGIO
        if seccion in ("calma", "tension", "groove"):
            div = 8 if seccion == "calma" else 16
            patron = [0, 1, 2, 3, 2, 1, 3, 2]
            for i in range(div):
                m = notas[patron[i % 8] % len(notas)] + 12
                g = {"calma": 0.32, "tension": 0.24 + 0.2 * prog_tension, "groove": 0.2}[seccion]
                vel = 1.0 if i % 4 == 0 else 0.7
                pl = pluck(m, bar / div * 0.9, 1400 + (3800 * prog_tension if seccion == "tension" else 1800))
                pan = 0.35 * np.sin(i * 1.3)
                pegar(seco, estereo(pl, pan), t0 + i * bar / div, g * vel)
                pegar(humedo, estereo(pl, -pan), t0 + i * bar / div, g * vel * 0.5)

        # BATERÍA
        if seccion == "calma":
            for i in (0, 2):
                pegar(seco, estereo(kick(0.5)), t0 + i * beat)
            for i in range(4):
                pegar(seco, estereo(hat(0.35), 0.3), t0 + (i + 0.5) * beat)
        if seccion == "tension":
            ultimos = b_drop - b
            for i in range(4):
                if not (ultimos == 1 and i == 3):  # hueco de medio compás antes del drop
                    pegar(seco, estereo(kick(0.55 + 0.25 * prog_tension)), t0 + i * beat)
            for i in range(8):
                pegar(seco, estereo(hat(0.25 + 0.25 * prog_tension), 0.25), t0 + (i + 0.5) * beat / 2)
            if ultimos <= 2:  # redoble que acelera
                div = 8 if ultimos == 2 else 16
                for i in range(div):
                    tt = t0 + i * bar / div
                    if ultimos == 1 and tt > t0 + 3 * beat:
                        break
                    v = 0.25 + 0.6 * (i / div) * (1 if ultimos == 1 else 0.5)
                    pegar(seco, estereo(snare(v)), tt)
                    pegar(humedo, estereo(snare(v)), tt, 0.3)
        if seccion in ("groove", "outro") and b < b_final:
            suave = seccion == "outro" or b >= b_drop + 8
            for i in range(4):
                tt = t0 + i * beat
                pegar(seco, estereo(kick(0.95 if not suave else 0.75)), tt)
                ii = int(tt * SR)
                L = int(0.32 * SR)
                if 0 <= ii < n:
                    curva = 1 - 0.6 * np.exp(-np.arange(min(L, n - ii)) / SR * 9)
                    bombeo[ii:ii + len(curva)] = np.minimum(bombeo[ii:ii + len(curva)], curva)
                if i in (1, 3):
                    c = clap(0.8 if not suave else 0.6)
                    pegar(seco, estereo(c), tt)
                    pegar(humedo, estereo(c), tt, 0.4)
                pegar(seco, estereo(hat(0.3, abierto=True), -0.2), tt + beat / 2)
                for j in (1, 3):
                    pegar(seco, estereo(hat(0.14), 0.3), tt + j * beat / 4)

        # GANCHO (lead) en los 8 compases tras el drop, y un eco en el outro
        if seccion == "groove" and b - b_drop < 8:
            frase = GANCHO[(b - b_drop) % 4]
            for i, m in enumerate(frase):
                if m is None:
                    continue
                largo = beat / 2 * (1.8 if (i + 1 < 8 and frase[i + 1] is None) else 0.9)
                s = supersaw(m, largo, 3600)
                g = 0.6 if b - b_drop < 4 else 0.42
                pegar(seco, s, t0 + i * beat / 2, g)
                pegar(humedo, s, t0 + i * beat / 2, g * 0.6)
        if seccion == "outro" and b < b_final:
            for i, m in enumerate([76, 79, 83, 86] if acorde == "G" else [72, 76, 77, 81]):
                pegar(humedo, campana(m, 2.0), t0 + i * beat, 0.35)

    # Bombeo (sidechain del kick) sobre todo lo melódico del groove
    seco *= bombeo[:, None] ** 0.8
    # Reverb: IR sintética estéreo (ruido con decaimiento exponencial, 2.4 s)
    ln = int(2.4 * SR)
    tt = np.arange(ln) / SR
    ir = np.stack([ruido(ln), ruido(ln)], axis=1) * np.exp(-tt * 2.9)[:, None]
    ir = lp(ir, 6000)
    ir /= np.sqrt((ir ** 2).sum(axis=0, keepdims=True))
    rev = np.stack([signal.fftconvolve(humedo[:, c], ir[:, c])[:n] for c in range(2)], axis=1)
    mus = seco + rev * 0.55 * bombeo[:, None] ** 0.5
    mus = hp(mus, 28)
    # Fundidos: entrada suave y salida al final del video
    fi = int(1.0 * SR)
    mus[:fi] *= np.linspace(0.2, 1, fi)[:, None]
    fo_ini = int((total - 1.6) * SR)
    fo = np.ones(n)
    fo[fo_ini:] = np.linspace(1, 0, n - fo_ini) ** 1.5
    return mus * fo[:, None]


# ───────────────────────── sonoridad (BS.1770) ─────────────────────────
def k_weight(x: np.ndarray) -> np.ndarray:
    b1 = [1.53512485958697, -2.69169618940638, 1.19839281085285]
    a1 = [1.0, -1.69065929318241, 0.73248077421585]
    b2 = [1.0, -2.0, 1.0]
    a2 = [1.0, -1.99004745483398, 0.99007225036621]
    return signal.lfilter(b2, a2, signal.lfilter(b1, a1, x, axis=0), axis=0)


def lufs(x: np.ndarray) -> float:
    y = k_weight(x)
    blk, hop = int(0.4 * SR), int(0.1 * SR)
    p = (y ** 2)
    cs = np.concatenate([np.zeros((1, 2)), np.cumsum(p, axis=0)])
    idx = np.arange(0, len(y) - blk, hop)
    z = (cs[idx + blk] - cs[idx]) / blk
    l = -0.691 + 10 * np.log10(z.sum(axis=1) + 1e-12)
    z1 = z[l > -70]
    if not len(z1):
        return -99.0
    lr = -0.691 + 10 * np.log10(z1.sum(axis=1).mean()) - 10
    z2 = z[l > lr]
    return float(-0.691 + 10 * np.log10(z2.sum(axis=1).mean()))


def pico_real(x: np.ndarray) -> float:
    up = signal.resample_poly(x, 4, 1, axis=0)
    return float(20 * np.log10(np.abs(up).max() + 1e-12))


def limitar(x: np.ndarray, techo_db: float = -1.5) -> np.ndarray:
    """Limitador con anticipación (12 ms) sobre la envolvente de pico sobremuestreada."""
    techo = db(techo_db)
    up = np.abs(signal.resample_poly(x, 4, 1, axis=0)).max(axis=1)
    pk = up.reshape(-1, 4).max(axis=1)[: len(x)]
    if len(pk) < len(x):
        pk = np.pad(pk, (0, len(x) - len(pk)))
    g = np.minimum(1.0, techo / np.maximum(pk, 1e-9))
    la = int(0.012 * SR)
    from scipy.ndimage import minimum_filter1d, uniform_filter1d
    gmin = minimum_filter1d(g, size=2 * la + 1, mode="nearest")
    gs = uniform_filter1d(gmin, size=la + 1, mode="nearest")
    return x * gs[:, None]


def ducking(voz: np.ndarray, reduccion_db: float = -12.0) -> np.ndarray:
    """Ganancia para la música: -12 dB cuando hay voz (seguidor de envolvente + suavizado)."""
    a = np.abs(voz)
    win = int(0.02 * SR)
    env = np.sqrt(np.convolve(a ** 2, np.ones(win) / win, mode="same"))
    umbral = db(-42)
    activo = (env > umbral).astype(float)
    # mantener 250 ms y suavizar: ataque ~60 ms, liberación ~350 ms
    from scipy.ndimage import maximum_filter1d
    activo = maximum_filter1d(activo, size=int(0.25 * SR))
    b_at, a_at = signal.butter(1, 1 / (2 * np.pi * 0.12), fs=SR)
    suave = signal.filtfilt(b_at, a_at, activo)
    suave = np.clip(suave, 0, 1)
    return db(reduccion_db) ** suave


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--solo-musica", action="store_true")
    ap.add_argument("--lufs", type=float, default=-15.0)
    a = ap.parse_args()

    lin = json.loads((PUB / "linea.json").read_text("utf-8"))
    total = lin["total_s"]
    n = int((total + 4) * SR)
    salida = PUB / "audio"
    salida.mkdir(parents=True, exist_ok=True)

    print(f"Componiendo musica ({total:.1f} s, {lin['musica']['bpm']} BPM, drop en {lin['musica']['drop']:.2f} s)…")
    mus = componer_musica(lin, total)[:n]

    # Narración: trozos de narracion.wav en su lugar de la línea de tiempo
    voz = np.zeros(n)
    if not a.solo_musica:
        sr, w = wavfile.read(PUB / "voz" / "narracion.wav")
        w = w.astype(np.float64)
        if w.ndim > 1:
            w = w.mean(axis=1)
        if np.abs(w).max() > 1.5:
            w /= 32768.0
        if sr != SR:
            w = signal.resample_poly(w, SR, sr)
        for seg in lin["narracion"]:
            x = w[int(seg["src_ini"] * SR):int(seg["src_fin"] * SR)].copy()
            f = int(0.012 * SR)
            x[:f] *= np.linspace(0, 1, f)
            x[-f:] *= np.linspace(1, 0, f)
            i = int(seg["dst"] * SR)
            voz[i:i + len(x)] += x[: n - i]
        voz = hp(voz, 70)

    # Efectos
    fx = np.zeros((n, 2))
    for e in lin["sfx"]:
        pegar(fx, sfx(e["tipo"], e.get("dur", 1.0)), e["t"], db(e["g"]))

    # Niveles relativos: música ~6 dB bajo la voz sin ducking; con voz, -12 dB más.
    rms = lambda s: np.sqrt(np.mean(s[np.abs(s) > 1e-4] ** 2)) if np.any(np.abs(s) > 1e-4) else 1.0
    voz_rms = rms(voz) if not a.solo_musica else 0.1
    mus *= (voz_rms * db(-5.5)) / rms(mus.mean(axis=1))
    fx *= (voz_rms * db(-3)) / max(1e-6, np.abs(fx).max() * 0.3)
    g_duck = ducking(voz) if not a.solo_musica else np.ones(n)

    wavfile.write(salida / "musica.wav", SR, (np.clip(mus / max(1e-9, np.abs(mus).max()) * 0.8, -1, 1) * 32767).astype(np.int16))

    mezcla = mus * g_duck[:, None] + estereo(voz) * 0.71 + fx * (0.6 + 0.4 * g_duck[:, None] ** 0.5)
    mezcla = mezcla[: int(total * SR)]

    # Sonoridad: normaliza, limita el pico real, repite una vez para quedar en objetivo.
    for _ in range(3):
        L = lufs(mezcla)
        mezcla *= db(a.lufs - L)
        mezcla = limitar(mezcla, -1.5)
    L, tp = lufs(mezcla), pico_real(mezcla)
    print(f"Mezcla: {L:.2f} LUFS integrados, pico real {tp:.2f} dBTP")
    wavfile.write(salida / "mezcla.wav", SR, (np.clip(mezcla, -1, 1) * 32767).astype(np.int16))
    (salida / "mezcla.json").write_text(json.dumps({"lufs": round(L, 2), "pico_real_dbtp": round(tp, 2), "duracion_s": total}, indent=1), "utf-8")
    print(f"→ {salida / 'mezcla.wav'}")


if __name__ == "__main__":
    main()
