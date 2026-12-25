"""Convierte las cuerdas de VSCO 2 CE (Versilian Studios Chamber Orchestra, Community Edition, CC0) a SoundFont 2.

Cada instrumento (sección de violines, violas, chelos, violín solista, contrabajo solista) sale en un SF2 con un preset
por articulación (sostenido con vibrato, trémolo, pizzicato, spiccato). Para cada muestra:
  * la octava del nombre depende del instrumento (secciones y contrabajo: do central = C3, o sea +12; violín solista:
    estándar; comprobado midiendo la energía en la fundamental); la afinación fina sale de la autocorrelación y solo se
    aplica si es clara y menor de 25 cents (una sección tiene sus propias desafinaciones);
  * las articulaciones sostenidas se loopean: se busca el punto de lazo donde la forma de onda de dos instantes coincide
    mejor y se funde el final del lazo con lo que hay antes del inicio (así no hay salto al volver);
  * las capas de fuerza (v1, v2, v3 o p/mp/mf/f) se reparten el rango de velocidad;
  * se iguala el volumen entre teclas de una misma capa (como máximo 8 dB de corrección);
  * de los «round robin» se usa solo el primero.

    python -I vsco_a_sf2.py <carpeta VSCO\\Strings> <carpeta de salida>
"""
import os
import re
import subprocess
import sys
import tempfile
import wave

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sf2lib as S  # noqa: E402

CREADOR = "Versilian Studios (Sam Gossner, Simon Dalzell)"
NOTAS = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}
DINAMICAS = {"pp": 0, "p": 1, "mp": 2, "mf": 3, "f": 4, "ff": 5}

# (carpeta del instrumento, nombre, {articulación: (subcarpeta, ¿lazo?, suelta en s)})
INSTRUMENTOS = [
    ("Violin Section", "VSCO Violines", 12, {"Sostenido vibrato": ("susvib", True, 0.7), "Tremolo": ("trem", True, 0.7), "Pizzicato": ("pizz", False, 0.4), "Spiccato": ("spic", False, 0.3)}),
    ("Viola Section", "VSCO Violas", 12, {"Sostenido vibrato": ("susvib", True, 0.7), "Tremolo": ("trem", True, 0.7), "Pizzicato": ("pizz", False, 0.4), "Spiccato": ("spic", False, 0.3)}),
    ("Cello Section", "VSCO Chelos", 12, {"Sostenido vibrato": ("susvib", True, 0.7), "Tremolo": ("trem", True, 0.7), "Pizzicato": ("pizzT", False, 0.4), "Spiccato": ("spic", False, 0.3)}),
    ("Solo Violin", "VSCO Violin solo", 0, {"Sostenido vibrato": ("arco vib", True, 0.5), "Tremolo": ("trem", True, 0.5), "Pizzicato": ("pizz", False, 0.4), "Spiccato": ("spic", False, 0.3)}),
    ("Solo Contrabass", "VSCO Contrabajo", 12, {"Sostenido vibrato": ("susvib", True, 0.6), "Sostenido sin vibrato": ("susnv", True, 0.6), "Tremolo": ("trem", True, 0.6), "Pizzicato": ("pizz", False, 0.5), "Spiccato": ("spic", False, 0.3)}),
]


def decodificar(ruta):
    with tempfile.TemporaryDirectory() as td:
        tmp = os.path.join(td, "a.wav")
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", ruta, "-acodec", "pcm_s16le", tmp], check=True)
        with wave.open(tmp, "rb") as w:
            sr, nc = w.getframerate(), w.getnchannels()
            a = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").reshape(-1, nc).astype(np.float64)
    return a, sr


def parsear(nombre):
    """(clase de altura, octava del nombre, capa de fuerza) o None."""
    base = os.path.splitext(nombre)[0]
    m = re.search(r"_([A-Ga-g])([#b]?)(-?\d)(?=_|$)", base)
    if not m:
        return None
    pc = NOTAS[m.group(1).lower()] + {"#": 1, "b": -1, "": 0}[m.group(2)]
    resto = base[m.end():].lower()
    capa = 0
    mv = re.search(r"_v(\d)", resto)
    if mv:
        capa = int(mv.group(1))
    else:
        md = re.search(r"_(pp|mp|mf|ff|p|f)(?=_|$)", resto)
        if md:
            capa = DINAMICAS[md.group(1)]
    rr = re.search(r"rr(\d)", resto)
    return pc, int(m.group(3)), capa, (int(rr.group(1)) if rr else 1)


def afinacion(m, sr, midi_esperado):
    """Desvío fino (cents) de la muestra respecto de su nota: pico de la autocorrelación cerca del período esperado.
    Solo se acepta si el pico es claro y el desvío es chico (una sección tiene sus propias desafinaciones)."""
    n = min(len(m), int(1.6 * sr))
    ini = max(0, min(len(m) - n, int(0.4 * sr)))
    x = m[ini:ini + n] - np.mean(m[ini:ini + n])
    f = np.fft.rfft(x, 2 * n)
    ac = np.fft.irfft(f * np.conj(f))[:n]
    ac /= ac[0] + 1e-9
    lag = sr / (440.0 * 2 ** ((midi_esperado - 69) / 12))
    i = int(round(lag))
    # varios períodos juntos dan un pico más fino: se mide en k·T y se divide
    k = max(1, int(0.05 * sr / lag))
    ik = int(round(lag * k))
    r = max(2, int(lag * k * 0.03))
    if ik + r + 2 >= n:
        return 0
    seg = ac[ik - r:ik + r + 1]
    j = int(np.argmax(seg)) + ik - r
    if ac[j] < 0.35:
        return 0
    y0, y1, y2 = ac[j - 1], ac[j], ac[j + 1]
    d = 0.5 * (y0 - y2) / (y0 - 2 * y1 + y2 + 1e-12)
    lag_real = (j + d) / k
    cents = 1200 * np.log2(lag / lag_real)
    return int(round(cents)) if abs(cents) <= 25 else 0


def buscar_lazo(m, sr):
    """Puntos de lazo (s, e) donde la forma de onda coincide; el lazo dura ~2 s dentro de la parte estable."""
    n = len(m)
    largo = int(min(2.2 * sr, 0.38 * n))
    s0 = int(max(0.30 * n, 0.9 * sr))
    if s0 + largo + int(0.5 * sr) >= n:
        s0 = max(int(0.4 * sr), n - largo - int(0.6 * sr))
    W = 4096
    mejor = None
    for ds in range(-int(0.25 * sr), int(0.25 * sr), 96):
        s = s0 + ds
        if s - W < 0:
            continue
        a = m[s - W:s]
        for de in range(-int(0.25 * sr), int(0.25 * sr), 96):
            e = s + largo + de
            if e + 1 >= n:
                continue
            b = m[e - W:e]
            c = float(np.dot(a, b) / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-9))
            # además de parecerse, las dos puntas tienen que sonar al mismo nivel
            niv = abs(20 * np.log10((np.linalg.norm(a) + 1e-9) / (np.linalg.norm(b) + 1e-9)))
            punt = c - 0.12 * niv
            if mejor is None or punt > mejor[0]:
                mejor = (punt, s, e, c)
    return mejor[1], mejor[2], mejor[3]


def aplicar_lazo(a, s, e, sr, coincidencia):
    """Funde lo que hay antes del inicio con lo que hay antes del final: al volver de e a s no hay salto.
    Si las dos partes se parecen poco, el fundido es de potencia constante (si no, el volumen se hunde 3 dB en el medio)."""
    X = int(min(0.45 * sr, s - 1, e - s - 1))
    a = a[:e + 1].copy()
    t = np.linspace(0.0, 1.0, X)[:, None]
    if coincidencia < 0.85:
        g_fin, g_ini = np.cos(t * np.pi / 2), np.sin(t * np.pi / 2)
    else:
        g_fin, g_ini = 1 - t, t
    a[e - X:e] = a[e - X:e] * g_fin + a[s - X:s] * g_ini
    return a


def pulsacion(a, s, e, sr):
    """Cuánto se nota el empalme del lazo: nivel (dB) en 200 ms alrededor del empalme contra el nivel medio del lazo."""
    m = a.mean(axis=1)
    lazo = m[s:e]
    señal = np.concatenate([lazo] * 3)
    L = len(lazo)
    w = int(0.1 * sr)
    medio = np.sqrt(np.mean(lazo ** 2)) + 1e-9
    peor = 0.0
    for k in (1, 2):
        r = np.sqrt(np.mean(señal[k * L - w:k * L + w] ** 2)) + 1e-9
        peor = max(peor, abs(20 * np.log10(r / medio)))
    return peor


def sin_lazo(a, sr, seg):
    n = int(seg * sr)
    if len(a) > n:
        f = int(0.5 * sr)
        a = a[:n].copy()
        a[-f:] *= np.linspace(1.0, 0.0, f)[:, None]
    return a


CORTO = {"Sostenido vibrato": "Sust vib", "Sostenido sin vibrato": "Sust s/vib", "Tremolo": "Trem", "Pizzicato": "Pizz", "Spiccato": "Spicc"}
OBJETIVO_RMS_DBFS = -18.0  # nivel de la capa fuerte del sostenido (calibrado para que el motor la entregue a ≈ −26 dBFS con velocidad 0,7)


def convertir(raiz, carpeta, titulo, octava, arts, salida):
    ganancia = None
    b = S.Banco(titulo, f"{titulo}: VSCO 2 CE (Versilian Studios Chamber Orchestra, Community Edition), CC0. Convertido por NORDICOe. No forma parte de NORDICOe.", CREADOR)
    for k, (art, (sub, lazo, suelta)) in enumerate(arts.items()):
        carp = None
        for d in os.listdir(os.path.join(raiz, carpeta)):
            if d.lower() == sub.lower():
                carp = os.path.join(raiz, carpeta, d)
        if carp is None:
            print("  (sin carpeta)", carpeta, sub)
            continue
        muestras = []
        for f in sorted(os.listdir(carp)):
            if not f.lower().endswith(".wav"):
                continue
            p = parsear(f)
            if p is None or p[3] != 1 and re.search(r"rr\d", f.lower()):
                continue
            muestras.append((f, p))
        capas = sorted({p[2] for _, p in muestras})
        # rango de fuerza de cada capa
        reparto = {}
        for i, c in enumerate(capas):
            lo = 1 if i == 0 else int(round(127 * i / len(capas))) + 1
            hi = 127 if i == len(capas) - 1 else int(round(127 * (i + 1) / len(capas)))
            reparto[c] = (lo, hi)
        if ganancia is None:
            # ganancia única del instrumento: lleva la capa fuerte del sostenido al nivel objetivo (las grabaciones son muy bajas)
            fuertes = [f for f, p in muestras if p[2] == capas[-1]]
            r = []
            for f in fuertes:
                a0, sr0 = decodificar(os.path.join(carp, f))
                seg = a0.mean(axis=1)[int(0.5 * sr0):int(3.5 * sr0)]
                r.append(20 * np.log10(np.sqrt(np.mean(seg ** 2)) / 32768 + 1e-9))
            ganancia = 10 ** (min(24.0, OBJETIVO_RMS_DBFS - float(np.median(r))) / 20)
            print(f"  ganancia del instrumento: {20 * np.log10(ganancia):+.1f} dB")
        datos = []  # (capa, midi_raiz, cents, audio, sr, bucle, rms_db)
        for f, (pc, octv, capa, _) in muestras:
            a, sr = decodificar(os.path.join(carp, f))
            m = a.mean(axis=1)
            # el nombre dice la nota; la octava real depende de la convención del autor (octava = +12 en las secciones)
            raiz_midi = (octv + 1) * 12 + pc + octava
            cents = afinacion(m, sr, raiz_midi)
            if lazo:
                s, e, c = buscar_lazo(m, sr)
                a = aplicar_lazo(a, s, e, sr, c)
                bucle = (s, e, c, pulsacion(a, s, e, sr))
            else:
                a = sin_lazo(a, sr, 6.0)
                bucle = None
            rms = 20 * np.log10(np.sqrt(np.mean(a[int(0.2 * sr):int(1.2 * sr)] ** 2)) + 1e-9)
            datos.append((capa, raiz_midi, cents, a, sr, bucle, rms, f))
        # nivel: dentro de cada capa, igualar las teclas hacia la mediana (en el audio, así también se sube lo que quedó bajo)
        escalas = {}
        for capa in capas:
            grupo = [d for d in datos if d[0] == capa]
            if grupo:
                med = float(np.median([d[6] for d in grupo]))
                for d in grupo:
                    escalas[d[7]] = ganancia * 10 ** (max(-8.0, min(8.0, med - d[6])) / 20)
        pico = max(float(np.abs(d[3]).max()) * escalas[d[7]] for d in datos)
        lim = min(1.0, 31000.0 / pico)
        if lim < 1.0:
            print(f"  {art}: tope de pico, {20 * np.log10(lim):.1f} dB")
        zonas = []
        for capa in capas:
            grupo = sorted([d for d in datos if d[0] == capa], key=lambda d: d[1])
            if not grupo:
                continue
            med = float(np.median([d[6] for d in grupo]))
            for i, (cp, rm, cents, a, sr, bucle, rms, f) in enumerate(grupo):
                lo = 0 if i == 0 else (grupo[i - 1][1] + rm) // 2 + 1
                hi = 127 if i == len(grupo) - 1 else (rm + grupo[i + 1][1]) // 2
                a = np.clip(a * escalas[f] * lim, -32768, 32767).astype(np.int16)
                att = 0
                nom = f"{art[:6]}{capa}_{rm}"[:18]
                lazo_sf = (bucle[0], bucle[1]) if bucle else None
                vlo, vhi = reparto[capa]
                for canal in range(a.shape[1]):
                    idx = b.muestra(f"{nom}{'LR'[canal] if a.shape[1] == 2 else ''}", np.ascontiguousarray(a[:, canal]), sr, rm, lazo_sf, (4 if canal == 0 else 2) if a.shape[1] == 2 else 1)
                    g = [(S.G_TECLAS, (hi << 8) | lo), (S.G_VEL, (vhi << 8) | vlo)]
                    if a.shape[1] == 2:
                        g.append((S.G_PAN, -500 if canal == 0 else 500))
                    g += [(S.G_SOLTAR, S.timecents(suelta)), (S.G_ATENUACION, att), (S.G_MODO_LOOP, 1 if lazo_sf else 0), (S.G_TONO_RAIZ, rm)]
                    if cents:
                        g.append((S.G_AFIN_FINA, -cents))
                    g.append((S.G_MUESTRA, idx))
                    zonas.append(g)
        nom_inst = f"{titulo[:12]} {art}"[:19]
        b.instrumentos.append((nom_inst, zonas))
        b.presets.append((CORTO.get(art, art)[:19], len(b.instrumentos) - 1))
        pul = [d[5][3] for d in datos if d[5]]
        print(f"  {art}: {len(datos)} muestras, {len(capas)} capas" + (f", empalme del lazo (dB de diferencia): mediana {np.median(pul):.1f} dB, peor {max(pul):.1f} dB" if pul else ""))
    b.escribir(salida)
    print("escrito", salida, f"{os.path.getsize(salida) / 1e6:.0f} MB, {len(b.muestras)} muestras")


if __name__ == "__main__":
    raiz, out = sys.argv[1], sys.argv[2]
    solo = sys.argv[3].lower() if len(sys.argv) > 3 else None
    os.makedirs(out, exist_ok=True)
    for carpeta, titulo, octava, arts in INSTRUMENTOS:
        if solo and solo not in carpeta.lower():
            continue
        print(titulo)
        convertir(raiz, carpeta, titulo, octava, arts, os.path.join(out, titulo + ".sf2"))
