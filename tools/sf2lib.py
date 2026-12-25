"""Escritor mínimo de SoundFont 2 para las herramientas de conversión de NORDICOe (solo numpy y la biblioteca estándar).
Sacado de convertir_mini_nord.py y generalizado: el creador y el comentario van en los metadatos del SF2."""
import math
import struct

import numpy as np

G_PAN, G_ATAQUE, G_SOLTAR, G_INSTRUMENTO, G_TECLAS, G_VEL, G_MUESTRA, G_MODO_LOOP, G_TONO_RAIZ, G_ATENUACION = 17, 34, 38, 41, 43, 44, 53, 54, 58, 48
G_AFIN_GRUESA, G_AFIN_FINA = 51, 52


def timecents(seg):
    return int(round(1200 * math.log2(seg)))


def chunk(i, datos):
    if len(datos) & 1:
        datos += b"\x00"
    return i + struct.pack("<I", len(datos)) + datos


def lista(tipo, partes):
    cuerpo = tipo + b"".join(partes)
    return b"LIST" + struct.pack("<I", len(cuerpo)) + cuerpo


def nombre(t, n):
    return t.encode("latin1", "replace")[: n - 1].ljust(n, b"\x00")


def gen(op, v):
    return struct.pack("<Hh", op, v)


class Banco:
    def __init__(self, titulo, comentario, creador="desconocido"):
        self.titulo, self.comentario, self.creador = titulo, comentario, creador
        self.muestras = []   # (nombre, datos int16, rate, raiz, ini_loop, fin_loop, tipo)
        self.instrumentos = []  # (nombre, [gens por zona])
        self.presets = []    # (nombre, indice_instrumento)

    def muestra(self, nom, datos, rate, raiz, lazo, tipo):
        self.muestras.append((nom, datos, rate, raiz, lazo, tipo))
        return len(self.muestras) - 1

    def escribir(self, ruta):
        # —— datos de audio: cada muestra seguida de 46 ceros
        pool, shdr, pos = [], b"", 0
        for nom, d, rate, raiz, lazo, tipo in self.muestras:
            n = len(d)
            ini_l, fin_l = (pos + lazo[0], pos + lazo[1]) if lazo else (pos, pos)
            shdr += nombre(nom, 20) + struct.pack("<5I", pos, pos + n, ini_l, fin_l, rate) + struct.pack("<BbHH", raiz, 0, 0, tipo)
            pool.append(d.astype("<i2").tobytes() + b"\x00" * 92)
            pos += n + 46
        shdr += nombre("EOS", 20) + struct.pack("<5I", 0, 0, 0, 0, 0) + struct.pack("<BbHH", 0, 0, 0, 1)
        # —— instrumentos y zonas
        inst, ibag, igen = b"", b"", b""
        ng = 0
        for i, (nom, zonas) in enumerate(self.instrumentos):
            inst += nombre(nom, 20) + struct.pack("<H", len(ibag) // 4)
            for gens in zonas:
                ibag += struct.pack("<HH", ng, 0)
                igen += b"".join(gen(o, v) for o, v in gens)
                ng += len(gens)
        inst += nombre("EOI", 20) + struct.pack("<H", len(ibag) // 4)
        ibag += struct.pack("<HH", ng, 0)
        igen += gen(0, 0)
        # —— presets (uno por sonido, apuntando a su instrumento)
        phdr, pbag, pgen = b"", b"", b""
        for k, (nom, ii) in enumerate(self.presets):
            phdr += nombre(nom, 20) + struct.pack("<HHHIII", k, 0, k, 0, 0, 0)
            pbag += struct.pack("<HH", k, 0)
            pgen += gen(G_INSTRUMENTO, ii)
        phdr += nombre("EOP", 20) + struct.pack("<HHHIII", 0, 0, len(self.presets), 0, 0, 0)
        pbag += struct.pack("<HH", len(self.presets), 0)
        pgen += gen(0, 0)
        info = [
            chunk(b"ifil", struct.pack("<HH", 2, 1)),
            chunk(b"isng", nombre("EMU8000", 8)),
            chunk(b"INAM", nombre(self.titulo, 64)),
            chunk(b"IENG", nombre(self.creador, 64)),
            chunk(b"ICMT", nombre(self.comentario, 255)),
            chunk(b"ISFT", nombre("NORDICOe sf2lib.py", 64)),
        ]
        pdta = [
            chunk(b"phdr", phdr), chunk(b"pbag", pbag), chunk(b"pmod", b"\x00" * 10), chunk(b"pgen", pgen),
            chunk(b"inst", inst), chunk(b"ibag", ibag), chunk(b"imod", b"\x00" * 10), chunk(b"igen", igen), chunk(b"shdr", shdr),
        ]
        cuerpo = lista(b"INFO", info) + lista(b"sdta", [chunk(b"smpl", b"".join(pool))]) + lista(b"pdta", pdta)
        with open(ruta, "wb") as f:
            f.write(b"RIFF" + struct.pack("<I", 4 + len(cuerpo)) + b"sfbk" + cuerpo)


