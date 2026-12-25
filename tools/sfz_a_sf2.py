"""Convierte un instrumento SFZ (muestras WAV/FLAC) a SoundFont 2 para NORDICOe.

Lee solo lo que hace falta para pianos eléctricos y acústicos: <control> default_path, <global>/<master>/<group>/<region>
con herencia, #define, sample, lokey/hikey/key, pitch_keycenter, lovel/hivel, volume, tune, transpose, ampeg_release y
loop_mode/loop_start/loop_end. Las muestras se decodifican con ffmpeg; las estéreo se parten en dos mono (pan ±500).

    python -I sfz_a_sf2.py <archivo.sfz> <salida.sf2> --titulo "..." --creador "..." \\
        [--max-seg 14] [--vel-cada 1] [--nota-cada 1] [--comentario "..."]

--max-seg recorta la cola de cada muestra (con fundido) para que el SF2 no pese de más; --vel-cada y --nota-cada
dejan solo una de cada N capas de fuerza / zonas de teclado (versión acotada).
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import wave

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sf2lib as S  # noqa: E402

NOTAS = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}


def nota(v):
    v = v.strip().lower()
    if re.fullmatch(r"-?\d+", v):
        return int(v)
    m = re.fullmatch(r"([a-g])([#b]?)(-?\d+)", v)
    if not m:
        raise ValueError(f"nota no válida: {v}")
    n = NOTAS[m.group(1)] + {"#": 1, "b": -1, "": 0}[m.group(2)]
    return (int(m.group(3)) + 1) * 12 + n  # do central = c4 = 60


def leer_sfz(ruta):
    """Lista de regiones (dict de opcodes ya heredados) y la carpeta de las muestras."""
    base = os.path.dirname(ruta)
    t = open(ruta, encoding="utf-8", errors="replace").read()
    t = re.sub(r"//[^\n]*", "", t)
    defs = {}
    for m in re.finditer(r"#define\s+(\$\w+)\s+(\S+)", t):
        defs[m.group(1)] = m.group(2)
    t = re.sub(r"#define[^\n]*", "", t)
    for k in sorted(defs, key=len, reverse=True):
        t = t.replace(k, defs[k])
    ctrl, glob, grupo = {}, {}, {}
    regiones = []
    nivel = None
    for m in re.finditer(r"<(\w+)>([^<]*)", t):
        cab, cuerpo = m.group(1), m.group(2)
        ops = {}
        for k, v in re.findall(r"(\w+)=((?:(?!\s\w+=).)*)", cuerpo.replace("\n", " ")):
            ops[k] = v.strip()
        if cab == "control":
            ctrl.update(ops)
        elif cab in ("global", "master"):
            glob.update(ops)
            grupo = {}
        elif cab == "group":
            grupo = dict(ops)
        elif cab == "region":
            r = {**glob, **grupo, **ops}
            regiones.append(r)
    return regiones, os.path.join(base, ctrl.get("default_path", "").replace("/", os.sep))


_cache = {}


def cargar(ruta, max_seg):
    """(muestras int16 [canales][n], frecuencia) de un WAV o FLAC (decodificado con ffmpeg)."""
    clave = (ruta, max_seg)
    if clave in _cache:
        return _cache[clave]
    with tempfile.TemporaryDirectory() as td:
        tmp = os.path.join(td, "a.wav")
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", ruta, "-acodec", "pcm_s16le", tmp], check=True)
        with wave.open(tmp, "rb") as w:
            sr, nc = w.getframerate(), w.getnchannels()
            a = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").reshape(-1, nc)
    if max_seg and len(a) > int(max_seg * sr):
        n = int(max_seg * sr)
        f = int(0.6 * sr)
        a = a[:n].astype(np.float64)
        a[-f:] *= np.linspace(1.0, 0.0, f)[:, None]
        a = a.astype(np.int16)
    res = ([np.ascontiguousarray(a[:, c]) for c in range(a.shape[1])], sr)
    _cache[clave] = res
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("sfz")
    ap.add_argument("salida")
    ap.add_argument("--titulo", required=True)
    ap.add_argument("--creador", default="desconocido")
    ap.add_argument("--comentario", default="")
    ap.add_argument("--max-seg", type=float, default=0.0)
    ap.add_argument("--vel-cada", type=int, default=1)
    ap.add_argument("--nota-cada", type=int, default=1)
    ap.add_argument("--release", type=float, default=0.4)
    a = ap.parse_args()

    regiones, carpeta = leer_sfz(a.sfz)
    regiones = [r for r in regiones if "sample" in r and r.get("trigger", "attack") == "attack"]
    # versión acotada: dejar solo algunas capas de fuerza y zonas de teclado
    capas = sorted({(int(r.get("lovel", 0)), int(r.get("hivel", 127))) for r in regiones})
    if a.vel_cada > 1:
        mantener = set(capas[:: a.vel_cada])
        if capas[-1] not in mantener:
            mantener.add(capas[-1])
        regiones = [r for r in regiones if (int(r.get("lovel", 0)), int(r.get("hivel", 127))) in mantener]
        # las capas que quedan se estiran para cubrir toda la fuerza
        orden = sorted(mantener)
        ext = {}
        for i, (lo, hi) in enumerate(orden):
            ext[(lo, hi)] = (0 if i == 0 else orden[i - 1][1] + 1, 127 if i == len(orden) - 1 else hi)
        for r in regiones:
            lo, hi = ext[(int(r.get("lovel", 0)), int(r.get("hivel", 127)))]
            r["lovel"], r["hivel"] = str(lo), str(hi)
    vol_max = max(float(r.get("volume", 0)) for r in regiones)

    b = S.Banco(a.titulo, a.comentario or f"Convertido de {os.path.basename(a.sfz)}. Biblioteca de terceros: no forma parte de NORDICOe.", a.creador)
    indices = {}
    zonas = []
    por_capa = {}
    for r in regiones:
        por_capa.setdefault((int(r.get("lovel", 0)), int(r.get("hivel", 127))), []).append(r)
    for (vlo, vhi), lista in sorted(por_capa.items()):
        lista = sorted(lista, key=lambda r: nota(r.get("lokey", r.get("key", "0"))))
        if a.nota_cada > 1:
            # se dejan zonas alternadas y las vecinas se estiran para cubrir el hueco
            lista = lista[:: a.nota_cada] if lista[-1] in lista[:: a.nota_cada] else lista[:: a.nota_cada] + [lista[-1]]
            for i, r in enumerate(lista):
                r["lokey"] = str(0 if i == 0 else int(nota(lista[i - 1]["hikey"])) + 1) if i > 0 else r.get("lokey", "0")
        for r in lista:
            lo = nota(r.get("lokey", r.get("key", "0")))
            hi = nota(r.get("hikey", r.get("key", "127")))
            raiz = nota(r["pitch_keycenter"]) if "pitch_keycenter" in r else (nota(r["key"]) if "key" in r else lo)
            ruta = os.path.join(carpeta, r["sample"].replace("/", os.sep))
            if not os.path.exists(ruta):
                print("falta", ruta)
                continue
            if ruta not in indices:
                canales, sr = cargar(ruta, a.max_seg)
                nom = os.path.splitext(os.path.basename(ruta))[0][:14]
                if len(canales) == 1:
                    indices[ruta] = [(b.muestra(nom, canales[0], sr, 60, None, 1), 0)]
                else:
                    indices[ruta] = [(b.muestra(nom + " L", canales[0], sr, 60, None, 4), -500), (b.muestra(nom + " R", canales[1], sr, 60, None, 2), 500)]
            atenuacion = max(0, int(round((vol_max - float(r.get("volume", 0))) * 10)))
            tono = float(r.get("tune", 0)) + 100.0 * float(r.get("transpose", 0))
            gruesa, fina = int(tono // 100) if tono >= 0 else -int((-tono) // 100), 0
            fina = int(round(tono - gruesa * 100))
            if fina > 99:
                gruesa, fina = gruesa + 1, fina - 100
            if fina < -99:
                gruesa, fina = gruesa - 1, fina + 100
            for idx, pan in indices[ruta]:
                g = [(S.G_TECLAS, (hi << 8) | lo), (S.G_VEL, (vhi << 8) | vlo)]
                if pan:
                    g.append((S.G_PAN, pan))
                g += [(S.G_SOLTAR, S.timecents(float(r.get("ampeg_release", a.release)))), (S.G_ATENUACION, atenuacion),
                      (S.G_MODO_LOOP, 0), (S.G_TONO_RAIZ, raiz)]
                if gruesa:
                    g.append((S.G_AFIN_GRUESA, gruesa))
                if fina:
                    g.append((S.G_AFIN_FINA, fina))
                g.append((S.G_MUESTRA, idx))
                zonas.append(g)
    b.instrumentos.append((a.titulo[:19], zonas))
    b.presets.append((a.titulo[:19], 0))
    b.escribir(a.salida)
    print("escrito", a.salida, f"{os.path.getsize(a.salida) / 1e6:.0f} MB, {len(b.muestras)} muestras, {len(zonas)} zonas")


if __name__ == "__main__":
    main()
