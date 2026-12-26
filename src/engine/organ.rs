//! Órgano tonewheel.
//!
//! Igual que el instrumento real, el generador son 91 ruedas que giran siempre (fase continua);
//! las teclas solo "conectan" ruedas a través de las nueve barras. Cada tecla toma de la tabla
//! `map` la rueda que le corresponde a cada barra, con foldback en los extremos.
//!
//! Cadena: ruedas → teclas/barras (+ percusión, leakage, click) → vibrato/chorus scanner.
//! El ampli y el Leslie viven en `fx`.

use super::{onepole_coef, Rng};
use std::f64::consts::TAU as TAU64;

pub const NUM_BARS: usize = 9;
const NUM_WHEELS: usize = 91;
/// Semitonos de cada barra respecto de la tecla: 16', 5⅓', 8', 4', 2⅔', 2', 1⅗', 1⅓', 1'.
const BAR_OFFSETS: [i32; NUM_BARS] = [-12, 7, 0, 12, 19, 24, 28, 31, 36];
/// Índice de las barras que alimentan la percusión: 4' (2º armónico) y 2⅔' (3º).
const PERC_BAR_SECOND: usize = 3;
const PERC_BAR_THIRD: usize = 4;
const BAR_1_FOOT: usize = 8;

/// Primera rueda (0-based) cableada a los manuales: la 13.
const FIRST_MANUAL_WHEEL: u8 = 12;

/// Cada tecla tiene nueve contactos, uno por barra, que cierran uno tras otro al bajar la tecla:
/// el primero a los 0 ms y el último ~1 ms después, cada uno con un cierre de 0,3 ms.
const CONTACT_SPACING_SECS: f32 = 0.000_13;
const CONTACT_CLOSE_SECS: f32 = 0.000_3;

/// "Loudness robbing": con más teclas sonando, cada una cede un poco de nivel (carga del
/// generador y del preamp). Con N teclas, el nivel de la suma se divide por 1 + k·(N − 1).
const ROBBING: f32 = 0.05;

/// Recarga del capacitor de la percusión, en segundos (constante de tiempo).
const PERC_RECHARGE_SECS: f32 = 1.0;

/// Cuánto ha cerrado el contacto de la barra `bar` a `age` muestras de apretar la tecla (0..1).
fn contact_gate(age: u32, bar: usize, sr: f32, close: f32) -> f32 {
    let t = age as f32 / sr - bar as f32 * CONTACT_SPACING_SECS;
    (t / close).clamp(0.0, 1.0)
}

/// Muestras tras las que todos los contactos ya cerraron.
fn contacts_done_after(sr: f32, close: f32) -> u32 {
    ((NUM_BARS as f32 * CONTACT_SPACING_SECS + close) * sr) as u32 + 1
}

/// Tiempo de cierre de un contacto según el nivel de click: un contacto que cierra más rápido hace un golpe más seco
/// (en el instrumento real el click es el escalón de tensión al conectarse una rueda que ya está girando).
fn contact_close_secs(click: f32) -> f32 {
    (CONTACT_CLOSE_SECS * (1.6 - 1.4 * click.clamp(0.0, 1.0))).max(0.000_04)
}

/// Pulso triangular de ancho `ancho` centrado en `c` (segundos).
fn pulso(t: f32, c: f32, ancho: f32) -> f32 {
    (1.0 - (t - c).abs() / ancho).max(0.0)
}

/// Rebote del contacto al cerrarse: dos micro-cortes en los primeros milisegundos (profundidad `d`, 0..1).
fn rebote(age_secs: f32, d: f32) -> f32 {
    if age_secs > 0.005 || d <= 0.0 {
        return 1.0;
    }
    let b = pulso(age_secs, 0.0014, 0.0003) + 0.7 * pulso(age_secs, 0.0027, 0.00022);
    1.0 - d * b.clamp(0.0, 1.0)
}

/// Cuánto se aleja de la senoide pura cada rueda: más en las graves, casi nada en las agudas.
fn forma_por_rueda(w: usize) -> f32 {
    1.0 - 0.7 * ((w as f32 - 24.0) / 48.0).clamp(0.0, 1.0)
}

/// Desvío fijo de afinación de cada rueda en cents (±1): el engranaje del Hammond no daba el temperamento igual exacto; las
/// ruedas de una misma nota (a distintas octavas) comparten engranaje, por eso depende solo de la clase de nota.
/// Pares de engranajes de baquelita (conductor, conducido) de las 12 notas, de do a si. El motor síncrono gira a 20 rev/s
/// (1200 rpm a 60 Hz) y la frecuencia de cada rueda es 20 Hz × conductor/conducido × dientes: no es el temperamento igual exacto.
const ENGRANAJES: [(f64, f64); 12] = [(85.0, 104.0), (71.0, 82.0), (67.0, 73.0), (105.0, 108.0), (103.0, 100.0), (84.0, 77.0), (74.0, 64.0), (98.0, 80.0), (96.0, 74.0), (88.0, 64.0), (67.0, 46.0), (108.0, 70.0)];

/// Frecuencia real (Hz) de la rueda `w` (0-based, 0 = la rueda 1 = do de 32,692 Hz). Las ruedas 1-84 tienen 2, 4, 8… 128 dientes
/// por octava; las ruedas 85-91 tienen 192 dientes y van sobre los ejes de los engranajes de fa a si.
fn frecuencia_de_rueda(w: usize) -> f64 {
    let n = w + 1;
    if n <= 84 {
        let (c, d) = ENGRANAJES[(n - 1) % 12];
        20.0 * c / d * (2u32 << ((n - 1) / 12)) as f64
    } else {
        let (c, d) = ENGRANAJES[5 + (n - 85)];
        20.0 * c / d * 192.0
    }
}

const ATTACK_SECS: f32 = 0.0015;
const RELEASE_SECS: f32 = 0.006;

#[derive(Clone, Copy)]
pub struct Settings {
    /// Nivel de cada barra, 0.0..=1.0.
    pub drawbars: [f32; NUM_BARS],
    pub perc_on: bool,
    /// `true`: 3er armónico (2⅔'); `false`: 2º (4').
    pub perc_third: bool,
    pub perc_fast: bool,
    pub perc_soft: bool,
    /// Click de contacto, 0..1.
    pub click: f32,
    /// Fuga entre ruedas vecinas, 0..1.
    pub leakage: f32,
    /// 0 apagado, 1-3 vibrato V1-V3, 4-6 chorus C1-C3.
    pub vibrato: u8,
    /// Nivel de la sección, lineal.
    pub level: f32,
    /// Forma del generador: cuánto se alejan las ruedas de la senoide pura (2.º y 3.er armónico), 0..1.
    pub gen_shape: f32,
    /// Estado del generador (nuevo → gastado → sucio): desvío de afinación de los engranajes y wow & flutter del motor, 0..1.
    pub gen_cond: f32,
    /// Diafonía: cada tecla deja pasar un poco de las nueve ruedas aunque las barras estén en cero, 0..1.
    pub crosstalk: f32,
    /// Rebote de los contactos al apretar la tecla, 0..1.
    pub bounce: f32,
    /// Click de suelta: cuanto más alto, más seco es el corte al soltar, 0..1.
    pub rel_click: f32,
    /// Nivel de la percusión en NORMAL y en SOFT (0..1; 0,625 = el nivel de fábrica de NORMAL y 0,28 el de SOFT), como en VB3-II.
    pub perc_norm: f32,
    pub perc_soft_lvl: f32,
    /// Tiempo de decaimiento de la percusión rápida (0,05–0,8 s) y lenta (0,3–3 s), 0..1.
    pub perc_fast_t: f32,
    pub perc_slow_t: f32,
    /// ¿La percusión anula la barra de 1'? (el B-3 sí; algunos modelos permiten mantenerla).
    pub perc_drop: bool,
    /// Duración del click (0,5–6 ms) y color (0 = oscuro, 1 = brillante), 0..1.
    pub click_len: f32,
    pub click_color: f32,
    /// Pérdida de volumen de las barras cuando la percusión está encendida en NORMAL (el manual de VB3-II la expone como
    /// «loudness loss when the volume tab is set to normal»): 0..1 equivale a 0..6 dB; el valor real no está documentado.
    pub perc_loss: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gen_shape: 0.06,
            gen_cond: 0.5,
            crosstalk: 0.25,
            bounce: 0.3,
            rel_click: 0.3,
            perc_loss: 0.55,
            perc_norm: 0.625,
            perc_soft_lvl: 0.28,
            perc_fast_t: 0.54,
            perc_slow_t: 0.41,
            perc_drop: true,
            click_len: 0.236,
            click_color: 0.05,
            drawbars: [1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            perc_on: false,
            perc_third: true,
            perc_fast: true,
            perc_soft: false,
            click: 0.3,
            leakage: 0.2,
            vibrato: 0,
            level: 1.0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Key {
    env: f32,
    click: f32,
    /// Muestras desde que se apretó la tecla (para el cierre escalonado de los contactos).
    age: u32,
    held: bool,
    active: bool,
    /// Qué tan fuerte rebota el contacto de esta pulsación (0..1, al azar).
    rebote: f32,
}

pub struct Organ {
    sr: f32,
    /// Fase de cada rueda en vueltas (0..1). Giran siempre.
    phase: [f64; NUM_WHEELS],
    inc: [f64; NUM_WHEELS],
    /// Wow & flutter del motor: dos oscilaciones lentas (vueltas).
    flutter: [f64; 2],
    /// Salida de cada rueda en la muestra actual (solo las "necesarias" se calculan).
    wheel: [f32; NUM_WHEELS],
    needed: [bool; NUM_WHEELS],
    /// Rueda (0-based) de cada barra para cada nota MIDI.
    map: [[u8; NUM_BARS]; 128],
    keys: [Key; 128],
    active: [u8; 128],
    n_active: usize,
    held_count: usize,
    perc_env: f32,
    /// Carga del capacitor de la percusión (0..1): un disparo nuevo suena en proporción a ella.
    perc_cap: f32,
    /// Factor de "robbing" suavizado.
    robbing: f32,
    /// Barras suavizadas para que moverlas no haga clic.
    bars: [f32; NUM_BARS],
    rng: Rng,
    click_prev: f32,
    click_lp: f32,
    vib: super::scanner::Scanner,
}

/// Rueda (0-based) que usa la barra de desplazamiento `offset` para la nota MIDI `note`.
/// La rueda 1 es el do más grave (MIDI 24); más allá de los extremos se pliega por octavas.
fn wheel_for(note: i32, offset: i32) -> u8 {
    let mut w = note - 23 + offset;
    while w > NUM_WHEELS as i32 {
        w -= 12;
    }
    while w < 1 {
        w += 12;
    }
    (w - 1) as u8
}

impl Organ {
    pub fn new() -> Self {
        let mut map = [[0u8; NUM_BARS]; 128];
        for (note, row) in map.iter_mut().enumerate() {
            for (b, w) in row.iter_mut().enumerate() {
                *w = wheel_for(note as i32, BAR_OFFSETS[b]);
                // Foldback del 16': las ruedas 1 a 12 no se cablean a los manuales (quedan para el
                // pedalero), así que el 16' de las teclas más graves se pliega a la octava de arriba.
                if b == 0 && *w < FIRST_MANUAL_WHEEL {
                    *w += 12;
                }
            }
        }
        let mut o = Self {
            sr: 44_100.0,
            phase: [0.0; NUM_WHEELS],
            inc: [0.0; NUM_WHEELS],
            flutter: [0.0, 0.31],
            wheel: [0.0; NUM_WHEELS],
            needed: [false; NUM_WHEELS],
            map,
            keys: [Key::default(); 128],
            active: [0; 128],
            n_active: 0,
            held_count: 0,
            perc_env: 0.0,
            perc_cap: 1.0,
            robbing: 1.0,
            bars: [0.0; NUM_BARS],
            rng: Rng::new(0x1234_5678),
            click_prev: 0.0,
            click_lp: 0.0,
            vib: super::scanner::Scanner::new(),
        };
        // Cada rueda empieza en una fase distinta: no se suman en fase al conectarse.
        for (w, p) in o.phase.iter_mut().enumerate() {
            *p = (w as f64 * 0.618_033_988_75).fract();
        }
        o.set_sample_rate(44_100.0);
        o
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.vib.set_sample_rate(sr);
        for w in 0..NUM_WHEELS {
            self.inc[w] = frecuencia_de_rueda(w) / sr as f64;
        }
    }

    pub fn reset(&mut self) {
        self.keys = [Key::default(); 128];
        self.n_active = 0;
        self.held_count = 0;
        self.perc_env = 0.0;
        self.perc_cap = 1.0;
        self.robbing = 1.0;
        self.bars = [0.0; NUM_BARS];
        self.vib.reset();
    }

    /// ¿Queda alguna tecla sonando?
    pub fn activo(&self) -> bool {
        self.n_active > 0
    }

    pub fn note_on(&mut self, note: u8) {
        let k = (note & 0x7F) as usize;
        if !self.keys[k].active {
            self.keys[k].active = true;
            self.active[self.n_active] = k as u8;
            self.n_active += 1;
        }
        if !self.keys[k].held {
            // La percusión se dispara solo con la primera tecla de una frase ligada, y suena en
            // proporción a lo cargado que esté su capacitor (que se recarga con el tiempo).
            if self.held_count == 0 {
                self.perc_env = self.perc_cap;
                self.perc_cap = 0.0;
            }
            self.keys[k].held = true;
            self.keys[k].age = 0;
            self.held_count += 1;
        }
        self.keys[k].click = 1.0;
        self.keys[k].rebote = self.rng.next().abs();
    }

    pub fn note_off(&mut self, note: u8) {
        let k = (note & 0x7F) as usize;
        if self.keys[k].held {
            self.keys[k].held = false;
            self.held_count = self.held_count.saturating_sub(1);
            self.keys[k].click = 0.35;
        }
    }

    pub fn all_notes_off(&mut self) {
        for k in self.keys.iter_mut() {
            k.held = false;
        }
        self.held_count = 0;
    }

    pub fn render(&mut self, s: &Settings, left: &mut [f32], right: &mut [f32]) {
        let sr = self.sr;
        let perc_bar = if s.perc_third { PERC_BAR_THIRD } else { PERC_BAR_SECOND };

        // Con la percusión activa, la barra de 1' se anula (como en el instrumento real).
        let mut target = s.drawbars;
        if s.perc_on && s.perc_drop {
            target[BAR_1_FOOT] = 0.0;
        }
        let total_bars: f32 = target.iter().sum::<f32>().max(1.0);
        let perc_loss = if s.perc_on && !s.perc_soft { 10f32.powf(-s.perc_loss.clamp(0.0, 1.0) * 6.0 / 20.0) } else { 1.0 };
        let norm = 0.10 / total_bars * perc_loss;
        // Nivel y tiempos calibrados contra VB3-II y DB-33 (referencias/calibracion, 2026-12-25).
        let perc_norm = 0.12;
        let perc_gain = if !s.perc_on {
            0.0
        } else if s.perc_soft {
            s.perc_soft_lvl.clamp(0.0, 1.0) * 1.36
        } else {
            s.perc_norm.clamp(0.0, 1.0) * 1.2
        };
        let leak = s.leakage.clamp(0.0, 1.0) * 0.012;
        let click_gain = s.click.clamp(0.0, 1.0) * 0.17;
        let xt = s.crosstalk.clamp(0.0, 1.0);
        let xt_gain = xt * 0.025 * 0.10;
        let forma = s.gen_shape.clamp(0.0, 1.0);
        let cond = s.gen_cond.clamp(0.0, 1.0);
        let close = contact_close_secs(s.click);
        let bounce = s.bounce.clamp(0.0, 1.0);
        // Wow & flutter del motor (±0,03 % con la condición al máximo); la afinación de los engranajes es siempre la real.
        let flutter_amp = cond as f64 * 0.0003;

        // Qué ruedas hay que calcular en este tramo.
        self.needed = [false; NUM_WHEELS];
        for j in 0..self.n_active {
            let row = self.map[self.active[j] as usize];
            for b in 0..NUM_BARS {
                if target[b] > 0.0 || self.bars[b] > 0.001 || xt > 0.0 {
                    self.needed[row[b] as usize] = true;
                }
            }
            if s.perc_on {
                self.needed[row[perc_bar] as usize] = true;
            }
            if leak > 0.0 {
                let w8 = row[2] as usize;
                self.needed[w8.saturating_sub(1)] = true;
                self.needed[(w8 + 1).min(NUM_WHEELS - 1)] = true;
            }
        }

        let bar_a = onepole_coef(25.0, sr);
        let att = 1.0 / (ATTACK_SECS * sr);
        // Soltar rápido = corte seco = click de suelta (con la rueda a mitad de ciclo, un escalón).
        let rel = 1.0 / (RELEASE_SECS * (1.0 - 0.92 * s.rel_click.clamp(0.0, 1.0)) * sr);
        let click_secs = 0.0005 + 0.0055 * s.click_len.clamp(0.0, 1.0);
        let click_decay = (-1.0 / (click_secs * sr)).exp();
        let click_color = s.click_color.clamp(0.0, 1.0);
        let click_lp_a = onepole_coef(1800.0, sr);
        let perc_secs = if s.perc_fast { 0.05 + 0.75 * s.perc_fast_t.clamp(0.0, 1.0) } else { 0.3 + 2.7 * s.perc_slow_t.clamp(0.0, 1.0) };
        let perc_decay = (-6.9 / (perc_secs * sr)).exp();
        let recharge_k = 1.0 - (-1.0 / (PERC_RECHARGE_SECS * sr)).exp();
        let rob_a = onepole_coef(15.0, sr);
        let contacts_done = contacts_done_after(sr, close);

        for i in 0..left.len() {
            for b in 0..NUM_BARS {
                self.bars[b] += bar_a * (target[b] - self.bars[b]);
            }
            self.flutter[0] = (self.flutter[0] + 0.83 / sr as f64).fract();
            self.flutter[1] = (self.flutter[1] + 3.1 / sr as f64).fract();
            let flut = 1.0 + flutter_amp * ((self.flutter[0] * TAU64).sin() * 0.7 + (self.flutter[1] * TAU64).sin() * 0.3);
            for w in 0..NUM_WHEELS {
                let mut p = self.phase[w] + self.inc[w] * flut;
                if p >= 1.0 {
                    p -= 1.0;
                }
                self.phase[w] = p;
                if self.needed[w] {
                    let (sn, cs) = (p * TAU64).sin_cos();
                    let mut v = sn as f32;
                    if forma > 0.0 {
                        // 2.º y 3.er armónico: los discos reales no dan una senoide perfecta.
                        let f = forma * forma_por_rueda(w);
                        let s2 = 2.0 * sn * cs;
                        let s3 = 3.0 * sn - 4.0 * sn * sn * sn;
                        v += f as f32 * (0.08 * s2 as f32 + 0.04 * s3 as f32);
                    }
                    self.wheel[w] = v;
                }
            }
            self.perc_env *= perc_decay;
            self.perc_cap += recharge_k * (1.0 - self.perc_cap);
            let rob_target = 1.0 / (1.0 + ROBBING * self.n_active.saturating_sub(1) as f32);
            self.robbing += rob_a * (rob_target - self.robbing);

            let (mut mix, mut pmix, mut lmix, mut click_sum, mut xmix) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let mut j = 0;
            while j < self.n_active {
                let k = self.active[j] as usize;
                let key = &mut self.keys[k];
                key.env = if key.held { (key.env + att).min(1.0) } else { (key.env - rel).max(0.0) };
                key.click *= click_decay;
                let row = &self.map[k];

                // Mientras los nueve contactos cierran, cada barra se incorpora a su tiempo.
                let staggered = key.held && key.age < contacts_done;
                key.age = key.age.saturating_add(1);
                let (age, mut sk) = (key.age, 0.0);
                let rb = if key.held { rebote(age as f32 / sr, bounce * key.rebote) } else { 1.0 };
                for b in 0..NUM_BARS {
                    let gate = if staggered { contact_gate(age, b, sr, close) } else { 1.0 };
                    sk += self.bars[b] * gate * self.wheel[row[b] as usize];
                    if xt > 0.0 {
                        xmix += key.env * gate * self.wheel[row[b] as usize];
                    }
                }
                mix += key.env * sk * rb;
                if s.perc_on {
                    let gate = if staggered { contact_gate(age, perc_bar, sr, close) } else { 1.0 };
                    pmix += key.env * gate * self.wheel[row[perc_bar] as usize];
                }
                if leak > 0.0 {
                    let w8 = row[2] as usize;
                    lmix += key.env * (self.wheel[w8.saturating_sub(1)] + self.wheel[(w8 + 1).min(NUM_WHEELS - 1)]);
                }
                click_sum += key.click;

                if !key.held && key.env <= 0.0 && key.click < 1e-3 {
                    key.active = false;
                    self.n_active -= 1;
                    self.active[j] = self.active[self.n_active];
                    continue;
                }
                j += 1;
            }

            let noise = self.rng.next();
            let alto = noise - self.click_prev; // ruido pasaaltos: el click es de banda ancha
            self.click_prev = noise;
            // Color: del ruido oscuro (pasabajos, con la ganancia compensada) al brillante.
            self.click_lp += click_lp_a * (noise - self.click_lp);
            let hp = click_color * alto + (1.0 - click_color) * 2.2 * self.click_lp;

            let out = (mix * norm + xt_gain * xmix + perc_gain * self.perc_env * pmix * perc_norm + leak * lmix * perc_norm) * self.robbing
                + click_sum * click_gain * hp * 0.5;
            let out = self.vib.process(out, s.vibrato) * s.level;
            left[i] += out;
            right[i] += out;
        }
    }
}

impl Default for Organ {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SR: f32 = 48_000.0;

    fn organ_with(s: Settings, notes: &[u8], secs: f32) -> Vec<f32> {
        let mut o = Organ::new();
        o.set_sample_rate(SR);
        for n in notes {
            o.note_on(*n);
        }
        let total = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; total], vec![0.0; total]);
        o.render(&s, &mut l, &mut r);
        l
    }

    fn bars_only(idx: usize) -> Settings {
        // Base limpia para los tests: sin las imperfecciones nuevas (forma, condición, crosstalk, rebote) ni suelta seca.
        let mut s = Settings { click: 0.0, leakage: 0.0, gen_shape: 0.0, gen_cond: 0.0, crosstalk: 0.0, bounce: 0.0, rel_click: 0.0, ..Default::default() };
        s.drawbars = [0.0; NUM_BARS];
        s.drawbars[idx] = 1.0;
        s
    }

    /// Graba la percusión del motor para compararla con las referencias: `cargo test percusion_a_wav -- --ignored`.
    #[test]
    #[ignore]
    fn percusion_a_wav() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../referencias/calibracion/percusion");
        for (vol, dec) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let s = Settings { perc_on: true, perc_soft: vol == 1, perc_fast: dec == 1, ..Default::default() };
            let x = organ_with(s, &[69], 7.0);
            let d: Vec<u8> = x.iter().flat_map(|v| [v.to_le_bytes(), v.to_le_bytes()].concat()).collect();
            let mut w = vec![0u8; 44];
            w.extend(d);
            std::fs::write(format!("{dir}/nordicoe_vol{vol}_dec{dec}.wav"), w).unwrap();
        }
    }

    /// Vibrato y click del motor para comparar con las referencias: `cargo test resto_a_wav -- --ignored`.
    #[test]
    #[ignore]
    fn resto_a_wav() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../referencias/calibracion/resto");
        let wav = |nombre: String, x: Vec<f32>| {
            let mut w = vec![0u8; 44];
            w.extend(x.iter().flat_map(|v| [v.to_le_bytes(), v.to_le_bytes()].concat()));
            std::fs::write(format!("{dir}/{nombre}.wav"), w).unwrap();
        };
        let mut una = Settings { drawbars: [0.0; NUM_BARS], ..Default::default() };
        una.drawbars[2] = 1.0;
        for (k, modo) in ["V1", "V2", "V3", "C1", "C2", "C3"].iter().enumerate() {
            let s = Settings { vibrato: k as u8 + 1, click: 0.0, leakage: 0.0, gen_cond: 0.0, crosstalk: 0.0, ..una };
            wav(format!("nordicoe_vib_{modo}"), organ_with(s, &[81], 4.0));
        }
        for n in [57u8, 64, 69, 76, 81] {
            wav(format!("nordicoe_click_{n}"), organ_with(una, &[n], 1.0));
        }
    }

    #[test]
    fn wheel_map_matches_the_instrument() {
        // La tecla más grave (do 2, MIDI 36): 8' = rueda 13. Su 16' caería en la rueda 1, pero las
        // ruedas 1-12 no se cablean a los manuales: el foldback lo pliega a la 13.
        assert_eq!(wheel_for(36, 0), 12);
        assert_eq!(wheel_for(36, -12), 0);
        let o = Organ::new();
        assert_eq!(o.map[36][0], 12, "foldback del 16' en la tecla más grave");
        assert_eq!(o.map[47][0], 23, "la última tecla plegada: rueda 24");
        assert_eq!(o.map[48][0], 12, "desde do 3 el 16' ya cae en la rueda 13, sin plegar");
        // En todo el teclado de manual (do 2 a do 7) ninguna barra usa las ruedas 1-12.
        for note in 36..=96 {
            for b in 0..NUM_BARS {
                assert!(o.map[note][b] >= FIRST_MANUAL_WHEEL, "nota {note}, barra {b}: rueda {}", o.map[note][b] + 1);
            }
        }
        // Las barras agudas de las teclas altas se pliegan una o más octavas, sin salirse.
        for note in 0..128 {
            for off in BAR_OFFSETS {
                assert!((wheel_for(note, off) as usize) < NUM_WHEELS);
            }
        }
    }

    #[test]
    fn la_forma_del_generador_agrega_armonicos_y_el_crosstalk_deja_pasar_barras_en_cero() {
        let base = Settings { click: 0.0, leakage: 0.0, crosstalk: 0.0, gen_shape: 0.0, gen_cond: 0.0, bounce: 0.0, ..bars_only(2) };
        let f = 220.0; // la 3 con la barra de 8'
        let puro = organ_with(base, &[57], 1.0);
        let forma = organ_with(Settings { gen_shape: 1.0, ..base }, &[57], 1.0);
        let seg = |x: &[f32]| x[(0.3 * SR) as usize..(0.9 * SR) as usize].to_vec();
        assert!(tone_level(&seg(&forma), 2.0 * f, SR) > 5.0 * tone_level(&seg(&puro), 2.0 * f, SR).max(1e-6), "el 2.º armónico debe aparecer");
        assert!(tone_level(&seg(&forma), 3.0 * f, SR) > 5.0 * tone_level(&seg(&puro), 3.0 * f, SR).max(1e-6), "el 3.er armónico debe aparecer");
        // Crosstalk: con solo la barra de 8' la rueda del 2' (una octava y quinta... 24 semitonos arriba) no debería sonar; con crosstalk sí.
        let sin_xt = organ_with(base, &[57], 1.0);
        let con_xt = organ_with(Settings { crosstalk: 1.0, ..base }, &[57], 1.0);
        let f2 = 880.0; // 2' = dos octavas arriba
        assert!(tone_level(&seg(&con_xt), f2, SR) > 20.0 * tone_level(&seg(&sin_xt), f2, SR).max(1e-6), "el crosstalk deja pasar las barras en cero");
    }

    #[test]
    fn las_91_ruedas_siguen_la_tabla_de_engranajes_del_hammond() {
        // Valores de la tabla: rueda 1 = 32,692 Hz, A4 (rueda 46) = 440 Hz exactos, rueda 73 = 2092,308 Hz, y las 7 ruedas de 192 dientes.
        assert!((frecuencia_de_rueda(0) - 32.6923).abs() < 1e-3);
        assert!((frecuencia_de_rueda(45) - 440.0).abs() < 1e-9);
        assert!((frecuencia_de_rueda(72) - 2092.3077).abs() < 1e-3);
        let altas = [4189.0909, 4440.0, 4704.0, 4981.6216, 5280.0, 5593.0435, 5924.5714];
        for (i, f) in altas.iter().enumerate() {
            assert!((frecuencia_de_rueda(84 + i) - f).abs() < 1e-2, "rueda {}: {}", 85 + i, frecuencia_de_rueda(84 + i));
        }
        // Ninguna se aparta más de 2 cents del temperamento igual (A4 = 440 Hz).
        for w in 0..NUM_WHEELS {
            let et = 440.0 * 2f64.powf((w as f64 + 24.0 - 69.0) / 12.0);
            let cents = 1200.0 * (frecuencia_de_rueda(w) / et).log2();
            assert!(cents.abs() < 2.0, "rueda {}: {cents} cents", w + 1);
        }
    }

    #[test]
    fn la_condicion_del_generador_mueve_el_motor() {
        let base = Settings { click: 0.0, leakage: 0.0, crosstalk: 0.0, gen_shape: 0.0, bounce: 0.0, ..bars_only(2) };
        let nuevo = organ_with(Settings { gen_cond: 0.0, ..base }, &[57], 2.0);
        let usado = organ_with(Settings { gen_cond: 1.0, ..base }, &[57], 2.0);
        assert!(all_finite(&nuevo) && all_finite(&usado));
        let x = |v: &[f32]| v[(0.5 * SR) as usize..(1.9 * SR) as usize].to_vec();
        assert!(tone_level(&x(&nuevo), 220.0, SR) > 0.01);
        let dif: f32 = x(&nuevo).iter().zip(x(&usado).iter()).map(|(a, b)| (a - b).abs()).sum();
        assert!(dif > 1.0, "con la condición al máximo el generador no suena igual ({dif})");
    }

    #[test]
    fn los_contactos_rebotan_y_la_suelta_seca_hace_click() {
        // Rebote: durante los primeros milisegundos el nivel se hunde; después queda en 1.
        assert!(rebote(0.0014, 1.0) < 0.2);
        assert!(rebote(0.0027, 1.0) < 0.5);
        assert_eq!(rebote(0.006, 1.0), 1.0);
        assert_eq!(rebote(0.0014, 0.0), 1.0);
        // Un click más alto cierra el contacto más rápido.
        assert!(contact_close_secs(1.0) < contact_close_secs(0.0) * 0.2);
        // Suelta seca: la energía en los 3 ms posteriores a soltar es mayor que con suelta suave (escalón vs. fundido).
        let tras_soltar = |rel_click: f32| {
            let mut o = Organ::new();
            o.set_sample_rate(SR);
            let s = Settings { click: 0.0, leakage: 0.0, crosstalk: 0.0, bounce: 0.0, gen_shape: 0.0, gen_cond: 0.0, rel_click, ..bars_only(2) };
            o.note_on(60);
            let (mut l, mut r) = (vec![0.0; (0.3 * SR) as usize], vec![0.0; (0.3 * SR) as usize]);
            o.render(&s, &mut l, &mut r);
            o.note_off(60);
            let n = (0.003 * SR) as usize;
            let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
            o.render(&s, &mut a, &mut b);
            a.iter().map(|v| v.abs()).sum::<f32>()
        };
        assert!(tras_soltar(0.0) > 0.0 && tras_soltar(1.0) < tras_soltar(0.0) * 0.8, "con suelta seca se apaga antes: menos señal tras soltar");
    }

    #[test]
    fn nine_contacts_close_one_after_another() {
        let sr = SR;
        let at = |ms: f32, bar: usize| contact_gate((ms * 0.001 * sr) as u32, bar, sr, CONTACT_CLOSE_SECS);
        // A los 0,2 ms el primer contacto ya cerró más que el último.
        assert!(at(0.2, 0) > at(0.2, 8) + 0.3);
        assert_eq!(at(0.0, 5), 0.0, "ningún contacto está cerrado en el instante de apretar");
        // A los 2 ms todos cerraron.
        assert!((0..NUM_BARS).all(|b| at(2.0, b) == 1.0));
        assert!(contacts_done_after(sr, CONTACT_CLOSE_SECS) as f32 / sr < 0.002);
    }

    #[test]
    fn percussion_capacitor_recharges_slowly() {
        // Notas seguidas y secas: el segundo disparo suena mucho más flojo; tras una pausa larga,
        // vuelve a pleno.
        let mut o = Organ::new();
        o.set_sample_rate(SR);
        let s = Settings::default();
        let step = |o: &mut Organ, secs: f32| {
            let n = (secs * SR) as usize;
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            o.render(&s, &mut l, &mut r);
        };
        o.note_on(60);
        let first = o.perc_env;
        o.note_off(60);
        step(&mut o, 0.15);
        o.note_on(60);
        let quick = o.perc_env;
        o.note_off(60);
        step(&mut o, 8.0);
        o.note_on(60);
        let rested = o.perc_env;
        assert_eq!(first, 1.0);
        assert!(quick < 0.35, "el capacitor aún está descargado ({quick})");
        assert!(rested > 0.99, "tras la pausa vuelve a pleno ({rested})");
    }

    #[test]
    fn loudness_robbing_makes_chords_less_than_the_sum_of_their_notes() {
        let s = bars_only(2);
        let one = rms(&organ_with(s, &[60], 1.0)[(0.3 * SR) as usize..]);
        let six = rms(&organ_with(s, &[60, 63, 66, 69, 72, 75], 1.0)[(0.3 * SR) as usize..]);
        // Seis tonos sin relación entre sí suman en potencia: √6 veces; el robbing lo baja.
        let ratio = six / (one * 6f32.sqrt());
        assert!(ratio < 0.9 && ratio > 0.6, "robbing fuera de rango ({ratio})");
    }

    #[test]
    fn each_drawbar_sounds_at_its_own_footage() {
        // Nota la3 (220 Hz). 8' → 220; 4' → 440; 2⅔' → 659.3 (quinta sobre el 4'); 16' → 110.
        let cases = [(2usize, 220.0f32), (3, 440.0), (4, 659.255), (0, 110.0), (5, 880.0)];
        for (bar, freq) in cases {
            let x = organ_with(bars_only(bar), &[57], 1.0);
            let x = &x[(0.2 * SR) as usize..];
            let at = tone_level(x, freq, SR);
            let off = tone_level(x, freq * 1.5, SR);
            assert!(at > 0.05, "barra {bar}: sin energía en {freq} Hz ({at})");
            assert!(at > off * 20.0, "barra {bar}: frecuencia equivocada");
        }
    }

    #[test]
    fn highest_and_lowest_keys_still_sound_with_all_bars() {
        for note in [0u8, 12, 36, 96, 108, 127] {
            let mut s = Settings::default();
            s.drawbars = [1.0; NUM_BARS];
            let x = organ_with(s, &[note], 0.3);
            assert!(all_finite(&x));
            assert!(rms(&x) > 0.001, "nota {note} muda");
        }
    }

    #[test]
    fn percussion_triggers_only_on_the_first_legato_key() {
        let mut o = Organ::new();
        o.set_sample_rate(SR);
        o.note_on(60);
        assert_eq!(o.perc_env, 1.0);
        o.perc_env = 0.3;
        o.note_on(64); // ligado: no vuelve a disparar
        assert_eq!(o.perc_env, 0.3);
        o.note_off(60);
        o.note_off(64);
        o.perc_cap = 1.0; // el capacitor ya se recargó
        o.note_on(67); // frase nueva: dispara
        assert_eq!(o.perc_env, 1.0);
    }

    #[test]
    fn percussion_adds_attack_that_decays_and_cancels_the_one_foot_bar() {
        let mut off = Settings { click: 0.0, leakage: 0.0, perc_loss: 0.0, ..Default::default() };
        off.drawbars = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let mut on = off;
        on.perc_on = true;
        let a = organ_with(off, &[60], 1.5);
        let b = organ_with(on, &[60], 1.5);
        let head = (0.05 * SR) as usize;
        let tail = (1.2 * SR) as usize;
        assert!(rms(&b[..head]) > rms(&a[..head]) * 1.2, "la percusión debe notarse al atacar");
        let ra = rms(&a[tail..]);
        let rb = rms(&b[tail..]);
        assert!((rb / ra - 1.0).abs() < 0.1, "al decaer vuelve al sonido base");
        // Con percusión, la barra de 1' no suena.
        let mut one = bars_only(BAR_1_FOOT);
        one.perc_on = true;
        let x = organ_with(one, &[48], 0.6);
        assert!(rms(&x[(0.4 * SR) as usize..]) < 1e-4);
    }

    #[test]
    fn la_percusion_en_normal_le_quita_volumen_a_las_barras_y_en_soft_no() {
        let mut base = bars_only(2);
        base.perc_on = true;
        base.perc_loss = 1.0; // 6 dB
        let tail = |s: Settings| rms(&organ_with(s, &[60], 2.5)[(2.0 * SR) as usize..]);
        let sin_perc = tail(Settings { perc_on: false, ..base });
        let normal = tail(Settings { perc_soft: false, ..base });
        let soft = tail(Settings { perc_soft: true, ..base });
        assert!((normal / sin_perc - 0.5).abs() < 0.06, "NORMAL: -6 dB sobre las barras ({})", normal / sin_perc);
        assert!((soft / sin_perc - 1.0).abs() < 0.06, "SOFT: las barras no pierden volumen ({})", soft / sin_perc);
    }

    #[test]
    fn la_percusion_se_ajusta_nivel_tiempos_y_la_barra_de_1_pie() {
        // Sin barras: solo suena la percusión (así los niveles y los tiempos se miden limpios).
        let base = Settings { perc_on: true, perc_soft: false, perc_third: true, perc_loss: 0.0, drawbars: [0.0; NUM_BARS], ..bars_only(2) };
        let cabeza = |s: Settings| rms(&organ_with(s, &[60], 1.0)[(0.0 * SR) as usize..(0.06 * SR) as usize]);
        // Nivel NORMAL: más alto = más golpe.
        assert!(cabeza(Settings { perc_norm: 1.0, ..base }) > 1.3 * cabeza(Settings { perc_norm: 0.3, ..base }));
        // Nivel SOFT independiente.
        assert!(cabeza(Settings { perc_soft: true, perc_soft_lvl: 0.9, ..base }) > 1.3 * cabeza(Settings { perc_soft: true, perc_soft_lvl: 0.1, ..base }));
        // Tiempo de decaimiento de la rápida: con 0,05 s el golpe se apaga mucho antes que con 0,8 s.
        let cola = |s: Settings| rms(&organ_with(s, &[60], 1.0)[(0.25 * SR) as usize..(0.5 * SR) as usize]);
        assert!(cola(Settings { perc_fast: true, perc_fast_t: 1.0, ..base }) > 3.0 * cola(Settings { perc_fast: true, perc_fast_t: 0.0, ..base }));
        // La barra de 1': con DROP el 1' no suena; sin DROP, sí.
        let uno = Settings { perc_on: true, perc_loss: 0.0, perc_norm: 0.0, perc_soft_lvl: 0.0, ..bars_only(BAR_1_FOOT) };
        let con = rms(&organ_with(Settings { perc_drop: true, ..uno }, &[48], 1.0)[(0.5 * SR) as usize..]);
        let sin = rms(&organ_with(Settings { perc_drop: false, ..uno }, &[48], 1.0)[(0.5 * SR) as usize..]);
        assert!(con < 1e-4 && sin > 0.005, "1' con DROP {con}, sin DROP {sin}");
    }

    #[test]
    fn el_click_cambia_de_duracion_y_de_color() {
        // Sin barras: se mide el click solo.
        let base = Settings { click: 1.0, bounce: 0.0, click_color: 0.8, drawbars: [0.0; NUM_BARS], ..bars_only(2) };
        let click = |s: Settings| organ_with(s, &[60], 0.05);
        let energia = |x: &[f32], a: f32, b: f32| x[(a * SR) as usize..(b * SR) as usize].iter().map(|v| v * v).sum::<f32>();
        // Más largo = más energía de click entre 3 y 8 ms.
        let corto = click(Settings { click_len: 0.0, ..base });
        let largo = click(Settings { click_len: 1.0, ..base });
        assert!(energia(&largo, 0.003, 0.008) > 1.5 * energia(&corto, 0.003, 0.008));
        // Color brillante: más energía en el diferencial (agudos) que el oscuro; se mide con la derivada.
        let deriv = |x: &[f32]| x[(0.0005 * SR) as usize..(0.01 * SR) as usize].windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>();
        let claro = click(Settings { click_color: 1.0, ..base });
        let oscuro = click(Settings { click_color: 0.0, ..base });
        assert!(deriv(&claro) > 2.0 * deriv(&oscuro), "claro {} oscuro {}", deriv(&claro), deriv(&oscuro));
    }

    #[test]
    fn click_is_broadband_and_tied_to_the_keypress() {
        let mut quiet = bars_only(2);
        quiet.click = 0.0;
        let mut loud = quiet;
        loud.click = 1.0;
        let a = organ_with(quiet, &[60], 0.1);
        let b = organ_with(loud, &[60], 0.1);
        let early = (0.004 * SR) as usize;
        assert!(rms(&b[..early]) > rms(&a[..early]) * 1.3);
        let late = (0.05 * SR) as usize;
        assert!((rms(&b[late..]) / rms(&a[late..]) - 1.0).abs() < 0.05, "el click no debe quedar sonando");
    }

    #[test]
    fn leakage_adds_neighbour_wheels_but_stays_small() {
        let mut clean = bars_only(2);
        clean.leakage = 0.0;
        let mut leaky = clean;
        leaky.leakage = 1.0;
        let a = organ_with(clean, &[57], 1.0);
        let b = organ_with(leaky, &[57], 1.0);
        let a = &a[(0.2 * SR) as usize..];
        let b = &b[(0.2 * SR) as usize..];
        let sem = 220.0 * 2f32.powf(1.0 / 12.0);
        assert!(tone_level(b, sem, SR) > tone_level(a, sem, SR) * 5.0 + 1e-5);
        assert!(tone_level(b, sem, SR) < tone_level(b, 220.0, SR) * 0.2, "la fuga debe ser pequeña");
    }

    #[test]
    fn vibrato_modulates_pitch_and_chorus_keeps_dry_signal() {
        let mut plain = bars_only(2);
        plain.vibrato = 0;
        let mut vib = plain;
        vib.vibrato = 3;
        let a = organ_with(plain, &[69], 1.0);
        let b = organ_with(vib, &[69], 1.0);
        let a = &a[(0.2 * SR) as usize..];
        let b = &b[(0.2 * SR) as usize..];
        // El vibrato reparte energía en bandas laterales: la línea central baja un poco.
        assert!(tone_level(b, 440.0, SR) < tone_level(a, 440.0, SR) * 0.99);
        let side = tone_level(b, 440.0 + 6.8, SR) + tone_level(b, 440.0 - 6.8, SR);
        assert!(side > tone_level(a, 440.0 + 6.8, SR) * 3.0);
        let mut ch = plain;
        ch.vibrato = 6;
        let c = organ_with(ch, &[69], 1.0);
        assert!(rms(&c[(0.2 * SR) as usize..]) > 0.3 * rms(a), "el chorus conserva la señal seca");
    }

    #[test]
    fn keys_release_to_silence_and_free_their_slot() {
        let mut o = Organ::new();
        o.set_sample_rate(SR);
        let s = Settings::default();
        let (mut l, mut r) = (vec![0.0; 4800], vec![0.0; 4800]);
        for n in 40..52 {
            o.note_on(n);
        }
        o.render(&s, &mut l, &mut r);
        o.all_notes_off();
        for _ in 0..3 {
            l.fill(0.0);
            r.fill(0.0);
            o.render(&s, &mut l, &mut r);
        }
        assert_eq!(o.n_active, 0);
        assert!(peak(&l) < 1e-6);
    }
}
