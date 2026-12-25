//! Los doce efectos de modulación de las columnas EFFECT 1 y EFFECT 2 (estilo Nord Electro).
//!
//! * EFFECT 1: PAN1, PAN2 (autopan), TREM1, TREM2 (trémolo), WAH, RM (modulación en anillo).
//! * EFFECT 2: FLANG, PHAS1, PHAS2 (fasers), CHOR1, CHOR2 (coros), VIBE (vibe tipo Uni-Vibe).
//!
//! La perilla de cada columna es la velocidad (en RM, la frecuencia de la portadora). DEEP (EFFECT 2) o la
//! profundidad por defecto (EFFECT 1) marcan cuánto actúa. Todo propio, sin asignaciones en el hilo de audio:
//! la línea de retardo se reserva al cambiar la frecuencia de muestreo.

use std::f32::consts::{PI, SQRT_2, TAU};

pub const N_TIPOS: u8 = 12;

/// Índices de `ModSettings::kind`.
pub const PAN1: u8 = 0;
pub const PAN2: u8 = 1;
pub const TREM1: u8 = 2;
pub const TREM2: u8 = 3;
pub const WAH: u8 = 4;
pub const RM: u8 = 5;
pub const FLANG: u8 = 6;
pub const PHAS1: u8 = 7;
pub const PHAS2: u8 = 8;
pub const CHOR1: u8 = 9;
pub const CHOR2: u8 = 10;
pub const VIBE: u8 = 11;

#[derive(Clone, Copy)]
pub struct ModSettings {
    pub on: bool,
    /// Uno de los doce tipos (`PAN1`…`VIBE`).
    pub kind: u8,
    /// Perilla 0..1: velocidad del LFO (en RM, frecuencia de la portadora).
    pub rate: f32,
    /// DEEP: profundidad máxima.
    pub deep: bool,
    /// Pedal de control: 0..1 reemplaza a la perilla (la posición del wah o la velocidad); negativo = no hay pedal.
    pub pedal: f32,
}

impl Default for ModSettings {
    fn default() -> Self {
        Self { on: false, kind: PAN1, rate: 0.5, deep: false, pedal: -1.0 }
    }
}

/// Velocidad en Hz de una perilla 0..1, exponencial entre dos extremos.
fn hz(r: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(r.clamp(0.0, 1.0))
}

const MAX_RETARDO_S: f32 = 0.05;
const ETAPAS: usize = 6;

pub struct ModFx {
    sr: f32,
    fase: f32,
    fase2: f32,
    portadora: f32,
    /// 0 = efecto apagado (pasa la señal tal cual), 1 = encendido; se cruza en ~12 ms para que el botón no haga un golpe.
    activo: f32,
    rate_s: f32,
    ped_s: f32,
    ap: [[f32; ETAPAS]; 2],
    buf: [Vec<f32>; 2],
    w: usize,
    fb: [f32; 2],
    svf: [[f32; 2]; 2],
    lp: [f32; 2],
}

impl ModFx {
    pub fn new(sr: f32) -> Self {
        let n = (MAX_RETARDO_S * sr) as usize + 8;
        Self {
            sr,
            fase: 0.0,
            fase2: 0.25,
            portadora: 0.0,
            activo: 0.0,
            rate_s: 0.5,
            ped_s: 0.5,
            ap: [[0.0; ETAPAS]; 2],
            buf: [vec![0.0; n], vec![0.0; n]],
            w: 0,
            fb: [0.0; 2],
            svf: [[0.0; 2]; 2],
            lp: [0.0; 2],
        }
    }

    /// Mientras el cruce de encendido / apagado no terminó hay que seguir procesando.
    pub fn vivo(&self) -> bool {
        self.activo >= 1e-4
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        *self = Self::new(sr);
    }

    pub fn reset(&mut self) {
        let sr = self.sr;
        *self = Self::new(sr);
    }

    /// Procesa un tramo estéreo en el lugar.
    pub fn process(&mut self, s: &ModSettings, l: &mut [f32], r: &mut [f32]) {
        if !s.on && self.activo < 1e-4 {
            self.activo = 0.0;
            return;
        }
        let sr = self.sr;
        let n = l.len().min(r.len());
        let cruce = 1.0 - (-1.0 / (0.012 * sr)).exp();
        let suave = 1.0 - (-TAU * 12.0 / sr).exp();
        let obj = if s.on { 1.0 } else { 0.0 };
        let kind = s.kind.min(N_TIPOS - 1);
        let prof = if s.deep { 1.0 } else { 0.55 };
        let largo = self.buf[0].len();
        let usar_pedal = s.pedal >= 0.0;
        for i in 0..n {
            self.activo += cruce * (obj - self.activo);
            self.rate_s += suave * (s.rate.clamp(0.0, 1.0) - self.rate_s);
            if usar_pedal {
                self.ped_s += suave * (s.pedal.clamp(0.0, 1.0) - self.ped_s);
            }
            // El pedal reemplaza a la perilla; en el wah mueve el filtro directamente.
            let rate = if usar_pedal && kind != WAH { self.ped_s } else { self.rate_s };
            let (dl, dr) = (l[i], r[i]);
            let hz_lfo = match kind {
                PAN1 | TREM1 | TREM2 => hz(rate, 0.2, 9.0),
                PAN2 => hz(rate, 0.3, 11.0),
                WAH => hz(rate, 0.3, 6.0),
                RM => hz(rate, 40.0, 2000.0),
                FLANG => hz(rate, 0.05, 4.0),
                PHAS1 | PHAS2 => hz(rate, 0.1, 6.0),
                CHOR1 | CHOR2 => hz(rate, 0.2, 5.0),
                _ => hz(rate, 0.5, 8.0),
            };
            if kind == RM {
                self.portadora = (self.portadora + hz_lfo / sr).fract();
            } else {
                self.fase = (self.fase + hz_lfo / sr).fract();
                self.fase2 = (self.fase2 + hz_lfo * 1.37 / sr).fract();
            }
            let sen = (TAU * self.fase).sin();
            let (wl, wr);
            match kind {
                PAN1 | PAN2 => {
                    let p = if kind == PAN1 { sen } else { (3.0 * sen).tanh() / 3.0f32.tanh() };
                    let a = (p * prof + 1.0) * PI / 4.0;
                    wl = dl * a.cos() * SQRT_2;
                    wr = dr * a.sin() * SQRT_2;
                }
                TREM1 => {
                    let g = (1.0 - prof * (0.5 + 0.5 * sen)) / (1.0 - 0.5 * prof);
                    wl = dl * g;
                    wr = dr * g;
                }
                TREM2 => {
                    // Trémolo armónico: graves y agudos en oposición de fase (como los amplis Fender de los 60).
                    let a_lp = 1.0 - (-TAU * 700.0 / sr).exp();
                    let mut o = [0.0f32; 2];
                    for ch in 0..2 {
                        let x = if ch == 0 { dl } else { dr };
                        self.lp[ch] += a_lp * (x - self.lp[ch]);
                        let bajo = self.lp[ch];
                        let alto = x - bajo;
                        o[ch] = bajo * (1.0 + 0.6 * prof * sen) + alto * (1.0 - 0.6 * prof * sen);
                    }
                    wl = o[0];
                    wr = o[1];
                }
                WAH => {
                    let pos = if usar_pedal { self.ped_s } else { 0.5 + 0.5 * sen };
                    let fc = hz(pos, 350.0, 2400.0).min(sr * 0.4);
                    let q = if s.deep { 5.0 } else { 3.0 };
                    let k = 1.0 / q;
                    let g = (PI * fc / sr).tan();
                    let (a1, a2, a3) = (1.0 / (1.0 + g * (g + k)), g / (1.0 + g * (g + k)), g * g / (1.0 + g * (g + k)));
                    let mut o = [0.0f32; 2];
                    for ch in 0..2 {
                        let x = if ch == 0 { dl } else { dr };
                        let v3 = x - self.svf[ch][1];
                        let v1 = a1 * self.svf[ch][0] + a2 * v3;
                        let v2 = self.svf[ch][1] + a2 * self.svf[ch][0] + a3 * v3;
                        self.svf[ch][0] = 2.0 * v1 - self.svf[ch][0];
                        self.svf[ch][1] = 2.0 * v2 - self.svf[ch][1];
                        // Pasabanda de ganancia unidad en el pico, más un poco del sonido directo.
                        o[ch] = (v1 * k) * 1.5 + 0.35 * x;
                    }
                    wl = o[0];
                    wr = o[1];
                }
                RM => {
                    let c = (TAU * self.portadora).sin();
                    wl = dl * c;
                    wr = dr * c;
                }
                FLANG => {
                    let (fb_k, rango_ms) = if s.deep { (0.75, 3.2) } else { (0.5, 2.0) };
                    let mut o = [0.0f32; 2];
                    for ch in 0..2 {
                        let x = if ch == 0 { dl } else { dr };
                        let fase_ch = if ch == 0 { 0.0 } else { 0.15 };
                        let m = 0.5 + 0.5 * (TAU * (self.fase + fase_ch)).sin();
                        let d = (0.4 + rango_ms * m) * 0.001 * sr;
                        let y = self.leer(ch, d, largo);
                        self.buf[ch][self.w] = x + fb_k * self.fb[ch];
                        self.fb[ch] = y;
                        o[ch] = (x + y) * 0.7071;
                    }
                    wl = o[0];
                    wr = o[1];
                }
                PHAS1 | PHAS2 | VIBE => {
                    let (etapas, fb_k, f0, f1) = match kind {
                        PHAS1 => (4usize, 0.0f32, 250.0f32, 2800.0f32),
                        PHAS2 => (6usize, if s.deep { 0.8 } else { 0.55 }, 180.0, 3600.0),
                        _ => (4usize, 0.0, 120.0, 1600.0),
                    };
                    let mut o = [0.0f32; 2];
                    for ch in 0..2 {
                        let x = if ch == 0 { dl } else { dr };
                        let fase_ch = if ch == 0 { 0.0 } else { 0.1 };
                        let m = 0.5 + 0.5 * (TAU * (self.fase + fase_ch)).sin();
                        let m = if kind == VIBE { m * m * (3.0 - 2.0 * m) } else { m };
                        let mut y = x + fb_k * self.fb[ch];
                        for e in 0..etapas {
                            // Cada etapa en su propio punto del barrido (en el Vibe están repartidas).
                            let desp = if kind == VIBE { 1.0 + 0.55 * e as f32 } else { 1.0 };
                            let fc = (hz(m * if s.deep || kind != PHAS1 { 1.0 } else { 0.8 }, f0, f1) * desp).min(sr * 0.45);
                            let t = (PI * fc / sr).tan();
                            let a = (t - 1.0) / (t + 1.0);
                            let z = self.ap[ch][e];
                            let salida = a * y + z;
                            self.ap[ch][e] = y - a * salida;
                            y = salida;
                        }
                        self.fb[ch] = y;
                        let mezcla = if kind == VIBE { prof * 0.5 + 0.2 } else { 0.5 };
                        o[ch] = x * (1.0 - mezcla) + y * mezcla;
                        if kind != VIBE {
                            o[ch] = (x + y) * 0.7071 * if s.deep { 1.0 } else { 0.92 };
                        }
                    }
                    wl = o[0];
                    wr = o[1];
                }
                _ => {
                    // CHOR1 / CHOR2: dos (o tres) voces con retardo de 12–20 ms.
                    let (base_ms, prof_ms) = if kind == CHOR1 { (12.0, 3.0 * prof) } else { (18.0, 5.0 * prof) };
                    let mut o = [0.0f32; 2];
                    for ch in 0..2 {
                        let x = if ch == 0 { dl } else { dr };
                        let fase_ch = if ch == 0 { 0.0 } else { 0.5 };
                        let m1 = (TAU * (self.fase + fase_ch)).sin();
                        let d1 = (base_ms + prof_ms * m1) * 0.001 * sr;
                        let mut y = self.leer(ch, d1, largo);
                        if kind == CHOR2 {
                            let m2 = (TAU * (self.fase2 + fase_ch)).sin();
                            let d2 = (base_ms * 0.7 + prof_ms * 0.8 * m2) * 0.001 * sr;
                            y = 0.6 * y + 0.5 * self.leer(ch, d2, largo);
                        }
                        self.buf[ch][self.w] = x;
                        o[ch] = x * 0.75 + y * 0.75;
                    }
                    wl = o[0];
                    wr = o[1];
                }
            }
            // Los efectos con retardo escriben su muestra después de leerla: el índice avanza una vez por muestra.
            if matches!(kind, FLANG | CHOR1 | CHOR2) {
                self.w = (self.w + 1) % largo;
            } else {
                // Mantiene la línea al día por si se cambia de tipo en pleno sonido.
                self.buf[0][self.w] = dl;
                self.buf[1][self.w] = dr;
                self.w = (self.w + 1) % largo;
            }
            l[i] = dl + self.activo * (wl - dl);
            r[i] = dr + self.activo * (wr - dr);
        }
    }

    /// Lee la línea de retardo `d` muestras atrás con interpolación lineal.
    fn leer(&self, ch: usize, d: f32, largo: usize) -> f32 {
        let d = d.clamp(1.0, (largo - 3) as f32);
        let pos = self.w as f32 + largo as f32 - d;
        let base = pos.floor();
        let fr = pos - base;
        let i0 = base as usize % largo;
        let i1 = (i0 + 1) % largo;
        self.buf[ch][i0] * (1.0 - fr) + self.buf[ch][i1] * fr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn seno(f: f32, n: usize, amp: f32) -> Vec<f32> {
        (0..n).map(|i| amp * (TAU * f * i as f32 / SR).sin()).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn pasa(s: ModSettings, f: f32, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut fx = ModFx::new(SR);
        let mut l = seno(f, n, 0.5);
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            fx.process(&s, cl, cr);
        }
        (l, r)
    }

    #[test]
    fn apagado_no_toca_nada() {
        let (l, _) = pasa(ModSettings { on: false, ..Default::default() }, 440.0, 24_000);
        let ref_ = seno(440.0, 24_000, 0.5);
        assert!(l.iter().zip(&ref_).all(|(a, b)| a == b));
    }

    #[test]
    fn los_doce_suenan_acotados_y_cambian_la_senal() {
        for kind in 0..N_TIPOS {
            for deep in [false, true] {
                for rate in [0.0, 0.5, 1.0] {
                    let (l, r) = pasa(ModSettings { on: true, kind, rate, deep, pedal: -1.0 }, 440.0, 48_000);
                    assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 2.5), "tipo {kind} deep {deep} rate {rate}");
                    let ref_ = seno(440.0, 48_000, 0.5);
                    let dif: f32 = l.iter().zip(&ref_).map(|(a, b)| (a - b).abs()).sum();
                    assert!(dif > 1.0, "tipo {kind} no cambia nada");
                    // Nivel razonable: ni silencio ni explosión (±9 dB del original) salvo el RM, que reparte la energía.
                    let n = ((rms(&l[12_000..]).powi(2) + rms(&r[12_000..]).powi(2)) / 2.0).sqrt() / rms(&ref_[12_000..]);
                    assert!(n > 0.25 && n < 2.8, "tipo {kind} nivel {n}");
                }
            }
        }
    }

    #[test]
    fn el_autopan_reparte_entre_canales_y_el_tremolo_no() {
        let (l, r) = pasa(ModSettings { on: true, kind: PAN1, rate: 0.3, deep: true, pedal: -1.0 }, 440.0, 96_000);
        let dif: f32 = l.iter().zip(&r).map(|(a, b)| (a.abs() - b.abs()).abs()).sum::<f32>() / l.len() as f32;
        assert!(dif > 0.05, "el autopan debería mover entre canales ({dif})");
        let (l, r) = pasa(ModSettings { on: true, kind: TREM1, rate: 0.3, deep: true, pedal: -1.0 }, 440.0, 96_000);
        assert!(l.iter().zip(&r).all(|(a, b)| (a - b).abs() < 1e-5));
    }

    #[test]
    fn el_anillo_genera_bandas_laterales() {
        // 440 Hz × portadora ~ 400 Hz → aparecen 40 y 840 Hz y desaparece (casi) el 440.
        let (l, _) = pasa(ModSettings { on: true, kind: RM, rate: 0.5, deep: false, pedal: -1.0 }, 440.0, 48_000);
        let ref_ = seno(440.0, 48_000, 0.5);
        let corr: f32 = l.iter().zip(&ref_).map(|(a, b)| a * b).sum::<f32>() / (rms(&l) * rms(&ref_) * l.len() as f32);
        assert!(corr.abs() < 0.2, "el RM no debería parecerse al original ({corr})");
    }

    #[test]
    fn el_pedal_mueve_el_wah() {
        let a = pasa(ModSettings { on: true, kind: WAH, rate: 0.0, deep: false, pedal: 0.0 }, 1800.0, 24_000).0;
        let b = pasa(ModSettings { on: true, kind: WAH, rate: 0.0, deep: false, pedal: 1.0 }, 1800.0, 24_000).0;
        // Con el pedal abierto (filtro cerca de 2,4 kHz) pasa mucho más de 1,8 kHz que con el pedal cerrado (350 Hz).
        assert!(rms(&b[12_000..]) > 1.5 * rms(&a[12_000..]));
    }

    #[test]
    fn el_flanger_y_los_coros_tienen_cola_corta_y_estable() {
        for kind in [FLANG, CHOR1, CHOR2, PHAS2] {
            let mut fx = ModFx::new(SR);
            let mut l = vec![0.0f32; 96_000];
            let mut r = l.clone();
            l[0] = 1.0;
            r[0] = 1.0;
            for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
                fx.process(&ModSettings { on: true, kind, rate: 0.5, deep: true, pedal: -1.0 }, cl, cr);
            }
            assert!(l.iter().all(|v| v.is_finite() && v.abs() < 4.0));
            assert!(rms(&l[80_000..]) < 1e-3, "tipo {kind} no se apaga");
        }
    }

    #[test]
    fn encender_y_apagar_no_da_golpes() {
        let mut fx = ModFx::new(SR);
        let mut l = seno(440.0, 4800, 0.5);
        let mut r = l.clone();
        fx.process(&ModSettings { on: true, kind: TREM2, rate: 0.5, deep: true, pedal: -1.0 }, &mut l, &mut r);
        let mut l2 = seno(440.0, 4800, 0.5);
        let mut r2 = l2.clone();
        fx.process(&ModSettings { on: false, ..Default::default() }, &mut l2, &mut r2);
        let salto = l.windows(2).chain(l2.windows(2)).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(salto < 0.2, "salto {salto}");
    }
}
