//! Moldeador: la cadena de edición que se le pone a cualquier fuente de muestras (Rhodes, Wurlitzer, pianos, cuerdas…),
//! como el filtro, la saturación y los efectos de inserción de un Triton:
//!
//!   saturación → filtro pasabajos resonante → trémolo / autopan → coro → EQ de graves y agudos
//!
//! Con los valores por defecto es transparente (no toca el audio). Todos los controles van de 0 a 1.

use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Frecuencia de corte del pasabajos: 1 = abierto (20 kHz), 0 = 250 Hz (escala exponencial).
    pub corte: f32,
    /// Resonancia del filtro (pico en el corte).
    pub reso: f32,
    /// Saturación suave (calor de válvula/cinta).
    pub drive: f32,
    /// Trémolo: profundidad de la variación de volumen y velocidad (0 = 0,5 Hz, 1 = 10 Hz).
    pub trem: f32,
    pub trem_vel: f32,
    /// Autopan (el trémolo estéreo del Rhodes Suitcase): profundidad; usa la misma velocidad.
    pub pan: f32,
    /// Coro / ensemble: cantidad.
    pub coro: f32,
    /// Graves y agudos (0,5 = plano, ±9 dB).
    pub eq_lo: f32,
    pub eq_hi: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { corte: 1.0, reso: 0.0, drive: 0.0, trem: 0.0, trem_vel: 0.4, pan: 0.0, coro: 0.0, eq_lo: 0.5, eq_hi: 0.5 }
    }
}

const BUF: usize = 2048;

#[derive(Clone)]
struct Linea {
    buf: Vec<f32>,
    w: usize,
}

impl Linea {
    fn nueva() -> Self {
        Self { buf: vec![0.0; BUF], w: 0 }
    }
    fn escribir(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) & (BUF - 1);
    }
    fn leer(&self, retardo: f32) -> f32 {
        let pos = self.w as f32 - retardo;
        let base = pos.floor();
        let f = pos - base;
        let i0 = (base as isize).rem_euclid(BUF as isize) as usize;
        self.buf[i0] * (1.0 - f) + self.buf[(i0 + 1) & (BUF - 1)] * f
    }
}

pub struct Moldeador {
    sr: f32,
    // filtro (SVF de variables de estado, forma TPT) por canal
    s1: [f32; 2],
    s2: [f32; 2],
    lfo: f32,
    lfo_coro: f32,
    lineas: [Linea; 2],
    eq_lp: [[f32; 2]; 2],
}

impl Moldeador {
    pub fn new() -> Self {
        Self { sr: 48_000.0, s1: [0.0; 2], s2: [0.0; 2], lfo: 0.0, lfo_coro: 0.0, lineas: [Linea::nueva(), Linea::nueva()], eq_lp: [[0.0; 2]; 2] }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    pub fn reset(&mut self) {
        *self = Self { sr: self.sr, ..Self::new() };
    }

    /// Procesa en el lugar un bloque estéreo.
    pub fn process(&mut self, s: &Settings, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let corte_hz = 250.0 * 80f32.powf(s.corte.clamp(0.0, 1.0));
        let filtra = s.corte < 0.999 || s.reso > 0.01;
        let g = (std::f32::consts::PI * corte_hz.min(0.45 * sr) / sr).tan();
        let q = 0.7 + 7.3 * s.reso.clamp(0.0, 1.0).powi(2);
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let drive = s.drive.clamp(0.0, 1.0);
        let gd = 1.0 + 5.0 * drive;
        let comp = 1.0 / gd.powf(0.7);
        let prof_t = s.trem.clamp(0.0, 1.0);
        let prof_p = s.pan.clamp(0.0, 1.0);
        let f_lfo = 0.5 + 9.5 * s.trem_vel.clamp(0.0, 1.0);
        let coro = s.coro.clamp(0.0, 1.0);
        let base = 0.0065 * sr;
        let prof_coro = 0.0022 * sr * coro.max(0.2);
        let g_lo = 10f32.powf((s.eq_lo.clamp(0.0, 1.0) - 0.5) * 18.0 / 20.0) - 1.0;
        let g_hi = 10f32.powf((s.eq_hi.clamp(0.0, 1.0) - 0.5) * 18.0 / 20.0) - 1.0;
        let a_lo = 1.0 - (-TAU * 250.0 / sr).exp();
        let a_hi = 1.0 - (-TAU * 3000.0 / sr).exp();

        for i in 0..l.len() {
            let mut x = [l[i], r[i]];
            if drive > 0.001 {
                for v in x.iter_mut() {
                    *v = (*v * gd).tanh() * comp;
                }
            }
            if filtra {
                for c in 0..2 {
                    let v3 = x[c] - self.s2[c];
                    let v1 = a1 * self.s1[c] + a2 * v3;
                    let v2 = self.s2[c] + a2 * self.s1[c] + a3 * v3;
                    self.s1[c] = 2.0 * v1 - self.s1[c];
                    self.s2[c] = 2.0 * v2 - self.s2[c];
                    x[c] = v2;
                }
            }
            if prof_t > 0.001 || prof_p > 0.001 {
                self.lfo = (self.lfo + f_lfo / sr).fract();
                let sen = (TAU * self.lfo).sin();
                let gt = 1.0 - prof_t * 0.5 * (1.0 - (TAU * self.lfo).cos());
                x[0] *= gt * (1.0 - prof_p * 0.5 * (1.0 + sen));
                x[1] *= gt * (1.0 - prof_p * 0.5 * (1.0 - sen));
            }
            if coro > 0.001 {
                self.lfo_coro = (self.lfo_coro + 0.55 / sr).fract();
                for c in 0..2 {
                    self.lineas[c].escribir(x[c]);
                }
                let mut hum = [0.0f32; 2];
                for c in 0..2 {
                    for k in 0..2 {
                        let ph = self.lfo_coro + (c * 2 + k) as f32 / 4.0;
                        hum[c] += self.lineas[c].leer(base + prof_coro * (TAU * ph).sin());
                    }
                    hum[c] *= 0.5;
                }
                for c in 0..2 {
                    x[c] = x[c] * (1.0 - 0.45 * coro) + hum[c] * 0.8 * coro;
                }
            }
            if g_lo != 0.0 || g_hi != 0.0 {
                for c in 0..2 {
                    self.eq_lp[c][0] += a_lo * (x[c] - self.eq_lp[c][0]);
                    self.eq_lp[c][1] += a_hi * (x[c] - self.eq_lp[c][1]);
                    x[c] += g_lo * self.eq_lp[c][0] + g_hi * (x[c] - self.eq_lp[c][1]);
                }
            }
            l[i] = x[0];
            r[i] = x[1];
        }
    }
}

impl Default for Moldeador {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SR: f32 = 48_000.0;

    fn pasa(s: Settings, f: f32, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut m = Moldeador::new();
        m.set_sample_rate(SR);
        let mut l: Vec<f32> = (0..n).map(|i| 0.3 * (TAU * f * i as f32 / SR).sin()).collect();
        let mut r = l.clone();
        for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            m.process(&s, a, b);
        }
        (l, r)
    }

    #[test]
    fn por_defecto_es_transparente() {
        let (l, _) = pasa(Settings::default(), 440.0, 48_000);
        let orig: Vec<f32> = (0..48_000).map(|i| 0.3 * (TAU * 440.0 * i as f32 / SR).sin()).collect();
        let dif: f32 = l.iter().zip(&orig).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(dif < 1e-5, "no debe tocar el audio ({dif})");
    }

    #[test]
    fn el_pasabajos_corta_los_agudos_y_la_resonancia_levanta_el_corte() {
        let cerrado = Settings { corte: 0.2, ..Default::default() };
        let hz_corte = 250.0 * 80f32.powf(0.2);
        let (a, _) = pasa(cerrado, 8000.0, 48_000);
        let (b, _) = pasa(Settings::default(), 8000.0, 48_000);
        assert!(rms(&a[24_000..]) < 0.1 * rms(&b[24_000..]), "el filtro debe cortar 8 kHz");
        let (c, _) = pasa(Settings { reso: 1.0, ..cerrado }, hz_corte, 48_000);
        let (d, _) = pasa(cerrado, hz_corte, 48_000);
        assert!(rms(&c[24_000..]) > 2.0 * rms(&d[24_000..]), "la resonancia debe levantar el corte");
    }

    #[test]
    fn tremolo_y_autopan_mueven_el_volumen() {
        let (l, r) = pasa(Settings { trem: 1.0, trem_vel: 0.5, ..Default::default() }, 440.0, 96_000);
        let niv = |x: &[f32]| (0..20).map(|k| rms(&x[k * 4800..(k + 1) * 4800])).fold((9.0f32, 0.0f32), |(mn, mx), v| (mn.min(v), mx.max(v)));
        let (mn, mx) = niv(&l);
        assert!(mx > 3.0 * mn, "el trémolo debe variar el volumen ({mn} {mx})");
        let (l2, r2) = pasa(Settings { pan: 1.0, trem_vel: 0.5, ..Default::default() }, 440.0, 96_000);
        let dif: f32 = l2.iter().zip(&r2).map(|(a, b)| (a - b).abs()).sum::<f32>() / l2.len() as f32;
        assert!(dif > 0.02, "el autopan debe abrir el estéreo ({dif})");
        assert!(r.iter().zip(&l).all(|(a, b)| (a - b).abs() < 1e-6), "el trémolo solo es igual en los dos canales");
    }

    #[test]
    fn coro_eq_y_saturacion_se_mantienen_sanos() {
        for s in [
            Settings { coro: 1.0, ..Default::default() },
            Settings { eq_lo: 1.0, eq_hi: 0.0, ..Default::default() },
            Settings { drive: 1.0, reso: 0.8, corte: 0.5, ..Default::default() },
        ] {
            let (l, r) = pasa(s, 220.0, 48_000);
            assert!(all_finite(&l) && all_finite(&r) && peak(&l) < 2.0);
        }
        let (a, _) = pasa(Settings { eq_lo: 1.0, ..Default::default() }, 130.0, 48_000);
        let (b, _) = pasa(Settings::default(), 130.0, 48_000);
        assert!(rms(&a[24_000..]) > 1.4 * rms(&b[24_000..]), "EQ graves arriba");
    }
}
