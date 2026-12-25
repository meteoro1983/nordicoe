//! Piano acústico por síntesis modal (sin muestras).
//!
//! Cada nota es una suma de osciladores amortiguados: un grupo por cuerda del coro (1 en el bajo,
//! 2 en el registro medio-grave, 3 de ahí hacia arriba), levemente desafinados, que dan el batido
//! y la doble pendiente de caída. Lo que le da carácter de piano:
//!
//! * parciales inarmónicos: `f_n = n·f0·√(1 + B·n²)`, con B creciendo hacia los agudos;
//! * afinación estirada: graves algo bajos y agudos algo altos (octavas "ensanchadas"), más una
//!   pequeña imperfección fija por nota, como una afinación real;
//! * espectro del martillo: golpe a 1/8 de la cuerda (anula el 8º parcial) y brillo según velocidad;
//! * tiempos de caída que dependen de la nota (graves largos) y del parcial (agudos más cortos);
//! * apagador: al soltar la tecla el sonido se corta rápido (con un golpecito seco), salvo con el
//!   pedal de sostenido; las notas muy agudas no tienen apagador;
//! * **resonancia por simpatía**: al tocar una nota vibran las cuerdas libres que comparten sus
//!   armónicos (octavas y quintas), las de teclas sostenidas o todas con el pedal bajado;
//! * golpe de martillo (ruido breve) y un filtro de brillo general tipo tapa de la caja.
//!
//! Cada oscilador se actualiza con una rotación amortiguada (s, c) → (a·s + b·c, a·c − b·s),
//! con `a = d·cos ω`, `b = d·sin ω`: la caída exponencial va incluida en la propia rotación.

use super::{midi_note_to_freq, onepole_coef, pan_gains, Rng};
use std::f32::consts::TAU;

/// Notas que pueden sonar a la vez.
const MAX_VOICES: usize = 24;
/// Cuerdas que vibran por simpatía a la vez (voces livianas, aparte de las notas tocadas).
const MAX_GHOSTS: usize = 12;
const MAX_PARTIALS: usize = 64;
const GHOST_PARTIALS: usize = 5;
const MAX_STRINGS: usize = 3;
const MAX_OSC: usize = MAX_PARTIALS * MAX_STRINGS;
/// Por encima de esta nota (do 7) el piano no tiene apagadores.
const LAST_DAMPED_NOTE: u8 = 93;
/// Teclas del piano (la0 a do8) y relación con la nota tocada: (semitonos, peso). Las cuerdas a una
/// octava, una quinta+octava o dos octavas comparten armónicos con la tocada.
const SYMPATHY: [(i32, f32); 6] = [(12, 1.0), (19, 0.7), (24, 0.5), (-12, 0.7), (-19, 0.5), (-24, 0.35)];
/// Cuánto más largo es el release con LONG RELEASE.
const LONG_RELEASE_SCALE: f32 = 2.4;

#[derive(Clone, Copy)]
pub struct Settings {
    /// Brillo general, 0..1 (0,5 neutro).
    pub brightness: f32,
    /// Multiplicador de la duración de las notas (0,5..1,5).
    pub sustain_time: f32,
    pub level: f32,
    /// 0 = piano de cola, 1 = vertical, 2 = clav (lo fija el motor según el selector).
    pub kind: u8,
    /// Nivel de la resonancia por simpatía, lineal (0 = apagada, 1 = normal).
    pub string_res: f32,
    /// Release más largo (más legato), como el LONG RELEASE del Nord.
    pub long_release: bool,
    /// Curva de toque, 0..1 (0,5 = neutra): más alto, menos fuerza hace falta para sonar fuerte.
    /// La aplica el motor a los pianos y a los eléctricos.
    pub touch: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { brightness: 0.5, sustain_time: 1.0, level: 1.0, kind: 0, string_res: 1.0, long_release: false, touch: 0.5 }
    }
}

#[derive(Clone, Copy, Default)]
struct Osc {
    s: f32,
    c: f32,
    a: f32,
    b: f32,
    gl: f32,
    gr: f32,
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    gate: bool,
    sustained: bool,
    /// Cuerda que vibra por simpatía (no se tocó): sigue viva mientras el pedal o su tecla la sueltan.
    ghost: bool,
    note: u8,
    kind: u8,
    age: u32,
    max_age: u32,
    n_osc: usize,
    env: f32,
    rel_k: f32,
    noise_env: f32,
    noise_k: f32,
    noise_amp: f32,
    noise_lp: f32,
    noise_a: f32,
    /// Subida del ataque (0→1): el fieltro del martillo no excita la cuerda de golpe.
    att: f32,
    att_a: f32,
    osc: [Osc; MAX_OSC],
}

impl Voice {
    fn idle() -> Self {
        Self {
            active: false,
            gate: false,
            sustained: false,
            ghost: false,
            note: 0,
            kind: 0,
            age: 0,
            max_age: 0,
            n_osc: 0,
            env: 0.0,
            rel_k: 1.0,
            noise_env: 0.0,
            noise_k: 0.0,
            noise_amp: 0.0,
            noise_lp: 0.0,
            noise_a: 0.0,
            att: 1.0,
            att_a: 1.0,
            osc: [Osc::default(); MAX_OSC],
        }
    }
}

/// Filtro de segundo orden (forma directa I) para la caja.
#[derive(Clone, Copy, Default)]
struct Bq {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Bq {
    fn pasaaltos(fc: f32, q: f32, sr: f32) -> Self {
        let w = TAU * fc / sr;
        let (c, al) = (w.cos(), w.sin() / (2.0 * q));
        let a0 = 1.0 + al;
        Self { b0: (1.0 + c) / 2.0 / a0, b1: -(1.0 + c) / a0, b2: (1.0 + c) / 2.0 / a0, a1: -2.0 * c / a0, a2: (1.0 - al) / a0, ..Default::default() }
    }
    /// Pasabanda de ganancia pico 1 en `fc`.
    fn pasabanda(fc: f32, q: f32, sr: f32) -> Self {
        let w = TAU * fc / sr;
        let (c, al) = (w.cos(), w.sin() / (2.0 * q));
        let a0 = 1.0 + al;
        Self { b0: al / a0, b1: 0.0, b2: -al / a0, a1: -2.0 * c / a0, a2: (1.0 - al) / a0, ..Default::default() }
    }
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
    fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }
}

/// Modos de la caja y el tablero: (frecuencia, Q, ganancia). Medidos contra Pianoteq: en do 2 la
/// segunda parcial queda ~24 dB por encima del fundamental porque el tablero no reproduce los 65 Hz.
const CAJA_MODOS: [(f32, f32, f32); 6] = [(110.0, 4.0, 0.8), (130.0, 5.0, 0.7), (165.0, 5.0, 0.9), (250.0, 5.0, 0.7), (400.0, 4.0, 0.15), (620.0, 3.0, 0.2)];
const CAJA_CORTE: f32 = 90.0;
const N_CAJA: usize = CAJA_MODOS.len();

pub struct Piano {
    /// Caja por canal: dos pasaaltos en serie (corte grave del tablero) y modos en paralelo.
    caja_hp: [[Bq; 2]; 2],
    caja_bp: [[Bq; N_CAJA]; 2],
    sr: f32,
    /// Las primeras `MAX_VOICES` son notas tocadas; las siguientes, cuerdas por simpatía.
    voices: Vec<Voice>,
    pedal: bool,
    /// Teclas apretadas ahora mismo (sus cuerdas no tienen el apagador puesto).
    held: [bool; 128],
    rng: Rng,
    tilt_lp: [f32; 2],
    /// Último valor de los ajustes, usado al empezar notas nuevas.
    time_scale: f32,
    kind: u8,
    string_res: f32,
    release_scale: f32,
}

/// Inarmonicidad de la cuerda: crece hacia los agudos.
fn inharmonicity(note: u8) -> f32 {
    (0.00015 * (0.075 * (note as f32 - 48.0)).exp()).clamp(0.00003, 0.02)
}

/// Tiempo de caída (a −60 dB) del primer parcial, en segundos.
fn fundamental_t60(freq: f32) -> f32 {
    (21.0 * (freq / 27.5).powf(-0.55)).clamp(1.4, 20.0)
}

/// Corrección del tiempo de caída por registro (medida contra la referencia): graves y medios caen
/// más rápido que el modelo base y los agudos bastante más lento.
fn t60_registro(note: u8) -> f32 {
    let n = note as f32;
    if n <= 60.0 {
        1.0
    } else if n <= 72.0 {
        1.0 + 1.1 * (n - 60.0) / 12.0
    } else {
        2.1 + 0.1 * ((n - 72.0) / 12.0).clamp(0.0, 1.0)
    }
}

/// Tiempo de caída (a −60 dB) del clav: corto, y más corto aún hacia los agudos.
fn clav_t60(freq: f32) -> f32 {
    (2.2 * (freq / 130.8).powf(-0.6)).clamp(0.25, 3.0)
}

/// Desvío de la afinación estirada, en cents, respecto de la temperada: nulo en el centro del
/// teclado, unos −25 cents en la0 y +25 en do8 (los parciales inarmónicos obligan a "abrir" las
/// octavas, como hace un afinador).
fn stretch_cents(note: u8) -> f32 {
    (2.9e-4 * (note as f32 - 65.0).powi(3)).clamp(-30.0, 30.0)
}

/// Constante de tiempo del apagador (s) por nota, medida contra la referencia: lento en los graves,
/// algo más rápido hacia do 5 y casi sin apagador en los agudos (do 6 sigue sonando al soltar).
fn damper_tau(note: u8) -> f32 {
    let n = note as f32;
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t.clamp(0.0, 1.0);
    if n <= 36.0 {
        0.15
    } else if n <= 60.0 {
        lerp(0.15, 0.13, (n - 36.0) / 24.0)
    } else if n <= 72.0 {
        lerp(0.13, 0.20, (n - 60.0) / 12.0)
    } else if n <= 84.0 {
        lerp(0.20, 0.90, (n - 72.0) / 12.0)
    } else {
        lerp(0.90, 2.0, (n - 84.0) / 9.0)
    }
}

/// Número pseudoaleatorio fijo por nota, en 0..1.
fn hash01(note: u8) -> f32 {
    let h = (note as u32).wrapping_mul(2_654_435_761) >> 8;
    (h & 0xFFFF) as f32 / 65_535.0
}

/// Imperfección fija de la afinación de cada nota, ±1,5 cents.
fn tuning_noise_cents(note: u8) -> f32 {
    (hash01(note) - 0.5) * 3.0
}

/// Cuerdas por nota: una en los bajos envueltos, dos en el registro medio-grave, tres arriba. El
/// clav tiene una sola.
fn strings_for(note: u8, kind: u8) -> usize {
    if kind == 2 || note <= 35 {
        1
    } else if note <= 46 {
        2
    } else {
        3
    }
}

impl Piano {
    pub fn new() -> Self {
        Self {
            sr: 44_100.0,
            voices: vec![Voice::idle(); MAX_VOICES + MAX_GHOSTS],
            pedal: false,
            held: [false; 128],
            rng: Rng::new(0xBEEF),
            tilt_lp: [0.0; 2],
            caja_hp: [[Bq::default(); 2]; 2],
            caja_bp: [[Bq::default(); N_CAJA]; 2],
            time_scale: 1.0,
            kind: 0,
            string_res: 1.0,
            release_scale: 1.0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        for c in 0..2 {
            self.caja_hp[c] = [Bq::pasaaltos(CAJA_CORTE, 0.707, sr); 2];
            for (i, (f, q, _)) in CAJA_MODOS.iter().enumerate() {
                self.caja_bp[c][i] = Bq::pasabanda(*f, *q, sr);
            }
        }
    }

    pub fn reset(&mut self) {
        for v in self.voices.iter_mut() {
            v.active = false;
        }
        self.pedal = false;
        self.held = [false; 128];
        self.tilt_lp = [0.0; 2];
        for c in 0..2 {
            self.caja_hp[c].iter_mut().for_each(Bq::reset);
            self.caja_bp[c].iter_mut().for_each(Bq::reset);
        }
    }

    pub fn sustain(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            for v in self.voices.iter_mut().filter(|v| v.active && v.sustained) {
                v.sustained = false;
            }
        }
    }

    pub fn all_notes_off(&mut self) {
        self.held = [false; 128];
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.gate = false;
        }
    }

    pub fn note_off(&mut self, note: u8) {
        let sr = self.sr;
        self.held[(note & 0x7F) as usize] = false;
        for v in self.voices.iter_mut().filter(|v| v.active && v.gate && v.note == note) {
            v.gate = false;
            v.sustained = self.pedal;
            if !self.pedal {
                // El golpecito seco del apagador al caer sobre la cuerda; en el clav, el fieltro
                // es más audible.
                let (amp, hz) = if v.kind == 2 { (0.03, 2500.0) } else { (0.010, 1400.0) };
                v.noise_env = 1.0;
                v.noise_k = (-1.0 / (0.004 * sr)).exp();
                v.noise_amp = amp * (1.2 - 0.6 * ((note as f32 - 21.0) / 87.0).clamp(0.0, 1.0));
                v.noise_a = onepole_coef(hz, sr);
            }
        }
    }

    /// Arma una voz. `ghost` = `Some(ganancia)` para una cuerda que vibra por simpatía: pocos
    /// parciales, una sola cuerda, sin golpe de martillo y a ese nivel relativo.
    fn build_voice(&self, note: u8, vel: f32, ghost: Option<f32>) -> Voice {
        let sr = self.sr;
        let kind = self.kind;
        let is_ghost = ghost.is_some();
        let f0 = midi_note_to_freq(note) * 2f32.powf((stretch_cents(note) + tuning_noise_cents(note)) / 1200.0);

        // Carácter de cada tipo: (posición del golpe, desvío del brillo, duración, inarmonicidad,
        // fuerza del golpe del martillo). El clav tiene cuerda simple, casi sin inarmonicidad y un
        // espectro muy brillante filtrado por la posición de la pastilla.
        let (strike_pos, rolloff_shift, t60_mul, inh_mul, hammer_mul, fc_mul) = match kind {
            1 => (1.0 / 9.0, 0.10, 0.55, 1.7, 1.4, 0.9),
            2 => (1.0 / 7.0, -0.85, 1.0, 0.15, 0.7, 6.0),
            _ => (1.0 / 8.0, 0.0, 1.0, 1.0, 1.0, 1.0),
        };
        let n_strings = if is_ghost { 1 } else { strings_for(note, kind) };
        // Los graves necesitan muchos más parciales para llegar a los 3–4 kHz (Pianoteq tiene energía ahí; con 24 se cortaba en ~1,5 kHz).
        let max_partials = if is_ghost { GHOST_PARTIALS } else if note < 42 { MAX_PARTIALS } else if note < 52 { 48 } else { 24 };
        let b_inh = inharmonicity(note) * inh_mul;
        let t60_base = if kind == 2 { clav_t60(f0) } else { fundamental_t60(f0) * t60_mul * t60_registro(note) };
        let t60_1 = t60_base * self.time_scale * if is_ghost { 0.7 } else { 1.0 };

        let mut v = Voice::idle();
        v.active = true;
        v.gate = !is_ghost;
        v.ghost = is_ghost;
        v.note = note;
        v.kind = kind;

        // Espectro del martillo: más brillante cuanto más fuerte se toca.
        let vel = vel.clamp(0.02, 1.0);
        // Graves: los parciales medios y altos pesan más (el espectro de Pianoteq en do 2 es casi plano hasta el 10.º).
        let rolloff = (1.5 - 0.9 * vel + rolloff_shift).max(0.2);
        // Pasabajos del contacto martillo-cuerda: corte más alto cuanto más fuerte se toca (medido contra
        // Pianoteq 9: brillo ≈ 0,6 kHz suave, 0,8 medio y 1,2 kHz fuerte; sin energía arriba de los ~2–3 kHz).
        // Los graves necesitan más corte (sus parciales están más juntos) y los agudos menos.
        let registro = 1.0 + 1.0 * ((56.0 - note as f32) / 20.0).clamp(0.0, 1.0) - 0.35 * ((note as f32 - 60.0) / 24.0).clamp(0.0, 1.0);
        // En los agudos casi todo es el fundamental: el corte nunca baja de 1,8× la frecuencia de la nota.
        // Graves: tocados fuerte se abren mucho más (Pianoteq: brillo ×2,3 entre suave y fuerte en do 2).
        let graves_abren = 1.0 + 1.3 * vel * vel * ((52.0 - note as f32) / 16.0).clamp(0.0, 1.0);
        let fc = ((650.0 + 2300.0 * vel.powf(1.3)) * registro * graves_abren * fc_mul).max(if note >= 72 { 1.5 } else { 1.8 } * f0);
        // Apertura estéreo de los parciales: ancha en el centro del teclado, angosta arriba.
        let apertura = 0.85 - 0.55 * ((note as f32 - 52.0) / 24.0).clamp(0.0, 1.0) - 0.65 * ((40.0 - note as f32) / 16.0).clamp(0.0, 1.0)
            + 0.25 * (1.0 - ((note as f32 - 57.0).abs() / 12.0).clamp(0.0, 1.0));
        let pan = ((note as f32 - 60.0) / 60.0 * 0.8).clamp(-0.8, 0.8);
        let fase_pan = 5.1 * hash01(note);
        // El ancho del coro cambia de una nota a otra: no todas baten igual.
        let width = 0.7 + 0.8 * hash01(note.wrapping_add(31));
        let mut n_osc = 0;
        let mut amp_sum = 0.0;

        for n in 1..=max_partials {
            let nf = n as f32;
            let fn_hz = nf * f0 * (1.0 + b_inh * nf * nf).sqrt();
            if fn_hz > 0.45 * sr {
                break;
            }
            // El martillo tiene ancho y las cuerdas rigidez: el nulo del golpe no es total (Pianoteq mantiene el 8.º a ≈ −8 dB).
            let mut strike = ((std::f32::consts::PI * nf * strike_pos).sin().powi(2) + 0.045).sqrt() / 1.0225_f32.sqrt();
            if kind == 2 {
                strike *= 0.5 + 0.5 * (std::f32::consts::PI * nf * 0.22).sin().abs();
            }
            let lp = 1.0 / (1.0 + (fn_hz / fc).powi(4));
            let amp = strike / nf.powf(rolloff) * lp;
            // Los parciales altos se apagan antes (por orden y por frecuencia absoluta).
            let bajo = ((60.0 - note as f32) / 24.0).clamp(0.0, 1.0);
            let t60 = (t60_1 / (1.0 + (0.30 - 0.17 * bajo) * (nf - 1.0) + 2.0 * (fn_hz / 3000.0).powf(1.5))).max(0.15);
            // Cada parcial vibra en un punto distinto del tablero: imagen estéreo ancha y poco correlada.
            let pan_n = (pan + apertura * (1.7 * nf + fase_pan).sin()).clamp(-0.95, 0.95);
            // Cada cuerda del coro: (desafinación en Hz, nivel, factor de duración, lado del panorama).
            // Las segundas y terceras cuerdas caen más lento (postsonido).
            let beat = (0.30 + 0.22 * ((n % 3) as f32)) * width;
            let strings = [(0.0f32, 1.0f32, 1.0f32, -0.22f32), (beat, 0.8, 1.6, 0.22), (-0.7 * beat, 0.7, 2.0, 0.0)];
            for (detune_hz, amp_mul, t60_mul, side) in strings.into_iter().take(n_strings) {
                let w = TAU * (fn_hz + detune_hz) / sr;
                let d = 10f32.powf(-3.0 / (t60 * t60_mul * sr));
                let (gl, gr) = pan_gains((pan_n + side).clamp(-1.0, 1.0));
                let a_j = amp * amp_mul;
                amp_sum += a_j;
                v.osc[n_osc] = Osc { s: 0.0, c: a_j, a: d * w.cos(), b: d * w.sin(), gl, gr };
                n_osc += 1;
            }
        }
        // Normaliza para que la energía inicial sea parecida en todas las notas, y escala por velocidad.
        // Más suave en los agudos: ahí el rango entre piano y forte es menor.
        // En los agudos más rango (Pianoteq: ~21 dB entre suave y fuerte también en do 6), con el nivel medio compensado.
        let agudo = ((note as f32 - 72.0) / 12.0).clamp(0.0, 1.0);
        let expo = 1.75 + 0.35 * agudo;
        let gain = 0.50 * (1.0 + 0.17 * agudo) * vel.powf(expo) / amp_sum.max(1e-3).sqrt().max(1.0) * ghost.unwrap_or(1.0);
        for o in v.osc[..n_osc].iter_mut() {
            o.c *= gain;
        }
        v.n_osc = n_osc;
        v.env = 1.0;
        if !is_ghost {
            // Ataque más lento cuanto más suave se toca (de ~15 ms a ~3 ms de constante de tiempo).
            let tau_att = if kind == 2 { 0.0008 } else { 0.003 + 0.013 * (1.0 - vel) };
            v.att = 0.0;
            v.att_a = 1.0 - (-1.0 / (tau_att * sr)).exp();
        }
        v.max_age = (t60_1 * 1.6 * sr) as u32;

        // Golpe del martillo: ruido filtrado, más presente en los graves y con velocidad alta.
        if !is_ghost {
            v.noise_env = 1.0;
            v.noise_k = (-1.0 / (0.010 * sr)).exp();
            v.noise_amp = 0.06 * hammer_mul * vel.powf(1.2) * (1.2 - 0.6 * ((note as f32 - 21.0) / 87.0).clamp(0.0, 1.0));
            v.noise_a = onepole_coef(900.0 + 3500.0 * vel, sr);
        }
        v
    }

    pub fn note_on(&mut self, note: u8, vel: f32) {
        let idx = self.voices[..MAX_VOICES]
            .iter()
            .position(|v| !v.active)
            // Sin voces libres: roba la más vieja.
            .or_else(|| self.voices[..MAX_VOICES].iter().enumerate().max_by_key(|(_, v)| v.age).map(|(i, _)| i))
            .unwrap_or(0);
        self.held[(note & 0x7F) as usize] = true;
        self.voices[idx] = self.build_voice(note, vel, None);

        // Resonancia por simpatía: las cuerdas libres que comparten armónicos con la tocada.
        if self.string_res > 0.01 {
            for (offset, weight) in SYMPATHY {
                let partner = note as i32 + offset;
                if !(21..=108).contains(&partner) {
                    continue;
                }
                let partner = partner as u8;
                // Solo vibran las cuerdas sin apagador: con el pedal bajado, todas; si no, las de
                // las teclas que siguen apretadas.
                if !(self.pedal || self.held[partner as usize]) {
                    continue;
                }
                if self.voices[MAX_VOICES..].iter().any(|g| g.active && g.note == partner) {
                    continue;
                }
                let gain = 0.10 * self.string_res * weight * vel.clamp(0.0, 1.0).powf(1.2);
                let ghost = self.build_voice(partner, 0.6, Some(gain));
                let slot = self.voices[MAX_VOICES..]
                    .iter()
                    .position(|g| !g.active)
                    .or_else(|| self.voices[MAX_VOICES..].iter().enumerate().max_by_key(|(_, g)| g.age).map(|(i, _)| i))
                    .unwrap_or(0);
                self.voices[MAX_VOICES + slot] = ghost;
            }
        }
    }

    pub fn render(&mut self, s: &Settings, left: &mut [f32], right: &mut [f32]) {
        let sr = self.sr;
        self.time_scale = s.sustain_time.clamp(0.3, 2.0);
        self.kind = s.kind.min(2);
        self.string_res = s.string_res.clamp(0.0, 2.0);
        self.release_scale = if s.long_release { LONG_RELEASE_SCALE } else { 1.0 };
        let tilt = -0.6 + 1.6 * s.brightness.clamp(0.0, 1.0);
        let tilt_a = onepole_coef(1500.0, sr);
        let level = 1.0 * s.level;
        let (pedal, held_keys, release_scale) = (self.pedal, self.held, self.release_scale);

        for i in 0..left.len() {
            let (mut sl, mut sr_mix) = (0.0f32, 0.0f32);
            for v in self.voices.iter_mut().filter(|v| v.active) {
                // Una cuerda que vibra por simpatía solo está libre mientras haya pedal o tecla.
                let held = if v.ghost { pedal || held_keys[v.note as usize] } else { v.gate || v.sustained };
                if !held && v.note <= LAST_DAMPED_NOTE {
                    if v.rel_k >= 1.0 {
                        // Apagador: los graves tardan más en callar que los agudos.
                        let tau = if v.kind == 2 { 0.012 } else { damper_tau(v.note) };
                        v.rel_k = (-1.0 / (tau * release_scale * sr)).exp();
                    }
                    v.env *= v.rel_k;
                } else if !held {
                    v.env *= 0.99998; // sin apagador: sigue sonando hasta apagarse sola
                } else {
                    v.rel_k = 1.0; // vuelve a estar libre: el próximo apagado calcula su tiempo
                }
                v.age = v.age.saturating_add(1);

                let (mut al, mut ar) = (0.0f32, 0.0f32);
                for o in v.osc[..v.n_osc].iter_mut() {
                    let s_new = o.a * o.s + o.b * o.c;
                    let c_new = o.a * o.c - o.b * o.s;
                    o.s = s_new;
                    o.c = c_new;
                    al += s_new * o.gl;
                    ar += s_new * o.gr;
                }
                v.att += (1.0 - v.att) * v.att_a;
                al *= v.att;
                ar *= v.att;
                // Golpe de martillo (y toc del apagador al soltar).
                if v.noise_env > 1e-4 {
                    v.noise_lp += v.noise_a * (self.rng.next() - v.noise_lp);
                    let n = v.noise_lp * v.noise_env * v.noise_amp;
                    v.noise_env *= v.noise_k;
                    al += n;
                    ar += n;
                }
                sl += al * v.env;
                sr_mix += ar * v.env;

                if v.env < 1e-4 || v.age > v.max_age {
                    v.active = false;
                }
            }
            // Respuesta de caja y tablero (no en el clav, que no tiene).
            if self.kind != 2 {
                for (c, x) in [&mut sl, &mut sr_mix].into_iter().enumerate() {
                    let h0 = self.caja_hp[c][0].process(*x);
                    let h = self.caja_hp[c][1].process(h0);
                    let mut y = h;
                    for (i, (_, _, g)) in CAJA_MODOS.iter().enumerate() {
                        y += g * self.caja_bp[c][i].process(h);
                    }
                    *x = y * 0.72; // compensa lo que suma la caja (≈ −3 dB)
                }
            }
            // Brillo de la caja: realce/atenuación de agudos con un pasabajos de 1,5 kHz.
            self.tilt_lp[0] += tilt_a * (sl - self.tilt_lp[0]);
            self.tilt_lp[1] += tilt_a * (sr_mix - self.tilt_lp[1]);
            left[i] += (sl + tilt * (sl - self.tilt_lp[0])) * level;
            right[i] += (sr_mix + tilt * (sr_mix - self.tilt_lp[1])) * level;
        }
    }
}

impl Default for Piano {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SR: f32 = 48_000.0;

    fn play(note: u8, vel: f32, secs: f32) -> (Vec<f32>, Vec<f32>) {
        let mut p = Piano::new();
        p.set_sample_rate(SR);
        p.note_on(note, vel);
        let n = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            p.render(&Settings::default(), cl, cr);
        }
        (l, r)
    }

    #[test]
    fn note_has_its_pitch_and_slightly_stretched_partials() {
        let (l, _) = play(57, 0.8, 1.5); // la3 = 220 Hz
        let x = &l[(0.1 * SR) as usize..];
        let f1 = tone_level(x, 220.0, SR);
        let f2 = tone_level(x, 440.0, SR).max(tone_level(x, 440.5, SR)).max(tone_level(x, 441.0, SR));
        assert!(f1 > 0.002, "falta el fundamental ({f1})");
        assert!(f2 > f1 * 0.05, "falta el 2º parcial");
        // Entre la nota y su quinta (330 Hz) no debe haber energía comparable: el timbre es tonal.
        assert!(tone_level(x, 330.0, SR) < f1 * 0.05);
    }

    #[test]
    fn harder_playing_is_louder_and_brighter() {
        let (soft, _) = play(60, 0.25, 1.0);
        let (hard, _) = play(60, 1.0, 1.0);
        assert!(rms(&hard) > rms(&soft) * 2.0);
        // Brillo = 6º parcial (estirado por la inarmonicidad, ~1580 Hz) sobre el fundamental (~261,7 Hz).
        let ratio = |x: &[f32]| {
            let x = &x[2400..];
            let p6 = tone_level(x, 1580.2, SR).max(tone_level(x, 1581.0, SR)).max(tone_level(x, 1582.0, SR));
            p6 / tone_level(x, 261.7, SR).max(1e-9)
        };
        let rs = ratio(&soft);
        let rh = ratio(&hard);
        assert!(rh > rs, "más fuerte debe ser más brillante ({rs} vs {rh})");
    }

    #[test]
    fn bass_rings_longer_than_treble() {
        let tail = |note| {
            let (l, _) = play(note, 0.8, 4.0);
            rms(&l[(3.0 * SR) as usize..]) / rms(&l[(0.2 * SR) as usize..(0.4 * SR) as usize]).max(1e-9)
        };
        assert!(tail(36) > tail(84) * 2.0);
    }

    #[test]
    fn damper_silences_the_key_but_the_pedal_holds_it() {
        let run = |pedal: bool| {
            let mut p = Piano::new();
            p.set_sample_rate(SR);
            p.sustain(pedal);
            p.note_on(60, 0.8);
            let mut l = vec![0.0; (0.3 * SR) as usize];
            let mut r = l.clone();
            p.render(&Settings::default(), &mut l, &mut r);
            p.note_off(60);
            let mut l2 = vec![0.0; (1.0 * SR) as usize];
            let mut r2 = l2.clone();
            for (cl, cr) in l2.chunks_mut(256).zip(r2.chunks_mut(256)) {
                p.render(&Settings::default(), cl, cr);
            }
            rms(&l2[(0.6 * SR) as usize..])
        };
        let released = run(false);
        let held = run(true);
        assert!(held > 0.002, "el pedal no sostiene ({held})");
        assert!(released < held * 0.02, "el apagador no calla la nota ({released} vs {held})");
    }

    #[test]
    fn pedal_up_releases_held_notes() {
        let mut p = Piano::new();
        p.set_sample_rate(SR);
        p.sustain(true);
        p.note_on(60, 0.8);
        p.note_off(60);
        p.sustain(false);
        let mut l = vec![0.0; (2.0 * SR) as usize];
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            p.render(&Settings::default(), cl, cr);
        }
        assert!(rms(&l[(1.6 * SR) as usize..]) < 1e-4);
    }

    #[test]
    fn loudness_is_similar_across_the_keyboard() {
        let levels: Vec<f32> = [28u8, 40, 52, 64, 76, 88, 100]
            .iter()
            .map(|&n| {
                let (l, _) = play(n, 0.7, 0.6);
                20.0 * rms(&l[(0.05 * SR) as usize..(0.45 * SR) as usize]).max(1e-9).log10()
            })
            .collect();
        let (min, max) = (levels.iter().cloned().fold(f32::MAX, f32::min), levels.iter().cloned().fold(f32::MIN, f32::max));
        assert!(max - min < 14.0, "parejo de grave a agudo: {levels:?}");
        assert!(max < -6.0, "demasiado fuerte: {levels:?}");
    }

    #[test]
    fn stereo_image_follows_the_keyboard() {
        let (lo_l, lo_r) = play(30, 0.8, 0.5);
        let (hi_l, hi_r) = play(90, 0.8, 0.5);
        assert!(rms(&lo_l) > rms(&lo_r), "los graves van a la izquierda");
        assert!(rms(&hi_r) > rms(&hi_l), "los agudos van a la derecha");
    }

    fn play_kind(kind: u8, note: u8, vel: f32, secs: f32) -> Vec<f32> {
        let mut p = Piano::new();
        p.set_sample_rate(SR);
        let s = Settings { kind, ..Default::default() };
        let n = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        p.render(&s, &mut l[..1], &mut r[..1]); // fija el tipo antes de la nota
        p.note_on(note, vel);
        for (cl, cr) in l[1..].chunks_mut(256).zip(r[1..].chunks_mut(256)) {
            p.render(&s, cl, cr);
        }
        l
    }

    #[test]
    fn upright_dies_faster_than_the_grand() {
        let tail = |kind| {
            let l = play_kind(kind, 48, 0.8, 5.0);
            rms(&l[(3.5 * SR) as usize..]) / rms(&l[(0.2 * SR) as usize..(0.4 * SR) as usize]).max(1e-9)
        };
        assert!(tail(1) < tail(0) * 0.6, "el vertical debe sostener menos ({} vs {})", tail(1), tail(0));
    }

    #[test]
    fn clav_is_bright_short_and_keeps_its_pitch() {
        let l = play_kind(2, 57, 0.9, 2.0);
        let x = &l[(0.02 * SR) as usize..(0.3 * SR) as usize];
        let f1 = tone_level(x, 220.0, SR);
        assert!(f1 > 0.002, "el clav pierde el tono ({f1})");
        // Muy brillante: hay energía clara en los armónicos altos.
        let high = (6..=12).map(|n| tone_level(x, 220.0 * n as f32, SR)).fold(0.0, f32::max);
        assert!(high > f1 * 0.08, "el clav debe ser brillante ({high} vs {f1})");
        // Mucho más corto que el piano de cola.
        let grand = play_kind(0, 57, 0.9, 2.0);
        let after = |v: &[f32]| rms(&v[(1.5 * SR) as usize..]) / rms(&v[(0.1 * SR) as usize..(0.3 * SR) as usize]).max(1e-9);
        assert!(after(&l) < after(&grand) * 0.3);
    }

    #[test]
    fn clav_has_a_release_thunk_but_other_pianos_do_not() {
        // Tras soltar, el clav dispara su golpecito (ruido a pleno); los otros pianos, no.
        let thunk_level = |kind: u8| {
            let mut p = Piano::new();
            p.set_sample_rate(SR);
            let s = Settings { kind, ..Default::default() };
            p.render(&s, &mut [0.0; 1], &mut [0.0; 1]);
            p.note_on(72, 0.6);
            let mut l = vec![0.0; (0.3 * SR) as usize];
            let mut r = l.clone();
            for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                p.render(&s, cl, cr);
            }
            p.note_off(72);
            p.voices.iter().filter(|v| v.active).map(|v| v.noise_env * v.noise_amp).fold(0.0, f32::max)
        };
        // Todos los pianos sueltan un golpecito de apagador; el fieltro del clav se oye mucho más.
        assert!(thunk_level(0) > 0.0, "el piano también debe soltar su golpecito");
        assert!(thunk_level(2) > thunk_level(0) * 2.0, "el toc del clav debe ser más fuerte");
    }

    #[test]
    fn tuning_is_stretched_and_strings_grow_with_the_register() {
        assert!(stretch_cents(21) < -15.0, "los graves deben quedar bajos ({})", stretch_cents(21));
        assert!(stretch_cents(108) > 15.0, "los agudos deben quedar altos ({})", stretch_cents(108));
        assert!(stretch_cents(65).abs() < 0.01, "el centro queda temperado");
        assert!(stretch_cents(30) < stretch_cents(50) && stretch_cents(50) < stretch_cents(90));
        // Una cuerda en el bajo, dos en el medio-grave, tres arriba; el clav, una sola.
        assert_eq!((strings_for(30, 0), strings_for(40, 0), strings_for(60, 0), strings_for(60, 2)), (1, 2, 3, 1));
        // Imperfección fija por nota: acotada y no siempre igual.
        let noise: Vec<f32> = (21..=108).map(tuning_noise_cents).collect();
        assert!(noise.iter().all(|c| c.abs() <= 1.5 + 1e-3));
        assert!(noise.iter().cloned().fold(f32::MIN, f32::max) - noise.iter().cloned().fold(f32::MAX, f32::min) > 1.0);
    }

    /// Cuánto suena la cuerda de do 4 (octava abajo) tras tocar do 5.
    fn ghost_level(pedal: bool, string_res: f32) -> f32 {
        let mut p = Piano::new();
        p.set_sample_rate(SR);
        let s = Settings { string_res, ..Default::default() };
        p.render(&s, &mut [0.0; 1], &mut [0.0; 1]); // fija los ajustes
        p.sustain(pedal);
        p.note_on(72, 0.9);
        let n = (2.0 * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            p.render(&s, cl, cr);
        }
        // do 5 (523 Hz) no tiene energía en 261,6 Hz: lo que haya ahí viene de la cuerda de simpatía.
        let x = &l[(0.3 * SR) as usize..];
        [261.2, 261.5, 261.8, 262.1].iter().map(|f| tone_level(x, *f, SR)).fold(0.0, f32::max)
    }

    #[test]
    fn sympathetic_strings_ring_with_the_pedal_down_and_only_then() {
        let with_pedal = ghost_level(true, 1.0);
        assert!(with_pedal > ghost_level(false, 1.0) * 3.0 + 1e-6, "con el pedal bajado deben vibrar las demás cuerdas");
        assert!(with_pedal > ghost_level(true, 0.0) * 3.0 + 1e-6, "STRING RES apagada no debe resonar");
        assert!(ghost_level(true, 2.0) > with_pedal * 1.5, "el nivel de resonancia debe controlar la cantidad");
    }

    #[test]
    fn held_keys_resonate_without_the_pedal() {
        // Con do 4 apretada, tocar do 5 hace vibrar su cuerda (la tecla apretada tiene el apagador
        // levantado); sin teclas ni pedal, todas las cuerdas están apagadas.
        let run = |hold_c4: bool| {
            let mut p = Piano::new();
            p.set_sample_rate(SR);
            let s = Settings::default();
            p.render(&s, &mut [0.0; 1], &mut [0.0; 1]);
            if hold_c4 {
                p.note_on(60, 0.5);
            }
            let before = p.voices[MAX_VOICES..].iter().filter(|g| g.active).count();
            p.note_on(72, 0.9);
            p.voices[MAX_VOICES..].iter().filter(|g| g.active).count() - before
        };
        assert!(run(true) >= 1, "la cuerda de una tecla apretada debe vibrar por simpatía");
        assert_eq!(run(false), 0, "sin pedal ni teclas, las cuerdas tienen el apagador puesto");
    }

    #[test]
    fn long_release_keeps_the_note_after_letting_go() {
        let after = |long: bool| {
            let mut p = Piano::new();
            p.set_sample_rate(SR);
            let s = Settings { long_release: long, string_res: 0.0, ..Default::default() };
            p.render(&s, &mut [0.0; 1], &mut [0.0; 1]);
            p.note_on(60, 0.8);
            let (mut l, mut r) = (vec![0.0; (0.2 * SR) as usize], vec![0.0; (0.2 * SR) as usize]);
            p.render(&s, &mut l, &mut r);
            p.note_off(60);
            let (mut l, mut r) = (vec![0.0; (0.5 * SR) as usize], vec![0.0; (0.5 * SR) as usize]);
            for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                p.render(&s, cl, cr);
            }
            rms(&l[(0.3 * SR) as usize..])
        };
        assert!(after(true) > after(false) * 4.0, "{} vs {}", after(true), after(false));
    }

    #[test]
    fn many_voices_do_not_blow_up() {
        let mut p = Piano::new();
        p.set_sample_rate(SR);
        for n in 30..90 {
            p.note_on(n, 1.0);
        }
        let mut l = vec![0.0; (1.0 * SR) as usize];
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            p.render(&Settings::default(), cl, cr);
        }
        assert!(all_finite(&l) && all_finite(&r));
    }
}
