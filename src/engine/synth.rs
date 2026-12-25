//! Sintetizador del Sample Synth (tipo SYNTH): un oscilador por voz con un control de timbre,
//! filtro multimodo y tres envolventes (amplitud, filtro y oscilador) del estilo "ataque,
//! caída, suelta": con la caída al máximo la nota se sostiene.
//!
//! Además: LFO, vibrato, glide, mono/legato, unísono estéreo, arpegiador y dos ondas FM.
//! Faltan las tablas de ondas.

use super::onepole_coef;
use std::f32::consts::{PI, TAU};

const MAX_VOICES: usize = 24;
/// Cada cuántas muestras se recalculan los coeficientes del filtro.
const CONTROL: u32 = 16;
/// Desde este tiempo de caída la envolvente sostiene (INF).
pub const DECAY_INF: f32 = 44.5;
pub const T_MIN: f32 = 0.0005;
pub const T_MAX: f32 = 45.0;

pub const ONDAS: [&str; 13] = ["SINE", "TRIANGLE", "SAW", "SQUARE", "SYNC SAW", "SYNC SQUARE", "SUPER SAW", "SUPER SQUARE", "SAW 8VA", "SAW 5TH", "NOISE", "FM", "FM INHARM"];
pub const LFO_DESTINOS: [&str; 4] = ["OFF", "OSC CTRL", "FILTER", "PITCH"];
pub const LFO_FORMAS: [&str; 5] = ["TRIANGLE", "SAW", "INV SAW", "SQUARE", "S/H"];
pub const VIB_MODOS: [&str; 4] = ["OFF", "ON", "DELAY", "WHEEL"];
pub const MODOS: [&str; 3] = ["POLY", "MONO", "LEGATO"];
pub const ARP_DIRECCIONES: [&str; 4] = ["UP", "DOWN", "UP/DOWN", "RANDOM"];
/// Desafinación de las voces laterales del unísono, en cents.
const UNISONO: [f32; 4] = [0.0, 7.0, 14.0, 26.0];
pub const FILTROS: [&str; 6] = ["LP12", "LP24", "LP LADDER", "LP+HP", "BP", "HP"];
pub const SEGUIMIENTO: [&str; 4] = ["OFF", "1/3", "2/3", "3/3"];

#[derive(Clone, Copy)]
pub struct Settings {
    /// Índice en [`ONDAS`].
    pub wave: u8,
    /// Timbre, 0..1; qué hace depende de la onda.
    pub ctrl: f32,
    /// Semitonos y cents.
    pub coarse: f32,
    pub fine: f32,
    pub osc_attack: f32,
    pub osc_decay: f32,
    pub osc_release: f32,
    /// Cuánto mueve la envolvente del oscilador, -1..1.
    pub osc_amount: f32,
    /// `true`: mueve la altura (±2 octavas); `false`: mueve el timbre.
    pub osc_to_pitch: bool,
    /// Índice en [`FILTROS`].
    pub filter: u8,
    /// Frecuencia de corte en Hz.
    pub cutoff: f32,
    /// Resonancia 0..1; en LP+HP es la frecuencia del pasaaltos.
    pub reso: f32,
    /// Índice en [`SEGUIMIENTO`].
    pub track: u8,
    /// Saturación antes del filtro, 0..3.
    pub drive: u8,
    /// Cuánto abre el filtro su envolvente, 0..1.
    pub filter_amount: f32,
    pub filter_attack: f32,
    pub filter_decay: f32,
    pub filter_release: f32,
    pub filter_vel: bool,
    pub amp_attack: f32,
    pub amp_decay: f32,
    pub amp_release: f32,
    /// Cuánto pesa la fuerza de la tecla en el volumen, 0..3.
    pub amp_vel: u8,
    /// Índices en [`LFO_DESTINOS`] y [`LFO_FORMAS`]; velocidad en Hz y cantidad 0..1.
    pub lfo_target: u8,
    pub lfo_shape: u8,
    pub lfo_rate: f32,
    pub lfo_amount: f32,
    /// Índice en [`VIB_MODOS`]; velocidad en Hz, profundidad 0..1 (1 = medio tono) y retardo en segundos.
    pub vib_mode: u8,
    pub vib_rate: f32,
    pub vib_amount: f32,
    pub vib_delay: f32,
    /// Portamento 0..1.
    pub glide: f32,
    /// Índice en [`MODOS`].
    pub mono: u8,
    /// Unísono 0..3.
    pub unison: u8,
    pub arp_on: bool,
    /// Índice en [`ARP_DIRECCIONES`], octavas que recorre (1..4) y tempo (una nota por semicorchea).
    pub arp_dir: u8,
    pub arp_range: u8,
    pub arp_bpm: f32,
    pub level: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            wave: 2,
            ctrl: 0.0,
            coarse: 0.0,
            fine: 0.0,
            osc_attack: T_MIN,
            osc_decay: 1.0,
            osc_release: 0.003,
            osc_amount: 0.0,
            osc_to_pitch: false,
            filter: 1,
            cutoff: 2500.0,
            reso: 0.15,
            track: 1,
            drive: 0,
            filter_amount: 0.3,
            filter_attack: T_MIN,
            filter_decay: 1.8,
            filter_release: 0.4,
            filter_vel: true,
            amp_attack: 0.003,
            amp_decay: T_MAX,
            amp_release: 0.25,
            amp_vel: 1,
            lfo_target: 0,
            lfo_shape: 0,
            lfo_rate: 4.0,
            lfo_amount: 0.25,
            vib_mode: 0,
            vib_rate: 5.4,
            vib_amount: 0.3,
            vib_delay: 0.5,
            glide: 0.0,
            mono: 0,
            unison: 0,
            arp_on: false,
            arp_dir: 0,
            arp_range: 1,
            arp_bpm: 120.0,
            level: 1.0,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Fase {
    #[default]
    Ataque,
    Caida,
    Suelta,
}

#[derive(Clone, Copy, Default)]
struct Env {
    v: f32,
    fase: Fase,
}

/// Coeficientes de una envolvente para todo un bloque.
#[derive(Clone, Copy)]
struct Tiempos {
    sube: f32,
    cae: f32,
    suelta: f32,
}

impl Tiempos {
    fn new(a: f32, d: f32, r: f32, sr: f32) -> Self {
        // En "caída" y "suelta" el tiempo es el que tarda en bajar 60 dB.
        let k = |t: f32| (-6.9 / (t.max(0.001) * sr)).exp();
        Self {
            sube: 1.0 / (a.clamp(T_MIN, T_MAX) * sr).max(1.0),
            cae: if d >= DECAY_INF { 1.0 } else { k(d) },
            suelta: k(r),
        }
    }
}

impl Env {
    #[inline]
    fn paso(&mut self, t: &Tiempos, apretada: bool) -> f32 {
        if !apretada {
            self.fase = Fase::Suelta;
        }
        match self.fase {
            Fase::Ataque => {
                self.v += t.sube;
                if self.v >= 1.0 {
                    self.v = 1.0;
                    self.fase = Fase::Caida;
                }
            }
            Fase::Caida => self.v *= t.cae,
            Fase::Suelta => self.v *= t.suelta,
        }
        self.v
    }
}

/// Corrección de banda limitada para un salto (PolyBLEP).
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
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

#[inline]
fn sierra(p: f32, dt: f32) -> f32 {
    2.0 * p - 1.0 - blep(p, dt)
}

/// Pulso de ancho `w`, sin componente continua.
#[inline]
fn pulso(p: f32, dt: f32, w: f32) -> f32 {
    let crudo = if p < w { 1.0 } else { -1.0 };
    crudo + blep(p, dt) - blep((p + 1.0 - w).fract(), dt) - (2.0 * w - 1.0)
}

/// Oscilador esclavo reiniciado por el maestro: fase maestra `m` (paso `dm`), relación `r` ≥ 1.
#[inline]
fn sincronizado(m: f32, dm: f32, r: f32, cuadrada: bool) -> f32 {
    let x = m * r;
    let s = x.fract();
    let ds = (dm * r).min(0.45);
    // Los saltos propios del esclavo solo existen si no caen justo en el reinicio del maestro.
    let propio = |t: f32| {
        let v = blep(t, ds);
        if (t < ds && x < 1.0) || (t > 1.0 - ds && (x.floor() + 1.0) >= r) {
            0.0
        } else {
            v
        }
    };
    let fin = r.fract();
    if cuadrada {
        let crudo = if s < 0.5 { 1.0 } else { -1.0 };
        let medio = if x.floor() + 0.5 < r { blep((s + 0.5).fract(), ds) } else { 0.0 };
        let salto = if fin > 0.0 && fin < 0.5 { 0.0 } else { 1.0 };
        crudo + propio(s) - medio + salto * blep(m, dm)
    } else {
        let salto = if fin == 0.0 { 1.0 } else { fin };
        2.0 * s - 1.0 - propio(s) - salto * blep(m, dm)
    }
}

#[inline]
fn altura_de(nota: u8) -> f32 {
    (nota as f32 - 69.0) / 12.0
}

/// Fases repartidas para que las sierras no arranquen alineadas (la primera de cada grupo en cero).
fn fases(semilla: u32) -> [[f32; 7]; 3] {
    let mut s = semilla;
    let mut f = [[0.0f32; 7]; 3];
    for (g, grupo) in f.iter_mut().enumerate() {
        for (i, x) in grupo.iter_mut().enumerate() {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *x = if i == 0 && g == 0 { 0.0 } else { (s >> 16) as f32 / 65_536.0 };
        }
    }
    f
}

/// Una muestra de la onda `wave` y avance de sus fases.
#[inline]
fn oscilador(wave: u8, fase: &mut [f32; 7], dt: f32, c: f32, semilla: &mut u32) -> f32 {
    let p = fase[0];
    let x = match wave {
        0 => {
            // Distorsión de fase: con c = 0 es una senoide pura.
            let corte = 0.5 - 0.45 * c;
            let q = if p < corte { 0.5 * p / corte } else { 0.5 + 0.5 * (p - corte) / (1.0 - corte) };
            -(TAU * q).cos()
        }
        1 => {
            let pico = 0.5 + 0.45 * c;
            if p < pico { 2.0 * p / pico - 1.0 } else { 1.0 - 2.0 * (p - pico) / (1.0 - pico) }
        }
        2 => {
            let a = sierra(p, dt);
            if c > 0.0 { a - c * sierra((p + 0.5).fract(), dt) } else { a }
        }
        3 => pulso(p, dt, 0.5 - 0.45 * c),
        4 => sincronizado(p, dt, 1.0 + 7.0 * c, false),
        5 => sincronizado(p, dt, 1.0 + 7.0 * c, true),
        6 | 7 => {
            let ancho = c.powf(1.5);
            let mut suma = 0.0;
            for (k, det) in SUPER_DET.iter().enumerate() {
                let dk = (dt * (1.0 + det * ancho)).min(0.45);
                suma += if wave == 6 { sierra(fase[k], dk) } else { pulso(fase[k], dk, 0.5) };
                if k > 0 {
                    fase[k] = (fase[k] + dk).fract();
                }
            }
            suma * 0.38
        }
        8 | 9 => {
            let razon = if wave == 8 { 2.0 } else { 1.498_307 };
            let d2 = (dt * razon * (1.0 + 0.02 * c)).min(0.45);
            let otra = sierra(fase[1], d2);
            fase[1] = (fase[1] + d2).fract();
            0.7 * (sierra(p, dt) + otra)
        }
        11 | 12 => {
            // FM de dos operadores; el índice baja en los agudos para no plegar espectro.
            let razon = if wave == 11 { 1.0 } else { 3.53 };
            let indice = 5.0 * c * (1.0 - 4.0 * dt).clamp(0.0, 1.0);
            let y = (TAU * p + indice * (TAU * fase[1]).sin()).sin();
            fase[1] = (fase[1] + dt * razon).fract();
            y
        }
        _ => {
            *semilla ^= *semilla << 13;
            *semilla ^= *semilla >> 17;
            *semilla ^= *semilla << 5;
            *semilla as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    };
    fase[0] = (p + dt).fract();
    x
}

/// Escalera de cuatro polos con realimentación resuelta en la misma muestra.
#[inline]
fn escalera(z: &mut [f32; 4], x: f32, g: f32, reso: f32) -> f32 {
    let g1 = g / (1.0 + g);
    let k = 3.9 * reso;
    let estado = (g1 * g1 * g1 * z[0] + g1 * g1 * z[1] + g1 * z[2] + z[3]) * (1.0 - g1);
    let u = (x * (1.0 + 0.5 * k) - k * estado) / (1.0 + k * g1 * g1 * g1 * g1);
    let mut u = u.clamp(-3.0, 3.0);
    u -= u * u * u / 27.0;
    for e in z.iter_mut() {
        let d = (u - *e) * g1;
        u = d + *e;
        *e = u + d;
    }
    u
}

/// Desafinación (en partes de la frecuencia) y peso de las siete sierras del "super".
const SUPER_DET: [f32; 7] = [0.0, -0.11, 0.107, -0.063, 0.062, -0.02, 0.019];

#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

#[derive(Clone, Copy, Default)]
struct SvfCoef {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl SvfCoef {
    fn new(g: f32, k: f32) -> Self {
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { k, a1, a2: g * a1, a3: g * g * a1 }
    }
}

impl Svf {
    /// Devuelve (pasabajos, pasabanda, pasaaltos).
    #[inline]
    fn paso(&mut self, x: f32, c: &SvfCoef) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - c.k * v1 - v2)
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    gate: bool,
    sustained: bool,
    note: u8,
    orden: u64,
    vel: f32,
    /// Fases del oscilador: centro y, con unísono, izquierda y derecha.
    fase: [[f32; 7]; 3],
    /// Altura actual en octavas (la del glide); `None` hasta el primer bloque.
    altura: Option<f32>,
    edad: u32,
    semilla: u32,
    amp: Env,
    fil: Env,
    osc: Env,
    svf: [[Svf; 2]; 2],
    escalera: [[f32; 4]; 2],
    // Coeficientes vigentes hasta la próxima actualización.
    c1: SvfCoef,
    c2: SvfCoef,
    g: f32,
    cuenta: u32,
}

pub struct Synth {
    sr: f32,
    voices: [Voice; MAX_VOICES],
    pedal: bool,
    bend: f32,
    bend_s: f32,
    contador: u64,
    rueda: f32,
    lfo_fase: f32,
    lfo_sh: f32,
    ruido: u32,
    /// Altura de la última nota tocada, de donde arranca el glide.
    ultima: Option<f32>,
    mono: u8,
    arp: bool,
    /// Teclas apretadas (nota, fuerza, sigue apretada), en el orden en que entraron: para mono y arpegiador.
    teclas: Vec<(u8, f32, bool)>,
    arp_reloj: f32,
    arp_paso: usize,
    arp_nota: Option<u8>,
}

impl Synth {
    pub fn new() -> Self {
        Self {
            sr: 44_100.0,
            voices: [Voice::default(); MAX_VOICES],
            pedal: false,
            bend: 0.0,
            bend_s: 0.0,
            contador: 0,
            rueda: 0.0,
            lfo_fase: 0.0,
            lfo_sh: 0.0,
            ruido: 0x1234_5678,
            ultima: None,
            mono: 0,
            arp: false,
            teclas: Vec::with_capacity(128),
            arp_reloj: 0.0,
            arp_paso: 0,
            arp_nota: None,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    pub fn reset(&mut self) {
        self.voices = [Voice::default(); MAX_VOICES];
        self.pedal = false;
        self.ultima = None;
        self.teclas.clear();
        self.arp_nota = None;
    }

    pub fn sustain(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            for v in self.voices.iter_mut() {
                v.sustained = false;
            }
            self.teclas.retain(|t| t.2);
        }
    }

    pub fn pitch_bend(&mut self, value: f32) {
        self.bend = value.clamp(-1.0, 1.0);
    }

    /// Rueda de modulación, 0..1 (vibrato en modo WHEEL).
    pub fn mod_wheel(&mut self, value: f32) {
        self.rueda = value.clamp(0.0, 1.0);
    }

    /// Modo de teclado (mono y arpegiador), que las notas necesitan antes de sonar.
    pub fn configurar(&mut self, s: &Settings) {
        if s.arp_on != self.arp || s.mono != self.mono {
            self.arp = s.arp_on;
            self.mono = s.mono;
            self.all_notes_off();
        }
    }

    pub fn all_notes_off(&mut self) {
        for v in self.voices.iter_mut() {
            v.gate = false;
            v.sustained = false;
        }
        self.teclas.clear();
        self.arp_nota = None;
    }

    pub fn note_on(&mut self, note: u8, vel: f32) {
        let habia = self.teclas.iter().any(|t| t.2);
        if self.arp && !habia {
            // Una mano nueva: el patrón arranca de cero y en el acto (y reemplaza lo que dejó el pedal).
            self.teclas.clear();
            self.arp_reloj = 0.0;
            self.arp_paso = 0;
        }
        self.teclas.retain(|t| t.0 != note);
        if self.teclas.len() < 128 {
            self.teclas.push((note, vel, true));
        }
        if self.arp {
            return;
        }
        if self.mono > 0 {
            let suena = self.voices.iter().any(|v| v.active && (v.gate || v.sustained));
            self.voz_mono(note, vel, !(self.mono == 2 && suena));
        } else {
            self.voz_on(note, vel);
        }
    }

    pub fn note_off(&mut self, note: u8) {
        if self.pedal && self.arp {
            if let Some(t) = self.teclas.iter_mut().find(|t| t.0 == note) {
                t.2 = false;
            }
            return;
        }
        self.teclas.retain(|t| t.0 != note);
        if self.arp {
            return;
        }
        if self.mono > 0 {
            // Al soltar la que suena vuelve la anterior que siga apretada.
            if self.voices[0].active && self.voices[0].note == note {
                if let Some(&(n, v, _)) = self.teclas.last() {
                    self.voz_mono(n, v, self.mono != 2);
                    return;
                }
            }
        }
        self.voz_off(note);
    }

    fn voz_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.gate && v.note == note) {
            v.gate = false;
            v.sustained = self.pedal;
        }
    }

    fn voz_mono(&mut self, note: u8, vel: f32, atacar: bool) {
        for v in self.voices.iter_mut().skip(1) {
            v.gate = false;
            v.sustained = false;
        }
        let v = &mut self.voices[0];
        if !v.active {
            *v = Voice::default();
            v.altura = self.ultima;
            v.semilla = 0x9E37_79B9;
            v.fase = fases(v.semilla);
        }
        if atacar || !v.gate {
            v.amp.fase = Fase::Ataque;
            v.fil = Env::default();
            v.osc = Env::default();
            v.edad = 0;
            v.vel = vel.clamp(0.0, 1.0);
        }
        v.cuenta = 0;
        v.active = true;
        v.gate = true;
        v.sustained = false;
        v.note = note;
        self.contador += 1;
        v.orden = self.contador;
        self.ultima = Some(altura_de(note));
    }

    fn voz_on(&mut self, note: u8, vel: f32) {
        // Voz libre; si no hay, la soltada más vieja y, en último caso, la más vieja de todas.
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| (v.gate || v.sustained, v.orden)).map(|(i, _)| i))
            .unwrap_or(0);
        self.contador += 1;
        let v = &mut self.voices[idx];
        if !v.active {
            *v = Voice::default();
            v.semilla = (note as u32 + 1).wrapping_mul(2_654_435_761) ^ (self.contador as u32).wrapping_mul(40_503);
            v.fase = fases(v.semilla);
        }
        // Una voz robada sigue desde su nivel: sin chasquido.
        v.amp.fase = Fase::Ataque;
        v.fil = Env::default();
        v.osc = Env::default();
        v.cuenta = 0;
        v.active = true;
        v.gate = true;
        v.sustained = false;
        v.note = note;
        v.vel = vel.clamp(0.0, 1.0);
        v.orden = self.contador;
        v.edad = 0;
        v.altura = self.ultima;
        self.ultima = Some(altura_de(note));
    }

    /// Un paso del arpegiador: cuándo suelta la nota y cuándo entra la siguiente.
    fn arpegio(&mut self, s: &Settings) {
        let paso = self.sr * 15.0 / s.arp_bpm.clamp(20.0, 400.0);
        if self.arp_nota.is_some() && self.arp_reloj <= paso * 0.4 {
            if let Some(n) = self.arp_nota.take() {
                self.voz_off(n);
            }
        }
        self.arp_reloj -= 1.0;
        if self.arp_reloj > 0.0 {
            return;
        }
        self.arp_reloj += paso;
        if let Some(n) = self.arp_nota.take() {
            self.voz_off(n);
        }
        if self.teclas.is_empty() {
            self.arp_reloj = 0.0;
            self.arp_paso = 0;
            return;
        }
        // Las notas apretadas en orden de altura, repetidas en cada octava del rango.
        let mut notas = [0u8; 128];
        let mut n = 0;
        for k in 0..128u8 {
            if self.teclas.iter().any(|t| t.0 == k) {
                notas[n] = k;
                n += 1;
            }
        }
        let largo = n * s.arp_range.clamp(1, 4) as usize;
        let i = match s.arp_dir {
            1 => largo - 1 - self.arp_paso % largo,
            2 if largo > 1 => {
                let ciclo = 2 * largo - 2;
                let k = self.arp_paso % ciclo;
                if k < largo { k } else { ciclo - k }
            }
            3 => {
                self.ruido ^= self.ruido << 13;
                self.ruido ^= self.ruido >> 17;
                self.ruido ^= self.ruido << 5;
                self.ruido as usize % largo
            }
            _ => self.arp_paso % largo,
        };
        self.arp_paso = self.arp_paso.wrapping_add(1);
        let nota = (notas[i % n] as usize + 12 * (i / n)).min(127) as u8;
        let vel = self.teclas.iter().find(|t| t.0 == notas[i % n]).map_or(0.8, |t| t.1);
        self.voz_on(nota, vel);
        self.arp_nota = Some(nota);
    }

    pub fn render(&mut self, s: &Settings, left: &mut [f32], right: &mut [f32]) {
        self.configurar(s);
        let sr = self.sr;
        let amp_t = Tiempos::new(s.amp_attack, s.amp_decay, s.amp_release, sr);
        let fil_t = Tiempos::new(s.filter_attack, s.filter_decay, s.filter_release, sr);
        let osc_t = Tiempos::new(s.osc_attack, s.osc_decay, s.osc_release, sr);
        let peso_vel = [0.0, 0.35, 0.65, 1.0][s.amp_vel.min(3) as usize];
        let track = s.track.min(3) as f32 / 3.0;
        let reso = s.reso.clamp(0.0, 1.0);
        let ctrl = s.ctrl.clamp(0.0, 1.0);
        let drive = 1.0 + 1.6 * s.drive.min(3) as f32;
        let drive_inv = 1.0 / drive.sqrt();
        let bend_a = onepole_coef(30.0, sr);
        let level = 0.22 * s.level;
        let afinacion = (s.coarse + s.fine / 100.0) / 12.0;
        let lfo_dt = s.lfo_rate.clamp(0.01, 60.0) / sr;
        let lfo_amt = s.lfo_amount.clamp(0.0, 1.0);
        let vib_dt = s.vib_rate.clamp(0.1, 20.0) / sr;
        let vib_oct = s.vib_amount.clamp(0.0, 1.0) * 0.5 / 12.0;
        let glide = s.glide.clamp(0.0, 1.0);
        let glide_k = if glide <= 0.0 { 1.0 } else { onepole_coef(1.0 / (TAU * 1.2 * glide * glide + 1e-3), sr) };
        let uni = s.unison.min(3) as usize;
        let uni_r = [(UNISONO[uni] / 1200.0).exp2(), (-UNISONO[uni] / 1200.0).exp2()];

        for i in 0..left.len() {
            self.bend_s += bend_a * (self.bend - self.bend_s);
            let bend = self.bend_s / 6.0;
            if self.arp {
                self.arpegio(s);
            }
            // LFO común a todas las voces.
            self.lfo_fase += lfo_dt;
            if self.lfo_fase >= 1.0 {
                self.lfo_fase -= 1.0;
                self.ruido ^= self.ruido << 13;
                self.ruido ^= self.ruido >> 17;
                self.ruido ^= self.ruido << 5;
                self.lfo_sh = self.ruido as f32 / u32::MAX as f32 * 2.0 - 1.0;
            }
            let f = self.lfo_fase;
            let lfo = lfo_amt
                * match s.lfo_shape {
                    1 => 2.0 * f - 1.0,
                    2 => 1.0 - 2.0 * f,
                    3 => {
                        if f < 0.5 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    4 => self.lfo_sh,
                    _ => 1.0 - 4.0 * (f - 0.5).abs(),
                };
            let (lfo_ctrl, lfo_filtro, lfo_tono) = match s.lfo_target {
                1 => (0.5 * lfo, 0.0, 0.0),
                2 => (0.0, 4.0 * lfo, 0.0),
                3 => (0.0, 0.0, lfo * lfo_amt),
                _ => (0.0, 0.0, 0.0),
            };
            let (mut izq, mut der) = (0.0f32, 0.0f32);
            for v in self.voices.iter_mut().filter(|v| v.active) {
                let apretada = v.gate || v.sustained;
                let amp = v.amp.paso(&amp_t, apretada);
                let fil = v.fil.paso(&fil_t, apretada);
                let osc = v.osc.paso(&osc_t, apretada) * s.osc_amount;

                // Altura: glide hacia la tecla, vibrato, LFO y envolvente del oscilador.
                let meta = altura_de(v.note);
                let alt = v.altura.get_or_insert(meta);
                *alt += glide_k * (meta - *alt);
                let mut octavas = *alt + afinacion + bend + lfo_tono;
                v.edad = v.edad.saturating_add(1);
                let vib = match s.vib_mode {
                    1 => 1.0,
                    2 => ((v.edad as f32 / sr - s.vib_delay) / 0.4).clamp(0.0, 1.0),
                    3 => self.rueda,
                    _ => 0.0,
                };
                if vib > 0.0 {
                    octavas += vib * vib_oct * (TAU * vib_dt * v.edad as f32).sin();
                }
                if s.osc_to_pitch {
                    octavas += 2.0 * osc;
                }
                let dt = (440.0 * octavas.exp2() / sr).clamp(0.0, 0.45);
                let c = (if s.osc_to_pitch { ctrl } else { ctrl + osc } + lfo_ctrl).clamp(0.0, 1.0);
                let centro = oscilador(s.wave, &mut v.fase[0], dt, c, &mut v.semilla);
                let mut x = [centro, centro];
                if uni > 0 {
                    for lado in 0..2 {
                        let otra = oscilador(s.wave, &mut v.fase[lado + 1], (dt * uni_r[lado]).min(0.45), c, &mut v.semilla);
                        x[lado] = 0.62 * (centro + otra);
                    }
                }

                // Filtro.
                if v.cuenta == 0 {
                    let fuerza = if s.filter_vel { 0.3 + 0.7 * v.vel } else { 1.0 };
                    let abre = 9.0 * s.filter_amount.clamp(0.0, 1.0) * fil * fuerza;
                    let sigue = track * (v.note as f32 - 60.0) / 12.0;
                    let fc = (s.cutoff * (abre + sigue + lfo_filtro).exp2()).clamp(14.0, 0.45 * sr);
                    let g = (PI * fc / sr).tan();
                    v.g = g;
                    match s.filter {
                        1 => {
                            v.c1 = SvfCoef::new(g, 1.85 - 1.79 * reso);
                            v.c2 = SvfCoef::new(g, 1.414);
                        }
                        3 => {
                            let hp = (14.0 * (9.2 * reso).exp2()).min(0.45 * sr);
                            v.c1 = SvfCoef::new(g, 1.414);
                            v.c2 = SvfCoef::new((PI * hp / sr).tan(), 1.414);
                        }
                        _ => v.c1 = SvfCoef::new(g, 2.0 - 1.94 * reso),
                    }
                    v.cuenta = CONTROL;
                }
                v.cuenta -= 1;
                // Con unísono el filtro trabaja en estéreo; sin él, una sola vez.
                let mut y = [0.0f32; 2];
                for lado in 0..if uni > 0 { 2 } else { 1 } {
                    let mut e = x[lado];
                    if s.drive > 0 {
                        e = (e * drive).tanh() * drive_inv;
                    }
                    let svf = &mut v.svf[lado];
                    y[lado] = match s.filter {
                        0 => svf[0].paso(e, &v.c1).0,
                        1 => {
                            let a = svf[0].paso(e, &v.c1).0;
                            svf[1].paso(a, &v.c2).0
                        }
                        2 => escalera(&mut v.escalera[lado], e, v.g, reso),
                        3 => {
                            let a = svf[0].paso(e, &v.c1).0;
                            svf[1].paso(a, &v.c2).2
                        }
                        4 => svf[0].paso(e, &v.c1).1,
                        _ => svf[0].paso(e, &v.c1).2,
                    };
                }
                if uni == 0 {
                    y[1] = y[0];
                }

                let g = amp * (1.0 - peso_vel + peso_vel * v.vel);
                izq += y[0] * g;
                der += y[1] * g;
                // Termina al soltarse o cuando una caída sin sostén ya no se oye.
                if amp < 1e-4 && v.amp.fase != Fase::Ataque {
                    v.active = false;
                }
            }
            left[i] += izq * level;
            right[i] += der * level;
        }
    }
}

impl Default for Synth {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SR: f32 = 48_000.0;

    /// Toca `nota`, la suelta a los `hold` segundos y devuelve `total` segundos del canal izquierdo.
    fn toca(s: Settings, nota: u8, vel: f32, hold: f32, total: f32) -> Vec<f32> {
        let mut e = Synth::new();
        e.set_sample_rate(SR);
        e.note_on(nota, vel);
        let n = (total * SR) as usize;
        let split = ((hold * SR) as usize).min(n);
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for (a, b) in l[..split].chunks_mut(256).zip(r[..split].chunks_mut(256)) {
            e.render(&s, a, b);
        }
        e.note_off(nota);
        for (a, b) in l[split..].chunks_mut(256).zip(r[split..].chunks_mut(256)) {
            e.render(&s, a, b);
        }
        l
    }

    fn abierto() -> Settings {
        Settings { cutoff: 18_000.0, reso: 0.0, filter_amount: 0.0, track: 0, amp_vel: 0, ..Default::default() }
    }

    fn entre(x: &[f32], a: f32, b: f32) -> &[f32] {
        &x[(a * SR) as usize..(b * SR) as usize]
    }

    #[test]
    fn todas_las_ondas_y_filtros_suenan_sin_pasarse() {
        for wave in 0..ONDAS.len() as u8 {
            for filter in 0..FILTROS.len() as u8 {
                for ctrl in [0.0, 0.63, 1.0] {
                    let s = Settings { wave, filter, ctrl, reso: 1.0, drive: 3, cutoff: 1200.0, ..Default::default() };
                    let l = toca(s, 48, 1.0, 0.3, 0.4);
                    assert!(all_finite(&l), "onda {wave} filtro {filter}");
                    assert!(peak(&l) < 2.0, "onda {wave} filtro {filter} ctrl {ctrl}: {}", peak(&l));
                    assert!(rms(&l) > 1e-4 || filter == 3, "onda {wave} filtro {filter} muda");
                }
            }
        }
    }

    #[test]
    fn la_altura_es_la_de_la_tecla_y_la_afinacion_la_mueve() {
        let l = toca(abierto(), 57, 0.8, 1.0, 1.0);
        let x = entre(&l, 0.2, 1.0);
        assert!(tone_level(x, 220.0, SR) > tone_level(x, 110.0, SR) * 8.0);
        let l = toca(Settings { coarse: 12.0, ..abierto() }, 57, 0.8, 1.0, 1.0);
        let x = entre(&l, 0.2, 1.0);
        assert!(tone_level(x, 440.0, SR) > tone_level(x, 220.0, SR) * 8.0);
    }

    #[test]
    fn caida_al_maximo_sostiene_y_caida_corta_apaga() {
        let l = toca(abierto(), 60, 0.8, 3.0, 3.0);
        assert!(rms(entre(&l, 2.5, 3.0)) > rms(entre(&l, 0.1, 0.5)) * 0.9);
        let l = toca(Settings { amp_decay: 0.3, ..abierto() }, 60, 0.8, 2.0, 2.0);
        assert!(rms(entre(&l, 1.0, 2.0)) < 1e-4);
    }

    #[test]
    fn la_suelta_dura_lo_que_dice() {
        let l = toca(Settings { amp_release: 1.0, ..abierto() }, 60, 0.8, 0.5, 2.5);
        let lleno = rms(entre(&l, 0.3, 0.5));
        assert!(rms(entre(&l, 0.6, 0.7)) > lleno * 0.2);
        assert!(rms(entre(&l, 2.0, 2.5)) < lleno * 0.002);
    }

    #[test]
    fn el_filtro_corta_los_agudos_y_su_envolvente_lo_abre() {
        let agudos = |s: Settings, a: f32, b: f32| {
            let l = toca(s, 45, 0.8, 1.5, 1.5);
            tone_level(entre(&l, a, b), 110.0 * 20.0, SR)
        };
        for filter in 0..3u8 {
            let cerrado = Settings { filter, cutoff: 300.0, ..abierto() };
            assert!(agudos(cerrado, 0.5, 1.5) < agudos(abierto(), 0.5, 1.5) * 0.1, "filtro {filter}");
        }
        let env = Settings { cutoff: 200.0, filter_amount: 0.8, filter_decay: 0.4, filter_vel: false, ..abierto() };
        assert!(agudos(env, 0.01, 0.11) > agudos(env, 1.0, 1.5) * 5.0);
    }

    #[test]
    fn la_fuerza_de_la_tecla_solo_pesa_si_se_pide() {
        let nivel = |amp_vel, vel| rms(&toca(Settings { amp_vel, ..abierto() }, 60, vel, 0.5, 0.5));
        assert!((nivel(0, 0.2) - nivel(0, 1.0)).abs() < 1e-3);
        assert!(nivel(3, 0.2) < nivel(3, 1.0) * 0.3);
    }

    #[test]
    fn la_envolvente_del_oscilador_mueve_la_altura() {
        let s = Settings { osc_to_pitch: true, osc_amount: 0.5, osc_attack: T_MIN, osc_decay: 0.2, ..abierto() };
        let l = toca(s, 57, 0.8, 1.5, 1.5);
        let x = entre(&l, 0.8, 1.5);
        assert!(tone_level(x, 220.0, SR) > tone_level(x, 440.0, SR) * 1.5);
    }

    #[test]
    fn el_sync_no_desplaza_la_nota() {
        for wave in [4u8, 5] {
            let l = toca(Settings { wave, ctrl: 0.37, ..abierto() }, 45, 0.8, 1.0, 1.0);
            let x = entre(&l, 0.2, 1.0);
            assert!(tone_level(x, 110.0, SR) > tone_level(x, 96.0, SR) * 5.0, "onda {wave}");
            assert!(peak(x) < 0.7);
        }
    }

    #[test]
    fn tocar_mas_notas_que_voces_no_rompe_nada() {
        let mut e = Synth::new();
        e.set_sample_rate(SR);
        for n in 30..90 {
            e.note_on(n, 1.0);
        }
        let (mut l, mut r) = (vec![0.0; 4096], vec![0.0; 4096]);
        e.render(&abierto(), &mut l, &mut r);
        assert!(all_finite(&l));
        e.all_notes_off();
        for _ in 0..200 {
            l.fill(0.0);
            r.fill(0.0);
            e.render(&abierto(), &mut l, &mut r);
        }
        assert!(peak(&l) < 1e-5);
    }

    /// Toca un acorde con la configuración ya puesta y devuelve (izquierda, derecha).
    fn acorde(s: Settings, notas: &[u8], total: f32) -> (Vec<f32>, Vec<f32>) {
        let mut e = Synth::new();
        e.set_sample_rate(SR);
        e.configurar(&s);
        for &n in notas {
            e.note_on(n, 0.8);
        }
        let n = (total * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            e.render(&s, a, b);
        }
        (l, r)
    }

    #[test]
    fn mono_toca_una_sola_nota_y_vuelve_a_la_anterior() {
        let s = Settings { mono: 1, ..abierto() };
        let (l, _) = acorde(s, &[57, 64], 1.0);
        let x = entre(&l, 0.3, 1.0);
        assert!(tone_level(x, 329.63, SR) > tone_level(x, 220.0, SR) * 6.0);
        let mut e = Synth::new();
        e.set_sample_rate(SR);
        e.configurar(&s);
        e.note_on(57, 0.8);
        e.note_on(64, 0.8);
        e.note_off(64);
        let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        e.render(&s, &mut l, &mut r);
        let x = entre(&l, 0.3, 1.0);
        assert!(tone_level(x, 220.0, SR) > tone_level(x, 329.63, SR) * 6.0);
    }

    #[test]
    fn el_glide_tarda_en_llegar() {
        let s = Settings { mono: 1, glide: 0.8, ..abierto() };
        let mut e = Synth::new();
        e.set_sample_rate(SR);
        e.configurar(&s);
        e.note_on(45, 0.8);
        let (mut l, mut r) = (vec![0.0; 24_000], vec![0.0; 24_000]);
        e.render(&s, &mut l, &mut r);
        e.note_on(69, 0.8);
        let (mut l, mut r) = (vec![0.0; 240_000], vec![0.0; 240_000]);
        e.render(&s, &mut l, &mut r);
        let (antes, despues) = (tone_level(entre(&l, 0.0, 0.2), 440.0, SR), tone_level(entre(&l, 4.0, 5.0), 440.0, SR));
        assert!(despues > antes * 4.0, "{antes} {despues}");
    }

    #[test]
    fn el_unisono_abre_el_estereo() {
        let (l, r) = acorde(abierto(), &[57], 0.5);
        assert!(l.iter().zip(&r).all(|(a, b)| a == b));
        let (l, r) = acorde(Settings { unison: 2, ..abierto() }, &[57], 0.5);
        assert!(all_finite(&l) && peak(&l) < 1.0);
        assert!(l.iter().zip(&r).map(|(a, b)| (a - b).abs()).sum::<f32>() / l.len() as f32 > 0.01);
    }

    #[test]
    fn el_arpegiador_toca_las_notas_de_a_una() {
        // 120 ppm: una nota cada 125 ms, do-mi-do-mi.
        let (l, _) = acorde(Settings { arp_on: true, amp_release: 0.003, ..abierto() }, &[57, 64], 0.5);
        for (k, (suena, calla)) in [(220.0, 329.63), (329.63, 220.0), (220.0, 329.63)].into_iter().enumerate() {
            let x = entre(&l, 0.125 * k as f32 + 0.005, 0.125 * k as f32 + 0.065);
            assert!(tone_level(x, suena, SR) > tone_level(x, calla, SR) * 3.0, "paso {k}");
        }
    }

    #[test]
    fn lfo_y_vibrato_cambian_el_sonido_sin_romperlo() {
        let base = acorde(abierto(), &[57], 0.6).0;
        for target in 1..4u8 {
            for shape in 0..5u8 {
                let s = Settings { lfo_target: target, lfo_shape: shape, lfo_amount: 0.8, cutoff: 800.0, ctrl: 0.4, ..abierto() };
                let l = acorde(s, &[57], 0.6).0;
                assert!(all_finite(&l) && peak(&l) < 1.5, "destino {target} forma {shape}");
            }
        }
        let v = acorde(Settings { vib_mode: 1, vib_amount: 1.0, ..abierto() }, &[57], 0.6).0;
        assert!(base.iter().zip(&v).map(|(a, b)| (a - b).abs()).sum::<f32>() / v.len() as f32 > 0.01);
    }
}
