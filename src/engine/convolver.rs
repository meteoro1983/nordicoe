//! Convolución particionada uniforme (overlap-save en el dominio de la frecuencia) para la reverb de resorte del órgano.
//!
//! * FFT radix-2 propia (sin dependencias: el motor se compila y se prueba con `rustc` solo).
//! * Bloque fijo de `B` muestras (512 por defecto). Con un IR de ~2,2 s a 48 kHz son ~200 particiones; cada bloque cuesta
//!   2 FFT más ~200 productos complejos por bin, mucho menos que la convolución en el tiempo.
//! * **Latencia de un bloque** (512 muestras ≈ 10,7 ms) en la rama mojada; la seca no se toca, y un resorte real ya tarda ~25-35 ms en responder.
//! * Cero reservas de memoria al procesar: todo se arma en `cargar_ir` (fuera del hilo de audio).
//!
//! También: lector de WAV (PCM 16/24/32 y float 32), remuestreador con filtro (los IR de 192 kHz), preparación del IR
//! (remuestrear, truncar con fundido, normalizar energía), IR sintético de prueba y el «excitador» del tanque (pasaaltos + micro-saturación).

use std::f32::consts::{PI, TAU};

/// Tamaño de bloque de la reverb de resorte.
pub const BLOQUE: usize = 512;

// ───────────────────────────── FFT ─────────────────────────────

pub struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
}

impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 4);
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let cos = (0..n / 2).map(|k| (TAU * k as f32 / n as f32).cos()).collect();
        let sin = (0..n / 2).map(|k| (TAU * k as f32 / n as f32).sin()).collect();
        Self { n, cos, sin, rev }
    }

    /// Transformada en el lugar. `inversa` invierte el signo del exponente y NO divide por n.
    pub fn transformar(&self, re: &mut [f32], im: &mut [f32], inversa: bool) {
        let n = self.n;
        for i in 0..n {
            let j = self.rev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let signo = if inversa { 1.0 } else { -1.0 };
        let mut len = 2;
        while len <= n {
            let paso = n / len;
            let mitad = len / 2;
            let mut i = 0;
            while i < n {
                for j in 0..mitad {
                    let (wr, wi) = (self.cos[j * paso], signo * self.sin[j * paso]);
                    let (a, b) = (i + j, i + j + mitad);
                    let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
                i += len;
            }
            len <<= 1;
        }
    }
}

// ───────────────────────────── convolución ─────────────────────────────

pub struct Convolver {
    b: usize,
    fft: Fft,
    partes: usize,
    ir_re: Vec<f32>,
    ir_im: Vec<f32>,
    fdl_re: Vec<f32>,
    fdl_im: Vec<f32>,
    cabeza: usize,
    entrada: Vec<f32>,
    salida: Vec<f32>,
    pos: usize,
    re: Vec<f32>,
    im: Vec<f32>,
    acc_re: Vec<f32>,
    acc_im: Vec<f32>,
}

impl Convolver {
    pub fn new(b: usize) -> Self {
        let mut c = Self {
            b,
            fft: Fft::new(2 * b),
            partes: 1,
            ir_re: Vec::new(),
            ir_im: Vec::new(),
            fdl_re: Vec::new(),
            fdl_im: Vec::new(),
            cabeza: 0,
            entrada: vec![0.0; 2 * b],
            salida: vec![0.0; b],
            pos: 0,
            re: vec![0.0; 2 * b],
            im: vec![0.0; 2 * b],
            acc_re: vec![0.0; b + 1],
            acc_im: vec![0.0; b + 1],
        };
        c.cargar_ir(&[1.0]);
        c
    }

    /// Calcula los espectros de las particiones del IR (reserva memoria: fuera del hilo de audio).
    pub fn cargar_ir(&mut self, ir: &[f32]) {
        let b = self.b;
        let partes = ir.len().div_ceil(b).max(1);
        self.partes = partes;
        self.ir_re = vec![0.0; partes * (b + 1)];
        self.ir_im = vec![0.0; partes * (b + 1)];
        self.fdl_re = vec![0.0; partes * (b + 1)];
        self.fdl_im = vec![0.0; partes * (b + 1)];
        for k in 0..partes {
            self.re.fill(0.0);
            self.im.fill(0.0);
            let desde = k * b;
            let hasta = (desde + b).min(ir.len());
            if desde < ir.len() {
                self.re[..hasta - desde].copy_from_slice(&ir[desde..hasta]);
            }
            self.fft.transformar(&mut self.re, &mut self.im, false);
            self.ir_re[k * (b + 1)..(k + 1) * (b + 1)].copy_from_slice(&self.re[..=b]);
            self.ir_im[k * (b + 1)..(k + 1) * (b + 1)].copy_from_slice(&self.im[..=b]);
        }
        self.reset();
    }

    pub fn reset(&mut self) {
        self.fdl_re.fill(0.0);
        self.fdl_im.fill(0.0);
        self.entrada.fill(0.0);
        self.salida.fill(0.0);
        self.pos = 0;
        self.cabeza = 0;
    }

    /// Una muestra de entrada → una de salida, con `b` muestras de latencia.
    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        self.entrada[self.b + self.pos] = x;
        let y = self.salida[self.pos];
        self.pos += 1;
        if self.pos == self.b {
            self.bloque();
            self.pos = 0;
        }
        y
    }

    fn bloque(&mut self) {
        let (b, partes) = (self.b, self.partes);
        let ancho = b + 1;
        self.re.copy_from_slice(&self.entrada);
        self.im.fill(0.0);
        self.fft.transformar(&mut self.re, &mut self.im, false);
        // La línea de retardo de espectros: la entrada más nueva queda en `cabeza`.
        self.cabeza = (self.cabeza + partes - 1) % partes;
        self.fdl_re[self.cabeza * ancho..(self.cabeza + 1) * ancho].copy_from_slice(&self.re[..=b]);
        self.fdl_im[self.cabeza * ancho..(self.cabeza + 1) * ancho].copy_from_slice(&self.im[..=b]);
        self.acc_re.fill(0.0);
        self.acc_im.fill(0.0);
        for k in 0..partes {
            let idx = (self.cabeza + k) % partes;
            let (fr, fi) = (&self.fdl_re[idx * ancho..(idx + 1) * ancho], &self.fdl_im[idx * ancho..(idx + 1) * ancho]);
            let (hr, hi) = (&self.ir_re[k * ancho..(k + 1) * ancho], &self.ir_im[k * ancho..(k + 1) * ancho]);
            for j in 0..ancho {
                self.acc_re[j] += fr[j] * hr[j] - fi[j] * hi[j];
                self.acc_im[j] += fr[j] * hi[j] + fi[j] * hr[j];
            }
        }
        // Espectro completo por simetría hermítica y vuelta al tiempo.
        self.re[..=b].copy_from_slice(&self.acc_re);
        self.im[..=b].copy_from_slice(&self.acc_im);
        for k in 1..b {
            self.re[2 * b - k] = self.acc_re[k];
            self.im[2 * b - k] = -self.acc_im[k];
        }
        self.fft.transformar(&mut self.re, &mut self.im, true);
        let esc = 1.0 / (2 * b) as f32;
        for i in 0..b {
            self.salida[i] = self.re[b + i] * esc;
        }
        self.entrada.copy_within(b.., 0);
    }

    pub fn partes(&self) -> usize {
        self.partes
    }
}

// ───────────────────────────── IR: lectura y preparación ─────────────────────────────

/// Lee un WAV (PCM de 16/24/32 bits o float de 32) y devuelve (mono promediado, frecuencia de muestreo).
pub fn leer_wav(bytes: &[u8]) -> Option<(Vec<f32>, f32)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let u16le = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32le = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (mut fmt, mut canales, mut sr, mut bits) = (0u16, 0usize, 0u32, 0u16);
    let mut pos = 12;
    let mut datos: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let n = u32le(pos + 4) as usize;
        let cuerpo = pos + 8;
        if id == b"fmt " && cuerpo + 16 <= bytes.len() {
            fmt = u16le(cuerpo);
            canales = u16le(cuerpo + 2) as usize;
            sr = u32le(cuerpo + 4);
            bits = u16le(cuerpo + 14);
            if fmt == 0xFFFE && n >= 26 && cuerpo + 26 <= bytes.len() {
                fmt = u16le(cuerpo + 24); // subformato de WAVE_FORMAT_EXTENSIBLE
            }
        } else if id == b"data" {
            datos = Some(&bytes[cuerpo..(cuerpo + n).min(bytes.len())]);
        }
        pos = cuerpo + n + (n & 1);
    }
    let datos = datos?;
    if canales == 0 || sr == 0 {
        return None;
    }
    let ancho = (bits / 8) as usize;
    if !matches!((fmt, bits), (1, 16) | (1, 24) | (1, 32) | (3, 32)) {
        return None;
    }
    let cuadros = datos.len() / (ancho * canales);
    let mut mono = Vec::with_capacity(cuadros);
    for f in 0..cuadros {
        let mut suma = 0.0f32;
        for c in 0..canales {
            let o = (f * canales + c) * ancho;
            suma += match (fmt, bits) {
                (1, 16) => i16::from_le_bytes([datos[o], datos[o + 1]]) as f32 / 32768.0,
                (1, 24) => (i32::from_le_bytes([0, datos[o], datos[o + 1], datos[o + 2]]) >> 8) as f32 / 8_388_608.0,
                (1, 32) => i32::from_le_bytes([datos[o], datos[o + 1], datos[o + 2], datos[o + 3]]) as f32 / 2_147_483_648.0,
                _ => f32::from_le_bytes([datos[o], datos[o + 1], datos[o + 2], datos[o + 3]]),
            };
        }
        mono.push(suma / canales as f32);
    }
    Some((mono, sr as f32))
}

/// Remuestrea con un sinc ventaneado (Hann, 24 cruces por cero); si baja la frecuencia, filtra antes para no plegar.
pub fn remuestrear(x: &[f32], sr_in: f32, sr_out: f32) -> Vec<f32> {
    if (sr_in - sr_out).abs() < 0.5 || x.is_empty() {
        return x.to_vec();
    }
    let razon = sr_out / sr_in;
    let corte = razon.min(1.0) * 0.96; // frecuencia de corte relativa a la de entrada (1 = Nyquist de entrada ×… )
    let mitad = 24.0 / corte.max(1e-3) / 2.0;
    let n_out = (x.len() as f32 * razon).floor() as usize;
    let mut y = vec![0.0f32; n_out];
    for (n, v) in y.iter_mut().enumerate() {
        let t = n as f32 / razon;
        let desde = (t - mitad).ceil().max(0.0) as usize;
        let hasta = ((t + mitad).floor() as usize).min(x.len() - 1);
        let mut acc = 0.0f32;
        let mut k = desde;
        while k <= hasta {
            let d = k as f32 - t;
            let s = if d.abs() < 1e-6 { 1.0 } else { (PI * corte * d).sin() / (PI * corte * d) };
            let ventana = 0.5 + 0.5 * (PI * d / mitad).cos();
            acc += x[k] * s * ventana;
            k += 1;
        }
        *v = acc * corte;
    }
    y
}

/// Deja el IR listo para la frecuencia del proyecto: remuestrea, trunca a `max_s` con fundido de salida y normaliza la energía
/// (raíz de la suma de cuadrados = 1) para que la mezcla sea comparable entre IR.
pub fn preparar_ir(ir: &[f32], sr_in: f32, sr_out: f32, max_s: f32) -> Vec<f32> {
    let max_in = ((max_s * sr_in) as usize + 64).min(ir.len());
    let mut y = remuestrear(&ir[..max_in], sr_in, sr_out);
    let max_n = (max_s * sr_out) as usize;
    if y.len() > max_n {
        y.truncate(max_n);
    }
    let fade = (y.len() / 8).max(16).min(y.len());
    let n = y.len();
    for i in 0..fade {
        let g = 0.5 + 0.5 * (PI * i as f32 / fade as f32).cos();
        y[n - fade + i] *= g;
    }
    let energia: f32 = y.iter().map(|v| v * v).sum::<f32>().sqrt();
    if energia > 1e-12 {
        for v in y.iter_mut() {
            *v /= energia;
        }
    }
    y
}

/// IR de prueba de un resorte: 30 ms de retardo físico, ruido blanco con decaimiento exponencial (T60 = `t60` s) y una cadena de 40
/// pasatodo de primer orden que dispersa las frecuencias (el «chirp» del resorte). Determinista (`semilla`).
pub fn ir_sintetico(sr: f32, t60: f32, semilla: u32) -> Vec<f32> {
    let n = (2.2 * sr) as usize;
    let pre = (0.030 * sr) as usize;
    let mut r = semilla.wrapping_mul(2_654_435_761).wrapping_add(12345);
    let mut y = vec![0.0f32; n];
    for (i, v) in y.iter_mut().enumerate().skip(pre) {
        r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let ruido = (r >> 8) as f32 / 8_388_608.0 - 1.0;
        *v = ruido * (-6.9 * (i - pre) as f32 / (t60 * sr)).exp();
    }
    let mut x1 = [0.0f32; 40];
    let mut y1 = [0.0f32; 40];
    for v in y.iter_mut() {
        let mut s = *v;
        for k in 0..40 {
            let o = -0.62 * s + x1[k] + 0.62 * y1[k];
            x1[k] = s;
            y1[k] = o;
            s = o;
        }
        *v = s;
    }
    // Pasabajos suave: un resorte no tiene agudos largos.
    let mut lp = 0.0f32;
    let a = 1.0 - (-TAU * 3800.0 / sr).exp();
    for v in y.iter_mut() {
        lp += a * (*v - lp);
        *v = lp;
    }
    y
}

// ───────────────────────────── excitador del tanque ─────────────────────────────

/// El pequeño transformador que excita el resorte: no deja pasar los graves profundos del órgano (pasaaltos suave de ~120 Hz) y
/// satura apenas (tanh) con las notas fuertes.
#[derive(Clone, Copy)]
pub struct Excitador {
    x1: f32,
    y1: f32,
    r: f32,
}

impl Excitador {
    pub fn new(sr: f32) -> Self {
        Self { x1: 0.0, y1: 0.0, r: (-TAU * 120.0 / sr).exp() }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let hp = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = hp;
        (hp * 1.6).tanh() / 1.6
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    // Cuenta las reservas de memoria de CADA hilo (los tests corren en paralelo).
    thread_local! {
        static RESERVAS: Cell<u64> = const { Cell::new(0) };
    }
    struct Contador;
    unsafe impl GlobalAlloc for Contador {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let _ = RESERVAS.try_with(|c| c.set(c.get() + 1));
            System.alloc(l)
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            System.dealloc(p, l)
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            let _ = RESERVAS.try_with(|c| c.set(c.get() + 1));
            System.realloc(p, l, n)
        }
    }
    #[global_allocator]
    static A: Contador = Contador;

    fn alea(n: usize, semilla: u32) -> Vec<f32> {
        let mut r = semilla;
        (0..n)
            .map(|_| {
                r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (r >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect()
    }

    #[test]
    fn la_fft_reconstruye_y_encuentra_el_tono() {
        let n = 1024;
        let f = Fft::new(n);
        let x: Vec<f32> = (0..n).map(|i| (TAU * 64.0 * i as f32 / n as f32).sin()).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        f.transformar(&mut re, &mut im, false);
        let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
        assert!(mag(64) > 0.49 * n as f32 && mag(10) < 1e-2 * n as f32, "tono en el bin 64");
        f.transformar(&mut re, &mut im, true);
        let err = re.iter().zip(&x).map(|(a, b)| (a / n as f32 - b).abs()).fold(0.0f32, f32::max);
        assert!(err < 1e-4, "ida y vuelta: {err}");
    }

    #[test]
    fn la_convolucion_por_bloques_da_lo_mismo_que_la_directa_con_un_bloque_de_latencia() {
        let b = 256;
        let ir = alea(3000, 1);
        let x = alea(12_000, 2);
        let mut c = Convolver::new(b);
        c.cargar_ir(&ir);
        let y: Vec<f32> = x.iter().map(|v| c.process_sample(*v)).collect();
        // Referencia en el tiempo, retrasada un bloque.
        let mut peor = 0.0f32;
        for n in b..x.len() {
            let m = n - b;
            let mut acc = 0.0f32;
            for (k, h) in ir.iter().enumerate() {
                if m >= k {
                    acc += h * x[m - k];
                }
            }
            peor = peor.max((acc - y[n]).abs());
        }
        assert!(peor < 5e-3, "diferencia máxima con la convolución directa: {peor}");
    }

    #[test]
    fn el_cruce_de_bloques_no_hace_clicks() {
        // Senoide por un IR corto (un solo eco): la salida tiene que ser una senoide limpia, sin saltos en los bordes de bloque.
        let b = 512;
        let mut ir = vec![0.0f32; 700];
        ir[0] = 0.5;
        ir[300] = 0.25;
        let mut c = Convolver::new(b);
        c.cargar_ir(&ir);
        let n = 20 * b;
        let y: Vec<f32> = (0..n).map(|i| c.process_sample((TAU * 440.0 * i as f32 / 48_000.0).sin())).collect();
        let tramo = &y[4 * b..];
        // En una senoide pura de 440 Hz con amplitud ≤ 0,75, la derivada segunda discreta es pequeña; un click la dispararía.
        let mut mx = 0.0f32;
        for w in tramo.windows(3) {
            mx = mx.max((w[0] - 2.0 * w[1] + w[2]).abs());
        }
        assert!(mx < 0.01, "salto de la derivada segunda: {mx}");
    }

    #[test]
    fn un_impulso_sale_retrasado_exactamente_un_bloque() {
        let b = 128;
        let mut c = Convolver::new(b);
        c.cargar_ir(&[1.0]);
        let mut y = vec![0.0f32; 4 * b];
        for (i, v) in y.iter_mut().enumerate() {
            *v = c.process_sample(if i == 10 { 1.0 } else { 0.0 });
        }
        let pico = y.iter().cloned().enumerate().fold((0, 0.0f32), |m, (i, v)| if v.abs() > m.1 { (i, v.abs()) } else { m });
        assert_eq!(pico.0, 10 + b);
        assert!((pico.1 - 1.0).abs() < 1e-4);
    }

    #[test]
    fn procesar_no_reserva_memoria() {
        let mut c = Convolver::new(BLOQUE);
        c.cargar_ir(&ir_sintetico(48_000.0, 1.8, 3));
        let mut e = Excitador::new(48_000.0);
        let x = alea(48_000, 5);
        for v in x.iter().take(2000) {
            c.process_sample(e.process(*v)); // calentamiento
        }
        RESERVAS.with(|r| r.set(0));
        let mut s = 0.0f32;
        for v in x.iter() {
            s += c.process_sample(e.process(*v));
        }
        let reservas = RESERVAS.with(|r| r.get());
        assert_eq!(reservas, 0, "el procesamiento hizo {reservas} reservas de memoria");
        assert!(s.is_finite());
    }

    #[test]
    fn el_ir_sintetico_es_estable_y_la_cola_decae() {
        let ir = preparar_ir(&ir_sintetico(48_000.0, 1.8, 7), 48_000.0, 48_000.0, 2.2);
        assert!(ir.iter().all(|v| v.is_finite()));
        let energia = |a: usize, b: usize| ir[a..b].iter().map(|v| v * v).sum::<f32>();
        assert!((energia(0, ir.len()) - 1.0).abs() < 1e-3, "energía normalizada");
        assert!(energia(0, 24_000) > 4.0 * energia(72_000, ir.len()), "la cola tiene que ser mucho más débil que el comienzo");
        assert!(ir[..1000].iter().all(|v| v.abs() < 1e-6), "los primeros 20 ms son el retardo físico");
        let mut c = Convolver::new(BLOQUE);
        c.cargar_ir(&ir);
        let x = alea(96_000, 9);
        let y: Vec<f32> = x.iter().map(|v| c.process_sample(*v)).collect();
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        let (rx, ry) = (rms(&x[48_000..]), rms(&y[48_000..]));
        assert!(ry > 0.4 * rx && ry < 2.5 * rx, "con energía unitaria el nivel mojado ≈ el de entrada ({rx} contra {ry})");
    }

    #[test]
    fn remuestrear_conserva_un_tono_y_corta_lo_que_no_cabe() {
        let sr_in = 192_000.0;
        let x: Vec<f32> = (0..96_000).map(|i| (TAU * 1000.0 * i as f32 / sr_in).sin() + (TAU * 60_000.0 * i as f32 / sr_in).sin()).collect();
        let y = remuestrear(&x, sr_in, 48_000.0);
        assert!((y.len() as f32 - 24_000.0).abs() < 2.0);
        let tramo = &y[2000..22_000];
        let nivel = |f: f32| {
            let w = TAU * f / 48_000.0;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, v) in tramo.iter().enumerate() {
                re += *v as f64 * (w as f64 * i as f64).cos();
                im += *v as f64 * (w as f64 * i as f64).sin();
            }
            2.0 * (re * re + im * im).sqrt() / tramo.len() as f64
        };
        assert!((nivel(1000.0) - 1.0).abs() < 0.05, "el tono de 1 kHz debe conservarse: {}", nivel(1000.0));
        // 60 kHz no existe a 48 kHz: tiene que quedar filtrado y no plegado (60 kHz se plegaría a 12 kHz).
        assert!(nivel(12_000.0) < 0.02, "plegado: {}", nivel(12_000.0));
    }

    #[test]
    fn el_lector_de_wav_entiende_16_y_24_bits_y_float() {
        let armar = |fmt: u16, bits: u16, canales: u16, sr: u32, datos: &[u8]| {
            let mut v = Vec::new();
            v.extend_from_slice(b"RIFF");
            v.extend_from_slice(&((36 + datos.len()) as u32).to_le_bytes());
            v.extend_from_slice(b"WAVEfmt ");
            v.extend_from_slice(&16u32.to_le_bytes());
            v.extend_from_slice(&fmt.to_le_bytes());
            v.extend_from_slice(&canales.to_le_bytes());
            v.extend_from_slice(&sr.to_le_bytes());
            v.extend_from_slice(&(sr * canales as u32 * bits as u32 / 8).to_le_bytes());
            v.extend_from_slice(&(canales * bits / 8).to_le_bytes());
            v.extend_from_slice(&bits.to_le_bytes());
            v.extend_from_slice(b"data");
            v.extend_from_slice(&(datos.len() as u32).to_le_bytes());
            v.extend_from_slice(datos);
            v
        };
        let d16: Vec<u8> = [16384i16, -16384, 8192, 8192].iter().flat_map(|v| v.to_le_bytes()).collect();
        let (m, sr) = leer_wav(&armar(1, 16, 2, 44_100, &d16)).unwrap();
        assert_eq!(sr, 44_100.0);
        assert!((m[0] - 0.0).abs() < 1e-6 && (m[1] - 0.25).abs() < 1e-6, "{m:?}");
        let d24: Vec<u8> = [4_194_304i32, -4_194_304].iter().flat_map(|v| v.to_le_bytes()[..3].to_vec()).collect();
        let (m, _) = leer_wav(&armar(1, 24, 1, 48_000, &d24)).unwrap();
        assert!((m[0] - 0.5).abs() < 1e-6 && (m[1] + 0.5).abs() < 1e-6, "{m:?}");
        let df: Vec<u8> = [0.25f32, -0.75].iter().flat_map(|v| v.to_le_bytes()).collect();
        let (m, _) = leer_wav(&armar(3, 32, 1, 192_000, &df)).unwrap();
        assert!((m[0] - 0.25).abs() < 1e-6 && (m[1] + 0.75).abs() < 1e-6);
        assert!(leer_wav(b"no es un wav").is_none());
    }

    #[test]
    fn el_excitador_quita_los_graves_profundos_y_no_explota() {
        let sr = 48_000.0;
        let mut e = Excitador::new(sr);
        let nivel = |f: f32| {
            let mut e = Excitador::new(sr);
            let y: Vec<f32> = (0..48_000).map(|i| e.process(0.1 * (TAU * f * i as f32 / sr).sin())).collect();
            (y[24_000..].iter().map(|v| v * v).sum::<f32>() / 24_000.0).sqrt()
        };
        assert!(nivel(40.0) < 0.4 * nivel(1000.0), "los graves profundos tienen que quedar bajos");
        assert!(e.process(10.0).abs() < 1.0 && e.process(-10.0).abs() < 1.0, "saturación acotada");
    }
}
