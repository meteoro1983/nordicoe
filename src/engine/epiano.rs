//! Piano eléctrico por síntesis, en dos sabores:
//!
//! * **Rhodes**: la barra de tine se modela con FM de dos operadores en relación 1:1 cuyo índice
//!   cae rápido tras el golpe (el "ladrido" del ataque, más fuerte con velocidad), más un parcial
//!   inarmónico agudo y breve (la campanita del tine).
//! * **Wurlitzer**: lengüeta con armónicos que decaen a distinta velocidad, empujada contra una
//!   saturación suave cuyo ataque depende de la velocidad (el "bark").
//!
//! Ambos pasan por un trémolo/autopan opcional, como el de los modelos con suitcase.

use super::{midi_note_to_freq, pan_gains};
use std::f32::consts::TAU;

const MAX_VOICES: usize = 16;

#[derive(Clone, Copy)]
pub struct Settings {
    /// 0 = Rhodes, 1 = Wurlitzer.
    pub kind: u8,
    /// Profundidad del autopan, 0..1.
    pub tremolo_depth: f32,
    /// Velocidad del autopan en Hz.
    pub tremolo_rate: f32,
    /// Dureza/brillo, 0..1 (0,5 neutro).
    pub bright: f32,
    pub level: f32,
    /// Release más largo (más legato).
    pub long_release: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { kind: 0, tremolo_depth: 0.0, tremolo_rate: 5.0, bright: 0.5, level: 1.0, long_release: false }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    gate: bool,
    sustained: bool,
    note: u8,
    age: u32,
    kind: u8,
    // Fases en vueltas.
    p_car: f32,
    p_mod: f32,
    p_bell: f32,
    inc: f32,
    amp: f32,
    amp_k: f32,
    idx: f32,
    idx_k: f32,
    bell: f32,
    bell_k: f32,
    h2: f32,
    h2_k: f32,
    h3: f32,
    h3_k: f32,
    drive: f32,
    rel: f32,
    rel_k: f32,
    gl: f32,
    gr: f32,
}

impl Voice {
    fn idle() -> Self {
        Self {
            active: false,
            gate: false,
            sustained: false,
            note: 0,
            age: 0,
            kind: 0,
            p_car: 0.0,
            p_mod: 0.0,
            p_bell: 0.0,
            inc: 0.0,
            amp: 0.0,
            amp_k: 1.0,
            idx: 0.0,
            idx_k: 1.0,
            bell: 0.0,
            bell_k: 1.0,
            h2: 0.0,
            h2_k: 1.0,
            h3: 0.0,
            h3_k: 1.0,
            drive: 1.0,
            rel: 1.0,
            rel_k: 1.0,
            gl: 0.7,
            gr: 0.7,
        }
    }
}

pub struct EPiano {
    sr: f32,
    voices: Vec<Voice>,
    pedal: bool,
    lfo: f32,
    /// Valores del último `render`, usados al empezar notas nuevas.
    kind: u8,
    bright: f32,
    release_scale: f32,
}

/// Factor de decaimiento por muestra para una caída de 60 dB en `t60` segundos.
fn decay_k(t60: f32, sr: f32) -> f32 {
    10f32.powf(-3.0 / (t60.max(0.001) * sr))
}

impl EPiano {
    pub fn new() -> Self {
        Self { sr: 44_100.0, voices: vec![Voice::idle(); MAX_VOICES], pedal: false, lfo: 0.0, kind: 0, bright: 0.5, release_scale: 1.0 }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    pub fn reset(&mut self) {
        for v in self.voices.iter_mut() {
            v.active = false;
        }
        self.pedal = false;
    }

    pub fn sustain(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            for v in self.voices.iter_mut() {
                v.sustained = false;
            }
        }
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
        let sr = self.sr;
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .or_else(|| self.voices.iter().enumerate().max_by_key(|(_, v)| v.age).map(|(i, _)| i))
            .unwrap_or(0);
        let f = midi_note_to_freq(note);
        let vel = vel.clamp(0.02, 1.0);
        let bright = self.bright;
        let kind = self.kind;
        let register = ((note as f32 - 36.0) / 60.0).clamp(0.0, 1.0); // 0 grave … 1 agudo
        let (gl, gr) = pan_gains(((note as f32 - 60.0) / 60.0 * 0.3).clamp(-0.4, 0.4));

        let mut v = Voice::idle();
        v.active = true;
        v.gate = true;
        v.note = note;
        v.kind = kind;
        v.inc = f / sr;
        v.gl = gl;
        v.gr = gr;
        v.rel = 1.0;
        let level = vel.powf(1.3);
        if kind == 0 {
            // Rhodes
            v.amp = 0.30 * level;
            v.amp_k = decay_k(7.0 * (261.6 / f).powf(0.4).clamp(0.35, 2.5), sr);
            v.idx = (0.35 + 2.6 * vel) * (0.5 + 0.9 * bright) * (1.0 - 0.55 * register);
            v.idx_k = decay_k(0.9 - 0.5 * register, sr);
            v.bell = if f * 14.0 < 0.45 * sr { 0.10 * vel * (0.4 + bright) } else { 0.0 };
            v.bell_k = decay_k(0.12, sr);
            v.rel_k = (-1.0 / (0.07 * self.release_scale * sr)).exp();
        } else {
            // Wurlitzer
            v.amp = 0.28 * level;
            v.amp_k = decay_k(3.5 * (261.6 / f).powf(0.35).clamp(0.4, 2.5), sr);
            v.h2 = 0.45 * (0.5 + bright);
            v.h2_k = decay_k(0.9, sr);
            v.h3 = 0.22 * (0.5 + bright);
            v.h3_k = decay_k(0.35, sr);
            v.drive = 1.0 + 2.4 * vel * (0.4 + bright);
            v.rel_k = (-1.0 / (0.05 * self.release_scale * sr)).exp();
        }
        self.voices[idx] = v;
    }

    pub fn render(&mut self, s: &Settings, left: &mut [f32], right: &mut [f32]) {
        self.kind = s.kind.min(1);
        self.bright = s.bright.clamp(0.0, 1.0);
        self.release_scale = if s.long_release { 2.4 } else { 1.0 };
        let sr = self.sr;
        let lfo_inc = s.tremolo_rate.clamp(0.1, 15.0) / sr;
        let depth = s.tremolo_depth.clamp(0.0, 1.0);
        let level = 1.2 * s.level;

        for i in 0..left.len() {
            self.lfo += lfo_inc;
            if self.lfo >= 1.0 {
                self.lfo -= 1.0;
            }
            let (mut sl, mut sr_mix) = (0.0f32, 0.0f32);
            for v in self.voices.iter_mut().filter(|v| v.active) {
                if !(v.gate || v.sustained) {
                    v.rel *= v.rel_k;
                }
                v.age = v.age.saturating_add(1);
                v.p_car += v.inc;
                v.p_car -= v.p_car.floor();
                let y = if v.kind == 0 {
                    v.p_mod += v.inc;
                    v.p_mod -= v.p_mod.floor();
                    v.p_bell += v.inc * 14.0;
                    v.p_bell -= v.p_bell.floor();
                    let car = (TAU * v.p_car + v.idx * (TAU * v.p_mod).sin()).sin();
                    let bell = v.bell * (TAU * v.p_bell).sin();
                    v.idx *= v.idx_k;
                    v.bell *= v.bell_k;
                    car + bell
                } else {
                    let p = TAU * v.p_car;
                    let x = p.sin() + v.h2 * (2.0 * p + 0.4).sin() + v.h3 * (3.0 * p).sin();
                    v.h2 *= v.h2_k;
                    v.h3 *= v.h3_k;
                    (v.drive * x).tanh() / v.drive.sqrt()
                };
                v.amp *= v.amp_k;
                let o = y * v.amp * v.rel;
                sl += o * v.gl;
                sr_mix += o * v.gr;
                if v.rel < 1e-3 || v.amp < 1e-5 {
                    v.active = false;
                }
            }
            // Autopan: los dos canales oscilan en oposición.
            let m = (TAU * self.lfo).sin();
            let gl = 1.0 - 0.5 * depth * (1.0 + m);
            let gr = 1.0 - 0.5 * depth * (1.0 - m);
            left[i] += sl * gl * level;
            right[i] += sr_mix * gr * level;
        }
    }
}

impl Default for EPiano {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SR: f32 = 48_000.0;

    fn play(kind: u8, note: u8, vel: f32, secs: f32, tweak: impl Fn(&mut Settings)) -> (Vec<f32>, Vec<f32>) {
        let mut e = EPiano::new();
        e.set_sample_rate(SR);
        let mut s = Settings { kind, ..Default::default() };
        tweak(&mut s);
        let n = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        // Un primer bloque corto fija el tipo antes de la nota (como hace el plugin).
        e.render(&s, &mut l[..1], &mut r[..1]);
        e.note_on(note, vel);
        for (cl, cr) in l[1..].chunks_mut(256).zip(r[1..].chunks_mut(256)) {
            e.render(&s, cl, cr);
        }
        (l, r)
    }

    #[test]
    fn both_kinds_play_the_right_pitch() {
        for kind in [0u8, 1] {
            let (l, _) = play(kind, 57, 0.8, 1.0, |_| {});
            let x = &l[(0.1 * SR) as usize..];
            let f = tone_level(x, 220.0, SR);
            assert!(f > 0.01, "tipo {kind}: sin fundamental ({f})");
            assert!(f > tone_level(x, 330.0, SR) * 8.0, "tipo {kind}: tono equivocado");
        }
    }

    #[test]
    fn rhodes_bark_is_stronger_when_played_hard() {
        let bark = |vel: f32| {
            let (l, _) = play(0, 52, vel, 1.0, |_| {});
            let head = &l[(0.01 * SR) as usize..(0.15 * SR) as usize];
            // Armónicos sobre el fundamental (la nota es 164,8 Hz): 2º y 3º.
            let h = tone_level(head, 329.6, SR) + tone_level(head, 494.4, SR);
            h / tone_level(head, 164.8, SR).max(1e-9)
        };
        assert!(bark(1.0) > bark(0.2) * 1.5, "más fuerte debe ladrar más");
    }

    #[test]
    fn rhodes_bark_fades_into_a_pure_tone() {
        let (l, _) = play(0, 52, 1.0, 3.0, |_| {});
        let ratio = |a: usize, b: usize| {
            let x = &l[(a as f32 * SR) as usize..(b as f32 * SR) as usize];
            (tone_level(x, 329.6, SR) + tone_level(x, 494.4, SR)) / tone_level(x, 164.8, SR).max(1e-9)
        };
        assert!(ratio(0, 1) > ratio(2, 3) * 1.5, "el timbre debe aclararse al decaer");
    }

    #[test]
    fn release_stops_sound_unless_pedal_is_down() {
        let run = |pedal: bool| {
            let mut e = EPiano::new();
            e.set_sample_rate(SR);
            let s = Settings::default();
            e.sustain(pedal);
            e.note_on(60, 0.8);
            let mut l = vec![0.0; 4800];
            let mut r = l.clone();
            e.render(&s, &mut l, &mut r);
            e.note_off(60);
            let mut l = vec![0.0; (1.0 * SR) as usize];
            let mut r = l.clone();
            for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                e.render(&s, cl, cr);
            }
            rms(&l[(0.7 * SR) as usize..])
        };
        assert!(run(false) < 1e-4);
        assert!(run(true) > 0.003);
    }

    #[test]
    fn tremolo_moves_the_sound_between_channels() {
        // Balance izquierda/derecha por ventanas de 50 ms: con trémolo oscila de punta a punta;
        // sin él, queda fijo (el decaimiento natural afecta a los dos canales por igual).
        let swing = |depth: f32| {
            let (l, r) = play(0, 60, 0.8, 2.0, |s| {
                s.tremolo_depth = depth;
                s.tremolo_rate = 4.0;
            });
            let start = (0.3 * SR) as usize;
            let bal: Vec<f32> = l[start..]
                .chunks(2400)
                .zip(r[start..].chunks(2400))
                .map(|(a, b)| rms(a) / (rms(a) + rms(b)).max(1e-9))
                .collect();
            bal.iter().cloned().fold(0.0, f32::max) - bal.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(swing(1.0) > 0.5, "no hay trémolo ({})", swing(1.0));
        assert!(swing(0.0) < 0.05, "sin trémolo el balance debe ser fijo ({})", swing(0.0));
    }

    #[test]
    fn stays_finite_with_a_dense_chord_and_loud_enough() {
        for kind in [0u8, 1] {
            let mut e = EPiano::new();
            e.set_sample_rate(SR);
            let s = Settings { kind, ..Default::default() };
            e.render(&s, &mut [0.0; 1], &mut [0.0; 1]);
            for n in 36..96 {
                e.note_on(n, 1.0);
            }
            let mut l = vec![0.0; (1.0 * SR) as usize];
            let mut r = l.clone();
            for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                e.render(&s, cl, cr);
            }
            assert!(all_finite(&l) && all_finite(&r));
        }
        let (l, _) = play(0, 60, 0.7, 1.0, |_| {});
        assert!(rms(&l[..4800]) > 0.02, "demasiado bajo ({})", rms(&l[..4800]));
    }
}
