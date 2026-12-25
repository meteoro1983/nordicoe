"""Prepara los 8 IR del Leslie («Rotary L 984» de la IR-Library de Conner / itsmusician, licencia MIT) para el motor.

Cada IR se recorta desde el golpe directo (los ~31 ms anteriores son silencio de captura), se limita a TAPS muestras (≈ 5,8 ms a
44,1 kHz) con una ventana Hann de salida en el último cuarto y se escala con UNA sola ganancia común a los 8 (así se conservan
las diferencias de nivel entre ángulos): la respuesta media entre 300 Hz y 3 kHz de los 8 ángulos queda en 1.
Salida: assets/ir/rotary984_8x256.f32  = 8 ángulos × 2 canales (L, R) × TAPS float32 little-endian, ángulos N, NE, E, SE, S, SW, O, NO.

    python -I preparar_ir_rotary.py
"""
import os
import wave

import numpy as np

AQUI = os.path.dirname(os.path.abspath(__file__))
IRDIR = os.path.normpath(os.path.join(AQUI, "..", "..", "referencias", "ir", "rotary_984"))
SALIDA = os.path.normpath(os.path.join(AQUI, "..", "assets", "ir"))
NOMBRES = ["1 (N)", "2 (NE)", "3 (E)", "4 (SE)", "5 (S)", "6 (SW)", "7 (W)", "8 (NW)"]
TAPS = 256


def leer(ruta):
    w = wave.open(ruta)
    n, nc = w.getnframes(), w.getnchannels()
    raw = np.frombuffer(w.readframes(n), dtype=np.uint8).reshape(n, nc, 3)
    v = raw[:, :, 0].astype(np.int32) | (raw[:, :, 1].astype(np.int32) << 8) | (raw[:, :, 2].astype(np.int32) << 16)
    v = np.where(v >= 1 << 23, v - (1 << 24), v) / float(1 << 23)
    return v


def main():
    irs = []
    for n in NOMBRES:
        x = leer(os.path.join(IRDIR, f"Rotary L 984 Full {n}.wav"))
        m = np.abs(x).max(1)
        i0 = max(0, int(np.argmax(m > m.max() * 0.1)) - 12)  # un poco antes del golpe
        h = x[i0:i0 + TAPS].copy()
        if len(h) < TAPS:
            h = np.vstack([h, np.zeros((TAPS - len(h), 2))])
        ventana = np.ones(TAPS)
        k = TAPS // 4
        ventana[-k:] = 0.5 + 0.5 * np.cos(np.linspace(0, np.pi, k))
        irs.append(h * ventana[:, None])
    irs = np.array(irs)  # 8, TAPS, 2
    # una sola ganancia: respuesta media 300 Hz – 3 kHz de los 8 ángulos y dos canales = 1
    fr = np.fft.rfftfreq(4096, 1 / 44100)
    banda = (fr >= 300) & (fr <= 3000)
    medias = [np.sqrt(np.mean(np.abs(np.fft.rfft(irs[a, :, c], 4096))[banda] ** 2)) for a in range(8) for c in range(2)]
    g = 1.0 / np.mean(medias)
    irs *= g
    os.makedirs(SALIDA, exist_ok=True)
    datos = np.transpose(irs, (0, 2, 1)).astype("<f4")  # 8, 2, TAPS
    datos.tofile(os.path.join(SALIDA, "rotary984_8x256.f32"))
    print("ganancia común %.3f; escrito %s (%d bytes)" % (g, os.path.join(SALIDA, "rotary984_8x256.f32"), datos.nbytes))
    for a, n in enumerate(NOMBRES):
        espectro = np.abs(np.fft.rfft(irs[a].mean(1), 4096))
        print("%-7s nivel 300-3k: %+.1f dB | centroide %d Hz" % (n, 20 * np.log10(np.sqrt(np.mean(espectro[banda] ** 2))), (espectro ** 2 * fr).sum() / (espectro ** 2).sum()))


if __name__ == "__main__":
    main()
