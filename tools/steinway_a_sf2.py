"""Versión acotada del Steinway B de VCSL (Versilian Community Sample Library, CC0) en SoundFont 2.

El original pesa 1,3 GB (muestras sin pedal y con pedal, tres capas de fuerza, hasta 35 s por nota, 24 bits). Esta versión:
  * usa solo las muestras SIN pedal (el pedal lo hace el sampler de NORDICOe) y el primer «round robin»;
  * conserva las 42 notas (una cada 3 semitonos como mucho) y las 3 capas de fuerza;
  * recorta la cola de cada nota según el registro (graves 10 s, medios 7 s, agudos 4 s) con fundido de salida;
  * pasa a 16 bits (estéreo, partido en dos mono con pan ±500 como pide SoundFont 2).
Las capas del original están NORMALIZADAS (misma sonoridad): se les devuelve el rango dinámico con una atenuación por capa.

    python -I steinway_a_sf2.py "<carpeta Grand Piano, Steinway B>" <salida.sf2>
"""
import os
import re
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sf2lib as S  # noqa: E402
from vsco_a_sf2 import decodificar  # noqa: E402

NOTAS = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}
# capa → (velocidad mínima, máxima, atenuación en décimas de dB)
CAPAS = {2: (1, 52, 110), 3: (53, 95, 55), 4: (96, 127, 0)}


def duracion(midi):
    return 10.0 if midi < 48 else (7.0 if midi < 72 else 4.0)


def suelta(midi):
    return 0.6 if midi < 48 else (0.35 if midi < 72 else 0.2)


def main():
    carpeta, salida = sys.argv[1], sys.argv[2]
    nosus = os.path.join(carpeta, "NoSus")
    b = S.Banco("Steinway B (VCSL, acotado)", "Steinway B de la Versilian Community Sample Library (CC0), versión acotada por NORDICOe: sin pedal, 3 capas, colas recortadas. No forma parte de NORDICOe.", "Versilian Studios (VCSL)")
    por_capa = {c: [] for c in CAPAS}
    for f in sorted(os.listdir(nosus)):
        m = re.search(r"_([A-G])(#?)(\d)_vl(\d)_rr(\d)\.wav$", f)
        if not m or int(m.group(5)) != 1 or int(m.group(4)) not in CAPAS:
            continue
        midi = (int(m.group(3)) + 1) * 12 + NOTAS[m.group(1).lower()] + (1 if m.group(2) else 0)
        por_capa[int(m.group(4))].append((midi, f))
    zonas = []
    for capa, lista in por_capa.items():
        lista.sort()
        vlo, vhi, att = CAPAS[capa]
        for i, (midi, f) in enumerate(lista):
            lo = 0 if i == 0 else (lista[i - 1][0] + midi) // 2 + 1
            hi = 127 if i == len(lista) - 1 else (midi + lista[i + 1][0]) // 2
            a, sr = decodificar(os.path.join(nosus, f))
            n = int(duracion(midi) * sr)
            if len(a) > n:
                fade = int(1.0 * sr)
                a = a[:n].copy()
                a[-fade:] *= np.linspace(1.0, 0.0, fade)[:, None]
            a = np.clip(a, -32768, 32767).astype(np.int16)
            for canal in range(2):
                idx = b.muestra(f"P{midi}v{capa}{'LR'[canal]}", np.ascontiguousarray(a[:, canal]), sr, midi, None, 4 if canal == 0 else 2)
                zonas.append([(S.G_TECLAS, (hi << 8) | lo), (S.G_VEL, (vhi << 8) | vlo), (S.G_PAN, -500 if canal == 0 else 500),
                              (S.G_SOLTAR, S.timecents(suelta(midi))), (S.G_ATENUACION, att), (S.G_MODO_LOOP, 0), (S.G_TONO_RAIZ, midi), (S.G_MUESTRA, idx)])
        print(f"capa {capa}: {len(lista)} notas")
    b.instrumentos.append(("Steinway B", zonas))
    b.presets.append(("Steinway B", 0))
    b.escribir(salida)
    print("escrito", salida, f"{os.path.getsize(salida) / 1e6:.0f} MB, {len(b.muestras)} muestras")


if __name__ == "__main__":
    main()
