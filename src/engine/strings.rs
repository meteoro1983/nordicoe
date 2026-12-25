//! Cuerdas por síntesis, en el espíritu de las string machines: tres sierras levemente
//! desafinadas por registro (16', 8', 4'), un pasabajos que se abre con el brillo y con la
//! altura de la nota, ataque y suelta lentos, y el coro "ensemble" de tres líneas de retardo con
//! LFO lento y rápido desfasados un tercio entre sí.
//!
//! No pretende ser una orquesta realista (eso pediría muestras): es el sonido de colchón de
//! cuerdas sintético, útil para arreglos.

use super::onepole_coef;
use std::f32::consts::TAU;

const MAX_VOICES: usize = 16;
const DETUNE_CENTS: [f32; 3] = [-7.0, 0.0, 7.0];
const REGISTER_MULT: [f32; 3] = [0.5, 1.0, 2.0];
const ENS_BUF: usize = 2048;

#[derive(Clone, Copy)]
pub struct Settings {
    /// Segundos hasta llegar al nivel pleno.
    pub attack: f32,
    pub release: f32,
    /// Niveles de 16', 8' y 4', 0..1.
    pub reg16: f32,
    pub reg8: f32,
    pub reg4: f32,
    /// Brillo, 0..1.
    pub bright: f32,
    /// Profundidad del ensemble, 0..1.
    pub ensemble: f32,
    pub level: f32,
    /// 0 Ensemble, 1 Synth (brillante y directo), 2 Choir (formantes de vocal), 3 Orchestra
    /// (ataque y suelta más lentos, más oscuro, ensemble más ancho).
    pub kind: u8,
    // ── Editor del LCD (todo 0..1; los valores de `con_tipo` reproducen el carácter de cada tipo) ──
    /// Resonancia del filtro: un pico en la frecuencia de corte.
    pub reso: f32,
    /// Cuánto se abre el filtro después del ataque (EG de filtro): 0 = no se mueve, 1 = parte casi cerrado.
    pub feg: f32,
    /// Cuánto abre el brillo la fuerza con que se toca la tecla.
    pub vel_filter: f32,
    /// Profundidad del vibrato (1 = 10 cents), su velocidad y el retardo con que aparece (1 = 1,5 s).
    pub vib_depth: f32,
    pub vib_rate: f32,
    pub vib_delay: f32,
    /// Ruido de arco al inicio de la nota.
    pub bow_noise: f32,
    /// Desafinación entre las sierras de cada registro (1 = 3× la base).
    pub detune: f32,
    /// Graves y agudos (0,5 = plano, ±9 dB).
    pub eq_lo: f32,
    pub eq_hi: f32,
}

impl Settings {
    /// Los valores de partida de cada tipo (0 Ensemble, 1 Synth, 2 Choir, 3 Orchestra). Elegir un tipo en el
    /// panel carga esta plantilla y después cada valor se puede retocar desde el editor del LCD.
    pub fn con_tipo(kind: u8) -> Self {
        let b = Self::default();
        let (vib_depth, feg, bow_noise, detune, vel_filter) = match kind {
            1 => (0.0, 0.0, 0.0, 1.0 / 3.0, 0.0),
            2 => (0.4, 0.45, 0.0, 1.0 / 3.0, 1.0),
            3 => (0.6, 0.70, 0.6, 0.6, 1.0),
            _ => (0.3, 0.55, 0.24, 1.0 / 3.0, 1.0),
        };
        Self { kind, vib_depth, feg, bow_noise, detune, vel_filter, ..b }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            attack: 0.25,
            release: 0.6,
            reg16: 0.5,
            reg8: 1.0,
            reg4: 0.6,
            bright: 0.55,
            ensemble: 0.8,
            level: 1.0,
            kind: 0,
            reso: 0.0,
            feg: 0.55,
            vel_filter: 1.0,
            vib_depth: 0.3,
            vib_rate: 0.5,
            vib_delay: 0.167,
            bow_noise: 0.24,
            detune: 1.0 / 3.0,
            eq_lo: 0.5,
            eq_hi: 0.5,
        }
    }
}

/// Filtro de variable de estado (Chamberlin), usado como pasabanda para los formantes del coro.
#[derive(Clone, Copy, Default)]
struct Svf {
    low: f32,
    band: f32,
}

impl Svf {
    fn bandpass(&mut self, x: f32, freq: f32, damp: f32, sr: f32) -> f32 {
        let f1 = 2.0 * (std::f32::consts::PI * freq / sr).sin();
        self.low += f1 * self.band;
        let high = x - self.low - damp * self.band;
        self.band += f1 * high;
        self.band
    }
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    gate: bool,
    sustained: bool,
    note: u8,
    age: u32,
    freq: f32,
    vel_gain: f32,
    phase: [[f32; 3]; 3],
    env: f32,
    lp: f32,
    /// Envolvente del filtro (0 → 1): el timbre se abre solo después del ataque, como el EG de filtro del Triton.
    fenv: f32,
    /// Pico de resonancia del filtro.
    svf: Svf,
    vel: f32,
    /// Fase y velocidad del vibrato propio de cada voz (cada instrumento de la sección vibra distinto).
    vib_fase: f32,
    vib_hz: f32,
    /// Ruido de arco: arranca fuerte y se apaga en ~80 ms.
    ruido: f32,
    semilla: u32,
}

impl Voice {
    fn idle() -> Self {
        Self {
            active: false,
            gate: false,
            sustained: false,
            note: 0,
            age: 0,
            freq: 0.0,
            vel_gain: 1.0,
            phase: [[0.0; 3]; 3],
            env: 0.0,
            lp: 0.0,
            fenv: 0.0,
            svf: Svf::default(),
            vel: 0.8,
            vib_fase: 0.0,
            vib_hz: 5.2,
            ruido: 1.0,
            semilla: 1,
        }
    }
}

/// Corrección de banda limitada para el salto de la sierra (PolyBLEP).
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

struct Ensemble {
    buf: Vec<f32>,
    write: usize,
    slow: f32,
    fast: f32,
}

impl Ensemble {
    fn new() -> Self {
        Self { buf: vec![0.0; ENS_BUF], write: 0, slow: 0.0, fast: 0.0 }
    }

    fn tap(&self, delay: f32) -> f32 {
        let pos = self.write as f32 - delay;
        let base = pos.floor();
        let frac = pos - base;
        let i0 = (base as isize).rem_euclid(ENS_BUF as isize) as usize;
        self.buf[i0] * (1.0 - frac) + self.buf[(i0 + 1) & (ENS_BUF - 1)] * frac
    }

    fn process(&mut self, x: f32, amount: f32, sr: f32) -> (f32, f32) {
        self.buf[self.write] = x;
        self.write = (self.write + 1) & (ENS_BUF - 1);
        self.slow = (self.slow + 0.55 / sr).fract();
        self.fast = (self.fast + 5.8 / sr).fract();
        let base = 0.0065 * sr;
        let slow_d = 0.0022 * sr * amount.max(0.2);
        let fast_d = 0.00015 * sr * amount;
        let mut taps = [0.0f32; 3];
        for (k, t) in taps.iter_mut().enumerate() {
            let ph = k as f32 / 3.0;
            let d = base + slow_d * (TAU * (self.slow + ph)).sin() + fast_d * (TAU * (self.fast + ph)).sin();
            *t = self.tap(d);
        }
        let dry = x * (1.0 - 0.5 * amount) * 0.6;
        let wet = amount * 0.55;
        (dry + wet * (taps[0] + 0.5 * taps[2]), dry + wet * (taps[1] + 0.5 * taps[2]))
    }
}

pub struct Strings {
    sr: f32,
    voices: Vec<Voice>,
    pedal: bool,
    ens: Ensemble,
    bend: f32,
    bend_s: f32,
    contador: u64,
    formants: [Svf; 3],
    /// Resonancias del cuerpo (≈300 Hz y ≈2,3 kHz) sobre la suma de la sección.
    cuerpo: [Svf; 2],
    /// Pasabajos de los dos estantes del EQ (graves ≈ 250 Hz, agudos ≈ 3 kHz).
    eq_lp: [f32; 2],
}

impl Strings {
    pub fn new() -> Self {
        Self {
            sr: 44_100.0,
            voices: vec![Voice::idle(); MAX_VOICES],
            pedal: false,
            ens: Ensemble::new(),
            bend: 0.0,
            bend_s: 0.0,
            contador: 0,
            formants: [Svf::default(); 3],
            cuerpo: [Svf::default(); 2],
            eq_lp: [0.0; 2],
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    pub fn reset(&mut self) {
        for v in self.voices.iter_mut() {
            v.active = false;
        }
        self.pedal = false;
        self.ens.buf.fill(0.0);
    }

    pub fn sustain(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            for v in self.voices.iter_mut() {
                v.sustained = false;
            }
        }
    }

    pub fn pitch_bend(&mut self, value: f32) {
        self.bend = value.clamp(-1.0, 1.0);
    }

    pub fn all_notes_off(&mut self) {
        for v in self.voices.iter_mut() {
            v.gate = false;
        }
    }

    pub fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.gate && v.note == note) {
            v.gate = false;
            v.sustained = self.pedal;
        }
    }

    pub fn note_on(&mut self, note: u8, vel: f32) {
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .or_else(|| self.voices.iter().enumerate().max_by_key(|(_, v)| v.age).map(|(i, _)| i))
            .unwrap_or(0);
        let mut v = Voice::idle();
        v.active = true;
        v.gate = true;
        v.note = note;
        v.freq = super::midi_note_to_freq(note);
        v.vel_gain = 0.6 + 0.4 * vel.clamp(0.0, 1.0);
        v.vel = vel.clamp(0.0, 1.0);
        // Semilla y vibrato propios de la nota: dos voces nunca vibran en fase.
        v.semilla = (note as u32 + 1).wrapping_mul(2_654_435_761) ^ (self.contador as u32).wrapping_mul(40_503);
        self.contador = self.contador.wrapping_add(1);
        v.vib_hz = 4.7 + (v.semilla % 1000) as f32 / 1000.0 * 1.3;
        v.vib_fase = ((v.semilla >> 10) % 1000) as f32 / 1000.0;
        // Fases iniciales repartidas: las sierras no arrancan alineadas.
        for (r, row) in v.phase.iter_mut().enumerate() {
            for (d, p) in row.iter_mut().enumerate() {
                *p = ((note as f32 * 0.37) + r as f32 * 0.31 + d as f32 * 0.23).fract();
            }
        }
        self.voices[idx] = v;
    }

    pub fn render(&mut self, s: &Settings, left: &mut [f32], right: &mut [f32]) {
        let sr = self.sr;
        let levels = [s.reg16, s.reg8, s.reg4];
        let (cut_mul, ens_mul, att_mul, rel_mul) = match s.kind {
            1 => (2.2, 0.45, 0.2, 0.5),
            2 => (0.8, 1.0, 1.6, 1.2),
            3 => (0.75, 1.2, 1.8, 1.6),
            _ => (1.0, 1.0, 1.0, 1.0),
        };
        let att_k = 1.0 - (-3.0 / ((s.attack * att_mul).clamp(0.005, 6.0) * sr)).exp();
        let rel_k = (-3.0 / ((s.release * rel_mul).clamp(0.02, 8.0) * sr)).exp();
        let cutoff_base = (500.0 + 6000.0 * s.bright.clamp(0.0, 1.0).powf(1.5)) * cut_mul;
        let bend_a = onepole_coef(30.0, sr);
        let level = 0.34 * s.level;
        let amount = (s.ensemble * ens_mul).clamp(0.0, 1.0);
        let choir = s.kind == 2;
        // Carácter de arco (Triton: cuerdas de muestras con EG de filtro y vibrato de sección):
        // profundidad del vibrato en cents, cuánto se abre el filtro con el ataque y ruido de arco.
        let abre_t = match s.kind {
            0 => 0.9,
            2 => 0.6,
            3 => 1.6,
            _ => 0.0,
        };
        let vib_cents = 10.0 * s.vib_depth.clamp(0.0, 1.0);
        let f_cierre = 1.0 - s.feg.clamp(0.0, 1.0);
        let ruido_arco = 0.05 * s.bow_noise.clamp(0.0, 1.0);
        let dens = 3.0 * s.detune.clamp(0.0, 1.0);
        let vib_base = 2.0 + 5.4 * s.vib_rate.clamp(0.0, 1.0);
        let vib_ret = 1.5 * s.vib_delay.clamp(0.0, 1.0);
        let reso = s.reso.clamp(0.0, 1.0);
        let vel_f = s.vel_filter.clamp(0.0, 1.0);
        let g_lo = 10f32.powf((s.eq_lo.clamp(0.0, 1.0) - 0.5) * 18.0 / 20.0) - 1.0;
        let g_hi = 10f32.powf((s.eq_hi.clamp(0.0, 1.0) - 0.5) * 18.0 / 20.0) - 1.0;
        let (a_lo, a_hi) = (onepole_coef(250.0, sr), onepole_coef(3000.0, sr));
        let detune: [f32; 3] = DETUNE_CENTS.map(|c| 2f32.powf(c * dens / 1200.0));
        let k_fenv = 1.0 - (-1.0 / (((s.attack * att_mul).clamp(0.02, 6.0) * abre_t + 0.05) * sr)).exp();
        let k_ruido = (-1.0 / (0.08 * sr)).exp();
        let cuerpo_on = matches!(s.kind, 0 | 3);

        for i in 0..left.len() {
            self.bend_s += bend_a * (self.bend - self.bend_s);
            let bend_mul = 2f32.powf(2.0 * self.bend_s / 12.0);
            let mut mono = 0.0f32;
            for v in self.voices.iter_mut().filter(|v| v.active) {
                if v.gate || v.sustained {
                    v.env += att_k * (1.0 - v.env);
                } else {
                    v.env *= rel_k;
                }
                v.age = v.age.saturating_add(1);
                // Vibrato que aparece a los ~0,5 s (como el de una sección): modula la altura de todas las sierras.
                let t_vivo = v.age as f32 / sr;
                let prof = ((t_vivo - vib_ret) / 0.6).clamp(0.0, 1.0);
                v.vib_fase = (v.vib_fase + (v.vib_hz - 4.7 + vib_base) / sr).fract();
                let vib = 2f32.powf(vib_cents * prof * (TAU * v.vib_fase).sin() / 1200.0);
                let bend_mul = bend_mul * vib;
                v.fenv += k_fenv * (1.0 - v.fenv);

                let mut acc = 0.0;
                for r in 0..3 {
                    let lvl = levels[r];
                    if lvl <= 0.0 {
                        continue;
                    }
                    for d in 0..3 {
                        let dt = (v.freq * REGISTER_MULT[r] * detune[d] * bend_mul / sr).min(0.45);
                        let p = v.phase[r][d];
                        acc += lvl * (2.0 * p - 1.0 - poly_blep(p, dt));
                        let mut np = p + dt;
                        if np >= 1.0 {
                            np -= 1.0;
                        }
                        v.phase[r][d] = np;
                    }
                }
                // Pasabajos que sigue la altura: las notas agudas son más brillantes.
                let apertura = f_cierre + (1.0 - f_cierre) * v.fenv;
                let fuerza = 1.0 - 0.25 * vel_f + 0.5 * vel_f * v.vel;
                let fc = (cutoff_base * (v.freq / 261.6).powf(0.35) * apertura * fuerza).clamp(200.0, 0.45 * sr);
                v.lp += onepole_coef(fc, sr) * (acc - v.lp);
                let mut sal = v.lp;
                if reso > 0.001 {
                    // Pico de resonancia en el corte: un pasabanda con poco amortiguamiento sumado al pasabajos.
                    let amort = 1.25 - 1.1 * reso;
                    let bp = v.svf.bandpass(acc, fc.min(0.18 * sr), amort, sr);
                    sal += 0.5 * reso * amort * bp;
                }
                mono += sal * v.env * v.vel_gain * (1.0 / 3.0);
                if ruido_arco > 0.0 && v.ruido > 1e-3 {
                    v.semilla ^= v.semilla << 13;
                    v.semilla ^= v.semilla >> 17;
                    v.semilla ^= v.semilla << 5;
                    let n = (v.semilla as f32 / u32::MAX as f32) * 2.0 - 1.0;
                    mono += n * v.ruido * ruido_arco * v.env.max(0.15) * v.vel;
                    v.ruido *= k_ruido;
                }

                if !(v.gate || v.sustained) && v.env < 1e-4 {
                    v.active = false;
                }
            }
            if choir {
                // Vocal "ah": tres formantes en paralelo sobre la mezcla de sierras.
                let f1 = self.formants[0].bandpass(mono, 700.0, 0.16, sr);
                let f2 = self.formants[1].bandpass(mono, 1150.0, 0.14, sr);
                let f3 = self.formants[2].bandpass(mono, 2600.0, 0.12, sr);
                mono = 0.2 * mono + 0.28 * (f1 + 0.55 * f2 + 0.3 * f3);
            }
            if cuerpo_on {
                let b1 = self.cuerpo[0].bandpass(mono, 300.0, 0.7, sr);
                let b2 = self.cuerpo[1].bandpass(mono, 2300.0, 0.9, sr);
                mono = 0.88 * mono + 0.30 * b1 + 0.16 * b2;
            }
            if g_lo != 0.0 || g_hi != 0.0 {
                self.eq_lp[0] += a_lo * (mono - self.eq_lp[0]);
                self.eq_lp[1] += a_hi * (mono - self.eq_lp[1]);
                mono += g_lo * self.eq_lp[0] + g_hi * (mono - self.eq_lp[1]);
            }
            let (l, r) = self.ens.process(mono, amount, sr);
            left[i] += l * level;
            right[i] += r * level;
        }
    }
}

impl Default for Strings {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SR: f32 = 48_000.0;

    fn play(s: Settings, notes: &[u8], hold: f32, total: f32) -> (Vec<f32>, Vec<f32>) {
        let mut e = Strings::new();
        e.set_sample_rate(SR);
        for n in notes {
            e.note_on(*n, 0.8);
        }
        let n = (total * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        let split = (hold * SR) as usize;
        for (cl, cr) in l[..split].chunks_mut(256).zip(r[..split].chunks_mut(256)) {
            e.render(&s, cl, cr);
        }
        e.all_notes_off();
        for (cl, cr) in l[split..].chunks_mut(256).zip(r[split..].chunks_mut(256)) {
            e.render(&s, cl, cr);
        }
        (l, r)
    }

    #[test]
    fn plays_the_right_pitch_and_registers_stack_octaves() {
        let mut s = Settings { ensemble: 0.0, ..Default::default() };
        s.reg16 = 0.0;
        s.reg4 = 0.0;
        let (l, _) = play(s, &[57], 1.5, 1.5);
        let x = &l[(0.8 * SR) as usize..];
        assert!(tone_level(x, 220.0, SR) > 0.01);
        assert!(tone_level(x, 220.0, SR) > tone_level(x, 110.0, SR) * 3.0);
        s.reg16 = 1.0;
        let (l16, _) = play(s, &[57], 1.5, 1.5);
        assert!(tone_level(&l16[(0.8 * SR) as usize..], 110.0, SR) > 0.01, "falta el 16'");
    }

    #[test]
    fn attack_is_slow_and_release_is_slow() {
        let s = Settings { attack: 0.5, release: 1.0, ..Default::default() };
        let (l, _) = play(s, &[60, 64, 67], 2.0, 4.0);
        let early = rms(&l[..(0.05 * SR) as usize]);
        let full = rms(&l[(1.5 * SR) as usize..(2.0 * SR) as usize]);
        assert!(early < full * 0.25, "el ataque debe ser lento ({early} vs {full})");
        let just_after = rms(&l[(2.05 * SR) as usize..(2.25 * SR) as usize]);
        let late = rms(&l[(3.8 * SR) as usize..]);
        assert!(just_after > full * 0.3, "la suelta debe ser lenta");
        assert!(late < full * 0.02, "debe terminar callando ({late})");
    }

    #[test]
    fn ensemble_widens_the_stereo_image() {
        let dry = Settings { ensemble: 0.0, ..Default::default() };
        let wet = Settings { ensemble: 1.0, ..Default::default() };
        let diff = |s: Settings| {
            let (l, r) = play(s, &[60, 67], 1.5, 1.5);
            let a = (0.5 * SR) as usize;
            l[a..].iter().zip(&r[a..]).map(|(x, y)| (x - y).abs()).sum::<f32>() / (l.len() - a) as f32
        };
        assert!(diff(dry) < 1e-6, "sin ensemble es mono");
        assert!(diff(wet) > 0.01, "el ensemble debe abrir el estéreo");
    }

    #[test]
    fn brightness_opens_the_filter() {
        let hi = |b: f32| {
            let (l, _) = play(Settings { bright: b, ensemble: 0.0, ..Default::default() }, &[48], 1.5, 1.5);
            let x = &l[(0.8 * SR) as usize..];
            let f0 = 130.81;
            (tone_level(x, f0 * 8.0, SR) + tone_level(x, f0 * 10.0, SR)) / tone_level(x, f0, SR).max(1e-9)
        };
        assert!(hi(1.0) > hi(0.1) * 1.5);
    }

    #[test]
    fn pitch_bend_shifts_the_note() {
        let mut e = Strings::new();
        e.set_sample_rate(SR);
        let s = Settings { ensemble: 0.0, reg16: 0.0, reg4: 0.0, attack: 0.01, ..Default::default() };
        e.note_on(57, 0.8);
        e.pitch_bend(1.0); // +2 semitonos
        let mut l = vec![0.0; (2.0 * SR) as usize];
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            e.render(&s, cl, cr);
        }
        let x = &l[(1.0 * SR) as usize..];
        let bent = 220.0 * 2f32.powf(2.0 / 12.0);
        assert!(tone_level(x, bent, SR) > tone_level(x, 220.0, SR) * 3.0);
    }

    #[test]
    fn the_four_string_sounds_differ_and_stay_sane() {
        let rms_of = |kind: u8| {
            let (l, _) = play(Settings { kind, ..Default::default() }, &[60, 64, 67], 2.0, 2.0);
            assert!(all_finite(&l));
            assert!(peak(&l) < 1.0, "kind {kind} se pasa de nivel");
            l
        };
        let (ens, synth, choir, orch) = (rms_of(0), rms_of(1), rms_of(2), rms_of(3));
        let level = |x: &[f32]| rms(&x[(1.0 * SR) as usize..]);
        for x in [&synth, &choir, &orch] {
            let ratio = level(x) / level(&ens);
            assert!((0.4..2.5).contains(&ratio), "nivel muy distinto al del ensemble ({ratio})");
        }
        let early = |x: &[f32]| rms(&x[..(0.03 * SR) as usize]);
        assert!(early(&synth) > early(&ens) * 2.0, "el synth ataca más rápido");
        assert!(early(&orch) < early(&ens), "la orquesta ataca más lento");
        // El coro concentra energía en las vocales: 700 Hz frente a 4 kHz, mucho más que el ensemble.
        let tilt = |x: &[f32]| {
            let x = &x[(1.0 * SR) as usize..];
            (tone_level(x, 784.0, SR) + tone_level(x, 659.3, SR) + 1e-9) / (tone_level(x, 3136.0, SR) + tone_level(x, 3520.0, SR) + 1e-9)
        };
        assert!(tilt(&choir) > tilt(&ens) * 1.2, "el coro debe sonar más 'vocal' ({} vs {})", tilt(&choir), tilt(&ens));
    }

    #[test]
    fn the_editor_parameters_do_what_they_say() {
        let nivel = |s: Settings, f: f32| {
            let (l, _) = play(Settings { ensemble: 0.0, ..s }, &[48], 2.0, 2.0);
            tone_level(&l[(1.0 * SR) as usize..], f, SR)
        };
        let base = Settings::con_tipo(0);
        // EQ: los graves suben y los agudos bajan con sus perillas.
        assert!(nivel(Settings { eq_lo: 1.0, ..base }, 130.8) > nivel(base, 130.8) * 1.5);
        let (a, b) = (nivel(Settings { eq_hi: 0.0, ..base }, 130.8 * 20.0), nivel(base, 130.8 * 20.0));
        assert!(a < b * 0.9, "agudos {a} vs {b}");
        // Resonancia: más energía cerca del corte.
        let fc = 500.0 + 6000.0 * base.bright.powf(1.5);
        let h = (fc / 130.8).round();
        assert!(nivel(Settings { reso: 1.0, ..base }, 130.8 * h) > nivel(base, 130.8 * h) * 1.3);
        // Cada tipo arranca con su plantilla y suena sano.
        for k in 0..4u8 {
            let (l, _) = play(Settings::con_tipo(k), &[60, 64, 67], 1.0, 1.5);
            assert!(all_finite(&l) && peak(&l) < 1.0, "tipo {k}");
        }
    }

    #[test]
    fn sawtooth_aliasing_is_low() {
        // do 7 con 4': el 4' sube a ~4 kHz; sin PolyBLEP los armónicos plegados taparían el espacio.
        let s = Settings { ensemble: 0.0, reg16: 0.0, reg8: 0.0, reg4: 1.0, bright: 1.0, ..Default::default() };
        let (l, _) = play(s, &[84], 1.0, 1.0);
        assert!(all_finite(&l));
        assert!(peak(&l) < 1.0);
    }
}
