"""Compara por audio el piano de NORDICOe con una referencia (Pianoteq 9) sobre la grilla
do 2–6 × tres fuerzas. Solo mide el audio de salida (sin ingeniería inversa).

    python -I analisis_piano.py <carpeta con los wav> <prefijo_ref> <prefijo_nuestro>

Mide por archivo: nivel pico/RMS, ataque, centroide espectral (brillo) al principio y más tarde,
pendiente de las parciales (dB por parcial), inarmonicidad B estimada, caída (dB/s) en la parte
sostenida, caída tras soltar y ancho estéreo. Escribe una tabla en Markdown por pantalla.
"""
import struct
import sys
import numpy as np

SR = 48000


def leer_wav(ruta):
    with open(ruta, 'rb') as f:
        d = f.read()
    pos = 12
    fmt = None
    while pos < len(d):
        idc = d[pos:pos + 4]
        n = struct.unpack('<I', d[pos + 4:pos + 8])[0]
        if idc == b'fmt ':
            fmt = struct.unpack('<HHIIHH', d[pos + 8:pos + 24])
        elif idc == b'data':
            datos = d[pos + 8:pos + 8 + n]
            break
        pos += 8 + n + (n & 1)
    tag, canales, sr, _, _, bits = fmt
    if tag == 3 or (tag == 0xFFFE and bits == 32):
        x = np.frombuffer(datos, dtype='<f4').astype(np.float64)
    elif bits == 16:
        x = np.frombuffer(datos, dtype='<i2').astype(np.float64) / 32768.0
    else:
        raise ValueError('formato no soportado %s' % (fmt,))
    x = x.reshape(-1, canales)
    return x, sr


def db(v):
    return 20 * np.log10(max(v, 1e-12))


def f_nota(n):
    return 440.0 * 2 ** ((n - 69) / 12.0)


def espectro(x, i0, dur, sr):
    seg = x[i0:i0 + int(dur * sr)]
    w = np.hanning(len(seg))
    nfft = 1 << int(np.ceil(np.log2(len(seg) * 4)))
    X = np.abs(np.fft.rfft(seg * w, nfft)) / (w.sum() / 2)
    return X, np.fft.rfftfreq(nfft, 1.0 / sr)


def parciales(x, i0, nota, sr, kmax=24):
    """Amplitud (dB) y frecuencia de las parciales k=1..kmax y ajuste de B (inarmonicidad)."""
    X, fr = espectro(x, i0 + int(0.05 * sr), 1.2, sr)
    f0 = f_nota(nota)
    # f0 real: pico cerca de la nominal (±60 cents)
    lo, hi = f0 * 2 ** (-60 / 1200), f0 * 2 ** (60 / 1200)
    m = (fr > lo) & (fr < hi)
    f1 = fr[m][np.argmax(X[m])] if m.any() else f0
    amps, frs = [], []
    for k in range(1, kmax + 1):
        fk = k * f1 * np.sqrt(1 + 4e-4 * k * k)  # semilla; ventana ancha
        ancho = max(f1 * 0.06 * k ** 0.5, 6.0)
        m = (fr > fk - ancho) & (fr < fk + ancho)
        if not m.any() or fk > 0.45 * sr:
            break
        j = np.argmax(X[m])
        frs.append(fr[m][j])
        amps.append(db(X[m][j]))
    frs, amps = np.array(frs), np.array(amps)
    ks = np.arange(1, len(frs) + 1)
    # fk/(k f1) = sqrt(1+B k^2)  →  (fk/(k f1))^2 - 1 = B k^2
    r = (frs / (ks * frs[0])) ** 2 - 1
    B = float(np.polyfit(ks[: min(len(ks), 12)] ** 2, r[: min(len(ks), 12)], 1)[0]) if len(ks) > 3 else float('nan')
    return f1, ks, amps, B


def analizar(ruta, nota):
    x, sr = leer_wav(ruta)
    m = x.mean(axis=1)
    umbral = 10 ** (-70 / 20)
    i0 = int(np.argmax(np.abs(m) > max(umbral, np.abs(m).max() * 1e-3)))
    pico = db(np.abs(x).max())
    rms1 = db(np.sqrt(np.mean(m[i0:i0 + sr] ** 2)))
    # ataque: tiempo hasta el 90 % del pico de la envolvente de 2 ms
    paso = int(0.002 * sr)
    env = np.array([np.abs(m[i:i + paso]).max() for i in range(i0, i0 + int(0.6 * sr), paso)])
    t_pico = float(np.argmax(env) * 0.002)
    # brillo: centroide 0–20 ms… se usa 0.05–0.25 s y 1–2 s
    def centroide(a, b):
        X, fr = espectro(m, i0 + int(a * sr), b - a, sr)
        return float((X * fr).sum() / max(X.sum(), 1e-12))
    c_ini, c_tarde = centroide(0.02, 0.25), centroide(1.0, 2.0)
    f1, ks, amps, B = parciales(m, i0, nota, sr)
    pend = float(np.polyfit(np.log2(ks[:12]), amps[:12], 1)[0]) if len(ks) >= 6 else float('nan')
    # caída sostenida: pendiente en dB/s del RMS de 50 ms entre 0.5 y 4 s tras el ataque
    ventana = int(0.05 * sr)
    tt, nv = [], []
    for t in np.arange(0.5, 4.0, 0.05):
        i = i0 + int(t * sr)
        nv.append(db(np.sqrt(np.mean(m[i:i + ventana] ** 2))))
        tt.append(t)
    caida = float(np.polyfit(tt, nv, 1)[0])
    # tras soltar (la nota se suelta 5.0 s después del ataque): nivel a 0.1 y 0.6 s relativo al instante de soltar
    def nivel_en(t):
        i = i0 + int(t * sr)
        return db(np.sqrt(np.mean(m[i:i + ventana] ** 2)))
    n_antes = nivel_en(4.95)
    suelta = nivel_en(5.0 + 0.5) - n_antes
    # ancho estéreo: correlación L/R en 0.1–2 s
    a = x[i0 + int(0.1 * sr): i0 + 2 * sr]
    corr = float(np.corrcoef(a[:, 0], a[:, 1])[0, 1]) if a.std() > 0 else 1.0
    # ruido de ataque: energía >5 kHz en los primeros 30 ms respecto de 0.3–0.6 s
    def alta(a, b):
        X, fr = espectro(m, i0 + int(a * sr), b - a, sr)
        return db(np.sqrt((X[fr > 5000] ** 2).sum()))
    ruido = alta(0.0, 0.03) - alta(0.3, 0.33)
    return dict(pico=pico, rms=rms1, t_pico=t_pico * 1000, c_ini=c_ini, c_tarde=c_tarde, pend=pend, B=B, caida=caida, suelta=suelta, corr=corr, ruido=ruido, f1=f1, amps=amps, ks=ks)


def main():
    carpeta, pref_ref, pref_nos = sys.argv[1], sys.argv[2], sys.argv[3]
    filas = []
    for nota in (36, 48, 60, 72, 84):
        for vel in (35, 80, 120):
            r = analizar('%s/%s_n%d_v%d.wav' % (carpeta, pref_ref, nota, vel), nota)
            n = analizar('%s/%s_n%d_v%d.wav' % (carpeta, pref_nos, nota, vel), nota)
            filas.append((nota, vel, r, n))
    print('| nota | vel | pico dB (ref/nos) | ataque ms | brillo ini Hz | brillo 1-2 s Hz | pend. dB/oct | B (x1e-4) | caída dB/s | suelta dB | ruido ataque dB | L/R |')
    print('|---|---|---|---|---|---|---|---|---|---|---|---|')
    for nota, vel, r, n in filas:
        def par(k, fmt='%.1f', esc=1.0):
            return (fmt + ' / ' + fmt) % (r[k] * esc, n[k] * esc)
        print('| %d | %d | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |' % (nota, vel, par('pico'), par('t_pico', '%.0f'), par('c_ini', '%.0f'), par('c_tarde', '%.0f'), par('pend'), par('B', '%.1f', 1e4), par('caida'), par('suelta'), par('ruido'), par('corr', '%.2f')))
    # nivel relativo entre fuerzas (dB) y brillo vs fuerza, para cada nota
    print()
    print('| nota | rango dinámico pico v120-v35 (ref / nos) | brillo ini v120/v35 (ref / nos) |')
    print('|---|---|---|')
    for nota in (36, 48, 60, 72, 84):
        g = {v: (r, n) for (nn, v, r, n) in filas if nn == nota}
        print('| %d | %.1f / %.1f | %.2f / %.2f |' % (nota, g[120][0]['rms'] - g[35][0]['rms'], g[120][1]['rms'] - g[35][1]['rms'], g[120][0]['c_ini'] / g[35][0]['c_ini'], g[120][1]['c_ini'] / g[35][1]['c_ini']))
    # perfil de parciales (nota 60, vel 80)
    print()
    for nota in (36, 60, 84):
        for vel in (80,):
            r = [f for f in filas if f[0] == nota and f[1] == vel][0]
            ar, an = r[2]['amps'], r[3]['amps']
            kmax = min(len(ar), len(an), 16)
            print('parciales nota %d vel %d (dB relativo a la 1ª) ref: %s' % (nota, vel, ' '.join('%.0f' % (a - ar[0]) for a in ar[:kmax])))
            print('parciales nota %d vel %d (dB relativo a la 1ª) nos: %s' % (nota, vel, ' '.join('%.0f' % (a - an[0]) for a in an[:kmax])))


if __name__ == '__main__':
    main()
