//! Cadena de efectos común: ampli Tennessee → Leslie → reverb → limitador suave.
//!
//! * Ampli: saturación tipo válvula (tanh con sesgo, así hay armónicos pares) con antialiasing por
//!   antiderivada de primer orden (ADAA): no hace falta sobremuestrear. Tono = pasabajos.
//! * Leslie: separación de graves/agudos a 800 Hz; bocina y tambor giran con velocidad propia y
//!   aceleración gradual; dos micrófonos dan el estéreo, con modulación de amplitud y Doppler.
//! * Reverb: algoritmo de Schroeder (8 peines + 4 pasatodo por canal), de dominio público.

use super::onepole_coef;
use super::convolver::{self, Convolver, Excitador};
use super::drive::{Drive, DriveSettings};
use super::modfx::{ModFx, ModSettings};
use std::f32::consts::{LN_2, TAU};

/// Rack FX del órgano en modo LIBRARY (bibliotecas SF2): le devuelve a las muestras lo que el B3 sintetizado ya tiene.
/// Con los valores de fábrica no cambia nada. `activo` lo pone el motor (solo si el órgano suena con una biblioteca).
#[derive(Clone, Copy)]
pub struct LibFx {
    pub activo: bool,
    /// AGE / WEAR: sube a la vez la deriva, el zumbido y la saturación, 0..1.
    pub age: f32,
    /// Deriva lenta de afinación (el motor síncrono), 0..1.
    pub wow: f32,
    /// Zumbido de fondo (fuga entre ruedas, sintética), 0..1.
    pub hum: f32,
    /// Pedal de expresión, 1 = abierto. Al bajarlo se oscurece y los graves se conservan más que los agudos.
    pub expr: f32,
    /// Preamp: 0 = el ampli de siempre, 1 = TUBE / CREAM, 2 = MOSFET / EDGE (el módulo DRIVE).
    pub pre: u8,
}

impl Default for LibFx {
    fn default() -> Self {
        Self { activo: false, age: 0.0, wow: 0.0, hum: 0.0, expr: 1.0, pre: 0 }
    }
}

#[derive(Clone, Copy)]
pub struct Settings {
    /// Saturación del ampli, 0..1.
    pub drive: f32,
    /// Apertura del tono, 0..1 (1 = abierto).
    pub tone: f32,
    /// Nivel de salida, lineal.
    pub level: f32,
    /// 0 apagado, 1 parado, 2 lento, 3 rápido.
    pub rotary: u8,
    /// Ángulo entre los micrófonos de la bocina: 0 = 90°, 1 = 180°.
    pub mic_spread: f32,
    /// Intensidad del Doppler, 0..1.
    pub doppler: f32,
    /// Sonido directo que se cuela sin pasar por los rotores, 0..1.
    pub dry_leak: f32,
    /// Brillo de la bocina, -1..1.
    pub horn_eq: f32,
    /// Coloración del gabinete por ángulo (8 IR medidos de un parlante rotatorio, interpolados según la posición de la bocina), 0..1.
    pub cab_ir: f32,
    /// Tipo de resorte: 0 = modelo de dispersión propio, 1 = IR «Spring_CC0», 2 = IR «Accutronics_Type4» (convolución; si no hay archivo, un IR sintético).
    pub spring_tipo: u8,
    /// Reverb de resorte del órgano (va entre el preamp y el Leslie, como en el B3): mezcla y duración, 0..1.
    pub spring: f32,
    pub spring_decay: f32,
    pub reverb_mix: f32,
    pub reverb_size: f32,
    /// Ecualizador: graves (150 Hz) y agudos (3,5 kHz), en dB.
    pub bass: f32,
    pub treble: f32,
    /// Delay estéreo (ping-pong): mezcla 0..1, tiempo en segundos y realimentación 0..0,9.
    pub delay_mix: f32,
    pub delay_time: f32,
    pub delay_feedback: f32,
    /// Delay: `true` = ping-pong (cada repetición rebota al otro canal), `false` = estéreo directo.
    pub delay_pingpong: bool,
    /// Reverb: 0 = ROOM, 1 = STAGE, 2 = HALL (se suma al tamaño); BRIGHT abre los agudos de la cola.
    pub reverb_tipo: u8,
    pub reverb_bright: bool,
    /// EFFECT 1 y EFFECT 2 (columnas de EFFECTS) y SPKR / COMP.
    pub mod1: ModSettings,
    pub mod2: ModSettings,
    /// CTRLPED de EFFECT 1: el pedal de control (CC 11) maneja la velocidad (o el wah).
    pub mod1_ctrl: bool,
    pub amp: AmpSettings,
    /// Fuente de cada columna con interruptor O / P / S (bit 0 = órgano, 1 = piano, 2 = sample): EFFECT 1, EFFECT 2, SPKR / COMP y DELAY.
    pub src: [u8; 4],
    /// El Leslie también sobre el piano (bit 1) y/o el sample (bit 2): lo que se le suma al órgano.
    pub rot_src: u8,
    /// AUTO GAIN: 0 = apagado; si no, qué tan fuerte es el volumen al que se igualan todos los sonidos.
    pub auto_gain: f32,
    /// Rack FX del órgano LIBRARY.
    pub lib: LibFx,
}

/// Columna SPKR / COMP: simulador de amplificador y parlante (TWIN, JC, SMALL) con compresor opcional.
#[derive(Clone, Copy)]
pub struct AmpSettings {
    pub on: bool,
    /// 0 = TWIN (válvula limpia), 1 = JC (transistor limpio), 2 = SMALL (ampli chico).
    pub kind: u8,
    /// DRIVE / COMP: cuánto se empuja el ampli y, con COMP, cuánto comprime. 0..1.
    pub amount: f32,
    /// TONE y LEVEL del módulo de saturación (0,5 = neutro), que quedan en el MENU.
    pub tone: f32,
    pub level: f32,
    pub comp: bool,
}

impl Default for AmpSettings {
    fn default() -> Self {
        Self { on: false, kind: 0, amount: 0.3, tone: 0.5, level: 0.5, comp: false }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            drive: 0.2,
            tone: 0.75,
            level: 1.0,
            rotary: 0,
            mic_spread: 0.5,
            doppler: 0.6,
            dry_leak: 0.1,
            horn_eq: 0.0,
            cab_ir: 0.0,
            spring_tipo: 0,
            spring: 0.15,
            spring_decay: 0.5,
            reverb_mix: 0.12,
            reverb_size: 0.5,
            bass: 0.0,
            treble: 0.0,
            delay_mix: 0.0,
            delay_time: 0.35,
            delay_feedback: 0.35,
            delay_pingpong: true,
            reverb_tipo: 1,
            reverb_bright: false,
            mod1: ModSettings::default(),
            mod2: ModSettings { kind: super::modfx::FLANG, ..ModSettings::default() },
            mod1_ctrl: false,
            amp: AmpSettings::default(),
            src: [7; 4],
            rot_src: 0,
            auto_gain: 0.0,
            lib: LibFx::default(),
        }
    }
}

// ───────────────────────────── reverb de resorte ─────────────────────────────

const SPRING_ETAPAS: usize = 48;

/// Resorte: una línea de retardo con realimentación cuya vuelta pasa por una cadena de pasatodo de primer orden. Los graves
/// tardan más que los agudos en cruzar la cadena (dispersión), que es lo que hace el «boing» y el goteo de los resortes.
struct Spring {
    buf: Vec<f32>,
    w: usize,
    x1: [f32; SPRING_ETAPAS],
    y1: [f32; SPRING_ETAPAS],
    lp: f32,
    hp_x: f32,
    hp_y: f32,
}

impl Spring {
    fn new(sr: f32) -> Self {
        Self { buf: vec![0.0; (0.034 * sr) as usize + 2], w: 0, x1: [0.0; SPRING_ETAPAS], y1: [0.0; SPRING_ETAPAS], lp: 0.0, hp_x: 0.0, hp_y: 0.0 }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.x1 = [0.0; SPRING_ETAPAS];
        self.y1 = [0.0; SPRING_ETAPAS];
        self.lp = 0.0;
        self.hp_x = 0.0;
        self.hp_y = 0.0;
    }

    /// Una muestra: devuelve solo la parte reverberada.
    fn process(&mut self, x: f32, realim: f32, damp: f32) -> f32 {
        // Pasaaltos suave: un resorte no deja pasar los graves profundos.
        let hp = 0.985 * (self.hp_y + x - self.hp_x);
        self.hp_x = x;
        self.hp_y = hp;
        let mut v = self.buf[self.w];
        const A: f32 = 0.62;
        for k in 0..SPRING_ETAPAS {
            let out = -A * v + self.x1[k] + A * self.y1[k];
            self.x1[k] = v;
            self.y1[k] = out;
            v = out;
        }
        self.lp += damp * (v - self.lp);
        let wet = self.lp;
        self.buf[self.w] = hp + realim * wet;
        self.w += 1;
        if self.w >= self.buf.len() {
            self.w = 0;
        }
        wet
    }
}

// ───────────────────────────── ampli ─────────────────────────────

fn ln_cosh(x: f32) -> f32 {
    let a = x.abs();
    a + (1.0 + (-2.0 * a).exp()).ln() - LN_2
}

#[derive(Clone, Copy, Default)]
struct AmpChannel {
    primed: bool,
    x1: f32,
    dc_x: f32,
    dc_y: f32,
    tone: f32,
}

impl AmpChannel {
    fn process(&mut self, x: f32, gain: f32, bias: f32, makeup: f32, tone_a: f32) -> f32 {
        let u = gain * x + bias;
        if !self.primed {
            // Sin esto, el primer salto desde cero al sesgo suena como un golpe.
            self.x1 = u;
            self.primed = true;
        }
        let d = u - self.x1;
        // tanh con antiderivada ln(cosh): promedia el salto entre muestras y evita el aliasing.
        let y = if d.abs() < 1e-4 { (0.5 * (u + self.x1)).tanh() } else { (ln_cosh(u) - ln_cosh(self.x1)) / d };
        self.x1 = u;
        let y = (y - bias.tanh()) * makeup;
        // Bloqueo de continua (el sesgo la genera).
        let dc = y - self.dc_x + 0.995 * self.dc_y;
        self.dc_x = y;
        self.dc_y = dc;
        self.tone += tone_a * (dc - self.tone);
        self.tone
    }
}

// ───────────────────────────── Leslie ─────────────────────────────
//
// Modelado con los valores publicados por GSi (VB3-II, "Notes on the rotation speeds"), medidos
// sobre Leslies 122, 142, 147 y 145 en buen estado:
//   bocina: 0,77 Hz lenta / 6,9 Hz rápida, 1 s subiendo y 0,8 s bajando;
//   tambor: 0,72 Hz lenta / 6,4 Hz rápida, 6 s subiendo y 3,5 s bajando.
// Tres micrófonos: dos sobre la bocina (ángulo entre ellos de 90° a 180°) y uno sobre el tambor.

const ROTARY_BUF: usize = 2048;

/// 8 respuestas al impulso estéreo (N, NE, E, SE, S, SO, O, NO) de «Rotary L 984» de la IR-Library de Conner (itsmusician), licencia MIT
/// (assets/ir/LICENSE_IR-Library_MIT.txt): 8 ángulos × 2 canales × 256 muestras a 44,1 kHz (float32 little-endian), ver tools/preparar_ir_rotary.py.
const IR_ROTARY: &[u8] = include_bytes!("../../assets/ir/rotary984_8x256.f32");
const IR_TAPS: usize = 256;
/// Máximo de muestras del IR ya llevado a la frecuencia de muestreo del proyecto (hasta 96 kHz).
const IR_MAX: usize = 560;
const IR_HIST: usize = 1024;
const CROSSOVER_HZ: f32 = 800.0;
const HORN_SLOW: f32 = 0.77;
const HORN_FAST: f32 = 6.9;
const BASS_SLOW: f32 = 0.72;
const BASS_FAST: f32 = 6.4;
const HORN_RAMP_UP: f32 = 1.0;
const HORN_RAMP_DOWN: f32 = 0.8;
const BASS_RAMP_UP: f32 = 6.0;
const BASS_RAMP_DOWN: f32 = 3.5;
/// Al frenar del todo el rotor tarda más que al bajar a lento (la inercia sigue girándolo).
const BRAKE_SLOWDOWN: f32 = 0.6;
/// Posición de parada preferida ("front stop"), en vueltas respecto del frente del gabinete.
const STOP_ANGLE: f32 = 0.0;
/// Por debajo de esta velocidad, al frenar, el rotor "repta" hasta la posición de parada.
const CREEP_HZ: f32 = 0.45;

struct Rotary {
    sr: f32,
    horn_angle: f32,
    drum_angle: f32,
    horn_hz: f32,
    drum_hz: f32,
    // Biquad pasabajos del crossover.
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
    hi_buf: Vec<f32>,
    lo_buf: Vec<f32>,
    write: usize,
    /// Estado del filtro de la EQ de la bocina.
    horn_lp: f32,
    /// IR del gabinete llevados a `sr`: [ángulo][canal][muestra], con `ir_n` muestras útiles.
    ir: Vec<f32>,
    ir_n: usize,
    /// Historia de la señal de bocina de cada canal y filtro interpolado vigente.
    hist: [Vec<f32>; 2],
    hist_w: usize,
    h_act: [Vec<f32>; 2],
    h_cuenta: u32,
}

/// Ajustes del Leslie que no son la velocidad.
#[derive(Clone, Copy)]
struct RotaryParams {
    /// Ángulo entre los dos micrófonos de la bocina: 0 = 90°, 1 = 180°.
    spread: f32,
    /// Intensidad del Doppler, 0..1.
    doppler: f32,
    /// Sonido directo que se cuela sin pasar por los rotores, 0..1.
    dry_leak: f32,
    /// Brillo de la bocina, -1..1.
    horn_eq: f32,
    /// Cuánto de la coloración medida del gabinete se aplica a la bocina, 0..1.
    cab: f32,
}

impl Rotary {
    fn new() -> Self {
        let mut r = Self {
            sr: 44_100.0,
            horn_angle: STOP_ANGLE,
            drum_angle: STOP_ANGLE,
            horn_hz: 0.0,
            drum_hz: 0.0,
            b: [0.0; 3],
            a: [0.0; 2],
            z: [0.0; 2],
            hi_buf: vec![0.0; ROTARY_BUF],
            lo_buf: vec![0.0; ROTARY_BUF],
            write: 0,
            horn_lp: 0.0,
            ir: Vec::new(),
            ir_n: 0,
            hist: [vec![0.0; IR_HIST], vec![0.0; IR_HIST]],
            hist_w: 0,
            h_act: [vec![0.0; IR_MAX], vec![0.0; IR_MAX]],
            h_cuenta: 0,
        };
        r.set_sample_rate(44_100.0);
        r
    }

    /// Lleva los 8 IR a la frecuencia del proyecto (interpolación lineal) y ajusta su cantidad de muestras.
    fn preparar_ir(&mut self) {
        let datos: Vec<f32> = IR_ROTARY.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let k = self.sr / 44_100.0;
        let n = ((IR_TAPS as f32 * k).round() as usize).clamp(8, IR_MAX);
        self.ir_n = n;
        self.ir = vec![0.0; 8 * 2 * IR_MAX];
        for ang in 0..8 {
            for c in 0..2 {
                let base = (ang * 2 + c) * IR_TAPS;
                for j in 0..n {
                    let pos = j as f32 / k;
                    let i0 = (pos.floor() as usize).min(IR_TAPS - 1);
                    let i1 = (i0 + 1).min(IR_TAPS - 1);
                    let fr = pos - pos.floor();
                    self.ir[(ang * 2 + c) * IR_MAX + j] = datos[base + i0] * (1.0 - fr) + datos[base + i1] * fr;
                }
            }
        }
    }

    fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        // Butterworth de 2º orden (Q = 1/√2).
        let w0 = TAU * CROSSOVER_HZ / sr;
        let (s, c) = (w0.sin(), w0.cos());
        let alpha = s / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        self.b = [(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0];
        self.a = [-2.0 * c / a0, (1.0 - alpha) / a0];
        self.preparar_ir();
    }

    fn reset(&mut self) {
        self.hist = [vec![0.0; IR_HIST], vec![0.0; IR_HIST]];
        self.h_cuenta = 0;
        self.z = [0.0; 2];
        self.hi_buf.fill(0.0);
        self.lo_buf.fill(0.0);
        self.horn_hz = 0.0;
        self.drum_hz = 0.0;
        self.horn_lp = 0.0;
    }

    fn read(buf: &[f32], write: usize, delay: f32) -> f32 {
        let mask = ROTARY_BUF - 1;
        let pos = write as f32 - delay;
        let base = pos.floor();
        let frac = pos - base;
        let i0 = (base as isize).rem_euclid(ROTARY_BUF as isize) as usize;
        buf[i0] * (1.0 - frac) + buf[(i0 + 1) & mask] * frac
    }

    /// Mueve un rotor hacia su velocidad objetivo con rampas lineales (un motor con par casi
    /// constante) y, al frenar, lo detiene en la posición preferida. Devuelve la nueva velocidad.
    #[allow(clippy::too_many_arguments)]
    fn step_rotor(angle: &mut f32, hz: &mut f32, mode: u8, slow: f32, fast: f32, ramp_up: f32, ramp_down: f32, sr: f32) {
        let span = fast - slow;
        let (up, down) = (span / ramp_up / sr, span / ramp_down / sr);
        if mode == 1 {
            // Freno: desacelera más despacio que al cambiar de rápido a lento; ya lento, repta
            // hasta la posición de parada y se clava ahí.
            if *hz > CREEP_HZ {
                *hz = (*hz - down * BRAKE_SLOWDOWN).max(CREEP_HZ * 0.999);
            } else {
                let dist = (STOP_ANGLE - *angle).rem_euclid(1.0);
                if dist < 0.003 || dist > 0.997 {
                    *hz = 0.0;
                    *angle = STOP_ANGLE;
                    return;
                }
                let target = (0.02 + dist * 1.2).min(CREEP_HZ);
                *hz += (target - *hz).clamp(-down, up);
            }
        } else {
            let target = if mode == 3 { fast } else { slow };
            if target > *hz {
                *hz = (*hz + up).min(target);
            } else {
                *hz = (*hz - down).max(target);
            }
        }
        *angle = (*angle + *hz / sr).rem_euclid(1.0);
    }

    /// `mode`: 1 parado, 2 lento, 3 rápido. `force_fast`: la rueda de modulación acelera el lento.
    fn process(&mut self, mode: u8, force_fast: bool, rp: RotaryParams, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let mode = if mode == 2 && force_fast { 3 } else { mode.clamp(1, 3) };
        let scale = sr / 48_000.0;
        let mask = ROTARY_BUF - 1;
        // Dos micrófonos sobre la bocina, uno a cada lado; uno solo, al frente, sobre el tambor.
        let half = 0.125 + 0.125 * rp.spread.clamp(0.0, 1.0);
        let mic = [-half, half];
        let doppler = rp.doppler.clamp(0.0, 1.0);
        let horn_range = 36.0 * doppler * scale;
        let drum_range = 14.0 * doppler * scale;
        let horn_base = 6.0 * scale + horn_range;
        let drum_base = 6.0 * scale + drum_range;
        let eq = rp.horn_eq.clamp(-1.0, 1.0);
        let eq_a = 1.0 - (-TAU * 4500.0 / sr).exp();

        for i in 0..l.len() {
            let m = 0.5 * (l[i] + r[i]);
            let lo = self.b[0] * m + self.z[0];
            self.z[0] = self.b[1] * m - self.a[0] * lo + self.z[1];
            self.z[1] = self.b[2] * m - self.a[1] * lo;
            let mut hi = m - lo;
            // EQ de la bocina: realza o apaga los agudos (hay bocinas más brillantes que otras).
            self.horn_lp += eq_a * (hi - self.horn_lp);
            hi += 0.8 * eq * (hi - self.horn_lp);
            self.hi_buf[self.write] = hi;
            self.lo_buf[self.write] = lo;
            self.write = (self.write + 1) & mask;

            Self::step_rotor(&mut self.horn_angle, &mut self.horn_hz, mode, HORN_SLOW, HORN_FAST, HORN_RAMP_UP, HORN_RAMP_DOWN, sr);
            Self::step_rotor(&mut self.drum_angle, &mut self.drum_hz, mode, BASS_SLOW, BASS_FAST, BASS_RAMP_UP, BASS_RAMP_DOWN, sr);

            // Tambor: un solo micrófono, así que sale igual por los dos canales.
            let cd = (TAU * self.drum_angle).cos();
            let drum = Self::read(&self.lo_buf, self.write, drum_base - drum_range * cd) * (0.78 + 0.22 * cd);

            // Filtro de gabinete: se interpola entre los dos IR vecinos al ángulo de la bocina (se recalcula cada 16 muestras).
            let cab = rp.cab.clamp(0.0, 1.0);
            if cab > 0.0 && self.h_cuenta == 0 {
                let pos = self.horn_angle.rem_euclid(1.0) * 8.0;
                let a = (pos.floor() as usize) % 8;
                let b = (a + 1) % 8;
                let eta = pos - pos.floor();
                for c in 0..2 {
                    for j in 0..self.ir_n {
                        self.h_act[c][j] = self.ir[(a * 2 + c) * IR_MAX + j] * (1.0 - eta) + self.ir[(b * 2 + c) * IR_MAX + j] * eta;
                    }
                }
            }
            self.h_cuenta = (self.h_cuenta + 1) % 16;
            let mut out = [0.0f32; 2];
            for ch in 0..2 {
                let ch_h = (TAU * (self.horn_angle - mic[ch])).cos();
                // Acercarse al micrófono acorta el recorrido del sonido (Doppler).
                let mut horn = Self::read(&self.hi_buf, self.write, horn_base - horn_range * ch_h) * (0.55 + 0.45 * ch_h);
                self.hist[ch][self.hist_w] = horn;
                if cab > 0.0 {
                    let (h, hist) = (&self.h_act[ch], &self.hist[ch]);
                    let mut fir = 0.0f32;
                    for j in 0..self.ir_n {
                        fir += h[j] * hist[(self.hist_w + IR_HIST - j) & (IR_HIST - 1)];
                    }
                    horn += cab * (fir - horn);
                }
                out[ch] = horn + drum + rp.dry_leak * m;
            }
            self.hist_w = (self.hist_w + 1) & (IR_HIST - 1);
            l[i] = out[0] * 1.25;
            r[i] = out[1] * 1.25;
        }
    }
}

// ───────────────────────────── reverb ─────────────────────────────

const COMB_TUNING: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_TUNING: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(1)], idx: 0, store: 0.0 }
    }

    fn process(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.store = out * (1.0 - damp) + self.store * damp;
        self.buf[self.idx] = x + self.store * feedback;
        self.idx += 1;
        if self.idx == self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(1)], idx: 0 }
    }

    fn process(&mut self, x: f32) -> f32 {
        let b = self.buf[self.idx];
        self.buf[self.idx] = x + b * 0.5;
        self.idx += 1;
        if self.idx == self.buf.len() {
            self.idx = 0;
        }
        b - x
    }
}

struct Reverb {
    combs: [Vec<Comb>; 2],
    allpass: [Vec<Allpass>; 2],
}

impl Reverb {
    fn new(sr: f32) -> Self {
        let k = sr / 44_100.0;
        let build = |spread: usize| {
            (
                COMB_TUNING.iter().map(|t| Comb::new(((t + spread) as f32 * k) as usize)).collect::<Vec<_>>(),
                ALLPASS_TUNING.iter().map(|t| Allpass::new(((t + spread) as f32 * k) as usize)).collect::<Vec<_>>(),
            )
        };
        let (c0, a0) = build(0);
        let (c1, a1) = build(STEREO_SPREAD);
        Self { combs: [c0, c1], allpass: [a0, a1] }
    }

    fn reset(&mut self) {
        for ch in 0..2 {
            for c in self.combs[ch].iter_mut() {
                c.buf.fill(0.0);
                c.store = 0.0;
            }
            for a in self.allpass[ch].iter_mut() {
                a.buf.fill(0.0);
            }
        }
    }

    fn process(&mut self, size: f32, damp: f32, mix: f32, l: &mut [f32], r: &mut [f32]) {
        let feedback = 0.70 + 0.27 * size.clamp(0.0, 1.0);
        for i in 0..l.len() {
            let input = (l[i] + r[i]) * 0.015;
            let mut wet = [0.0f32; 2];
            for ch in 0..2 {
                let mut acc = 0.0;
                for c in self.combs[ch].iter_mut() {
                    acc += c.process(input, feedback, damp);
                }
                for a in self.allpass[ch].iter_mut() {
                    acc = a.process(acc);
                }
                wet[ch] = acc;
            }
            l[i] += mix * wet[0] * 3.0;
            r[i] += mix * wet[1] * 3.0;
        }
    }
}

// ───────────────────────────── ecualizador ─────────────────────────────

/// Dos repisas (shelving) de primer orden: graves a 150 Hz y agudos a 3,5 kHz.
#[derive(Clone, Copy, Default)]
struct Eq {
    low: [f32; 2],
    high: [f32; 2],
}

impl Eq {
    fn process(&mut self, bass_db: f32, treble_db: f32, sr: f32, l: &mut [f32], r: &mut [f32]) {
        if bass_db.abs() < 0.05 && treble_db.abs() < 0.05 {
            return;
        }
        let g_low = 10f32.powf(bass_db / 20.0) - 1.0;
        let g_high = 10f32.powf(treble_db / 20.0) - 1.0;
        let a_low = onepole_coef(150.0, sr);
        let a_high = onepole_coef(3500.0, sr);
        for (ch, buf) in [l, r].into_iter().enumerate() {
            for x in buf.iter_mut() {
                self.low[ch] += a_low * (*x - self.low[ch]);
                self.high[ch] += a_high * (*x - self.high[ch]);
                *x += g_low * self.low[ch] + g_high * (*x - self.high[ch]);
            }
        }
    }
}

// ───────────────────────────── delay ─────────────────────────────

const MAX_DELAY_SECS: f32 = 1.2;

struct Delay {
    buf: [Vec<f32>; 2],
    write: usize,
    time_s: f32,
    lp: [f32; 2],
    /// Hasta la primera llamada el tiempo no tiene valor: arranca directamente en el pedido.
    primed: bool,
}

impl Delay {
    fn new(sr: f32) -> Self {
        let len = (MAX_DELAY_SECS * sr) as usize + 4;
        Self { buf: [vec![0.0; len], vec![0.0; len]], write: 0, time_s: 0.35 * sr, lp: [0.0; 2], primed: false }
    }

    fn reset(&mut self) {
        self.buf[0].fill(0.0);
        self.buf[1].fill(0.0);
        self.lp = [0.0; 2];
    }

    /// `solo_eco`: deja en `l`/`r` solo las repeticiones (para usarlo como envío); si no, las suma a la señal.
    #[allow(clippy::too_many_arguments)]
    fn process(&mut self, sr: f32, time: f32, feedback: f32, mix: f32, pingpong: bool, solo_eco: bool, l: &mut [f32], r: &mut [f32]) {
        let len = self.buf[0].len();
        let target = (time.clamp(0.02, MAX_DELAY_SECS) * sr).min((len - 2) as f32);
        let slew = onepole_coef(4.0, sr);
        let damp = onepole_coef(5000.0, sr);
        let fb = feedback.clamp(0.0, 0.9);
        if !self.primed {
            self.time_s = target;
            self.primed = true;
        }
        for i in 0..l.len() {
            // El tiempo se suaviza para que moverlo no haga saltos.
            self.time_s += slew * (target - self.time_s);
            let pos = self.write as f32 + len as f32 - self.time_s;
            let base = pos.floor();
            let frac = pos - base;
            let i0 = base as usize % len;
            let i1 = (i0 + 1) % len;
            let yl = self.buf[0][i0] * (1.0 - frac) + self.buf[0][i1] * frac;
            let yr = self.buf[1][i0] * (1.0 - frac) + self.buf[1][i1] * frac;
            // Ping-pong: cada repetición rebota al otro canal, con las agudas atenuándose.
            let (cl, cr) = if pingpong { (yr, yl) } else { (yl, yr) };
            self.lp[0] += damp * (cl - self.lp[0]);
            self.lp[1] += damp * (cr - self.lp[1]);
            self.buf[0][self.write] = l[i] + fb * self.lp[0];
            self.buf[1][self.write] = r[i] + fb * self.lp[1];
            self.write = (self.write + 1) % len;
            if solo_eco {
                l[i] = mix * yl;
                r[i] = mix * yr;
            } else {
                l[i] += mix * yl;
                r[i] += mix * yr;
            }
        }
    }
}

// ───────────────────────────── SPKR / COMP ─────────────────────────────

/// Compresor estéreo enlazado (sin anticipación): umbral y compensación salen de un solo control.
#[derive(Clone, Copy)]
struct Comp {
    env: f32,
    ganancia: f32,
}

impl Comp {
    fn process(&mut self, cantidad: f32, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let a = cantidad.clamp(0.0, 1.0);
        let umbral_db = -8.0 - 28.0 * a;
        let umbral = 10f32.powf(umbral_db / 20.0);
        let ratio = 3.0 + 3.0 * a;
        // Compensa un poco más de la mitad de lo que se comprime a nivel del umbral.
        let makeup = 10f32.powf((-umbral_db * (1.0 - 1.0 / ratio) * 0.55) / 20.0);
        let ataque = 1.0 - (-1.0 / (0.005 * sr)).exp();
        let suelta = 1.0 - (-1.0 / (0.15 * sr)).exp();
        let suave = 1.0 - (-TAU * 200.0 / sr).exp();
        for i in 0..l.len() {
            let x = l[i].abs().max(r[i].abs());
            let k = if x > self.env { ataque } else { suelta };
            self.env += k * (x - self.env);
            let objetivo = if self.env > umbral { (self.env / umbral).powf(1.0 / ratio - 1.0) } else { 1.0 };
            self.ganancia += suave * (objetivo - self.ganancia);
            let g = self.ganancia * makeup;
            l[i] *= g;
            r[i] *= g;
        }
    }
}

/// Parlante del ampli: pasaaltos y pasabajos de dos polos según el modelo.
#[derive(Clone, Copy, Default)]
struct Parlante {
    hp: [f32; 2],
    lp1: [f32; 2],
    lp2: [f32; 2],
}

impl Parlante {
    fn process(&mut self, hp_hz: f32, lp_hz: f32, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let a_hp = onepole_coef(hp_hz, sr);
        let a_lp = onepole_coef(lp_hz.min(sr * 0.45), sr);
        for (ch, buf) in [l, r].into_iter().enumerate() {
            for x in buf.iter_mut() {
                self.hp[ch] += a_hp * (*x - self.hp[ch]);
                let y = *x - self.hp[ch];
                self.lp1[ch] += a_lp * (y - self.lp1[ch]);
                self.lp2[ch] += a_lp * (self.lp1[ch] - self.lp2[ch]);
                *x = self.lp2[ch];
            }
        }
    }
}

// ───────────────────────────── AUTO GAIN ─────────────────────────────

/// Iguala el volumen entre sonidos: mide la energía de lo que toca (ventana de ~0,4 s) y lleva una ganancia lenta
/// hacia el nivel pedido. Mientras no hay sonido la ganancia se queda quieta (no sube el ruido de fondo) y baja más
/// rápido de lo que sube, para que un sonido fuerte no pegue.
struct AutoGain {
    ms: f32,
    db: f32,
    lin: f32,
    cuenta: u32,
}

impl AutoGain {
    fn new() -> Self {
        Self { ms: 0.0, db: 0.0, lin: 1.0, cuenta: 0 }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    /// `cantidad` 0..1: 0 apagado; 1 = −12 dBFS RMS, 0,01 ≈ −30 dBFS.
    fn process(&mut self, cantidad: f32, sr: f32, l: &mut [f32], r: &mut [f32]) {
        if cantidad <= 0.001 {
            // Apagado: la ganancia vuelve a 1 sin golpe y no queda memoria.
            if (self.lin - 1.0).abs() > 1e-4 {
                let suave = 1.0 - (-TAU * 5.0 / sr).exp();
                for i in 0..l.len() {
                    self.lin += suave * (1.0 - self.lin);
                    l[i] *= self.lin;
                    r[i] *= self.lin;
                }
            }
            *self = Self::new();
            return;
        }
        let objetivo_db = -30.0 + 18.0 * cantidad.clamp(0.0, 1.0);
        let a_env = 1.0 - (-1.0 / (0.4 * sr)).exp();
        let suave = 1.0 - (-TAU * 8.0 / sr).exp();
        let paso = 64u32;
        for i in 0..l.len() {
            let e = 0.5 * (l[i] * l[i] + r[i] * r[i]);
            self.ms += a_env * (e - self.ms);
            self.cuenta += 1;
            if self.cuenta >= paso {
                self.cuenta = 0;
                // Con menos de −55 dBFS no se aprende nada.
                if self.ms > 3.2e-6 {
                    let nivel_db = 10.0 * self.ms.log10();
                    let quiero = (objetivo_db - nivel_db).clamp(-18.0, 18.0);
                    let dt = paso as f32 / sr;
                    let vel = if quiero < self.db { 18.0 } else { 4.0 };
                    self.db += (quiero - self.db).clamp(-vel * dt, vel * dt);
                }
            }
            let g = 10f32.powf(self.db / 20.0);
            self.lin += suave * (g - self.lin);
            l[i] *= self.lin;
            r[i] *= self.lin;
        }
    }
}

// ───────────────────────────── conjunto ─────────────────────────────

pub struct Fx {
    sr: f32,
    amp: [AmpChannel; 2],
    drive_s: f32,
    level_s: f32,
    rotary: Rotary,
    spring: Spring,
    /// Resorte por convolución: perfiles 1 (CC0) y 2 (Accutronics), el IR original (para rehacerlos si cambia la frecuencia) y el excitador del tanque.
    conv: [Option<Convolver>; 2],
    conv_raw: [Option<(Vec<f32>, f32)>; 2],
    exc: Excitador,
    reverb: Reverb,
    eq: Eq,
    delay: Delay,
    /// Módulo DRIVE de la columna SPKR / COMP (válvula / MOSFET), con parlante y compresor.
    drive: Drive,
    parlante: Parlante,
    comp: Comp,
    /// EFFECT 1 y EFFECT 2, el Leslie de piano y sample, el EQ del envío del delay y AUTO GAIN.
    mod1: ModFx,
    mod2: ModFx,
    rot_ps: Rotary,
    eq_envio: Eq,
    auto: AutoGain,
    /// Preamp TUBE / MOSFET del órgano LIBRARY (aparte del DRIVE de la columna de efectos).
    drive_org: Drive,
    hum_fase: [f64; 4],
    hum_rng: u32,
    hum_lp: f32,
    expr_s: f32,
    expr_lp: [f32; 2],
}

fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.9;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh())
    }
}

impl Fx {
    pub fn new() -> Self {
        Self {
            sr: 44_100.0,
            amp: [AmpChannel::default(); 2],
            drive_s: 0.2,
            level_s: 1.0,
            rotary: Rotary::new(),
            spring: Spring::new(44_100.0),
            conv: [None, None],
            conv_raw: [None, None],
            exc: Excitador::new(44_100.0),
            reverb: Reverb::new(44_100.0),
            eq: Eq::default(),
            delay: Delay::new(44_100.0),
            drive: Drive::new(44_100.0),
            parlante: Parlante::default(),
            comp: Comp { env: 0.0, ganancia: 1.0 },
            mod1: ModFx::new(44_100.0),
            mod2: ModFx::new(44_100.0),
            rot_ps: Rotary::new(),
            eq_envio: Eq::default(),
            auto: AutoGain::new(),
            drive_org: Drive::new(44_100.0),
            hum_fase: [0.0; 4],
            hum_rng: 0x1234_5678,
            hum_lp: 0.0,
            expr_s: 1.0,
            expr_lp: [0.0; 2],
        }
    }

    /// Reserva memoria: fuera del hilo de audio.
    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.rotary.set_sample_rate(sr);
        self.spring = Spring::new(sr);
        self.exc = Excitador::new(sr);
        self.reverb = Reverb::new(sr);
        self.delay = Delay::new(sr);
        self.drive.set_sample_rate(sr);
        self.drive_org.set_sample_rate(sr);
        self.mod1.set_sample_rate(sr);
        self.mod2.set_sample_rate(sr);
        self.rot_ps.set_sample_rate(sr);
        self.armar_resortes();
    }

    /// (Re)arma los dos convolvers para la frecuencia actual: con el IR cargado desde archivo o, si no hay, con uno sintético de prueba.
    /// Reserva memoria: solo desde `set_sample_rate` o `cargar_resorte`, nunca en el hilo de audio.
    fn armar_resortes(&mut self) {
        for perfil in 0..2 {
            let ir = match &self.conv_raw[perfil] {
                Some((ir, sr_ir)) => convolver::preparar_ir(ir, *sr_ir, self.sr, 2.2),
                None => convolver::preparar_ir(&convolver::ir_sintetico(self.sr, if perfil == 0 { 1.9 } else { 2.0 }, 11 + perfil as u32), self.sr, self.sr, 2.2),
            };
            let mut c = Convolver::new(convolver::BLOQUE);
            c.cargar_ir(&ir);
            self.conv[perfil] = Some(c);
        }
    }

    /// Carga el IR de un perfil de resorte (0 = CC0, 1 = Accutronics) a la frecuencia `sr_ir` del archivo.
    pub fn cargar_resorte(&mut self, perfil: usize, ir: Vec<f32>, sr_ir: f32) {
        if perfil < 2 && !ir.is_empty() {
            self.conv_raw[perfil] = Some((ir, sr_ir));
            self.armar_resortes();
        }
    }

    pub fn reset(&mut self) {
        self.amp = [AmpChannel::default(); 2];
        self.rotary.reset();
        self.spring.reset();
        self.reverb.reset();
        self.delay.reset();
        self.drive.reset();
        self.drive_org.reset();
        self.parlante = Parlante::default();
        self.comp = Comp { env: 0.0, ganancia: 1.0 };
        self.mod1.reset();
        self.mod2.reset();
        self.rot_ps.reset();
        self.eq_envio = Eq::default();
        self.auto.reset();
        self.hum_lp = 0.0;
        self.expr_s = 1.0;
        self.expr_lp = [0.0; 2];
        self.eq = Eq::default();
    }

    /// Velocidad actual de la bocina en Hz (solo para tests).
    #[cfg(test)]
    pub fn horn_hz(&self) -> f32 {
        self.rotary.horn_hz
    }

    /// Todo junto: órgano (ampli + Leslie) y maestro. Lo usan los tests.
    #[allow(dead_code)]
    pub fn process(&mut self, s: &Settings, leslie_fast: bool, l: &mut [f32], r: &mut [f32]) {
        self.process_organ(s, leslie_fast, l, r);
        self.process_master(s, l, r);
    }

    /// Cadena propia del órgano, como en el Nord: ampli de válvula y después el Leslie.
    pub fn process_organ(&mut self, s: &Settings, leslie_fast: bool, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let smooth = onepole_coef(15.0, sr);
        let tone_hz = (1500.0 * 2f32.powf(s.tone.clamp(0.0, 1.0) * 3.9)).min(sr * 0.45);
        let tone_a = onepole_coef(tone_hz, sr);

        let lib = s.lib.activo;
        let age = if lib { s.lib.age.clamp(0.0, 1.0) } else { 0.0 };
        // AGE empuja un poco la saturación; sin rack (o con AGE en cero) es exactamente la de siempre.
        let drive_obj = if lib { (s.drive + 0.35 * age).clamp(0.0, 1.0) } else { s.drive.clamp(0.0, 1.0) };

        // Zumbido de fondo (fuga sintética entre ruedas): 60 Hz y armónicos más un soplido; entra antes del preamp, que lo colorea.
        if lib {
            let hum = (s.lib.hum + 0.5 * age).clamp(0.0, 1.0);
            if hum > 0.001 {
                let nivel = 10f32.powf((-58.0 + 12.0 * hum) / 20.0);
                let dt = 1.0 / sr as f64;
                const ARMONICOS: [(f64, f32); 4] = [(1.0, 1.0), (2.0, 0.5), (3.0, 0.35), (5.0, 0.2)];
                for i in 0..l.len() {
                    let mut h = 0.0f32;
                    for (k, (m, amp)) in ARMONICOS.iter().enumerate() {
                        self.hum_fase[k] = (self.hum_fase[k] + 60.0 * m * dt).fract();
                        h += amp * (TAU as f64 * self.hum_fase[k]).sin() as f32;
                    }
                    self.hum_rng = self.hum_rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let ruido = (self.hum_rng >> 8) as f32 / 8_388_608.0 - 1.0;
                    self.hum_lp += 0.05 * (ruido - self.hum_lp);
                    let y = (0.5 * h + 3.0 * self.hum_lp) * nivel;
                    l[i] += y;
                    r[i] += 0.85 * y;
                }
            }
        }

        if lib && s.lib.pre > 0 {
            // Preamp del módulo DRIVE (TUBE o MOSFET), con el TONE del órgano como inclinación.
            let ds = DriveSettings { on: true, drive: drive_obj, tone: 0.25 + 0.5 * s.tone.clamp(0.0, 1.0), level: 0.5, mosfet: s.lib.pre == 2 };
            self.drive_org.process(&ds, l, r);
        } else {
            for i in 0..l.len() {
                self.drive_s += smooth * (drive_obj - self.drive_s);
                self.level_s += smooth * (s.level - self.level_s);
                let d = self.drive_s;
                let gain = 1.0 + 19.0 * d * d;
                let bias = 0.7 * d;
                let makeup = self.level_s / gain.sqrt();
                l[i] = self.amp[0].process(l[i], gain, bias, makeup, tone_a);
                r[i] = self.amp[1].process(r[i], gain, bias, makeup, tone_a);
            }
        }

        // Pedal de expresión (swell): al bajarlo, los agudos caen más que los graves (no queda delgado).
        let expr_obj = if lib { s.lib.expr.clamp(0.0, 1.0) } else { 1.0 };
        if expr_obj < 0.999 || self.expr_s < 0.999 {
            let a_lp = onepole_coef(400.0, sr);
            for i in 0..l.len() {
                self.expr_s += smooth * (expr_obj - self.expr_s);
                let e = self.expr_s.max(0.0);
                let (g_lo, g_hi) = (e.powf(0.6), e.powf(1.8));
                for (ch, buf) in [&mut *l, &mut *r].into_iter().enumerate() {
                    let x = buf[i];
                    self.expr_lp[ch] += a_lp * (x - self.expr_lp[ch]);
                    buf[i] = self.expr_lp[ch] * g_lo + (x - self.expr_lp[ch]) * g_hi;
                }
            }
        } else {
            self.expr_s = 1.0;
        }

        // Reverb de resorte por convolución (IR de un tanque real o sintético), con el excitador delante.
        let perfil = (s.spring_tipo as usize).min(2);
        if s.spring > 0.001 && perfil > 0 && self.conv[perfil - 1].is_some() {
            let mezcla = s.spring.clamp(0.0, 1.0) * 0.6;
            let conv = self.conv[perfil - 1].as_mut().unwrap();
            for i in 0..l.len() {
                let excitada = self.exc.process(0.5 * (l[i] + r[i]));
                let wet = conv.process_sample(excitada) * mezcla;
                l[i] += wet;
                r[i] += wet;
            }
        } else if s.spring > 0.001 {
            // Modelo de dispersión propio (sin archivos).
            let mezcla = s.spring.clamp(0.0, 1.0) * 0.9;
            let realim = 0.45 + 0.5 * s.spring_decay.clamp(0.0, 1.0);
            let damp = 0.55 - 0.3 * s.spring_decay.clamp(0.0, 1.0);
            for i in 0..l.len() {
                let wet = self.spring.process(0.5 * (l[i] + r[i]), realim, damp) * mezcla;
                l[i] += wet;
                r[i] += wet;
            }
        }

        if s.rotary > 0 {
            let rp = RotaryParams { spread: s.mic_spread, doppler: s.doppler, dry_leak: s.dry_leak, horn_eq: s.horn_eq, cab: s.cab_ir };
            self.rotary.process(s.rotary, leslie_fast, rp, l, r);
        }
    }

    // ── Etapas sueltas: el motor las usa por fuente (O / P / S); `process_master` las junta para los tests. ──

    /// Leslie del órgano aplicado al piano y/o sample (`s.rot_src`); `modo` 1 parado, 2 lento, 3 rápido.
    pub fn rotary_ps(&mut self, s: &Settings, modo: u8, l: &mut [f32], r: &mut [f32]) {
        let rp = RotaryParams { spread: s.mic_spread, doppler: s.doppler, dry_leak: s.dry_leak, horn_eq: s.horn_eq, cab: s.cab_ir };
        self.rot_ps.process(modo, false, rp, l, r);
    }

    /// EFFECT 1. `pedal` es el valor del pedal de control (CC 11), que solo cuenta si CTRLPED está encendido.
    pub fn efecto1(&mut self, s: &Settings, pedal: f32, l: &mut [f32], r: &mut [f32]) {
        let m = ModSettings { pedal: if s.mod1_ctrl { pedal } else { -1.0 }, ..s.mod1 };
        self.mod1.process(&m, l, r);
    }

    pub fn efecto2(&mut self, s: &Settings, l: &mut [f32], r: &mut [f32]) {
        self.mod2.process(&ModSettings { pedal: -1.0, ..s.mod2 }, l, r);
    }

    /// SPKR / COMP: ampli (TWIN, JC o SMALL) con su parlante y, si COMP está encendido, el compresor.
    pub fn ampli(&mut self, s: &Settings, l: &mut [f32], r: &mut [f32]) {
        let a = &s.amp;
        if !a.on {
            self.drive.process(&DriveSettings { on: false, ..DriveSettings::default() }, l, r);
            return;
        }
        let (mosfet, inclina, hp, lp) = match a.kind {
            0 => (false, 0.0, 75.0, 6800.0),
            1 => (true, 0.0, 60.0, 8800.0),
            _ => (false, -0.08, 160.0, 4400.0),
        };
        let ds = DriveSettings { on: true, drive: (0.12 + 0.55 * a.amount).clamp(0.0, 1.0), tone: (a.tone + inclina).clamp(0.0, 1.0), level: a.level, mosfet };
        self.drive.process(&ds, l, r);
        self.parlante.process(hp, lp, self.sr, l, r);
        if a.comp {
            self.comp.process(a.amount, self.sr, l, r);
        }
    }

    /// EQ de toda la mezcla (graves y agudos).
    pub fn ecualizador(&mut self, s: &Settings, l: &mut [f32], r: &mut [f32]) {
        self.eq.process(s.bass.clamp(-12.0, 12.0), s.treble.clamp(-12.0, 12.0), self.sr, l, r);
    }

    /// DELAY como envío: entra la suma de las fuentes elegidas (antes del EQ) y sale solo el eco, para sumarlo a la mezcla.
    /// Con el EQ propio del envío da lo mismo que repetir la mezcla ya ecualizada.
    pub fn delay_envio(&mut self, s: &Settings, l: &mut [f32], r: &mut [f32]) {
        if s.delay_mix <= 0.001 {
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        self.eq_envio.process(s.bass.clamp(-12.0, 12.0), s.treble.clamp(-12.0, 12.0), self.sr, l, r);
        self.delay.process(self.sr, s.delay_time, s.delay_feedback, s.delay_mix.clamp(0.0, 1.0), s.delay_pingpong, true, l, r);
    }

    /// Reverb de toda la mezcla, AUTO GAIN y limitador suave.
    pub fn cola(&mut self, s: &Settings, l: &mut [f32], r: &mut [f32]) {
        if s.reverb_mix > 0.001 {
            let tam = (s.reverb_size + [-0.25, 0.0, 0.3][(s.reverb_tipo as usize).min(2)]).clamp(0.0, 1.0);
            let damp = if s.reverb_bright { 0.15 } else { 0.35 };
            self.reverb.process(tam, damp, s.reverb_mix.clamp(0.0, 1.0), l, r);
        }
        self.auto.process(s.auto_gain, self.sr, l, r);
        for v in l.iter_mut().chain(r.iter_mut()) {
            *v = soft_limit(*v);
        }
    }

    /// ¿EFFECT 1 / EFFECT 2 siguen sonando (por ejemplo en el cruce al apagarlos)?
    pub fn efecto1_vivo(&self) -> bool {
        self.mod1.vivo()
    }

    pub fn efecto2_vivo(&self) -> bool {
        self.mod2.vivo()
    }

    /// Ganancia que aplica AUTO GAIN ahora mismo, en dB (para mostrarla).
    pub fn auto_gain_db(&self) -> f32 {
        self.auto.db
    }

    /// Todo junto sobre un solo bus (tests y herramientas): EFFECT 1 → EFFECT 2 → SPKR / COMP → EQ → delay → reverb.
    #[allow(dead_code)]
    pub fn process_master(&mut self, s: &Settings, l: &mut [f32], r: &mut [f32]) {
        self.efecto1(s, 0.5, l, r);
        self.efecto2(s, l, r);
        self.ampli(s, l, r);
        let (mut el, mut er) = (l.to_vec(), r.to_vec());
        self.delay_envio(s, &mut el, &mut er);
        self.ecualizador(s, l, r);
        for i in 0..l.len() {
            l[i] += el[i];
            r[i] += er[i];
        }
        self.cola(s, l, r);
    }
}

impl Default for Fx {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, amp: f32, secs: f32) -> Vec<f32> {
        (0..(secs * SR) as usize).map(|n| amp * (TAU * freq * n as f32 / SR).sin()).collect()
    }

    fn run(s: &Settings, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut fx = Fx::new();
        fx.set_sample_rate(SR);
        let (mut l, mut r) = (input.to_vec(), input.to_vec());
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            fx.process(s, false, cl, cr);
        }
        (l, r)
    }

    fn bare() -> Settings {
        Settings { drive: 0.0, tone: 1.0, level: 1.0, rotary: 0, reverb_mix: 0.0, reverb_size: 0.5, ..Default::default() }
    }

    /// Saturación del órgano (una barra de 8', Leslie parado): `cargo test drive_a_wav -- --ignored`.
    #[test]
    #[ignore]
    fn drive_a_wav() {
        use super::super::organ::{Organ, Settings as Organo, NUM_BARS};
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../referencias/calibracion/resto");
        let mut barras = Organo { drawbars: [0.0; NUM_BARS], ..Default::default() };
        barras.drawbars[2] = 1.0;
        for drive in [0.0f32, 0.2, 0.6, 1.0] {
            let mut o = Organ::new();
            o.set_sample_rate(SR);
            o.note_on(57);
            let (mut l, mut r) = (vec![0.0; 3 * SR as usize], vec![0.0; 3 * SR as usize]);
            o.render(&barras, &mut l, &mut r);
            let mut fx = Fx::new();
            fx.set_sample_rate(SR);
            let s = Settings { drive, rotary: 1, reverb_mix: 0.0, ..Default::default() };
            for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                fx.process_organ(&s, false, cl, cr);
            }
            let mut w = vec![0u8; 44];
            w.extend(l.iter().zip(&r).flat_map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat()));
            std::fs::write(format!("{dir}/nordicoe_drive_{drive}.wav"), w).unwrap();
        }
    }

    #[test]
    fn amp_is_nearly_transparent_when_clean_and_adds_harmonics_when_driven() {
        let x = sine(440.0, 0.05, 1.0);
        let (clean, _) = run(&bare(), &x);
        let g = tone_level(&clean[4800..], 440.0, SR) / tone_level(&x[4800..], 440.0, SR);
        assert!((g - 1.0).abs() < 0.1, "ganancia limpia {g}");
        let loud = sine(440.0, 0.5, 1.0);
        let driven = Settings { drive: 0.9, ..bare() };
        let (d, _) = run(&driven, &loud);
        let d = &d[4800..];
        let h2 = tone_level(d, 880.0, SR);
        let h3 = tone_level(d, 1320.0, SR);
        assert!(h2 > 0.004 && h3 > 0.01, "la saturación debe crear armónicos pares e impares ({h2}, {h3})");
        assert!(all_finite(d) && peak(d) <= 1.0001);
    }

    fn lib_on(f: impl Fn(&mut LibFx)) -> Settings {
        let mut lf = LibFx { activo: true, ..Default::default() };
        f(&mut lf);
        Settings { lib: lf, ..bare() }
    }

    #[test]
    fn el_rack_con_valores_de_fabrica_no_cambia_nada_y_sin_biblioteca_no_actua() {
        let x = sine(440.0, 0.3, 0.5);
        let (base, _) = run(&bare(), &x);
        let (neutro, _) = run(&lib_on(|_| {}), &x);
        assert_eq!(base, neutro);
        // Con todo al máximo pero `activo` apagado (órgano sintetizado): idéntico.
        let (apagado, _) = run(&Settings { lib: LibFx { activo: false, age: 1.0, wow: 1.0, hum: 1.0, expr: 0.2, pre: 2 }, ..bare() }, &x);
        assert_eq!(base, apagado);
    }

    #[test]
    fn el_hum_agrega_zumbido_de_60_hz_en_silencio() {
        let silencio = vec![0.0f32; 48_000];
        let (l, _) = run(&lib_on(|f| f.hum = 1.0), &silencio);
        let l = &l[4800..];
        assert!(tone_level(l, 60.0, SR) > 5e-4 && all_finite(l) && peak(l) < 0.02);
        let (sin, _) = run(&lib_on(|_| {}), &silencio);
        let (base, _) = run(&bare(), &silencio);
        assert_eq!(sin, base, "sin hum el silencio queda igual que sin rack");
    }

    #[test]
    fn la_expresion_oscurece_y_conserva_mas_los_graves_que_los_agudos() {
        let grave = sine(150.0, 0.2, 0.5);
        let agudo = sine(5000.0, 0.2, 0.5);
        let rel = |e: f32, x: &[f32], f: f32| {
            let (y, _) = run(&lib_on(|l| l.expr = e), x);
            tone_level(&y[9600..], f, SR) / tone_level(&x[9600..], f, SR)
        };
        let (g, a) = (rel(0.4, &grave, 150.0), rel(0.4, &agudo, 5000.0));
        assert!(g > 2.0 * a, "graves {g} contra agudos {a}");
        assert!((rel(1.0, &agudo, 5000.0) - 1.0).abs() < 0.05);
    }

    #[test]
    fn el_preamp_tube_y_mosfet_saturan_y_siguen_acotados() {
        let x = sine(440.0, 0.4, 0.5);
        for pre in [1u8, 2] {
            let (y, _) = run(&lib_on(|f| f.pre = pre), &x);
            let y = &y[4800..];
            assert!(all_finite(y) && peak(y) <= 1.0001);
            assert!(tone_level(y, 1320.0, SR) > 0.005, "pre {pre} sin armónicos");
        }
    }

    #[test]
    fn el_gabinete_medido_colorea_la_bocina_sin_romper_nada() {
        let sr = 48_000.0;
        let ruido = |n: usize| {
            let mut r = 7u32;
            (0..n)
                .map(|_| {
                    r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    ((r >> 8) as f32 / 8_388_608.0 - 1.0) * 0.3
                })
                .collect::<Vec<f32>>()
        };
        let corre = |cab: f32| {
            let mut f = Fx::new();
            f.set_sample_rate(sr);
            let s = Settings { rotary: 3, drive: 0.0, spring: 0.0, reverb_mix: 0.0, cab_ir: cab, ..Default::default() };
            let mut l = ruido(96_000);
            let mut r = l.clone();
            for (a, b) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
                f.process_organ(&s, true, a, b);
            }
            (l, r)
        };
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let (l0, _) = corre(0.0);
        let (l1, r1) = corre(1.0);
        assert!(l1.iter().chain(r1.iter()).all(|v| v.is_finite() && v.abs() < 3.0), "el gabinete debe quedar acotado");
        let (a, b) = (rms(&l0[48_000..]), rms(&l1[48_000..]));
        assert!(b > 0.2 * a && b < 3.0 * a, "el nivel con gabinete tiene que quedar cerca del de sin gabinete ({a} contra {b})");
        let dif: f32 = l0.iter().zip(&l1).map(|(x, y)| (x - y).abs()).sum();
        assert!(dif > 1.0, "con CAB IR al máximo el sonido tiene que cambiar");
        // Los IR quedaron cargados: 8 ángulos × 2 canales con energía.
        let r = Rotary::new();
        assert!(r.ir_n >= 200 && r.ir.iter().take(IR_MAX).any(|v| v.abs() > 1e-4));
    }

    #[test]
    fn el_resorte_alarga_la_cola_sin_inestabilizarse() {
        let sr = 48_000.0;
        let mut f = Fx::new();
        f.set_sample_rate(sr);
        let mut l = vec![0.0f32; (2.0 * sr) as usize];
        let mut r = l.clone();
        for (i, v) in l.iter_mut().take(2400).enumerate() {
            *v = 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / sr).sin(); // ráfaga de 50 ms y silencio
        }
        r.copy_from_slice(&l);
        let s = Settings { spring: 1.0, spring_decay: 0.8, drive: 0.0, reverb_mix: 0.0, ..Default::default() };
        for (a, b) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            f.process_organ(&s, false, a, b);
        }
        let cola = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        assert!(cola(&l[(0.2 * sr) as usize..(0.6 * sr) as usize]) > 0.003, "debe haber cola de resorte después de la ráfaga");
        assert!(cola(&l[(1.6 * sr) as usize..]) < cola(&l[(0.2 * sr) as usize..(0.6 * sr) as usize]), "y debe apagarse");
        assert!(l.iter().all(|v| v.is_finite() && v.abs() < 2.0));
        // Sin resorte no hay cola.
        let mut l2 = vec![0.0f32; (1.0 * sr) as usize];
        let mut r2 = l2.clone();
        for (i, v) in l2.iter_mut().take(2400).enumerate() {
            *v = 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / sr).sin();
        }
        r2.copy_from_slice(&l2);
        let mut g = Fx::new();
        g.set_sample_rate(sr);
        let s0 = Settings { spring: 0.0, drive: 0.0, reverb_mix: 0.0, ..Default::default() };
        for (a, b) in l2.chunks_mut(512).zip(r2.chunks_mut(512)) {
            g.process_organ(&s0, false, a, b);
        }
        assert!(cola(&l2[(0.2 * sr) as usize..(0.6 * sr) as usize]) < 0.0005);
    }

    #[test]
    fn el_resorte_por_convolucion_da_cola_en_los_dos_perfiles_y_cargar_un_ir_lo_cambia() {
        let sr = 48_000.0;
        let cola = |tipo: u8, f: &mut Fx| {
            let mut l = vec![0.0f32; (1.5 * sr) as usize];
            for (i, v) in l.iter_mut().take(2400).enumerate() {
                *v = 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / sr).sin();
            }
            let mut r = l.clone();
            let s = Settings { spring: 1.0, spring_tipo: tipo, drive: 0.0, reverb_mix: 0.0, ..Default::default() };
            for (a, b) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
                f.process_organ(&s, false, a, b);
            }
            assert!(l.iter().all(|v| v.is_finite() && v.abs() < 3.0));
            (l[(0.3 * sr) as usize..(0.9 * sr) as usize].iter().map(|v| v * v).sum::<f32>() / (0.6 * sr)).sqrt()
        };
        let mut f = Fx::new();
        f.set_sample_rate(sr);
        assert!(cola(1, &mut f) > 0.002, "perfil 1 (CC0) sin cola");
        let mut g = Fx::new();
        g.set_sample_rate(sr);
        assert!(cola(2, &mut g) > 0.002, "perfil 2 (Accutronics) sin cola");
        // Un IR cargado a otra frecuencia (192 kHz) se remuestrea: queda estable y con cola.
        let mut h = Fx::new();
        h.set_sample_rate(sr);
        let mut rr = 5u32;
        let ir192: Vec<f32> = (0..384_000)
            .map(|i| {
                rr = rr.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (-(i as f32) / 120_000.0).exp() * ((rr >> 8) as f32 / 8_388_608.0 - 1.0)
            })
            .collect();
        h.cargar_resorte(0, ir192, 192_000.0);
        assert!(cola(1, &mut h) > 0.0005, "IR de 192 kHz sin cola");
    }

    #[test]
    fn amp_saturation_does_not_alias_much() {
        // 7 kHz muy saturado: un 7º armónico (49 kHz) plegaría a 1 kHz sin antialiasing.
        let x = sine(7000.0, 0.8, 1.0);
        let (d, _) = run(&Settings { drive: 1.0, ..bare() }, &x);
        let d = &d[4800..];
        let fundamental = tone_level(d, 7000.0, SR);
        let alias = tone_level(d, 1000.0, SR);
        assert!(alias < fundamental * 0.03, "alias {alias} vs fundamental {fundamental}");
    }

    #[test]
    fn amp_has_no_dc_offset() {
        let x = sine(220.0, 0.6, 1.0);
        let (d, _) = run(&Settings { drive: 1.0, ..bare() }, &x);
        let mean = d[24_000..].iter().sum::<f32>() / (d.len() - 24_000) as f32;
        assert!(mean.abs() < 0.01, "continua {mean}");
    }

    #[test]
    fn rotary_makes_motion_in_the_stereo_image_and_speeds_up_gradually() {
        let x = sine(1500.0, 0.3, 6.0);
        let mut fx = Fx::new();
        fx.set_sample_rate(SR);
        let s = Settings { rotary: 3, ..bare() };
        let (mut l, mut r) = (x.clone(), x.clone());
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            fx.process(&s, false, cl, cr);
        }
        assert!(all_finite(&l) && all_finite(&r));
        // El canal izquierdo no es una copia del derecho: hay movimiento.
        let diff: f32 = l.iter().zip(&r).map(|(a, b)| (a - b).abs()).sum::<f32>() / l.len() as f32;
        assert!(diff > 0.02, "sin estéreo ({diff})");
        // La modulación de amplitud crece al acelerar: poco al principio, mucho al llegar a rápido.
        let env = |x: &[f32]| {
            let w = 480;
            let e: Vec<f32> = x.chunks(w).map(rms).collect();
            e.iter().cloned().fold(0.0, f32::max) - e.iter().cloned().fold(f32::MAX, f32::min)
        };
        let early = env(&l[..(0.05 * SR) as usize]);
        let late = env(&l[(5.0 * SR) as usize..]);
        assert!(late > early * 1.5, "el rotor no acelera gradualmente ({early} → {late})");
    }

    #[test]
    fn rotary_stop_parks_the_rotors() {
        // 8 kHz: va todo a la bocina (el tambor, que frena más lento, casi no la oye).
        let x = sine(8000.0, 0.3, 14.0);
        let mut fx = Fx::new();
        fx.set_sample_rate(SR);
        let (mut l, mut r) = (x.clone(), x.clone());
        let half = l.len() / 2;
        let (l_fast, l_stop) = l.split_at_mut(half);
        let (r_fast, r_stop) = r.split_at_mut(half);
        for (cl, cr) in l_fast.chunks_mut(256).zip(r_fast.chunks_mut(256)) {
            fx.process(&Settings { rotary: 3, ..bare() }, false, cl, cr);
        }
        for (cl, cr) in l_stop.chunks_mut(256).zip(r_stop.chunks_mut(256)) {
            fx.process(&Settings { rotary: 1, ..bare() }, false, cl, cr);
        }
        let tail = &l[l.len() - (1.0 * SR) as usize..];
        let chunks: Vec<f32> = tail.chunks(480).map(rms).collect();
        let spread = chunks.iter().cloned().fold(0.0, f32::max) - chunks.iter().cloned().fold(f32::MAX, f32::min);
        assert!(spread < 0.02, "sigue girando ({spread})");
    }

    const RP: RotaryParams = RotaryParams { spread: 0.5, doppler: 0.6, dry_leak: 0.1, horn_eq: 0.0, cab: 0.0 };

    /// Hace correr el Leslie `secs` segundos en el modo dado, con ruido como entrada.
    fn spin(r: &mut Rotary, mode: u8, secs: f32, rp: RotaryParams) {
        let n = (secs * SR) as usize;
        let mut l = sine(3000.0, 0.2, secs);
        let mut rr = l.clone();
        assert_eq!(l.len(), n);
        r.process(mode, false, rp, &mut l, &mut rr);
    }

    #[test]
    fn rotor_speeds_and_ramps_follow_the_published_leslie_values() {
        // GSi (VB3-II) publica, medido en Leslies reales: bocina 0,77 / 6,9 Hz con 1 s de subida;
        // tambor 0,72 / 6,4 Hz con 6 s de subida.
        let mut r = Rotary::new();
        r.set_sample_rate(SR);
        spin(&mut r, 2, 12.0, RP);
        assert!((r.horn_hz - 0.77).abs() < 0.01, "bocina lenta {}", r.horn_hz);
        assert!((r.drum_hz - 0.72).abs() < 0.01, "tambor lento {}", r.drum_hz);
        spin(&mut r, 3, 1.05, RP);
        assert!(r.horn_hz > 6.85, "la bocina debe llegar a rápido en ~1 s ({})", r.horn_hz);
        assert!(r.drum_hz < 2.0, "el tambor es lento para acelerar ({})", r.drum_hz);
        spin(&mut r, 3, 5.2, RP);
        assert!((r.drum_hz - 6.4).abs() < 0.05, "el tambor llega a rápido en ~6 s ({})", r.drum_hz);
    }

    #[test]
    fn braking_is_slower_than_slowing_down_and_parks_at_the_front() {
        let mut slow = Rotary::new();
        slow.set_sample_rate(SR);
        spin(&mut slow, 3, 8.0, RP);
        let mut brake = Rotary::new();
        brake.set_sample_rate(SR);
        spin(&mut brake, 3, 8.0, RP);
        spin(&mut slow, 2, 0.9, RP);
        spin(&mut brake, 1, 0.9, RP);
        assert!(slow.horn_hz < 0.9, "de rápido a lento, la bocina baja en <1 s ({})", slow.horn_hz);
        assert!(brake.horn_hz > slow.horn_hz + 0.5, "frenar del todo es más lento que bajar a lento");
        // Con tiempo, ambos rotores quedan clavados en la posición de parada.
        spin(&mut brake, 1, 14.0, RP);
        assert_eq!((brake.horn_hz, brake.drum_hz), (0.0, 0.0), "no se detuvieron");
        assert_eq!((brake.horn_angle, brake.drum_angle), (STOP_ANGLE, STOP_ANGLE), "no frenaron en el frente");
    }

    #[test]
    fn wider_mic_spread_makes_a_wider_stereo_image() {
        let width = |spread: f32| {
            let mut r = Rotary::new();
            r.set_sample_rate(SR);
            let rp = RotaryParams { spread, ..RP };
            spin(&mut r, 3, 4.0, rp);
            let mut l = sine(6000.0, 0.2, 3.0);
            let mut rr = l.clone();
            r.process(3, false, rp, &mut l, &mut rr);
            // Diferencia de envolvente entre canales (ventanas de 10 ms): el movimiento en estéreo.
            let env = |x: &[f32]| x.chunks(480).map(rms).collect::<Vec<f32>>();
            env(&l).iter().zip(env(&rr)).map(|(a, b)| (a - b).abs()).sum::<f32>() / (l.len() / 480) as f32
        };
        assert!(width(1.0) > width(0.0) * 1.15, "{} vs {}", width(1.0), width(0.0));
    }

    #[test]
    fn dry_leak_lets_unrotated_signal_through() {
        // Con los rotores parados y el seco al máximo, hay más señal que sin fuga.
        let level = |dry_leak: f32| {
            let mut r = Rotary::new();
            r.set_sample_rate(SR);
            let rp = RotaryParams { dry_leak, ..RP };
            spin(&mut r, 1, 3.0, rp);
            let mut l = sine(100.0, 0.2, 1.0);
            let mut rr = l.clone();
            r.process(1, false, rp, &mut l, &mut rr);
            rms(&l)
        };
        assert!(level(1.0) > level(0.0) * 1.1);
    }

    #[test]
    fn reverb_adds_a_decaying_tail_and_stays_stable() {
        let mut x = vec![0.0; (3.0 * SR) as usize];
        x[0] = 0.5;
        let (dry, _) = run(&bare(), &x);
        let (wet, _) = run(&Settings { reverb_mix: 0.3, reverb_size: 0.8, ..bare() }, &x);
        assert!(all_finite(&wet));
        let tail_dry = rms(&dry[(0.3 * SR) as usize..(1.0 * SR) as usize]);
        let tail_wet = rms(&wet[(0.3 * SR) as usize..(1.0 * SR) as usize]);
        assert!(tail_wet > tail_dry + 1e-5, "no hay cola");
        assert!(rms(&wet[(2.5 * SR) as usize..]) < tail_wet, "la cola debe decaer");
    }

    #[test]
    fn eq_boosts_and_cuts_only_its_own_band() {
        let low = sine(60.0, 0.1, 1.0);
        let high = sine(9000.0, 0.1, 1.0);
        let mid = sine(800.0, 0.1, 1.0);
        let eq = Settings { bass: 9.0, treble: -9.0, ..bare() };
        let level = |x: &[f32], f: f32| {
            let (y, _) = run(&eq, x);
            tone_level(&y[4800..], f, SR) / tone_level(&x[4800..], f, SR)
        };
        assert!(level(&low, 60.0) > 2.0, "los graves deben subir");
        assert!(level(&high, 9000.0) < 0.5, "los agudos deben bajar");
        assert!((level(&mid, 800.0) - 1.0).abs() < 0.25, "los medios no cambian");
    }

    #[test]
    fn delay_repeats_at_the_set_time_and_bounces_between_channels() {
        let mut x = vec![0.0; (1.5 * SR) as usize];
        x[0] = 0.5;
        let mut fx = Fx::new();
        fx.set_sample_rate(SR);
        let s = Settings { delay_mix: 1.0, delay_time: 0.25, delay_feedback: 0.6, ..bare() };
        let (mut l, mut r) = (x.clone(), vec![0.0; x.len()]);
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            fx.process(&s, false, cl, cr);
        }
        let win = |v: &[f32], t: f32| peak(&v[((t - 0.02) * SR) as usize..((t + 0.02) * SR) as usize]);
        assert!(win(&l, 0.25) > 0.15, "falta la primera repetición en el canal izquierdo");
        assert!(win(&r, 0.25) < 0.02);
        assert!(win(&r, 0.50) > 0.02, "la segunda repetición debe rebotar al derecho");
    }

    #[test]
    fn output_never_exceeds_full_scale() {
        let x = sine(300.0, 4.0, 0.5);
        let (l, r) = run(&Settings { drive: 1.0, level: 3.0, reverb_mix: 0.5, ..bare() }, &x);
        assert!(peak(&l) <= 1.0001 && peak(&r) <= 1.0001);
    }

    /// Cola del reverb ante un impulso: (nivel, energía en agudos) entre 0,5 y 1,5 s.
    fn cola_impulso(tipo: u8, bright: bool) -> (f32, f32) {
        let s = Settings { reverb_mix: 0.5, reverb_tipo: tipo, reverb_bright: bright, ..bare() };
        let mut x = vec![0.0f32; 96_000];
        x[0] = 0.5;
        let (l, _) = run(&s, &x);
        let v = &l[24_000..72_000];
        let hf: Vec<f32> = v.windows(2).map(|w| w[1] - w[0]).collect();
        (rms(v), rms(&hf))
    }

    #[test]
    fn el_reverb_hall_dura_mas_que_room() {
        let (room, _) = cola_impulso(0, false);
        let (stage, _) = cola_impulso(1, false);
        let (hall, _) = cola_impulso(2, false);
        assert!(room < stage && stage < hall, "ROOM {room}, STAGE {stage}, HALL {hall}");
    }

    #[test]
    fn el_bright_deja_mas_agudos_en_la_cola() {
        let (_, normal) = cola_impulso(1, false);
        let (_, bright) = cola_impulso(1, true);
        assert!(bright > normal * 1.2, "normal {normal}, bright {bright}");
    }

    #[test]
    fn el_delay_sin_ping_pong_no_cambia_de_canal() {
        let mut fx = Fx::new();
        fx.set_sample_rate(SR);
        let s = Settings { delay_mix: 1.0, delay_time: 0.1, delay_feedback: 0.5, delay_pingpong: false, ..bare() };
        let mut l = vec![0.0f32; 24_000];
        let mut r = vec![0.0f32; 24_000];
        l[0] = 1.0;
        fx.delay_envio(&s, &mut l, &mut r);
        assert!(l.iter().map(|v| v.abs()).sum::<f32>() > 0.5);
        assert!(r.iter().map(|v| v.abs()).sum::<f32>() < 1e-6, "sin ping-pong el eco no debería pasar al otro canal");
        // Con ping-pong sí rebota.
        let mut fx = Fx::new();
        fx.set_sample_rate(SR);
        let s = Settings { delay_pingpong: true, ..s };
        let (mut l, mut r) = (vec![0.0f32; 24_000], vec![0.0f32; 24_000]);
        l[0] = 1.0;
        fx.delay_envio(&s, &mut l, &mut r);
        assert!(r.iter().map(|v| v.abs()).sum::<f32>() > 0.1);
    }
}
