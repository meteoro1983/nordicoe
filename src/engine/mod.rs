//! Motor de audio de NORDICOe. No sabe nada de CLAP/VST3: recibe notas y rellena buffers.
//!
//! Cuatro familias de instrumento (una activa a la vez) y una cadena de efectos común:
//!
//! * `organ`   — órgano tonewheel: generador de 91 ruedas, barras, foldback, click, percusión,
//!               leakage y vibrato/chorus tipo scanner.
//! * `epiano`  — piano eléctrico: tine por FM (tipo Rhodes) y lengüeta (tipo Wurlitzer).
//! * `piano`   — piano acústico por síntesis modal: parciales inarmónicos, cuerdas dobles, martillo.
//! * `strings` — ensemble de cuerdas por síntesis (sierras + coro de ensemble), sin muestras.
//! * `fx`      — ampli (saturación sin aliasing), Leslie, reverb.
//! * `sf2` / `sampler` / `biblioteca` — complemento: reproduce SoundFonts de terceros (solo
//!               órgano, piano y cuerdas) para lo que la síntesis propia todavía no cubre.
//!
//! Todo el código es propio. Sin asignaciones de memoria en `render` ni en los eventos de nota.

pub mod biblioteca;
pub mod convolver;
pub mod drive;
pub mod epiano;
pub mod fx;
pub mod modfx;
pub mod moldeador;
pub mod npno;
pub mod nsmp;
pub mod organ;
pub mod piano;
pub mod sampler;
pub mod scanner;
pub mod sf2;
pub mod strings;
pub mod synth;

use std::f32::consts::TAU;
use std::sync::Arc;

pub fn midi_note_to_freq(note: u8) -> f32 {
    440.0 * 2f32.powf((note as f32 - 69.0) / 12.0)
}

/// Curva de toque (KBD TOUCH): `touch` 0,5 deja la velocidad como llega; más alto, con menos fuerza
/// se llega a las velocidades altas; más bajo, hace falta tocar más fuerte.
pub fn touch_curve(vel: f32, touch: f32) -> f32 {
    vel.clamp(0.0, 1.0).powf(2f32.powf((0.5 - touch.clamp(0.0, 1.0)) * 2.0))
}

/// Sensibilidad de las teclas (perilla VELOCITY): 0,5 deja la velocidad como llega; por debajo se achata hacia una
/// velocidad fija (0 = siempre la misma); por encima hace falta más fuerza para llegar a lo fuerte (más rango dinámico).
pub fn velocity_curve(vel: f32, sens: f32) -> f32 {
    let v = vel.clamp(0.0, 1.0);
    let s = sens.clamp(0.0, 1.0);
    if s < 0.5 {
        let k = (0.5 - s) * 2.0;
        v + (0.8 - v) * k
    } else {
        v.powf(1.0 + (s - 0.5) * 2.0)
    }
}

/// Ruido blanco barato y determinista (xorshift32), en -1..1.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Coeficiente de un filtro de un polo con frecuencia de corte `freq`.
/// Valor de `strings.kind` que toca el sintetizador en lugar de la maquina de cuerdas.
pub const TIPO_SYNTH: u8 = 1;

pub fn onepole_coef(freq: f32, sr: f32) -> f32 {
    1.0 - (-TAU * freq / sr).exp()
}

/// Panorama de potencia constante: `pan` en -1 (izquierda)..1 (derecha) → (gain_l, gain_r).
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (a.cos(), a.sin())
}

/// Selector de la sección de piano, como en el Nord.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PianoSel {
    EPiano,
    Clav,
    Upright,
    Grand,
}

/// Los tres motores de sonido del Nord Electro 5 (manual, cap. 3): cada Parte elige uno.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MotorSel {
    Organ,
    Piano,
    /// Sample Synth: cuerdas, orquestales y voces (sintetizados o de una biblioteca SF2).
    Sample,
}

impl MotorSel {
    fn idx(self) -> usize {
        match self {
            MotorSel::Organ => 0,
            MotorSel::Piano => 1,
            MotorSel::Sample => 2,
        }
    }
}

/// Zona del teclado a la que responde un motor: LOWER (por defecto) o UPPER. Con KB SPLIT apagado
/// las dos zonas reciben todo el teclado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zona {
    Lo,
    Up,
}

/// Canal de un motor (órgano, piano o sample): encendido, zona, octava y pedal de sustain. Los canales
/// encendidos suenan a la vez y se mezclan por el nivel propio de cada motor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Parte {
    pub on: bool,
    pub zona: Zona,
    /// OCTAVE SHIFT, −2..2.
    pub octava: i8,
    /// SUSTPED: el pedal de sustain actúa sobre este canal.
    pub sust: bool,
}

impl Parte {
    pub fn new(on: bool) -> Self {
        Self { on, zona: Zona::Lo, octava: 0, sust: true }
    }
}

/// Los seis puntos de KB SPLIT del Nord: C3, F3, C4, F4, C5 y F5.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Split {
    C3,
    F3,
    C4,
    F4,
    C5,
    F5,
}

impl Split {
    /// Primera nota de la Parte UPPER (numeración MIDI con do central = C4 = 60).
    pub fn nota(self) -> u8 {
        match self {
            Split::C3 => 48,
            Split::F3 => 53,
            Split::C4 => 60,
            Split::F4 => 65,
            Split::C5 => 72,
            Split::F5 => 77,
        }
    }
}

/// Todos los ajustes que el adaptador le pasa al motor en cada tramo de audio.
///
/// Tres canales (órgano, piano, sample), cada uno con ON y zona LO/UP; se mezclan por el nivel de cada
/// motor y `kb_split` reparte el teclado (zona LO a la izquierda, UP a la derecha).
#[derive(Clone, Copy)]
pub struct Settings {
    /// Canal de cada motor, en el orden [órgano, piano, sample] (`MotorSel::idx`).
    pub motores: [Parte; 3],
    /// KB SPLIT: `None` = apagado (las dos Partes reciben todo el teclado).
    pub kb_split: Option<Split>,
    /// Registración propia para debajo del split (LOWER del órgano B3). Con `None` (o sin split) hay una sola.
    pub organ_lower: Option<[f32; organ::NUM_BARS]>,
    pub piano_sel: PianoSel,
    /// Fuente de cada motor: `false` = la síntesis propia, `true` = la biblioteca SF2 cargada en ese
    /// motor (si no hay ninguna cargada, sigue sonando la síntesis).
    pub organ_sf2: bool,
    pub piano_sf2: bool,
    pub sample_sf2: bool,
    /// Panel del Sample Synth (DYNAMICS, FILTER VEL, ATTACK, DECAY/RELEASE) para el motor Sample.
    pub sf2: sampler::Controles,
    /// Mixer de capas dentro de Piano (`[0]`), Sample Synth (`[1]`) y Organ (`[2]`): niveles de la capa A (la fuente de siempre,
    /// síntesis o biblioteca), B y C (bibliotecas extra), 0..1. Con una sola capa cargada no cambia nada.
    pub capas: [[f32; 3]; 3],
    pub organ: organ::Settings,
    pub epiano: epiano::Settings,
    pub piano: piano::Settings,
    pub strings: strings::Settings,
    pub synth: synth::Settings,
    /// Moldeador (filtro, saturación, trémolo, coro, EQ) que se le pone a las bibliotecas de muestras del Piano y del Sample.
    pub mold_piano: moldeador::Settings,
    pub mold_sample: moldeador::Settings,
    pub fx: fx::Settings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            motores: [Parte::new(true), Parte::new(false), Parte::new(false)],
            kb_split: None,
            organ_lower: None,
            piano_sel: PianoSel::Grand,
            organ_sf2: false,
            piano_sf2: false,
            sample_sf2: false,
            sf2: sampler::Controles::neutro(),
            capas: [[1.0; 3]; 3],
            organ: Default::default(),
            epiano: Default::default(),
            piano: Default::default(),
            strings: Default::default(),
            synth: Default::default(),
            mold_piano: Default::default(),
            mold_sample: Default::default(),
            fx: Default::default(),
        }
    }
}

impl Settings {
    /// Atajo (tests y herramientas): enciende los motores indicados (todos en la zona LO).
    #[allow(dead_code)]
    pub fn parts(organ: bool, piano: bool, strings: bool) -> Self {
        Self { motores: [Parte::new(organ), Parte::new(piano), Parte::new(strings)], ..Default::default() }
    }
}

/// Bloque máximo que se procesa de una vez (el órgano usa un bus propio de este tamaño).
const MAX_BLOCK: usize = 4096;

/// Qué había encendido la última vez (para cortar lo que deja de sonar).
#[derive(Clone, Copy, PartialEq)]
struct Active {
    on: [bool; 3],
    sel: PianoSel,
}

impl Active {
    /// Motores encendidos: [órgano, piano, sample].
    fn en_uso(&self) -> [bool; 3] {
        self.on
    }
}

/// Lo que se disparó con cada nota de entrada y cada motor: (motor, nota ya con la octava aplicada).
type Disparo = Option<(MotorSel, u8)>;

pub struct Engine {
    organ: organ::Organ,
    /// Segundo juego de ruedas para LOWER: suena con su propia registración.
    organ_lo: organ::Organ,
    epiano: epiano::EPiano,
    piano: piano::Piano,
    strings: strings::Strings,
    synth: synth::Synth,
    fx: fx::Fx,
    /// Velocidad del Leslie cuando está girando: `true` rápido, `false` lento. La cambia la rueda
    /// de modulación (arriba = rápido) o los botones LENTO/RÁPIDO; gana la última acción.
    leslie_fast: bool,
    /// Último modo de Leslie visto, para notar cuándo se tocan los botones.
    prev_rotary: u8,
    /// Curva de toque (KBD TOUCH) de los pianos, 0..1.
    touch: f32,
    /// Qué Partes y motores estaban encendidos la última vez: a ellos llegan las notas nuevas.
    cur: Active,
    settings: Settings,
    /// Notas que cada Parte disparó, para soltar exactamente esas aunque cambie la octava o el split.
    disparadas: [[Disparo; 3]; 128],
    /// Estado del pedal de sustain y a qué motores les llega (SUSTPED de cada Parte).
    pedal: bool,
    pedal_aplicado: [bool; 3],
    /// Bus del órgano: pasa por su propio ampli y Leslie antes de mezclarse con el resto.
    bus_l: Vec<f32>,
    bus_r: Vec<f32>,
    /// Bus de los demás motores.
    pbl: Vec<f32>,
    pbr: Vec<f32>,
    /// Bus del sample synth y envío del delay.
    sbl: Vec<f32>,
    sbr: Vec<f32>,
    envl: Vec<f32>,
    envr: Vec<f32>,
    /// Valor del pedal de control (CC 11).
    ctrl_pedal: f32,
    /// Un reproductor de SF2 por motor [órgano, piano, sample].
    samplers: [sampler::Sampler; 3],
    /// Capas B y C de Piano (`[0]`) y de Sample Synth (`[1]`): reproductores de SF2 extra que suenan junto a la capa A.
    extras: [[sampler::Sampler; 2]; 3],
    /// Moldeadores de las bibliotecas del Piano y del Sample.
    moldeadores: [moldeador::Moldeador; 2],
    /// Qué motores suenan hoy con su biblioteca (la fuente pedida y una biblioteca cargada).
    usa_sf2: [bool; 3],
}

impl Engine {
    pub fn new() -> Self {
        let mut e = Self {
            organ: organ::Organ::new(),
            organ_lo: organ::Organ::new(),
            epiano: epiano::EPiano::new(),
            piano: piano::Piano::new(),
            strings: strings::Strings::new(),
            synth: synth::Synth::new(),
            fx: fx::Fx::new(),
            leslie_fast: false,
            prev_rotary: 0,
            touch: 0.5,
            cur: Active { on: [true, false, false], sel: PianoSel::Grand },
            settings: Settings::default(),
            disparadas: [[None; 3]; 128],
            pedal: false,
            pedal_aplicado: [false; 3],
            bus_l: vec![0.0; MAX_BLOCK],
            bus_r: vec![0.0; MAX_BLOCK],
            pbl: vec![0.0; MAX_BLOCK],
            pbr: vec![0.0; MAX_BLOCK],
            sbl: vec![0.0; MAX_BLOCK],
            sbr: vec![0.0; MAX_BLOCK],
            envl: vec![0.0; MAX_BLOCK],
            envr: vec![0.0; MAX_BLOCK],
            ctrl_pedal: 0.5,
            samplers: [sampler::Sampler::new(), sampler::Sampler::new(), sampler::Sampler::new()],
            extras: [[sampler::Sampler::new(), sampler::Sampler::new()], [sampler::Sampler::new(), sampler::Sampler::new()], [sampler::Sampler::new(), sampler::Sampler::new()]],
            moldeadores: [moldeador::Moldeador::new(), moldeador::Moldeador::new()],
            usa_sf2: [false; 3],
        };
        e.set_sample_rate(44_100.0);
        e
    }

    /// Carga (o quita, con `None`) la biblioteca SF2 de un motor y elige su sonido. El banco ya viene
    /// cargado: esto no lee archivos ni reserva memoria. Devuelve el banco anterior, que hay que soltar
    /// fuera del hilo de audio.
    #[must_use]
    pub fn set_banco(&mut self, motor: MotorSel, banco: Option<Arc<sf2::Banco>>, preset: usize) -> Option<Arc<sf2::Banco>> {
        self.disparadas_de_motor_a_cero(motor);
        self.samplers[motor.idx()].set_banco(banco, preset)
    }

    /// Cambia de sonido dentro de la biblioteca ya cargada de un motor.
    pub fn set_preset_sf2(&mut self, motor: MotorSel, preset: usize) {
        self.disparadas_de_motor_a_cero(motor);
        self.samplers[motor.idx()].set_preset(preset);
    }

    /// Índice del mixer de capas de un motor.
    fn mezcla_idx(m: MotorSel) -> Option<usize> {
        match m {
            MotorSel::Piano => Some(0),
            MotorSel::Sample => Some(1),
            MotorSel::Organ => Some(2),
        }
    }

    /// Carga (o quita) la biblioteca de la capa extra `capa` (1 = B, 2 = C) de Piano o Sample. Igual que `set_banco`:
    /// devuelve el banco anterior para soltarlo fuera del audio.
    #[must_use]
    pub fn set_banco_capa(&mut self, motor: MotorSel, capa: usize, banco: Option<Arc<sf2::Banco>>, preset: usize) -> Option<Arc<sf2::Banco>> {
        let (Some(mi), true) = (Self::mezcla_idx(motor), (1..=2).contains(&capa)) else { return banco };
        self.disparadas_de_motor_a_cero(motor);
        self.extras[mi][capa - 1].set_banco(banco, preset)
    }

    /// Cambia de sonido dentro de la biblioteca ya cargada en una capa extra.
    pub fn set_preset_capa(&mut self, motor: MotorSel, capa: usize, preset: usize) {
        if let (Some(mi), true) = (Self::mezcla_idx(motor), (1..=2).contains(&capa)) {
            self.extras[mi][capa - 1].set_preset(preset);
        }
    }

    pub fn tiene_capa(&self, motor: MotorSel, capa: usize) -> bool {
        match (Self::mezcla_idx(motor), capa) {
            (Some(mi), 1 | 2) => self.extras[mi][capa - 1].tiene_banco(),
            _ => false,
        }
    }

    pub fn tiene_biblioteca(&self, motor: MotorSel) -> bool {
        self.samplers[motor.idx()].tiene_banco()
    }

    fn disparadas_de_motor_a_cero(&mut self, m: MotorSel) {
        for por_nota in self.disparadas.iter_mut() {
            for d in por_nota.iter_mut() {
                if matches!(d, Some((mm, _)) if *mm == m) {
                    *d = None;
                }
            }
        }
    }

    /// Reserva memoria: llamar fuera del hilo de audio (al inicializar el plugin).
    pub fn set_sample_rate(&mut self, sr: f32) {
        self.organ.set_sample_rate(sr);
        self.organ_lo.set_sample_rate(sr);
        self.epiano.set_sample_rate(sr);
        self.piano.set_sample_rate(sr);
        self.strings.set_sample_rate(sr);
        self.synth.set_sample_rate(sr);
        for s in self.samplers.iter_mut().chain(self.extras.iter_mut().flatten()) {
            s.set_sample_rate(sr);
        }
        for m in self.moldeadores.iter_mut() {
            m.set_sample_rate(sr);
        }
        self.fx.set_sample_rate(sr);
    }

    /// Carga el IR de un perfil de resorte (0 = CC0, 1 = Accutronics); reserva memoria: fuera del hilo de audio.
    pub fn cargar_resorte(&mut self, perfil: usize, ir: Vec<f32>, sr_ir: f32) {
        self.fx.cargar_resorte(perfil, ir, sr_ir);
    }

    pub fn reset(&mut self) {
        self.organ.reset();
        self.organ_lo.reset();
        self.epiano.reset();
        self.piano.reset();
        self.strings.reset();
        self.synth.reset();
        for s in self.samplers.iter_mut().chain(self.extras.iter_mut().flatten()) {
            s.reset();
        }
        for m in self.moldeadores.iter_mut() {
            m.reset();
        }
        self.fx.reset();
        self.disparadas = [[None; 3]; 128];
    }

    fn reset_motor(&mut self, m: MotorSel) {
        match m {
            MotorSel::Organ => {
                self.organ.reset();
                self.organ_lo.reset();
            }
            MotorSel::Piano => {
                self.piano.reset();
                self.epiano.reset();
            }
            MotorSel::Sample => {
                self.strings.reset();
                self.synth.reset();
            }
        }
        self.samplers[m.idx()].reset();
        if let Some(mi) = Self::mezcla_idx(m) {
            for e in self.extras[mi].iter_mut() {
                e.reset();
            }
        }
        self.disparadas_de_motor_a_cero(m);
    }

    /// Aplica las Partes, el motor de cada una y qué piano está elegido. Llamar antes de enviar
    /// notas: apagar una Parte, cambiarle el motor o cambiar de piano corta lo que sonaba.
    pub fn configure(&mut self, s: &Settings) {
        // Tocar LENTO o RÁPIDO en los botones fija la velocidad (después la rueda puede cambiarla).
        if s.fx.rotary != self.prev_rotary {
            match s.fx.rotary {
                2 => self.leslie_fast = false,
                3 => self.leslie_fast = true,
                _ => {}
            }
            self.prev_rotary = s.fx.rotary;
        }
        self.touch = s.piano.touch;
        if (s.strings.kind == TIPO_SYNTH) != (self.settings.strings.kind == TIPO_SYNTH) {
            self.reset_motor(MotorSel::Sample);
        }
        self.synth.configurar(&s.synth);
        self.settings = *s;
        // Fuente de cada motor (síntesis o biblioteca); cambiarla corta lo que sonaba en ese motor.
        let usa = [s.organ_sf2 && self.samplers[0].tiene_banco(), s.piano_sf2 && self.samplers[1].tiene_banco(), s.sample_sf2 && self.samplers[2].tiene_banco()];
        for (i, m) in [MotorSel::Organ, MotorSel::Piano, MotorSel::Sample].into_iter().enumerate() {
            if usa[i] != self.usa_sf2[i] {
                self.reset_motor(m);
            }
        }
        self.usa_sf2 = usa;
        // Rack FX del órgano: la deriva (WOW) vive en los reproductores del órgano; solo suena con biblioteca.
        let lib_organ = usa[0] || self.extras[2].iter().any(|e| e.tiene_banco());
        let lf = s.fx.lib;
        let wow = if lib_organ { 9.0 * (lf.wow + 0.6 * lf.age).clamp(0.0, 1.0) } else { 0.0 };
        self.samplers[0].wow_cents = wow;
        for e in self.extras[2].iter_mut() {
            e.wow_cents = wow;
        }
        // Nivel y panel de cada reproductor. El órgano y el piano no tienen panel de Sample Synth:
        // el piano usa LONG RELEASE y el órgano deja el SF2 tal cual.
        self.samplers[0].volumen = 0.5 * s.organ.level;
        self.samplers[1].volumen = 0.5 * s.piano.level;
        self.samplers[2].volumen = 0.5 * s.strings.level;
        self.samplers[0].controles = sampler::Controles::neutro();
        self.samplers[1].controles = sampler::Controles { decay_release: if s.piano.long_release { 0.65 } else { 0.5 }, ..sampler::Controles::neutro() };
        self.samplers[2].controles = s.sf2;
        // Capas B y C: mismo nivel de motor, por el fader de cada capa; Sample comparte el panel de Sample Synth.
        for (mi, base, ctl) in [(0usize, s.piano.level, self.samplers[1].controles), (1, s.strings.level, s.sf2), (2, s.organ.level, sampler::Controles::neutro())] {
            for c in 0..2 {
                self.extras[mi][c].volumen = 0.5 * base * s.capas[mi][c + 1].clamp(0.0, 1.0);
                self.extras[mi][c].controles = ctl;
            }
        }
        let next = Active { on: [s.motores[0].on, s.motores[1].on, s.motores[2].on], sel: s.piano_sel };
        if next != self.cur {
            let (antes, ahora) = (self.cur.en_uso(), next.en_uso());
            for (i, m) in [MotorSel::Organ, MotorSel::Piano, MotorSel::Sample].into_iter().enumerate() {
                let cambia_piano = m == MotorSel::Piano && next.sel != self.cur.sel;
                if (antes[i] && !ahora[i]) || (ahora[i] && cambia_piano) {
                    self.reset_motor(m);
                }
            }
            self.cur = next;
        }
        self.aplicar_pedal();
    }

    /// El pedal llega solo a los motores cuya Parte tiene SUSTPED encendido.
    fn aplicar_pedal(&mut self) {
        let mut llega = [false; 3];
        for (i, p) in self.settings.motores.iter().enumerate() {
            llega[i] = p.on && p.sust;
        }
        for (i, m) in [MotorSel::Organ, MotorSel::Piano, MotorSel::Sample].into_iter().enumerate() {
            let efectivo = self.pedal && llega[i];
            if efectivo != self.pedal_aplicado[i] {
                self.pedal_aplicado[i] = efectivo;
                self.sustain_motor(m, efectivo);
            }
        }
    }

    fn sustain_motor(&mut self, m: MotorSel, down: bool) {
        match m {
            MotorSel::Organ => {}
            MotorSel::Piano => {
                self.epiano.sustain(down);
                self.piano.sustain(down);
            }
            MotorSel::Sample => {
                self.strings.sustain(down);
                self.synth.sustain(down);
            }
        }
        self.samplers[m.idx()].sustain(down);
        if let Some(mi) = Self::mezcla_idx(m) {
            for e in self.extras[mi].iter_mut() {
                e.sustain(down);
            }
        }
    }

    /// ¿A qué Partes les toca esta nota? (LOWER, UPPER) según KB SPLIT.
    fn reparto(&self, note: u8) -> (bool, bool) {
        match self.settings.kb_split {
            None => (true, true),
            Some(sp) => {
                let sube = note >= sp.nota();
                (!sube, sube)
            }
        }
    }

    /// El órgano tiene LOWER propio: hay split, se eligió su registración y suena el motor B3.
    fn con_lower(&self) -> bool {
        self.settings.kb_split.is_some() && self.settings.organ_lower.is_some() && !self.usa_sf2[MotorSel::Organ.idx()]
    }

    fn nota_en_motor(&mut self, m: MotorSel, note: u8, vel: f32, lower: bool) {
        if let Some(mi) = Self::mezcla_idx(m) {
            let v = if m == MotorSel::Piano { touch_curve(vel, self.touch) } else { vel };
            for e in self.extras[mi].iter_mut() {
                e.note_on(note, v);
            }
        }
        if self.usa_sf2[m.idx()] {
            let vel = if m == MotorSel::Piano { touch_curve(vel, self.touch) } else { vel };
            self.samplers[m.idx()].note_on(note, vel);
            return;
        }
        match m {
            MotorSel::Organ if lower => self.organ_lo.note_on(note),
            MotorSel::Organ => self.organ.note_on(note),
            MotorSel::Piano => {
                let played = touch_curve(vel, self.touch);
                match self.cur.sel {
                    PianoSel::EPiano => self.epiano.note_on(note, played),
                    _ => self.piano.note_on(note, played),
                }
            }
            MotorSel::Sample => {
                if self.settings.strings.kind == TIPO_SYNTH {
                    self.synth.note_on(note, vel)
                } else {
                    self.strings.note_on(note, vel)
                }
            }
        }
    }

    fn soltar_en_motor(&mut self, m: MotorSel, note: u8) {
        self.samplers[m.idx()].note_off(note);
        if let Some(mi) = Self::mezcla_idx(m) {
            for e in self.extras[mi].iter_mut() {
                e.note_off(note);
            }
        }
        match m {
            MotorSel::Organ => {
                self.organ.note_off(note);
                self.organ_lo.note_off(note);
            }
            MotorSel::Piano => {
                self.epiano.note_off(note);
                self.piano.note_off(note);
            }
            MotorSel::Sample => {
                self.strings.note_off(note);
                self.synth.note_off(note);
            }
        }
    }

    /// `vel` en 0..1. Cada motor encendido cuya zona recibe la nota (según KB SPLIT) la toca con su
    /// octava; los motores encendidos suenan en capas.
    pub fn note_on(&mut self, note: u8, vel: f32) {
        let vel = vel.clamp(0.0, 1.0);
        let (a_lo, a_up) = self.reparto(note);
        let motores = [MotorSel::Organ, MotorSel::Piano, MotorSel::Sample];
        for (i, motor) in motores.into_iter().enumerate() {
            let p = self.settings.motores[i];
            // Con LOWER propio el órgano ocupa todo el teclado: cada lado con su registración.
            let dos_manuales = motor == MotorSel::Organ && self.con_lower();
            let recibe = dos_manuales
                || match p.zona {
                    Zona::Lo => a_lo,
                    Zona::Up => a_up,
                };
            let n = (note as i32 + 12 * p.octava.clamp(-2, 2) as i32).clamp(0, 127) as u8;
            // Volver a pulsar una tecla que ya sonaba deja las dos voces vivas (como siempre); solo se
            // suelta la anterior si cambió la octava, para no dejar una nota huérfana.
            if let Some(viejo) = self.disparadas[note as usize & 127][i] {
                if !(p.on && recibe && viejo == (motor, n)) {
                    self.disparadas[note as usize & 127][i] = None;
                    self.soltar_en_motor(viejo.0, viejo.1);
                }
            }
            if !p.on || !recibe {
                continue;
            }
            self.nota_en_motor(motor, n, vel, dos_manuales && a_lo);
            self.disparadas[note as usize & 127][i] = Some((motor, n));
        }
    }

    /// Suelta exactamente lo que esa tecla disparó (aunque desde entonces haya cambiado la octava,
    /// el split o el motor), y además la nota tal cual en todos los motores: no deja notas colgadas.
    pub fn note_off(&mut self, note: u8) {
        for i in 0..3 {
            if let Some((m, n)) = self.disparadas[note as usize & 127][i].take() {
                self.soltar_en_motor(m, n);
            }
        }
    }

    pub fn all_notes_off(&mut self) {
        self.organ.all_notes_off();
        self.organ_lo.all_notes_off();
        self.epiano.all_notes_off();
        self.piano.all_notes_off();
        self.strings.all_notes_off();
        self.synth.all_notes_off();
        for s in self.samplers.iter_mut().chain(self.extras.iter_mut().flatten()) {
            s.all_notes_off();
        }
        self.disparadas = [[None; 3]; 128];
    }

    /// Pedal de sustain (CC 64): actúa sobre las Partes con SUSTPED encendido.
    pub fn sustain(&mut self, down: bool) {
        self.pedal = down;
        self.aplicar_pedal();
    }

    /// Rueda de modulación, 0..1: arriba acelera el Leslie a rápido y abajo lo baja a lento.
    /// Con un poco de histéresis, para que no oscile si la rueda queda cerca del medio.
    pub fn mod_wheel(&mut self, value: f32) {
        self.synth.mod_wheel(value);
        if value > 0.55 {
            self.leslie_fast = true;
        } else if value < 0.45 {
            self.leslie_fast = false;
        }
    }

    /// `true` si el Leslie está (o va hacia) la velocidad rápida; lo muestra la interfaz.
    pub fn leslie_fast(&self) -> bool {
        self.leslie_fast
    }

    /// Pitch bend, -1..1 (solo lo usan las cuerdas).
    pub fn pitch_bend(&mut self, value: f32) {
        self.strings.pitch_bend(value);
        self.synth.pitch_bend(value);
    }

    /// PANIC: corta todas las notas y vacía las colas de los efectos.
    pub fn panic(&mut self) {
        // Primero el pedal: si quedó «apretado», las notas seguirían sostenidas.
        self.sustain(false);
        self.all_notes_off();
        self.fx.reset();
    }

    /// Pedal de control (CC 11), 0..1: lo usa EFFECT 1 cuando CTRLPED está encendido.
    pub fn ctrl_pedal(&mut self, value: f32) {
        self.ctrl_pedal = value.clamp(0.0, 1.0);
    }

    /// Ganancia que está aplicando AUTO GAIN, en dB.
    pub fn auto_gain_db(&self) -> f32 {
        self.fx.auto_gain_db()
    }

    /// Suma el audio de las Partes encendidas en `left`/`right` (que deben llegar en cero) y aplica
    /// los efectos. Cada motor encendido se renderiza en su propio bus; los efectos de las columnas
    /// (EFFECT 1, EFFECT 2, SPKR / COMP, DELAY) actúan solo sobre las fuentes que tienen elegidas con O / P / S.
    pub fn render(&mut self, s: &Settings, left: &mut [f32], right: &mut [f32]) {
        self.configure(s);
        let mut piano_settings = s.piano;
        piano_settings.kind = match s.piano_sel {
            PianoSel::Upright => 1,
            PianoSel::Clav => 2,
            _ => 0,
        };
        // Cada motor encendido suena a su nivel propio (LEVEL de su panel): ahí se mezclan los canales.
        let mut nivel = [0.0f32; 3];
        for (i, p) in s.motores.iter().enumerate() {
            if p.on {
                nivel[i] = 1.0;
            }
        }

        let n = left.len().min(right.len());
        let mut done = 0;
        while done < n {
            let m = (n - done).min(MAX_BLOCK);
            let (l, r) = (&mut left[done..done + m], &mut right[done..done + m]);

            // Órgano: su propio ampli y Leslie antes de entrar a la mezcla.
            if nivel[MotorSel::Organ.idx()] > 0.0 {
                let (bl, br) = (&mut self.bus_l[..m], &mut self.bus_r[..m]);
                bl.fill(0.0);
                br.fill(0.0);
                if self.usa_sf2[MotorSel::Organ.idx()] {
                    self.samplers[0].render(bl, br);
                } else {
                    self.organ.render(&s.organ, bl, br);
                    if s.organ_lower.is_some() || self.organ_lo.activo() {
                        // La percusión es solo del manual de arriba, como en el Hammond.
                        let mut abajo = s.organ;
                        abajo.drawbars = s.organ_lower.unwrap_or(s.organ.drawbars);
                        abajo.perc_on = false;
                        self.organ_lo.render(&abajo, bl, br);
                    }
                }
                let a = s.capas[2][0].clamp(0.0, 1.0);
                if a != 1.0 {
                    for i in 0..m {
                        bl[i] *= a;
                        br[i] *= a;
                    }
                }
                for e in self.extras[2].iter_mut() {
                    e.render(bl, br);
                }
                // Con el Leslie girando (lento o rápido), la velocidad la decide la rueda o el
                // último botón; parado y apagado se respetan tal cual.
                let mut organ_fx = s.fx;
                organ_fx.lib.activo = self.usa_sf2[0] || self.extras[2].iter().any(|e| e.tiene_banco());
                if organ_fx.rotary >= 2 {
                    organ_fx.rotary = if self.leslie_fast { 3 } else { 2 };
                }
                self.fx.process_organ(&organ_fx, false, bl, br);
                let g = nivel[MotorSel::Organ.idx()];
                if g != 1.0 {
                    for i in 0..m {
                        bl[i] *= g;
                        br[i] *= g;
                    }
                }
            } else {
                self.bus_l[..m].fill(0.0);
                self.bus_r[..m].fill(0.0);
            }
            // Piano.
            if nivel[MotorSel::Piano.idx()] > 0.0 {
                let (tl, tr) = (&mut self.pbl[..m], &mut self.pbr[..m]);
                tl.fill(0.0);
                tr.fill(0.0);
                if self.usa_sf2[MotorSel::Piano.idx()] {
                    self.samplers[1].render(tl, tr);
                } else {
                    match s.piano_sel {
                        PianoSel::EPiano => self.epiano.render(&s.epiano, tl, tr),
                        _ => self.piano.render(&piano_settings, tl, tr),
                    }
                }
                let a = s.capas[0][0].clamp(0.0, 1.0);
                if a != 1.0 {
                    for i in 0..m {
                        tl[i] *= a;
                        tr[i] *= a;
                    }
                }
                for e in self.extras[0].iter_mut() {
                    e.render(tl, tr);
                }
                self.moldeadores[0].process(&s.mold_piano, tl, tr);
                let g = nivel[MotorSel::Piano.idx()];
                if g != 1.0 {
                    for i in 0..m {
                        tl[i] *= g;
                        tr[i] *= g;
                    }
                }
            } else {
                self.pbl[..m].fill(0.0);
                self.pbr[..m].fill(0.0);
            }
            // Sample Synth.
            if nivel[MotorSel::Sample.idx()] > 0.0 {
                let (tl, tr) = (&mut self.sbl[..m], &mut self.sbr[..m]);
                tl.fill(0.0);
                tr.fill(0.0);
                let hay_extras = self.extras[1].iter().any(|e| e.tiene_banco());
                if self.usa_sf2[MotorSel::Sample.idx()] {
                    self.samplers[2].render(tl, tr);
                } else {
                    if s.strings.kind == TIPO_SYNTH {
                        let synth = synth::Settings { level: s.strings.level, ..s.synth };
                        self.synth.render(&synth, tl, tr);
                    } else {
                        self.strings.render(&s.strings, tl, tr);
                    }
                }
                let a = s.capas[1][0].clamp(0.0, 1.0);
                if a != 1.0 {
                    for i in 0..m {
                        tl[i] *= a;
                        tr[i] *= a;
                    }
                }
                for e in self.extras[1].iter_mut() {
                    e.render(tl, tr);
                }
                if self.usa_sf2[MotorSel::Sample.idx()] || hay_extras {
                    self.moldeadores[1].process(&s.mold_sample, tl, tr);
                }
                let g = nivel[MotorSel::Sample.idx()];
                if g != 1.0 {
                    for i in 0..m {
                        tl[i] *= g;
                        tr[i] *= g;
                    }
                }
            } else {
                self.sbl[..m].fill(0.0);
                self.sbr[..m].fill(0.0);
            }

            // Los tres buses [órgano, piano, sample] y qué fuentes lleva cada uno (los efectos que juntan fuentes las mezclan).
            let mut has = [1u8, 2, 4];
            let mut bl: [&mut [f32]; 3] = [&mut self.bus_l[..m], &mut self.pbl[..m], &mut self.sbl[..m]];
            let mut br: [&mut [f32]; 3] = [&mut self.bus_r[..m], &mut self.pbr[..m], &mut self.sbr[..m]];
            let fxs = &s.fx;
            // El Leslie del órgano también sobre el piano y/o el sample.
            let rot = fxs.rot_src & 6;
            if fxs.rotary > 0 && rot != 0 {
                if let Some(t) = fusionar(&mut bl, &mut br, &mut has, rot) {
                    let modo = if fxs.rotary >= 2 { if self.leslie_fast { 3 } else { 2 } } else { fxs.rotary };
                    self.fx.rotary_ps(fxs, modo, &mut *bl[t], &mut *br[t]);
                }
            }
            if fxs.mod1.on || self.fx.efecto1_vivo() {
                if let Some(t) = fusionar(&mut bl, &mut br, &mut has, fxs.src[0]) {
                    self.fx.efecto1(fxs, self.ctrl_pedal, &mut *bl[t], &mut *br[t]);
                }
            }
            if fxs.mod2.on || self.fx.efecto2_vivo() {
                if let Some(t) = fusionar(&mut bl, &mut br, &mut has, fxs.src[1]) {
                    self.fx.efecto2(fxs, &mut *bl[t], &mut *br[t]);
                }
            }
            if fxs.amp.on {
                if let Some(t) = fusionar(&mut bl, &mut br, &mut has, fxs.src[2]) {
                    self.fx.ampli(fxs, &mut *bl[t], &mut *br[t]);
                }
            }
            // Envío del delay: suma de las fuentes elegidas (sin tocar los buses).
            let con_delay = fxs.delay_mix > 0.001;
            if con_delay {
                let (el, er) = (&mut self.envl[..m], &mut self.envr[..m]);
                el.fill(0.0);
                er.fill(0.0);
                for i in 0..3 {
                    if has[i] & fxs.src[3] != 0 {
                        for k in 0..m {
                            el[k] += bl[i][k];
                            er[k] += br[i][k];
                        }
                    }
                }
            }
            for k in 0..m {
                l[k] = bl[0][k] + bl[1][k] + bl[2][k];
                r[k] = br[0][k] + br[1][k] + br[2][k];
            }
            self.fx.ecualizador(fxs, l, r);
            if con_delay {
                let (el, er) = (&mut self.envl[..m], &mut self.envr[..m]);
                self.fx.delay_envio(fxs, el, er);
                for k in 0..m {
                    l[k] += el[k];
                    r[k] += er[k];
                }
            }
            self.fx.cola(fxs, l, r);
            done += m;
        }
    }
}

/// Junta en un solo bus todos los que llevan alguna de las fuentes de `mask` (O = 1, P = 2, S = 4) y devuelve cuál quedó.
/// Los demás buses quedan en cero y su contenido pasa a figurar en el elegido. `None` si ninguno lleva esas fuentes.
fn fusionar(bl: &mut [&mut [f32]; 3], br: &mut [&mut [f32]; 3], has: &mut [u8; 3], mask: u8) -> Option<usize> {
    let mut destino: Option<usize> = None;
    for i in 0..3 {
        if has[i] & mask == 0 {
            continue;
        }
        match destino {
            None => destino = Some(i),
            Some(t) => {
                let (xl, yl) = bl.split_at_mut(i);
                let (xr, yr) = br.split_at_mut(i);
                for k in 0..yl[0].len() {
                    xl[t][k] += yl[0][k];
                    xr[t][k] += yr[0][k];
                    yl[0][k] = 0.0;
                    yr[0][k] = 0.0;
                }
                has[t] |= has[i];
                has[i] = 0;
            }
        }
    }
    destino
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    /// Amplitud de la componente de frecuencia `freq` en `x`, con ventana Hann (así un tono fuerte
    /// no tapa por fuga espectral a otro mucho más chico).
    pub fn tone_level(x: &[f32], freq: f32, sr: f32) -> f32 {
        let w = std::f64::consts::TAU * freq as f64 / sr as f64;
        let n_total = x.len().max(2) as f64;
        let (mut re, mut im, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
        for (n, v) in x.iter().enumerate() {
            let win = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / (n_total - 1.0)).cos();
            let p = w * n as f64;
            re += *v as f64 * win * p.cos();
            im += *v as f64 * win * p.sin();
            wsum += win;
        }
        (2.0 * (re * re + im * im).sqrt() / wsum.max(1e-12)) as f32
    }

    pub fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    pub fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    pub fn all_finite(x: &[f32]) -> bool {
        x.iter().all(|s| s.is_finite())
    }

    /// Renderiza `secs` segundos en bloques de 256 muestras; devuelve (L, R).
    pub fn render_secs(e: &mut super::Engine, s: &super::Settings, sr: f32, secs: f32) -> (Vec<f32>, Vec<f32>) {
        let total = (secs * sr) as usize;
        let (mut l, mut r) = (vec![0.0; total], vec![0.0; total]);
        let mut i = 0;
        while i < total {
            let n = 256.min(total - i);
            e.render(s, &mut l[i..i + n], &mut r[i..i + n]);
            i += n;
        }
        (l, r)
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;

    #[test]
    fn a4_is_440() {
        assert!((midi_note_to_freq(69) - 440.0).abs() < 1e-3);
    }

    fn all_sections() -> Vec<(&'static str, Settings)> {
        let mut v = vec![
            ("órgano", Settings::parts(true, false, false)),
            ("cuerdas", Settings::parts(false, false, true)),
        ];
        for (name, sel) in [
            ("piano eléctrico", PianoSel::EPiano),
            ("clav", PianoSel::Clav),
            ("vertical", PianoSel::Upright),
            ("piano de cola", PianoSel::Grand),
        ] {
            v.push((name, Settings { piano_sel: sel, ..Settings::parts(false, true, false) }));
        }
        v
    }

    #[test]
    fn every_section_is_silent_without_notes() {
        for (name, s) in all_sections() {
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.3);
            assert!(peak(&l) < 1e-6, "{name} suena sin notas");
        }
    }

    #[test]
    fn every_section_plays_and_stays_finite_and_bounded() {
        for (name, s) in all_sections() {
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.configure(&s);
            for n in [36, 48, 55, 60, 64, 67, 72, 84, 96, 108] {
                e.note_on(n, 1.0);
            }
            let (l, r) = render_secs(&mut e, &s, 48_000.0, 1.5);
            assert!(all_finite(&l) && all_finite(&r), "{name} produjo NaN/inf");
            assert!(rms(&l) > 0.003, "{name} casi mudo: {}", rms(&l));
            assert!(peak(&l) <= 1.0001 && peak(&r) <= 1.0001, "{name} pasa de 0 dBFS: {}", peak(&l));
        }
    }

    #[test]
    fn el_moldeador_del_piano_cambia_el_sonido_y_por_defecto_no_lo_toca() {
        let toca = |m: moldeador::Settings| {
            let s = Settings { mold_piano: m, ..Settings::parts(false, true, false) };
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.configure(&s);
            e.note_on(60, 0.9);
            let (l, _) = render_secs(&mut e, &s, 48_000.0, 1.0);
            l
        };
        let base = toca(moldeador::Settings::default());
        let oscuro = toca(moldeador::Settings { corte: 0.15, ..Default::default() });
        let f = 261.6 * 8.0;
        assert!(tone_level(&oscuro[10_000..40_000], f, 48_000.0) < 0.3 * tone_level(&base[10_000..40_000], f, 48_000.0), "el corte debe oscurecer el piano");
        let tremolo = toca(moldeador::Settings { trem: 1.0, trem_vel: 0.6, ..Default::default() });
        // fluctuación: mayor salto de nivel (dB) entre ventanas de 25 ms contiguas, después del ataque
        let salto = |x: &[f32]| {
            let v: Vec<f32> = (8..36).map(|k| 20.0 * (rms(&x[k * 1200..(k + 1) * 1200]) + 1e-9).log10()).collect();
            v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max)
        };
        assert!(salto(&tremolo) > 3.0 * salto(&base).max(0.5), "el trémolo debe mover el volumen ({} contra {})", salto(&tremolo), salto(&base));
    }

    #[test]
    fn sections_layer_when_several_are_on() {
        let play = |s: Settings| {
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.configure(&s);
            e.note_on(60, 0.8);
            let (l, _) = render_secs(&mut e, &s, 48_000.0, 1.0);
            rms(&l[4800..])
        };
        let organ = play(Settings::parts(true, false, false));
        let piano = play(Settings::parts(false, true, false));
        let both = play(Settings::parts(true, true, false));
        assert!(both > organ * 1.05 && both > piano * 1.05, "no se superponen ({organ}, {piano}, {both})");
    }

    #[test]
    fn leslie_only_touches_the_organ() {
        // Piano con Leslie "rápido": el piano no debe salir modulado, porque el rotor es del órgano.
        let mut s = Settings::parts(false, true, false);
        s.fx.rotary = 3;
        s.fx.reverb_mix = 0.0;
        let mut dry = s;
        dry.fx.rotary = 0;
        let go = |s: &Settings| {
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.configure(s);
            e.note_on(72, 0.8);
            render_secs(&mut e, s, 48_000.0, 1.0).0
        };
        let (a, b) = (go(&s), go(&dry));
        assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-6), "el rotary alteró al piano");
    }

    #[test]
    fn touch_curve_bends_velocity_both_ways() {
        assert!((touch_curve(0.5, 0.5) - 0.5).abs() < 1e-6, "0,5 no cambia nada");
        assert!(touch_curve(0.3, 0.9) > 0.3 && touch_curve(0.3, 0.1) < 0.3);
        assert_eq!(touch_curve(1.0, 0.0), 1.0);
        assert_eq!(touch_curve(0.0, 1.0), 0.0);
        // Los pianos suenan más fuerte con un toque que llega a velocidades altas con poca fuerza.
        let loud = |touch: f32| {
            let mut s = Settings { piano_sel: PianoSel::Grand, ..Settings::parts(false, true, false) };
            s.piano.touch = touch;
            s.fx.reverb_mix = 0.0;
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.configure(&s);
            e.note_on(60, 0.3);
            rms(&render_secs(&mut e, &s, 48_000.0, 0.5).0)
        };
        assert!(loud(0.9) > loud(0.1) * 1.5);
    }

    #[test]
    fn mod_wheel_switches_the_leslie_between_slow_and_fast() {
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        let mut s = Settings::parts(true, false, false);
        s.fx.rotary = 2; // LENTO en los botones
        s.fx.reverb_mix = 0.0;
        e.configure(&s);
        e.note_on(60, 1.0);
        render_secs(&mut e, &s, 48_000.0, 3.0);
        assert!((e.fx.horn_hz() - 0.77).abs() < 0.05, "arranca lento ({})", e.fx.horn_hz());

        e.mod_wheel(1.0);
        render_secs(&mut e, &s, 48_000.0, 2.0);
        assert!(e.fx.horn_hz() > 6.8, "rueda arriba: rápido ({})", e.fx.horn_hz());
        e.mod_wheel(0.0);
        render_secs(&mut e, &s, 48_000.0, 2.0);
        assert!(e.fx.horn_hz() < 1.0, "rueda abajo: lento ({})", e.fx.horn_hz());

        // También manda cuando los botones dicen RÁPIDO: la última acción gana.
        s.fx.rotary = 3;
        render_secs(&mut e, &s, 48_000.0, 2.0);
        assert!(e.fx.horn_hz() > 6.8, "el botón RÁPIDO lo acelera");
        e.mod_wheel(0.0);
        render_secs(&mut e, &s, 48_000.0, 2.0);
        assert!(e.fx.horn_hz() < 1.0, "la rueda puede bajarlo aunque el botón diga RÁPIDO");

        // Histéresis: a mitad de recorrido no cambia nada.
        e.mod_wheel(1.0);
        e.mod_wheel(0.5);
        assert!(e.leslie_fast());
        e.mod_wheel(0.4);
        assert!(!e.leslie_fast());
    }

    #[test]
    fn brake_and_off_ignore_the_mod_wheel() {
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        let mut s = Settings::parts(true, false, false);
        s.fx.rotary = 1; // parado
        s.fx.reverb_mix = 0.0;
        e.configure(&s);
        e.note_on(60, 1.0);
        e.mod_wheel(1.0);
        render_secs(&mut e, &s, 48_000.0, 3.0);
        assert_eq!(e.fx.horn_hz(), 0.0, "parado no debe girar aunque la rueda esté arriba");
    }

    #[test]
    fn turning_a_section_off_cuts_it_and_notes_off_reach_everything() {
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        let mut s = Settings::parts(true, false, false);
        s.fx.reverb_mix = 0.0;
        e.configure(&s);
        e.note_on(60, 1.0);
        assert!(rms(&render_secs(&mut e, &s, 48_000.0, 0.2).0) > 0.003);
        // El canal del órgano se apaga y se enciende el del sample synth: lo que sonaba en el órgano se corta.
        s.motores[0].on = false;
        s.motores[2].on = true;
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.5);
        assert!(rms(&l[l.len() / 2..]) < 1e-4, "quedó sonando el órgano apagado");
    }

    // ---------------------------------------------------------------- esquema de Partes del Nord

    /// Nivel de una nota tocada con `s`, medido en el tramo estable.
    fn nivel_de(s: &Settings, nota: u8) -> f32 {
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        let mut s = *s;
        s.fx.reverb_mix = 0.0;
        e.configure(&s);
        e.note_on(nota, 0.9);
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.6);
        rms(&l[l.len() / 2..])
    }

    #[test]
    fn los_canales_encendidos_se_mezclan_y_cada_uno_se_apaga_solo() {
        let (org, pia) = (nivel_de(&Settings::parts(true, false, false), 60), nivel_de(&Settings::parts(false, true, false), 60));
        assert!(org > 0.003 && pia > 0.003);
        let ambos = nivel_de(&Settings::parts(true, true, false), 60);
        assert!(ambos > org.max(pia) * 0.95, "con los dos encendidos suenan los dos: {ambos} vs {org} / {pia}");
        // Apagar un canal deja solo el otro.
        let mut s = Settings::parts(true, true, false);
        s.motores[1].on = false;
        assert!((nivel_de(&s, 60) - org).abs() < 0.02 * org, "piano apagado = solo órgano");
        // El nivel propio de un motor se mezcla en su canal.
        let mut s = Settings::parts(true, true, false);
        s.piano.level = 0.0;
        assert!((nivel_de(&s, 60) - org).abs() < 0.05 * org, "piano a cero = solo órgano");
    }

    #[test]
    fn con_split_el_organo_tiene_registracion_propia_abajo() {
        let nivel = |lower: Option<[f32; organ::NUM_BARS]>, nota: u8| {
            let mut s = Settings::parts(true, false, false);
            s.kb_split = Some(Split::C4);
            s.organ_lower = lower;
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.render(&s, &mut [0.0; 64], &mut [0.0; 64]);
            e.note_on(nota, 0.8);
            let (mut l, mut r) = (vec![0.0_f32; 9600], vec![0.0_f32; 9600]);
            e.render(&s, &mut l, &mut r);
            l.iter().map(|x| x.abs()).sum::<f32>()
        };
        let mudo = Some([0.0; organ::NUM_BARS]);
        assert!(nivel(mudo, 48) < nivel(None, 48) * 0.3, "abajo tiene que usar la registración LOWER");
        assert!(nivel(mudo, 72) > nivel(None, 72) * 0.7, "arriba sigue con las barras");
    }

    #[test]
    fn kb_split_reparte_el_teclado_entre_lower_y_upper() {
        let mut s = Settings::parts(true, true, false);
        s.motores[1].zona = Zona::Up; // el órgano queda en LO (por defecto) y el piano pasa a UP
        s.kb_split = Some(Split::C4);
        // Debajo del C4 solo toca LO (órgano); desde el C4, solo UP (piano).
        let (org48, pia48) = (nivel_de(&Settings::parts(true, false, false), 48), nivel_de(&Settings::parts(false, true, false), 48));
        let (org72, pia72) = (nivel_de(&Settings::parts(true, false, false), 72), nivel_de(&Settings::parts(false, true, false), 72));
        assert!((nivel_de(&s, 48) - org48).abs() < 0.02 * org48.max(pia48), "nota 48 → órgano");
        assert!((nivel_de(&s, 72) - pia72).abs() < 0.02 * pia72.max(org72), "nota 72 → piano");
        assert!((nivel_de(&s, 59) - nivel_de(&Settings::parts(true, false, false), 59)).abs() < 1e-3, "59 es la última de LOWER");
        assert!((nivel_de(&s, 60) - nivel_de(&Settings::parts(false, true, false), 60)).abs() < 1e-3, "60 (C4) ya es UPPER");
        // Los seis puntos del Nord.
        let puntos: Vec<u8> = [Split::C3, Split::F3, Split::C4, Split::F4, Split::C5, Split::F5].iter().map(|p| p.nota()).collect();
        assert_eq!(puntos, vec![48, 53, 60, 65, 72, 77]);
    }

    #[test]
    fn octave_shift_transpone_solo_a_su_parte() {
        let mut s = Settings::parts(false, false, true); // sample synth (cuerdas) en LOWER
        s.fx.reverb_mix = 0.0;
        let tono = |s: &Settings| {
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.configure(s);
            e.note_on(60, 0.9);
            let (l, _) = render_secs(&mut e, s, 48_000.0, 0.8);
            let x = &l[12_000..];
            (tone_level(x, 130.81, 48_000.0), tone_level(x, 261.63, 48_000.0), tone_level(x, 523.25, 48_000.0))
        };
        let (a0, f0, f1) = tono(&s);
        s.motores[2].octava = 1;
        let (_, g0, g1) = tono(&s);
        // +1 octava: la energía se mueve hacia 523 Hz (la proporción 261/523 cae a menos de la mitad).
        assert!(g0 / g1 < 0.5 * (f0 / f1), "sin shift {f0}/{f1}, con +1 octava {g0}/{g1}");
        s.motores[2].octava = -1;
        let (h_bajo, _, _) = tono(&s);
        // −1 octava: aparece el do de 130 Hz que sin shift casi no estaba.
        assert!(h_bajo > 2.0 * a0, "con −1 octava el 130 Hz sube más del doble: {h_bajo} vs {a0}");
    }

    #[test]
    fn el_pedal_de_sustain_llega_solo_a_las_partes_con_sustped() {
        let cola = |sust: bool| {
            let mut s = Settings::parts(false, true, false);
            s.motores[1].sust = sust;
            s.fx.reverb_mix = 0.0;
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            e.configure(&s);
            e.sustain(true);
            e.note_on(48, 0.9);
            render_secs(&mut e, &s, 48_000.0, 0.3);
            e.note_off(48);
            let (l, _) = render_secs(&mut e, &s, 48_000.0, 2.0);
            rms(&l[48_000..96_000]) // el segundo entero después de soltar
        };
        let (con, sin) = (cola(true), cola(false));
        assert!(con > 4.0 * sin.max(1e-6), "con SUSTPED la nota sigue sonando: {con} vs {sin}");
    }

    #[test]
    fn soltar_la_tecla_suelta_lo_que_se_disparo_aunque_haya_cambiado_la_octava() {
        let mut s = Settings::parts(false, false, true);
        s.motores[2].octava = 1;
        s.fx.reverb_mix = 0.0;
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        e.configure(&s);
        e.note_on(60, 0.9);
        render_secs(&mut e, &s, 48_000.0, 0.3);
        s.motores[2].octava = -1; // se mueve la octava con la tecla apretada
        e.configure(&s);
        e.note_off(60);
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 4.0);
        assert!(rms(&l[l.len() - 24_000..]) < 1e-4, "quedó una nota colgada");
    }

    #[test]
    fn los_tres_motores_en_capas_suenan_y_se_sueltan() {
        let mut s = Settings::parts(true, true, true);
        s.motores[2].octava = 1;
        s.fx.reverb_mix = 0.0;
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        e.configure(&s);
        e.note_on(60, 0.9);
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.8);
        assert!(rms(&l[12_000..]) > 0.003, "las capas suenan");
        e.note_off(60);
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 6.0);
        assert!(rms(&l[l.len() - 24_000..]) < 1e-3);
    }

    // ---------------------------------------------------------------- bibliotecas SF2 en los motores

    use super::sf2::pruebas_sf2::{escribir_temporal, sf2_sintetico};
    use super::sf2::Banco;

    fn banco_de_prueba(nombre: &str) -> std::sync::Arc<Banco> {
        let ruta = escribir_temporal(nombre, &sf2_sintetico(&[], false));
        std::sync::Arc::new(Banco::abrir(&ruta).unwrap())
    }

    /// El SF2 sintético es un seno de 3528 Hz en la nota 69 (La 4): un tono que la síntesis propia no tiene.
    const TONO_SF2: f32 = 3528.0;

    fn tono_sf2(e: &mut Engine, s: &Settings, nota: u8, vel: f32) -> f32 {
        e.note_on(nota, vel);
        let (l, _) = render_secs(e, s, 48_000.0, 0.5);
        tone_level(&l[12_000..], TONO_SF2, 48_000.0)
    }

    fn ajustes_sin_efectos(mut s: Settings) -> Settings {
        s.fx.reverb_mix = 0.0;
        s.fx.rotary = 0;
        s.fx.drive = 0.0;
        s
    }

    #[test]
    fn cada_motor_toca_con_su_biblioteca_cuando_se_la_pide_y_con_su_sintesis_si_no() {
        for (motor, parte) in [(MotorSel::Organ, Settings::parts(true, false, false)), (MotorSel::Piano, Settings::parts(false, true, false)), (MotorSel::Sample, Settings::parts(false, false, true))] {
            let mut s = ajustes_sin_efectos(parte);
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            assert!(!e.tiene_biblioteca(motor));
            let _ = e.set_banco(motor, Some(banco_de_prueba("nordicoe_motor_a.sf2")), 0);
            assert!(e.tiene_biblioteca(motor));
            // Biblioteca cargada pero fuente = síntesis: no aparece el tono del SF2.
            e.configure(&s);
            let sintesis = tono_sf2(&mut e, &s, 69, 0.9);
            e.note_off(69);
            // Fuente = biblioteca: suena el seno de 3528 Hz.
            match motor {
                MotorSel::Organ => s.organ_sf2 = true,
                MotorSel::Piano => s.piano_sf2 = true,
                MotorSel::Sample => s.sample_sf2 = true,
            }
            e.configure(&s);
            let con_sf2 = tono_sf2(&mut e, &s, 69, 0.9);
            assert!(con_sf2 > 0.01 && con_sf2 > 20.0 * sintesis.max(1e-6), "{motor:?}: sf2 {con_sf2} vs síntesis {sintesis}");
        }
    }

    #[test]
    fn pedir_biblioteca_sin_tenerla_deja_sonar_la_sintesis() {
        let mut s = ajustes_sin_efectos(Settings::parts(true, false, false));
        s.organ_sf2 = true; // pero no hay nada cargado
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        e.configure(&s);
        e.note_on(60, 0.9);
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.5);
        assert!(rms(&l[12_000..]) > 0.003, "tenía que seguir sonando el órgano sintetizado");
    }

    #[test]
    fn cambiar_de_fuente_o_quitar_la_biblioteca_corta_limpio() {
        let mut s = ajustes_sin_efectos(Settings::parts(false, false, true));
        s.sample_sf2 = true;
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        let viejo = e.set_banco(MotorSel::Sample, Some(banco_de_prueba("nordicoe_motor_b.sf2")), 0);
        assert!(viejo.is_none(), "la primera vez no hay banco anterior");
        e.configure(&s);
        e.note_on(69, 0.9);
        render_secs(&mut e, &s, 48_000.0, 0.2);
        // Se cambia el banco con la tecla apretada: devuelve el anterior (para soltarlo fuera del audio) y corta.
        let anterior = e.set_banco(MotorSel::Sample, Some(banco_de_prueba("nordicoe_motor_c.sf2")), 0);
        assert!(anterior.is_some());
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.3);
        assert!(rms(&l[l.len() / 2..]) < 1e-4, "quedó sonando el banco anterior");
        // Soltar una tecla cuya biblioteca ya no existe no rompe nada.
        e.note_on(69, 0.9);
        let _ = e.set_banco(MotorSel::Sample, None, 0);
        e.note_off(69);
        let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.3);
        assert!(all_finite(&l));
    }

    #[test]
    fn el_panel_del_sample_synth_llega_al_sonido() {
        let nivel = |dinamica: u8, vel: f32| {
            let mut s = ajustes_sin_efectos(Settings::parts(false, false, true));
            s.sample_sf2 = true;
            s.sf2.dinamica = dinamica;
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            let _ = e.set_banco(MotorSel::Sample, Some(banco_de_prueba("nordicoe_motor_d.sf2")), 0);
            e.configure(&s);
            tono_sf2(&mut e, &s, 69, vel)
        };
        // DYNAMICS apagado: suave y fuerte suenan igual; con DYNAMICS alto, no.
        assert!((nivel(0, 0.2) / nivel(0, 1.0) - 1.0).abs() < 0.05);
        assert!(nivel(3, 0.2) < 0.2 * nivel(3, 1.0));
    }

    #[test]
    fn la_biblioteca_de_organo_pasa_por_el_ampli_y_el_leslie_como_el_organo() {
        // Con el Leslie girando el nivel del tono oscila (modulación); sin Leslie es estable.
        let variacion = |rotary: u8| {
            let mut s = ajustes_sin_efectos(Settings::parts(true, false, false));
            s.organ_sf2 = true;
            s.fx.rotary = rotary;
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            let _ = e.set_banco(MotorSel::Organ, Some(banco_de_prueba("nordicoe_motor_e.sf2")), 0);
            e.configure(&s);
            e.note_on(69, 0.9);
            let (l, _) = render_secs(&mut e, &s, 48_000.0, 2.0);
            let ventanas: Vec<f32> = (0..13).map(|i| rms(&l[12_000 + i * 6_000..12_000 + (i + 1) * 6_000])).collect();
            let (mx, mn) = (ventanas.iter().cloned().fold(0.0, f32::max), ventanas.iter().cloned().fold(f32::MAX, f32::min));
            (mx - mn) / mx.max(1e-6)
        };
        assert!(variacion(0) < 0.05, "sin Leslie el nivel es estable: {}", variacion(0));
        assert!(variacion(3) > 2.0 * variacion(0), "con el Leslie rápido el nivel oscila: {}", variacion(3));
    }

    #[test]
    fn las_capas_extra_de_piano_y_sample_suenan_junto_a_la_a_y_su_fader_las_apaga() {
        for (motor, parte, mi) in [(MotorSel::Piano, Settings::parts(false, true, false), 0usize), (MotorSel::Sample, Settings::parts(false, false, true), 1)] {
            let mut s = ajustes_sin_efectos(parte);
            let mut e = Engine::new();
            e.set_sample_rate(48_000.0);
            assert!(!e.tiene_capa(motor, 1));
            let viejo = e.set_banco_capa(motor, 1, Some(banco_de_prueba("nordicoe_capa_b.sf2")), 0);
            assert!(viejo.is_none() && e.tiene_capa(motor, 1) && !e.tiene_capa(motor, 2));
            // Capa B al máximo: aparece el tono del SF2 aunque la capa A sea la síntesis.
            s.capas[mi] = [1.0, 1.0, 1.0];
            e.configure(&s);
            let con = tono_sf2(&mut e, &s, 69, 0.9);
            e.all_notes_off();
            assert!(con > 0.01, "{motor:?}: la capa B no suena ({con})");
            // Fader de B a cero: se va.
            s.capas[mi][1] = 0.0;
            e.configure(&s);
            let sin = tono_sf2(&mut e, &s, 69, 0.9);
            e.all_notes_off();
            assert!(sin < con * 0.05, "{motor:?}: B a cero sigue sonando ({sin} vs {con})");
            // Mitad de fader = menos nivel que a pleno.
            s.capas[mi][1] = 0.5;
            e.configure(&s);
            let medio = tono_sf2(&mut e, &s, 69, 0.9);
            assert!(medio < con * 0.8 && medio > con * 0.2, "{motor:?}: {medio} contra {con}");
        }
    }

    #[test]
    fn el_organ_tambien_tiene_capas_y_sin_banco_extra_el_resultado_no_cambia() {
        let s = ajustes_sin_efectos(Settings::parts(true, false, false));
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        assert!(e.set_banco_capa(MotorSel::Organ, 1, Some(banco_de_prueba("nordicoe_capa_o.sf2")), 0).is_none());
        assert!(e.tiene_capa(MotorSel::Organ, 1) && !e.tiene_capa(MotorSel::Organ, 2));
        // Sin banco extra, tocar con cualquier nivel de capas B y C da exactamente lo mismo.
        let mut e1 = Engine::new();
        let mut e2 = Engine::new();
        e1.set_sample_rate(48_000.0);
        e2.set_sample_rate(48_000.0);
        let mut s2 = s;
        s2.capas[2] = [1.0, 0.3, 0.7];
        e1.note_on(60, 0.8);
        e2.note_on(60, 0.8);
        let (a, _) = render_secs(&mut e1, &s, 48_000.0, 0.3);
        let (b, _) = render_secs(&mut e2, &s2, 48_000.0, 0.3);
        assert_eq!(a, b);
    }

    // ───────────── columnas de EFFECTS por fuente (O / P / S) ─────────────

    /// Toca una nota en un motor y devuelve el audio estéreo (con el reverb apagado).
    fn toca(s: &Settings, nota: u8, secs: f32) -> (Vec<f32>, Vec<f32>) {
        let mut s = *s;
        s.fx.reverb_mix = 0.0;
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        e.configure(&s);
        e.note_on(nota, 0.8);
        render_secs(&mut e, &s, 48_000.0, secs)
    }

    #[test]
    fn el_autopan_solo_toca_las_fuentes_elegidas() {
        use super::modfx::{ModSettings, PAN2};
        // Piano y órgano suenan; EFFECT 1 (autopan fuerte) solo sobre el piano (bit 1).
        let mut s = Settings::parts(true, true, false);
        s.fx.mod1 = ModSettings { on: true, kind: PAN2, rate: 0.4, deep: true, pedal: -1.0 };
        s.fx.src[0] = 2;
        let (con_l, con_r) = toca(&s, 60, 1.5);
        let mut s0 = s;
        s0.fx.mod1.on = false;
        let (sin_l, sin_r) = toca(&s0, 60, 1.5);
        let dif = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>();
        assert!(dif(&con_l, &sin_l) + dif(&con_r, &sin_r) > 1.0, "el efecto no actuó");
        // Con la fuente puesta solo en el sample (que está apagado) no cambia nada.
        s.fx.src[0] = 4;
        let (otro_l, _) = toca(&s, 60, 1.5);
        assert_eq!(otro_l, sin_l);
    }

    #[test]
    fn el_leslie_tambien_puede_girar_el_piano_y_el_sample() {
        let mut s = Settings::parts(false, true, false);
        s.fx.rotary = 2;
        let (sin_l, sin_r) = toca(&s, 60, 1.5);
        s.fx.rot_src = 2;
        let (con_l, con_r) = toca(&s, 60, 1.5);
        let dif: f32 = sin_l.iter().zip(&con_l).chain(sin_r.iter().zip(&con_r)).map(|(a, b)| (a - b).abs()).sum();
        assert!(dif > 1.0, "el Leslie no llegó al piano");
        // Con el rotary apagado no pasa nada aunque el piano esté elegido.
        s.fx.rotary = 0;
        let (off_l, _) = toca(&s, 60, 1.5);
        assert_eq!(off_l, sin_l);
        // El órgano no se toca solo por pedir piano.
        let mut o = Settings::parts(true, false, false);
        o.fx.rotary = 2;
        let (a, _) = toca(&o, 60, 1.0);
        o.fx.rot_src = 6;
        let (b, _) = toca(&o, 60, 1.0);
        assert_eq!(a, b);
    }

    #[test]
    fn el_delay_por_fuente_repite_solo_lo_elegido_y_con_todo_da_lo_de_siempre() {
        let mut s = Settings::parts(true, true, false);
        s.fx.delay_mix = 0.5;
        s.fx.delay_time = 0.25;
        s.fx.src[3] = 2; // solo el piano llega al delay
        let (a, _) = toca(&s, 60, 1.0);
        s.fx.src[3] = 1; // solo el órgano
        let (b, _) = toca(&s, 60, 1.0);
        assert!(a.iter().zip(&b).any(|(x, y)| (x - y).abs() > 1e-3), "el delay no distingue la fuente");
        // Con delay en cero, la fuente da igual.
        s.fx.delay_mix = 0.0;
        let (c, _) = toca(&s, 60, 1.0);
        s.fx.src[3] = 7;
        let (d, _) = toca(&s, 60, 1.0);
        assert_eq!(c, d);
    }

    /// Toca acordes repetidos (cada 0,5 s) durante 10 s con una fuerza dada y devuelve el nivel de los últimos 2 s.
    fn nivel_tocando(auto: f32, vel: f32) -> (f32, f32) {
        let mut s = Settings::parts(false, true, false);
        s.fx.auto_gain = auto;
        let mut e = Engine::new();
        e.set_sample_rate(48_000.0);
        e.configure(&s);
        let mut cola = Vec::new();
        for paso in 0..20 {
            for nota in [48u8, 55, 60, 64] {
                e.note_on(nota, vel);
            }
            let (l, _) = render_secs(&mut e, &s, 48_000.0, 0.5);
            for nota in [48u8, 55, 60, 64] {
                e.note_off(nota);
            }
            if paso >= 16 {
                cola.extend(l);
            }
        }
        (rms(&cola), e.auto_gain_db())
    }

    #[test]
    fn auto_gain_acerca_un_sonido_flojo_y_uno_fuerte_al_mismo_nivel() {
        let (c, _) = nivel_tocando(0.0, 0.25);
        let (d, _) = nivel_tocando(0.0, 1.0);
        let (a, ga) = nivel_tocando(0.6, 0.25);
        let (b, gb) = nivel_tocando(0.6, 1.0);
        let antes = (20.0 * (d / c).log10()).abs();
        let despues = (20.0 * (b / a).log10()).abs();
        assert!(despues < antes * 0.6, "AUTO GAIN no iguala: {antes:.1} dB antes, {despues:.1} dB después");
        // El flojo sube y el fuerte baja respecto de la ganancia unidad, dentro de los topes.
        assert!(ga > 1.0 && gb < ga, "ganancias {ga} y {gb}");
        assert!(ga <= 18.01 && gb >= -18.01);
    }

    #[test]
    fn auto_gain_apagado_no_cambia_nada() {
        let mut s = Settings::parts(true, true, true);
        let (a, _) = toca(&s, 60, 1.0);
        s.fx.auto_gain = 0.0;
        let (b, _) = toca(&s, 60, 1.0);
        assert_eq!(a, b);
    }

    #[test]
    fn spkr_comp_cambia_el_sonido_y_se_apaga_sin_dejar_rastro() {
        use super::fx::AmpSettings;
        let mut s = Settings::parts(false, true, false);
        let (base, _) = toca(&s, 60, 1.0);
        for kind in 0..3u8 {
            for comp in [false, true] {
                s.fx.amp = AmpSettings { on: true, kind, amount: 0.7, comp, ..AmpSettings::default() };
                let (x, y) = toca(&s, 60, 1.0);
                assert!(x.iter().chain(&y).all(|v| v.is_finite() && v.abs() <= 1.0001), "kind {kind} comp {comp}");
                assert!(x.iter().zip(&base).any(|(a, b)| (a - b).abs() > 1e-3), "kind {kind} no cambia nada");
            }
        }
        s.fx.amp.on = false;
        let (apagado, _) = toca(&s, 60, 1.0);
        assert_eq!(apagado, base);
    }
}
