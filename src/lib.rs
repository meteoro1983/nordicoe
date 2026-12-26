//! NORDICOe — adaptador CLAP (nih-plug). La lógica musical vive en `engine`; la interfaz,
//! inspirada en la disposición de un Nord Electro, en `ui`.

#[cfg(windows)]
#[macro_use]
mod idioma;
mod captura;
mod engine;
mod hub;
mod opcion_split;
mod midi_learn;
mod teclado73;
mod skin;

use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, widgets, EguiState};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

// ───────────────────────────── opciones enumeradas ─────────────────────────────

#[derive(Enum, PartialEq, Eq, Clone, Copy)]
enum VibMode {
    #[id = "v1"]
    #[name = "V1"]
    V1,
    #[id = "v2"]
    #[name = "V2"]
    V2,
    #[id = "v3"]
    #[name = "V3"]
    V3,
    #[id = "c1"]
    #[name = "C1"]
    C1,
    #[id = "c2"]
    #[name = "C2"]
    C2,
    #[id = "c3"]
    #[name = "C3"]
    C3,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy)]
enum RotaryChoice {
    #[id = "off"]
    #[name = "Apagado"]
    Off,
    #[id = "stop"]
    #[name = "Parado"]
    Stop,
    #[id = "slow"]
    #[name = "Lento"]
    Slow,
    #[id = "fast"]
    #[name = "Rápido"]
    Fast,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy)]
enum PianoChoice {
    #[id = "epiano"]
    #[name = "E. Piano"]
    EPiano,
    #[id = "clav"]
    #[name = "Clav"]
    Clav,
    #[id = "upright"]
    #[name = "Vertical"]
    Upright,
    #[id = "grand"]
    #[name = "Cola"]
    Grand,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy)]
enum EpKind {
    #[id = "rhodes"]
    #[name = "Rhodes"]
    Rhodes,
    #[id = "wurly"]
    #[name = "Wurlitzer"]
    Wurlitzer,
}

/// Zona del teclado de un canal (ZONE SELECT): LOWER (por defecto) o UPPER.
#[derive(Enum, PartialEq, Eq, Clone, Copy)]
enum ZonaChoice {
    #[id = "lo"]
    #[name = "Lower"]
    Lo,
    #[id = "up"]
    #[name = "Upper"]
    Up,
}

/// Los seis puntos de KB SPLIT del Nord (o apagado).
#[derive(Enum, PartialEq, Eq, Clone, Copy)]
enum SplitChoice {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "c3"]
    #[name = "C3"]
    C3,
    #[id = "f3"]
    #[name = "F3"]
    F3,
    #[id = "c4"]
    #[name = "C4"]
    C4,
    #[id = "f4"]
    #[name = "F4"]
    F4,
    #[id = "c5"]
    #[name = "C5"]
    C5,
    #[id = "f5"]
    #[name = "F5"]
    F5,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy)]
enum StringsChoice {
    #[id = "ensemble"]
    #[name = "Ensemble"]
    Ensemble,
    #[id = "synth"]
    #[name = "Synth"]
    Synth,
    #[id = "choir"]
    #[name = "Choir"]
    Choir,
    #[id = "orchestra"]
    #[name = "Orchestra"]
    Orchestra,
}

// ───────────────────────────── teclado de la interfaz ─────────────────────────────

/// Estado compartido entre la interfaz y el audio, sin bloqueos: la interfaz escribe qué teclas
/// del teclado en pantalla están apretadas (con velocidad) y el audio escribe qué notas suenan.
pub struct Keys {
    vel: Vec<AtomicU8>,
    /// Fuerza (0 = suelta) con la que se ve apretada cada tecla.
    lit: Vec<AtomicU8>,
    /// Cuenta los mensajes MIDI que entran: la interfaz hace parpadear el LED MIDI cuando cambia.
    midi: std::sync::atomic::AtomicU32,
    /// El Leslie está en (o yendo a) rápido: lo cambia la rueda de modulación, así que la
    /// interfaz lo lee del audio para mostrarlo.
    fast: AtomicBool,
    /// Ganancia que aplica AUTO GAIN, en centésimas de dB (la interfaz la muestra bajo la perilla).
    auto_gain_cdb: std::sync::atomic::AtomicI32,
    /// PANIC (columna REVERB): la interfaz lo pide y el audio corta notas y colas.
    panic: AtomicBool,
}

impl Keys {
    fn new() -> Self {
        Self {
            midi: std::sync::atomic::AtomicU32::new(0),
            fast: AtomicBool::new(false),
            auto_gain_cdb: std::sync::atomic::AtomicI32::new(0),
            panic: AtomicBool::new(false),
            vel: (0..128).map(|_| AtomicU8::new(0)).collect(),
            lit: (0..128).map(|_| AtomicU8::new(0)).collect(),
        }
    }
}

// ───────────────────────────── parámetros ─────────────────────────────

#[derive(Params)]
struct NordicoeParams {
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,

    #[id = "gain"]
    gain: FloatParam,

    // Canales: uno por motor, con ON, zona LO/UP (LO por defecto), octava y pedal de sustain.
    // Los canales encendidos suenan juntos y se mezclan con el LEVEL de cada panel.
    #[id = "organ_on"]
    organ_on: BoolParam,
    #[id = "organ_zone"]
    organ_zone: EnumParam<ZonaChoice>,
    #[id = "organ_oct"]
    organ_oct: IntParam,
    #[id = "organ_sust"]
    organ_sust: BoolParam,
    #[id = "piano_on"]
    piano_on: BoolParam,
    #[id = "piano_zone"]
    piano_zone: EnumParam<ZonaChoice>,
    #[id = "piano_oct"]
    piano_oct: IntParam,
    #[id = "piano_sust"]
    piano_sust: BoolParam,
    #[id = "sample_on"]
    sample_on: BoolParam,
    #[id = "sample_zone"]
    sample_zone: EnumParam<ZonaChoice>,
    #[id = "sample_oct"]
    sample_oct: IntParam,
    #[id = "sample_sust"]
    sample_sust: BoolParam,
    #[id = "kb_split"]
    kb_split: EnumParam<SplitChoice>,
    /// Registración clásica para debajo del split (0 = sin LOWER propio).
    #[id = "organ_lower"]
    organ_lower: IntParam,

    // Bibliotecas SF2: fuente de cada motor y panel del Sample Synth (DYNAMICS, FILTER VEL, ATTACK, DECAY/RELEASE)
    #[id = "organ_sf2"]
    organ_sf2: BoolParam,
    #[id = "piano_sf2"]
    piano_sf2: BoolParam,
    #[id = "sample_sf2"]
    sample_sf2: BoolParam,
    #[id = "ss_dyn"]
    ss_dyn: IntParam,
    #[id = "ss_fvel"]
    ss_fvel: BoolParam,
    #[id = "ss_att"]
    ss_att: FloatParam,
    #[id = "ss_dr"]
    ss_dr: FloatParam,
    #[id = "ss_skip"]
    ss_skip: BoolParam,
    /// Biblioteca elegida en cada motor («ruta|sonido»), para que la sesión del DAW la recuerde.
    #[persist = "lib-organ"]
    lib_organ: Arc<Mutex<String>>,
    #[persist = "lib-piano"]
    lib_piano: Arc<Mutex<String>>,
    #[persist = "lib-sample"]
    lib_sample: Arc<Mutex<String>>,
    /// Bibliotecas de las capas B y C de Piano y de Sample Synth.
    #[persist = "lib-piano-b"]
    lib_piano_b: Arc<Mutex<String>>,
    #[persist = "lib-piano-c"]
    lib_piano_c: Arc<Mutex<String>>,
    #[persist = "lib-sample-b"]
    lib_sample_b: Arc<Mutex<String>>,
    #[persist = "lib-sample-c"]
    lib_sample_c: Arc<Mutex<String>>,

    /// MIDI learn: enlaces mando → perilla (ver `midi_learn`).
    apr: Arc<midi_learn::Aprendiz>,

    // Órgano
    #[id = "organ_lvl"]
    organ_level: FloatParam,
    #[id = "db16"]
    db16: FloatParam,
    #[id = "db5_3"]
    db5_3: FloatParam,
    #[id = "db8"]
    db8: FloatParam,
    #[id = "db4"]
    db4: FloatParam,
    #[id = "db2_2_3"]
    db2_2_3: FloatParam,
    #[id = "db2"]
    db2: FloatParam,
    #[id = "db1_3_5"]
    db1_3_5: FloatParam,
    #[id = "db1_1_3"]
    db1_1_3: FloatParam,
    #[id = "db1"]
    db1: FloatParam,
    #[id = "vib_on"]
    vib_on: BoolParam,
    #[id = "vib_mode"]
    vib_mode: EnumParam<VibMode>,
    #[id = "perc_on"]
    perc_on: BoolParam,
    #[id = "perc_3rd"]
    perc_third: BoolParam,
    #[id = "perc_fast"]
    perc_fast: BoolParam,
    #[id = "perc_soft"]
    perc_soft: BoolParam,
    #[id = "click"]
    click: FloatParam,
    #[id = "leakage"]
    leakage: FloatParam,
    #[id = "rotary"]
    rotary: EnumParam<RotaryChoice>,
    #[id = "les_spread"]
    leslie_spread: FloatParam,
    #[id = "les_doppler"]
    leslie_doppler: FloatParam,
    #[id = "les_dry"]
    leslie_dry: FloatParam,
    #[id = "les_horn"]
    leslie_horn_eq: FloatParam,
    #[id = "fx_drive"]
    fx_drive: FloatParam,
    #[id = "fx_tone"]
    fx_tone: FloatParam,

    // Piano
    #[id = "piano_lvl"]
    piano_level: FloatParam,
    #[id = "piano_sel"]
    piano_sel: EnumParam<PianoChoice>,
    #[id = "ep_kind"]
    ep_kind: EnumParam<EpKind>,
    #[id = "pn_bright"]
    pn_bright: FloatParam,
    #[id = "pn_sustain"]
    pn_sustain: FloatParam,
    #[id = "pn_stringres"]
    pn_string_res: FloatParam,
    #[id = "pn_longrel"]
    pn_long_release: BoolParam,
    #[id = "pn_touch"]
    pn_touch: FloatParam,
    #[id = "ep_trem_d"]
    ep_trem_depth: FloatParam,
    #[id = "ep_trem_r"]
    ep_trem_rate: FloatParam,

    // Cuerdas (Sample Synth)
    #[id = "strings_lvl"]
    strings_level: FloatParam,
    #[id = "strings_sel"]
    strings_sel: EnumParam<StringsChoice>,
    #[id = "st_attack"]
    st_attack: FloatParam,
    #[id = "st_release"]
    st_release: FloatParam,
    #[id = "st_bright"]
    st_bright: FloatParam,
    #[id = "st_ens"]
    st_ensemble: FloatParam,
    // Sintetizador (tipo SYNTH del Sample Synth)
    #[id = "sy_wave"]
    sy_wave: IntParam,
    #[id = "sy_ctrl"]
    sy_ctrl: FloatParam,
    #[id = "sy_coarse"]
    sy_coarse: FloatParam,
    #[id = "sy_fine"]
    sy_fine: FloatParam,
    #[id = "sy_oatt"]
    sy_oatt: FloatParam,
    #[id = "sy_odec"]
    sy_odec: FloatParam,
    #[id = "sy_orel"]
    sy_orel: FloatParam,
    #[id = "sy_oamt"]
    sy_oamt: FloatParam,
    #[id = "sy_opitch"]
    sy_opitch: BoolParam,
    #[id = "sy_ftype"]
    sy_ftype: IntParam,
    #[id = "sy_cutoff"]
    sy_cutoff: FloatParam,
    #[id = "sy_reso"]
    sy_reso: FloatParam,
    #[id = "sy_track"]
    sy_track: IntParam,
    #[id = "sy_drive"]
    sy_drive: IntParam,
    #[id = "sy_famt"]
    sy_famt: FloatParam,
    #[id = "sy_fatt"]
    sy_fatt: FloatParam,
    #[id = "sy_fdec"]
    sy_fdec: FloatParam,
    #[id = "sy_frel"]
    sy_frel: FloatParam,
    #[id = "sy_fvel"]
    sy_fvel: BoolParam,
    #[id = "sy_aatt"]
    sy_aatt: FloatParam,
    #[id = "sy_adec"]
    sy_adec: FloatParam,
    #[id = "sy_arel"]
    sy_arel: FloatParam,
    #[id = "sy_avel"]
    sy_avel: IntParam,
    #[id = "sy_lfot"]
    sy_lfot: IntParam,
    #[id = "sy_lfos"]
    sy_lfos: IntParam,
    #[id = "sy_lfor"]
    sy_lfor: FloatParam,
    #[id = "sy_lfoa"]
    sy_lfoa: FloatParam,
    #[id = "sy_vibm"]
    sy_vibm: IntParam,
    #[id = "sy_vibr"]
    sy_vibr: FloatParam,
    #[id = "sy_viba"]
    sy_viba: FloatParam,
    #[id = "sy_glide"]
    sy_glide: FloatParam,
    #[id = "sy_mono"]
    sy_mono: IntParam,
    #[id = "sy_uni"]
    sy_uni: IntParam,
    #[id = "sy_arp"]
    sy_arp: BoolParam,
    #[id = "sy_arpd"]
    sy_arpd: IntParam,
    #[id = "sy_arpr"]
    sy_arpr: IntParam,
    #[id = "sy_bpm"]
    sy_bpm: FloatParam,
    // Editor del LCD (síntesis propia del Sample Synth)
    #[id = "mp_cut"]
    mp_cut: FloatParam,
    #[id = "mp_reso"]
    mp_reso: FloatParam,
    #[id = "mp_drive"]
    mp_drive: FloatParam,
    #[id = "mp_trem"]
    mp_trem: FloatParam,
    #[id = "mp_tvel"]
    mp_tvel: FloatParam,
    #[id = "mp_pan"]
    mp_pan: FloatParam,
    #[id = "mp_coro"]
    mp_coro: FloatParam,
    #[id = "mp_eqlo"]
    mp_eqlo: FloatParam,
    #[id = "mp_eqhi"]
    mp_eqhi: FloatParam,
    #[id = "ms_cut"]
    ms_cut: FloatParam,
    #[id = "ms_reso"]
    ms_reso: FloatParam,
    #[id = "ms_drive"]
    ms_drive: FloatParam,
    #[id = "ms_trem"]
    ms_trem: FloatParam,
    #[id = "ms_tvel"]
    ms_tvel: FloatParam,
    #[id = "ms_pan"]
    ms_pan: FloatParam,
    #[id = "ms_coro"]
    ms_coro: FloatParam,
    #[id = "ms_eqlo"]
    ms_eqlo: FloatParam,
    #[id = "ms_eqhi"]
    ms_eqhi: FloatParam,
    #[id = "og_pnorm"]
    og_pnorm: FloatParam,
    #[id = "og_psoft"]
    og_psoft: FloatParam,
    #[id = "og_pfast"]
    og_pfast: FloatParam,
    #[id = "og_pslow"]
    og_pslow: FloatParam,
    #[id = "og_pdrop"]
    og_pdrop: BoolParam,
    #[id = "og_cklen"]
    og_cklen: FloatParam,
    #[id = "og_ckcol"]
    og_ckcol: FloatParam,
    #[id = "og_sptype"]
    og_sptype: IntParam,
    #[id = "og_cab"]
    og_cab: FloatParam,
    #[id = "og_percloss"]
    og_percloss: FloatParam,
    #[id = "og_shape"]
    og_shape: FloatParam,
    #[id = "og_cond"]
    og_cond: FloatParam,
    #[id = "og_xtalk"]
    og_xtalk: FloatParam,
    #[id = "og_bounce"]
    og_bounce: FloatParam,
    #[id = "og_relclk"]
    og_relclk: FloatParam,
    #[id = "og_spring"]
    og_spring: FloatParam,
    #[id = "og_spdec"]
    og_spdec: FloatParam,
    #[id = "st_reg16"]
    st_reg16: FloatParam,
    #[id = "st_reg8"]
    st_reg8: FloatParam,
    #[id = "st_reg4"]
    st_reg4: FloatParam,
    #[id = "st_reso"]
    st_reso: FloatParam,
    #[id = "st_feg"]
    st_feg: FloatParam,
    #[id = "st_vfilt"]
    st_vfilt: FloatParam,
    #[id = "st_vibd"]
    st_vibd: FloatParam,
    #[id = "st_vibr"]
    st_vibr: FloatParam,
    #[id = "st_vibt"]
    st_vibt: FloatParam,
    #[id = "st_noise"]
    st_noise: FloatParam,
    #[id = "st_detune"]
    st_detune: FloatParam,
    #[id = "st_eqlo"]
    st_eqlo: FloatParam,
    #[id = "st_eqhi"]
    st_eqhi: FloatParam,

    // Efectos
    #[id = "eq_bass"]
    eq_bass: FloatParam,
    #[id = "eq_treble"]
    eq_treble: FloatParam,
    #[id = "dly_on"]
    delay_on: BoolParam,
    #[id = "rev_on"]
    rev_on: BoolParam,
    #[id = "dly_mix"]
    delay_mix: FloatParam,
    #[id = "dly_time"]
    delay_time: FloatParam,
    #[id = "dly_fb"]
    delay_feedback: FloatParam,
    #[id = "rev_mix"]
    rev_mix: FloatParam,
    #[id = "rev_size"]
    rev_size: FloatParam,
    // Módulo DRIVE híbrido (válvula / MOSFET)
    #[id = "drv_on"]
    drv_on: BoolParam,
    #[id = "drv_drive"]
    drv_drive: FloatParam,
    #[id = "drv_tone"]
    drv_tone: FloatParam,
    #[id = "drv_level"]
    drv_level: FloatParam,
    #[id = "amp_kind"]
    amp_kind: IntParam,
    #[id = "amp_comp"]
    amp_comp: BoolParam,
    #[id = "amp_src"]
    amp_src: IntParam,
    // EFFECT 1 / EFFECT 2 (columnas de EFFECTS)
    #[id = "fx1_on"]
    fx1_on: BoolParam,
    #[id = "fx1_kind"]
    fx1_kind: IntParam,
    #[id = "fx1_rate"]
    fx1_rate: FloatParam,
    #[id = "fx1_ctrl"]
    fx1_ctrl: BoolParam,
    #[id = "fx1_src"]
    fx1_src: IntParam,
    #[id = "fx2_on"]
    fx2_on: BoolParam,
    #[id = "fx2_kind"]
    fx2_kind: IntParam,
    #[id = "fx2_rate"]
    fx2_rate: FloatParam,
    #[id = "fx2_deep"]
    fx2_deep: BoolParam,
    #[id = "fx2_src"]
    fx2_src: IntParam,
    #[id = "dly_src"]
    delay_src: IntParam,
    #[id = "dly_pp"]
    delay_pp: BoolParam,
    #[id = "rev_tipo"]
    rev_tipo: IntParam,
    #[id = "rev_bright"]
    rev_bright: BoolParam,
    // Leslie también sobre el piano y el sample
    #[id = "amp_rot"]
    amp_rot: BoolParam,
    // Cuarta perilla del MIXER y perilla de velocity del panel PROGRAM
    #[id = "auto_gain"]
    auto_gain: FloatParam,
    #[id = "vel_sens"]
    vel_sens: FloatParam,
    // Mixer de capas dentro de Piano y de Sample Synth (A = la fuente de siempre, B y C = bibliotecas extra)
    // Rack FX del órgano LIBRARY
    #[id = "rk_age"]
    rk_age: FloatParam,
    #[id = "rk_wow"]
    rk_wow: FloatParam,
    #[id = "rk_hum"]
    rk_hum: FloatParam,
    #[id = "rk_expr"]
    rk_expr: FloatParam,
    #[id = "rk_pre"]
    rk_pre: IntParam,
    #[id = "og_capa_a"]
    og_capa_a: FloatParam,
    #[id = "og_capa_b"]
    og_capa_b: FloatParam,
    #[id = "og_capa_c"]
    og_capa_c: FloatParam,
    #[persist = "lib-organ-b"]
    lib_organ_b: Arc<Mutex<String>>,
    #[persist = "lib-organ-c"]
    lib_organ_c: Arc<Mutex<String>>,
    #[id = "pn_capa_a"]
    pn_capa_a: FloatParam,
    #[id = "pn_capa_b"]
    pn_capa_b: FloatParam,
    #[id = "pn_capa_c"]
    pn_capa_c: FloatParam,
    #[id = "sm_capa_a"]
    sm_capa_a: FloatParam,
    #[id = "sm_capa_b"]
    sm_capa_b: FloatParam,
    #[id = "sm_capa_c"]
    sm_capa_c: FloatParam,
}

fn drawbar_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 8.0 }).with_step_size(1.0)
}

/// Perilla 0..1 que se lee de 0 a 10, como en el Nord.
fn diez_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 }).with_value_to_string(Arc::new(|v| format!("{:.1}", v * 10.0)))
}

/// Entero con signo en pasos de a uno, de -`tope` a +`tope`.
fn paso_param(name: &str, default: f32, tope: f32, unidad: &'static str) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: -tope, max: tope })
        .with_step_size(1.0)
        .with_value_to_string(Arc::new(move |v| format!("{:+.0}{unidad}", v)))
}

/// Tiempo de envolvente, de 0,5 ms a 45 s; en las caídas el máximo se lee INF (sostiene).
fn env_param(name: &str, default: f32, caida: bool) -> FloatParam {
    use engine::synth::{DECAY_INF, T_MAX, T_MIN};
    FloatParam::new(name, default, FloatRange::Skewed { min: T_MIN, max: T_MAX, factor: FloatRange::skew_factor(-2.6) }).with_value_to_string(Arc::new(move |v| {
        if caida && v >= DECAY_INF {
            "INF".to_string()
        } else if v < 1.0 {
            format!("{:.0} ms", v * 1000.0)
        } else {
            format!("{v:.2} s")
        }
    }))
}

/// Frecuencia de corte, repartida por octavas.
fn corte_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min: 14.0, max: 21_000.0, factor: FloatRange::skew_factor(-2.3) })
        .with_value_to_string(Arc::new(|v| if v < 1000.0 { format!("{v:.0} Hz") } else { format!("{:.1} kHz", v / 1000.0) }))
}

fn unit_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// Perilla 0..1 que se lee en dB (0,5 = plano, ±9 dB).
fn eq_unit_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(|v| format!("{:+.1} dB", (v - 0.5) * 18.0)))
}

fn seconds_param(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-1.5) }).with_unit(" s")
}

fn db_gain_param(name: &str, default_db: f32, min_db: f32, max_db: f32) -> FloatParam {
    FloatParam::new(
        name,
        util::db_to_gain(default_db),
        FloatRange::Skewed {
            min: util::db_to_gain(min_db),
            max: util::db_to_gain(max_db),
            factor: FloatRange::gain_skew_factor(min_db, max_db),
        },
    )
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
    .with_string_to_value(formatters::s2v_f32_gain_to_db())
}

fn eq_param(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: -12.0, max: 12.0 })
        .with_unit(" dB")
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for NordicoeParams {
    fn default() -> Self {
        let d = engine::Settings::default();
        Self {
            editor_state: {
                let _ = opcion_split::habilitado();
                EguiState::from_size(ui::ventana().0, ui::ventana().1)
            },
            gain: db_gain_param("Master", -3.0, -40.0, 6.0).with_smoother(SmoothingStyle::Logarithmic(30.0)),

            organ_on: BoolParam::new(tr!("Órgano: on", "Organ: on"), true),
            organ_zone: EnumParam::new(tr!("Órgano: zona", "Organ: zone"), ZonaChoice::Lo),
            organ_oct: IntParam::new(tr!("Órgano: octava", "Organ: octave"), 0, IntRange::Linear { min: -2, max: 2 }),
            organ_sust: BoolParam::new(tr!("Órgano: pedal de sustain", "Organ: sustain pedal"), true),
            piano_on: BoolParam::new("Piano: on", false),
            piano_zone: EnumParam::new(tr!("Piano: zona", "Piano: zone"), ZonaChoice::Lo),
            piano_oct: IntParam::new(tr!("Piano: octava", "Piano: octave"), 0, IntRange::Linear { min: -2, max: 2 }),
            piano_sust: BoolParam::new(tr!("Piano: pedal de sustain", "Piano: sustain pedal"), true),
            sample_on: BoolParam::new("Sample: on", false),
            sample_zone: EnumParam::new(tr!("Sample: zona", "Sample: zone"), ZonaChoice::Lo),
            sample_oct: IntParam::new(tr!("Sample: octava", "Sample: octave"), 0, IntRange::Linear { min: -2, max: 2 }),
            sample_sust: BoolParam::new(tr!("Sample: pedal de sustain", "Sample: sustain pedal"), true),
            kb_split: EnumParam::new("KB split", SplitChoice::Off),
            organ_lower: IntParam::new(tr!("Órgano: LOWER", "Organ: LOWER"), 0, IntRange::Linear { min: 0, max: 9 }),

            organ_sf2: BoolParam::new(tr!("Órgano: usar biblioteca", "Organ: use library"), false),
            piano_sf2: BoolParam::new(tr!("Piano: usar biblioteca", "Piano: use library"), true),
            sample_sf2: BoolParam::new(tr!("Sample: usar biblioteca", "Sample: use library"), false),
            ss_dyn: IntParam::new("Sample: dynamics", 3, IntRange::Linear { min: 0, max: 3 }),
            ss_fvel: BoolParam::new("Sample: filter vel", false),
            ss_skip: BoolParam::new(tr!("Sample: sin ataque", "Sample: no attack"), false),
            ss_att: unit_param("Sample: attack", 0.0),
            // 0,5 (las 12 en punto) = sustain; a la izquierda decae, a la derecha alarga la caída al soltar.
            ss_dr: unit_param("Sample: decay/release", 0.5),
            lib_organ: Arc::new(Mutex::new(String::new())),
            lib_piano: Arc::new(Mutex::new(String::new())),
            lib_sample: Arc::new(Mutex::new(String::new())),
            lib_piano_b: Arc::new(Mutex::new(String::new())),
            lib_piano_c: Arc::new(Mutex::new(String::new())),
            lib_sample_b: Arc::new(Mutex::new(String::new())),
            lib_sample_c: Arc::new(Mutex::new(String::new())),
            apr: Arc::new(midi_learn::Aprendiz::nuevo()),

            organ_level: db_gain_param(tr!("Órgano: nivel", "Organ: level"), 0.0, -24.0, 6.0),
            db16: drawbar_param("16'", d.organ.drawbars[0] * 8.0),
            db5_3: drawbar_param("5 1/3'", d.organ.drawbars[1] * 8.0),
            db8: drawbar_param("8'", d.organ.drawbars[2] * 8.0),
            db4: drawbar_param("4'", d.organ.drawbars[3] * 8.0),
            db2_2_3: drawbar_param("2 2/3'", d.organ.drawbars[4] * 8.0),
            db2: drawbar_param("2'", d.organ.drawbars[5] * 8.0),
            db1_3_5: drawbar_param("1 3/5'", d.organ.drawbars[6] * 8.0),
            db1_1_3: drawbar_param("1 1/3'", d.organ.drawbars[7] * 8.0),
            db1: drawbar_param("1'", d.organ.drawbars[8] * 8.0),
            vib_on: BoolParam::new("Vibrato", false),
            vib_mode: EnumParam::new(tr!("Vibrato: modo", "Vibrato: mode"), VibMode::C3),
            perc_on: BoolParam::new(tr!("Percusión", "Percussion"), d.organ.perc_on),
            perc_third: BoolParam::new(tr!("Percusión 3ª", "Percussion 3rd"), d.organ.perc_third),
            perc_fast: BoolParam::new(tr!("Percusión rápida", "Fast percussion"), d.organ.perc_fast),
            perc_soft: BoolParam::new(tr!("Percusión suave", "Soft percussion"), d.organ.perc_soft),
            click: unit_param("Click", d.organ.click),
            leakage: unit_param(tr!("Fuga", "Leakage"), d.organ.leakage),
            rotary: EnumParam::new("Leslie", RotaryChoice::Slow),
            leslie_spread: unit_param(tr!("Leslie: separación de micrófonos", "Leslie: mic spread"), d.fx.mic_spread),
            leslie_doppler: unit_param(tr!("Leslie: Doppler", "Leslie: Doppler"), d.fx.doppler),
            leslie_dry: unit_param(tr!("Leslie: fuga del seco", "Leslie: dry leak"), d.fx.dry_leak),
            leslie_horn_eq: FloatParam::new(tr!("Leslie: brillo de bocina", "Leslie: horn brightness"), d.fx.horn_eq, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            fx_drive: unit_param(tr!("Saturación", "Saturation"), d.fx.drive),
            fx_tone: unit_param(tr!("Tono", "Tone"), d.fx.tone),

            piano_level: db_gain_param(tr!("Piano: nivel", "Piano: level"), 0.0, -24.0, 6.0),
            piano_sel: EnumParam::new(tr!("Piano: tipo", "Piano: type"), PianoChoice::Grand),
            ep_kind: EnumParam::new(tr!("E. Piano: modelo", "E. Piano: model"), EpKind::Rhodes),
            pn_bright: unit_param(tr!("Piano: brillo", "Piano: brightness"), d.piano.brightness),
            pn_sustain: FloatParam::new(tr!("Piano: duración", "Piano: decay"), d.piano.sustain_time, FloatRange::Linear { min: 0.5, max: 1.6 })
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            // 0,5 = nivel normal de la resonancia por simpatía (el motor la duplica: 0..2).
            pn_string_res: unit_param(tr!("Piano: resonancia de cuerdas", "Piano: string resonance"), 0.5),
            pn_long_release: BoolParam::new(tr!("Piano: release largo", "Piano: long release"), d.piano.long_release),
            pn_touch: unit_param(tr!("Piano: toque", "Piano: touch"), d.piano.touch),
            ep_trem_depth: unit_param(tr!("Trémolo", "Tremolo"), 0.3),
            ep_trem_rate: FloatParam::new(tr!("Trémolo: velocidad", "Tremolo: speed"), d.epiano.tremolo_rate, FloatRange::Linear { min: 0.5, max: 10.0 })
                .with_unit(" Hz"),

            strings_level: db_gain_param(tr!("Cuerdas: nivel", "Strings: level"), 0.0, -24.0, 6.0),
            strings_sel: EnumParam::new(tr!("Cuerdas: tipo", "Strings: type"), StringsChoice::Ensemble),
            st_attack: seconds_param(tr!("Ataque", "Attack"), d.strings.attack, 0.01, 3.0),
            st_release: seconds_param(tr!("Suelta", "Release"), d.strings.release, 0.05, 4.0),
            st_bright: unit_param(tr!("Brillo", "Brightness"), d.strings.bright),
            st_ensemble: unit_param("Ensemble", d.strings.ensemble),
            mp_cut: unit_param(tr!("Piano: Corte", "Piano: Cutoff"), d.mold_piano.corte),
            mp_reso: unit_param(tr!("Piano: Resonancia", "Piano: Resonance"), d.mold_piano.reso),
            mp_drive: unit_param(tr!("Piano: Saturación", "Piano: Saturation"), d.mold_piano.drive),
            mp_trem: unit_param(tr!("Piano: Trémolo", "Piano: Tremolo"), d.mold_piano.trem),
            mp_tvel: unit_param(tr!("Piano: Trémolo velocidad", "Piano: Tremolo speed"), d.mold_piano.trem_vel),
            mp_pan: unit_param("Piano: Autopan", d.mold_piano.pan),
            mp_coro: unit_param(tr!("Piano: Coro", "Piano: Chorus"), d.mold_piano.coro),
            mp_eqlo: eq_unit_param(tr!("Piano: EQ graves", "Piano: EQ low"), d.mold_piano.eq_lo),
            mp_eqhi: eq_unit_param(tr!("Piano: EQ agudos", "Piano: EQ high"), d.mold_piano.eq_hi),
            ms_cut: unit_param(tr!("Sample: Corte", "Sample: Cutoff"), d.mold_sample.corte),
            ms_reso: unit_param(tr!("Sample: Resonancia", "Sample: Resonance"), d.mold_sample.reso),
            ms_drive: unit_param(tr!("Sample: Saturación", "Sample: Saturation"), d.mold_sample.drive),
            ms_trem: unit_param(tr!("Sample: Trémolo", "Sample: Tremolo"), d.mold_sample.trem),
            ms_tvel: unit_param(tr!("Sample: Trémolo velocidad", "Sample: Tremolo speed"), d.mold_sample.trem_vel),
            ms_pan: unit_param("Sample: Autopan", d.mold_sample.pan),
            ms_coro: unit_param(tr!("Sample: Coro", "Sample: Chorus"), d.mold_sample.coro),
            ms_eqlo: eq_unit_param(tr!("Sample: EQ graves", "Sample: EQ low"), d.mold_sample.eq_lo),
            ms_eqhi: eq_unit_param(tr!("Sample: EQ agudos", "Sample: EQ high"), d.mold_sample.eq_hi),
            og_pnorm: unit_param(tr!("Órgano: percusión nivel NORMAL", "Organ: percussion level NORMAL"), d.organ.perc_norm),
            og_psoft: unit_param(tr!("Órgano: percusión nivel SOFT", "Organ: percussion level SOFT"), d.organ.perc_soft_lvl),
            og_pfast: unit_param(tr!("Órgano: percusión tiempo rápido", "Organ: percussion fast time"), d.organ.perc_fast_t),
            og_pslow: unit_param(tr!("Órgano: percusión tiempo lento", "Organ: percussion slow time"), d.organ.perc_slow_t),
            og_pdrop: BoolParam::new(tr!("Órgano: la percusión anula el 1'", "Organ: percussion mutes the 1'"), d.organ.perc_drop),
            og_cklen: unit_param(tr!("Órgano: duración del click", "Organ: click length"), d.organ.click_len),
            og_ckcol: unit_param(tr!("Órgano: color del click", "Organ: click color"), d.organ.click_color),
            og_sptype: IntParam::new(tr!("Órgano: tipo de resorte", "Organ: spring type"), 0, IntRange::Linear { min: 0, max: 2 }),
            og_cab: unit_param(tr!("Órgano: gabinete medido (CAB IR)", "Organ: measured cabinet (CAB IR)"), d.fx.cab_ir),
            og_percloss: unit_param(tr!("Órgano: pérdida con percusión", "Organ: percussion loudness loss"), d.organ.perc_loss),
            og_shape: unit_param(tr!("Órgano: forma del generador", "Organ: generator shape"), d.organ.gen_shape),
            og_cond: unit_param(tr!("Órgano: condición del generador", "Organ: generator condition"), d.organ.gen_cond),
            og_xtalk: unit_param(tr!("Órgano: crosstalk", "Organ: crosstalk"), d.organ.crosstalk),
            og_bounce: unit_param(tr!("Órgano: rebote de contactos", "Organ: contact bounce"), d.organ.bounce),
            og_relclk: unit_param(tr!("Órgano: click de suelta", "Organ: release click"), d.organ.rel_click),
            og_spring: unit_param(tr!("Órgano: resorte", "Organ: spring"), d.fx.spring),
            og_spdec: unit_param(tr!("Órgano: resorte duración", "Organ: spring decay"), d.fx.spring_decay),
            sy_wave: IntParam::new(tr!("Synth: onda", "Synth: wave"), d.synth.wave as i32, IntRange::Linear { min: 0, max: engine::synth::ONDAS.len() as i32 - 1 }).with_value_to_string(Arc::new(|v| engine::synth::ONDAS[v as usize].to_string())),
            sy_ctrl: diez_param(tr!("Synth: timbre", "Synth: timbre"), d.synth.ctrl),
            sy_coarse: paso_param(tr!("Synth: semitonos", "Synth: semitones"), d.synth.coarse, 24.0, " semi"),
            sy_fine: paso_param("Synth: cents", d.synth.fine, 50.0, " cent"),
            sy_oatt: env_param(tr!("Synth: osc ataque", "Synth: osc attack"), d.synth.osc_attack, false),
            sy_odec: env_param(tr!("Synth: osc caída", "Synth: osc decay"), d.synth.osc_decay, true),
            sy_orel: env_param(tr!("Synth: osc suelta", "Synth: osc release"), d.synth.osc_release, false),
            sy_oamt: paso_param(tr!("Synth: osc envolvente", "Synth: osc envelope"), d.synth.osc_amount * 100.0, 100.0, " %"),
            sy_opitch: BoolParam::new(tr!("Synth: envolvente a la altura", "Synth: envelope to pitch"), d.synth.osc_to_pitch),
            sy_ftype: IntParam::new(tr!("Synth: tipo de filtro", "Synth: filter type"), d.synth.filter as i32, IntRange::Linear { min: 0, max: 5 }).with_value_to_string(Arc::new(|v| engine::synth::FILTROS[v as usize].to_string())),
            sy_cutoff: corte_param(tr!("Synth: corte", "Synth: cutoff"), d.synth.cutoff),
            sy_reso: diez_param(tr!("Synth: resonancia", "Synth: resonance"), d.synth.reso),
            sy_track: IntParam::new(tr!("Synth: seguimiento", "Synth: key tracking"), d.synth.track as i32, IntRange::Linear { min: 0, max: 3 }).with_value_to_string(Arc::new(|v| engine::synth::SEGUIMIENTO[v as usize].to_string())),
            sy_drive: IntParam::new("Synth: drive", d.synth.drive as i32, IntRange::Linear { min: 0, max: 3 }),
            sy_famt: diez_param(tr!("Synth: filtro envolvente", "Synth: filter envelope"), d.synth.filter_amount),
            sy_fatt: env_param(tr!("Synth: filtro ataque", "Synth: filter attack"), d.synth.filter_attack, false),
            sy_fdec: env_param(tr!("Synth: filtro caída", "Synth: filter decay"), d.synth.filter_decay, true),
            sy_frel: env_param(tr!("Synth: filtro suelta", "Synth: filter release"), d.synth.filter_release, false),
            sy_fvel: BoolParam::new(tr!("Synth: fuerza al filtro", "Synth: velocity to filter"), d.synth.filter_vel),
            sy_aatt: env_param(tr!("Synth: ataque", "Synth: attack"), d.synth.amp_attack, false),
            sy_adec: env_param(tr!("Synth: caída", "Synth: decay"), d.synth.amp_decay, true),
            sy_arel: env_param(tr!("Synth: suelta", "Synth: release"), d.synth.amp_release, false),
            sy_avel: IntParam::new(tr!("Synth: fuerza al volumen", "Synth: velocity to volume"), d.synth.amp_vel as i32, IntRange::Linear { min: 0, max: 3 }),
            sy_lfot: IntParam::new(tr!("Synth: LFO destino", "Synth: LFO target"), d.synth.lfo_target as i32, IntRange::Linear { min: 0, max: engine::synth::LFO_DESTINOS.len() as i32 - 1 }).with_value_to_string(Arc::new(|v| engine::synth::LFO_DESTINOS[v as usize].to_string())),
            sy_lfos: IntParam::new(tr!("Synth: LFO forma", "Synth: LFO shape"), d.synth.lfo_shape as i32, IntRange::Linear { min: 0, max: engine::synth::LFO_FORMAS.len() as i32 - 1 }).with_value_to_string(Arc::new(|v| engine::synth::LFO_FORMAS[v as usize].to_string())),
            sy_lfor: FloatParam::new(tr!("Synth: LFO velocidad", "Synth: LFO rate"), d.synth.lfo_rate, FloatRange::Skewed { min: 0.05, max: 20.0, factor: FloatRange::skew_factor(-1.6) }).with_value_to_string(Arc::new(|v| format!("{v:.2} Hz"))),
            sy_lfoa: diez_param(tr!("Synth: LFO cantidad", "Synth: LFO amount"), d.synth.lfo_amount),
            sy_vibm: IntParam::new("Synth: vibrato", d.synth.vib_mode as i32, IntRange::Linear { min: 0, max: engine::synth::VIB_MODOS.len() as i32 - 1 }).with_value_to_string(Arc::new(|v| engine::synth::VIB_MODOS[v as usize].to_string())),
            sy_vibr: FloatParam::new(tr!("Synth: vibrato velocidad", "Synth: vibrato rate"), d.synth.vib_rate, FloatRange::Linear { min: 3.0, max: 9.0 }).with_value_to_string(Arc::new(|v| format!("{v:.1} Hz"))),
            sy_viba: diez_param(tr!("Synth: vibrato cantidad", "Synth: vibrato depth"), d.synth.vib_amount),
            sy_glide: diez_param("Synth: glide", d.synth.glide),
            sy_mono: IntParam::new(tr!("Synth: teclado", "Synth: keyboard"), d.synth.mono as i32, IntRange::Linear { min: 0, max: engine::synth::MODOS.len() as i32 - 1 }).with_value_to_string(Arc::new(|v| engine::synth::MODOS[v as usize].to_string())),
            sy_uni: IntParam::new(tr!("Synth: unísono", "Synth: unison"), d.synth.unison as i32, IntRange::Linear { min: 0, max: 3 }),
            sy_arp: BoolParam::new(tr!("Synth: arpegiador", "Synth: arpeggiator"), d.synth.arp_on),
            sy_arpd: IntParam::new(tr!("Synth: arpegio dirección", "Synth: arpeggio direction"), d.synth.arp_dir as i32, IntRange::Linear { min: 0, max: engine::synth::ARP_DIRECCIONES.len() as i32 - 1 }).with_value_to_string(Arc::new(|v| engine::synth::ARP_DIRECCIONES[v as usize].to_string())),
            sy_arpr: IntParam::new(tr!("Synth: arpegio octavas", "Synth: arpeggio octaves"), d.synth.arp_range as i32, IntRange::Linear { min: 1, max: 4 }),
            sy_bpm: FloatParam::new(tr!("Synth: arpegio tempo", "Synth: arpeggio tempo"), d.synth.arp_bpm, FloatRange::Linear { min: 40.0, max: 240.0 }).with_step_size(1.0).with_value_to_string(Arc::new(|v| format!("{v:.0} BPM"))),
            st_reg16: unit_param(tr!("Cuerdas: 16'", "Strings: 16'"), d.strings.reg16),
            st_reg8: unit_param(tr!("Cuerdas: 8'", "Strings: 8'"), d.strings.reg8),
            st_reg4: unit_param(tr!("Cuerdas: 4'", "Strings: 4'"), d.strings.reg4),
            st_reso: unit_param(tr!("Cuerdas: resonancia", "Strings: resonance"), d.strings.reso),
            st_feg: unit_param(tr!("Cuerdas: EG de filtro", "Strings: filter EG"), d.strings.feg),
            st_vfilt: unit_param(tr!("Cuerdas: fuerza al filtro", "Strings: velocity to filter"), d.strings.vel_filter),
            st_vibd: unit_param(tr!("Cuerdas: vibrato", "Strings: vibrato"), d.strings.vib_depth),
            st_vibr: unit_param(tr!("Cuerdas: vibrato velocidad", "Strings: vibrato rate"), d.strings.vib_rate),
            st_vibt: unit_param(tr!("Cuerdas: vibrato retardo", "Strings: vibrato delay"), d.strings.vib_delay),
            st_noise: unit_param(tr!("Cuerdas: ruido de arco", "Strings: bow noise"), d.strings.bow_noise),
            st_detune: unit_param(tr!("Cuerdas: desafinación", "Strings: detune"), d.strings.detune),
            st_eqlo: eq_unit_param(tr!("Cuerdas: EQ graves", "Strings: EQ low"), d.strings.eq_lo),
            st_eqhi: eq_unit_param(tr!("Cuerdas: EQ agudos", "Strings: EQ high"), d.strings.eq_hi),

            eq_bass: eq_param(tr!("Graves", "Bass")),
            eq_treble: eq_param(tr!("Agudos", "Treble")),
            delay_on: BoolParam::new("Delay: on", true),
            rev_on: BoolParam::new("Reverb: on", true),
            delay_mix: unit_param(tr!("Delay: mezcla", "Delay: mix"), 0.0),
            delay_time: seconds_param(tr!("Delay: tiempo", "Delay: time"), d.fx.delay_time, 0.05, 1.0),
            delay_feedback: unit_param(tr!("Delay: repeticiones", "Delay: repeats"), d.fx.delay_feedback),
            rev_mix: unit_param(tr!("Reverb: mezcla", "Reverb: mix"), d.fx.reverb_mix),
            rev_size: unit_param(tr!("Reverb: tamaño", "Reverb: size"), d.fx.reverb_size),
            drv_on: BoolParam::new("Drive: on", false),
            drv_drive: unit_param(tr!("Drive: ganancia", "Drive: gain"), d.fx.amp.amount),
            drv_tone: unit_param(tr!("Drive: tono", "Drive: tone"), d.fx.amp.tone),
            drv_level: unit_param(tr!("Drive: nivel", "Drive: level"), d.fx.amp.level),
            amp_kind: IntParam::new(tr!("Ampli: modelo", "Amp: model"), 0, IntRange::Linear { min: 0, max: 2 }),
            amp_comp: BoolParam::new(tr!("Ampli: compresor", "Amp: compressor"), false),
            amp_src: IntParam::new(tr!("Ampli: fuente", "Amp: source"), 7, IntRange::Linear { min: 1, max: 7 }),
            fx1_on: BoolParam::new(tr!("Efecto 1: on", "Effect 1: on"), false),
            fx1_kind: IntParam::new(tr!("Efecto 1: tipo", "Effect 1: type"), 0, IntRange::Linear { min: 0, max: 5 }),
            fx1_rate: unit_param(tr!("Efecto 1: velocidad", "Effect 1: speed"), 0.5),
            fx1_ctrl: BoolParam::new(tr!("Efecto 1: pedal de control", "Effect 1: control pedal"), false),
            fx1_src: IntParam::new(tr!("Efecto 1: fuente", "Effect 1: source"), 7, IntRange::Linear { min: 1, max: 7 }),
            fx2_on: BoolParam::new("Efecto 2: on", false),
            fx2_kind: IntParam::new(tr!("Efecto 2: tipo", "Effect 2: type"), 0, IntRange::Linear { min: 0, max: 5 }),
            fx2_rate: unit_param(tr!("Efecto 2: velocidad", "Effect 2: speed"), 0.5),
            fx2_deep: BoolParam::new(tr!("Efecto 2: profundo", "Effect 2: deep"), false),
            fx2_src: IntParam::new(tr!("Efecto 2: fuente", "Effect 2: source"), 7, IntRange::Linear { min: 1, max: 7 }),
            delay_src: IntParam::new(tr!("Delay: fuente", "Delay: source"), 7, IntRange::Linear { min: 1, max: 7 }),
            delay_pp: BoolParam::new("Delay: ping pong", true),
            rev_tipo: IntParam::new(tr!("Reverb: tipo", "Reverb: type"), 1, IntRange::Linear { min: 0, max: 2 }),
            rev_bright: BoolParam::new("Reverb: bright", false),
            amp_rot: BoolParam::new(tr!("Ampli: rotary", "Amp: rotary"), false),
            auto_gain: unit_param("Auto gain", 0.0),
            vel_sens: unit_param("Velocity", 0.5),
            rk_age: unit_param("Rack: AGE", 0.0),
            rk_wow: unit_param("Rack: WOW", 0.0),
            rk_hum: unit_param("Rack: HUM", 0.0),
            rk_expr: unit_param(tr!("Rack: EXPR", "Rack: preamp type"), 1.0),
            rk_pre: IntParam::new("Rack: tipo de preamp", 0, IntRange::Linear { min: 0, max: 2 }),
            og_capa_a: unit_param(tr!("Órgano: capa A", "Organ: layer A"), 1.0),
            og_capa_b: unit_param(tr!("Órgano: capa B", "Organ: layer B"), 1.0),
            og_capa_c: unit_param(tr!("Órgano: capa C", "Organ: layer C"), 1.0),
            lib_organ_b: Arc::new(Mutex::new(String::new())),
            lib_organ_c: Arc::new(Mutex::new(String::new())),
            pn_capa_a: unit_param(tr!("Piano: capa A", "Piano: layer A"), 1.0),
            pn_capa_b: unit_param(tr!("Piano: capa B", "Piano: layer B"), 1.0),
            pn_capa_c: unit_param(tr!("Piano: capa C", "Piano: layer C"), 1.0),
            sm_capa_a: unit_param(tr!("Sample: capa A", "Sample: layer A"), 1.0),
            sm_capa_b: unit_param(tr!("Sample: capa B", "Sample: layer B"), 1.0),
            sm_capa_c: unit_param(tr!("Sample: capa C", "Sample: layer C"), 1.0),
        }
    }
}

impl NordicoeParams {
    /// Pasa los valores actuales de los parámetros al formato que entiende el motor.
    /// Valor de una perilla: si un mando MIDI enlazado la está moviendo y todavía no pasó al parámetro real, manda el mando.
    fn vf(&self, p: &FloatParam) -> f32 {
        match self.apr.sobre(p.as_ptr()) {
            Some(n) => p.preview_plain(n),
            None => p.value(),
        }
    }

    fn settings(&self) -> engine::Settings {
        use engine::{epiano, fx, organ, piano, strings, Parte, PianoSel, Settings, Split, Zona};
        let zona = |z: ZonaChoice| match z {
            ZonaChoice::Lo => Zona::Lo,
            ZonaChoice::Up => Zona::Up,
        };
        let vibrato = if self.vib_on.value() { self.vib_mode.value() as u8 + 1 } else { 0 };
        Settings {
            capas: [[self.vf(&self.pn_capa_a), self.vf(&self.pn_capa_b), self.vf(&self.pn_capa_c)], [self.vf(&self.sm_capa_a), self.vf(&self.sm_capa_b), self.vf(&self.sm_capa_c)], [self.vf(&self.og_capa_a), self.vf(&self.og_capa_b), self.vf(&self.og_capa_c)]],
            motores: [
                Parte { on: self.organ_on.value(), zona: zona(self.organ_zone.value()), octava: self.organ_oct.value() as i8, sust: self.organ_sust.value() },
                Parte { on: self.piano_on.value(), zona: zona(self.piano_zone.value()), octava: self.piano_oct.value() as i8, sust: self.piano_sust.value() },
                Parte { on: self.sample_on.value(), zona: zona(self.sample_zone.value()), octava: self.sample_oct.value() as i8, sust: self.sample_sust.value() },
            ],
            kb_split: match if opcion_split::habilitado() { self.kb_split.value() } else { SplitChoice::Off } {
                SplitChoice::Off => None,
                SplitChoice::C3 => Some(Split::C3),
                SplitChoice::F3 => Some(Split::F3),
                SplitChoice::C4 => Some(Split::C4),
                SplitChoice::F4 => Some(Split::F4),
                SplitChoice::C5 => Some(Split::C5),
                SplitChoice::F5 => Some(Split::F5),
            },
            organ_lower: ui::registracion_lower(self.organ_lower.value()),
            organ_sf2: self.organ_sf2.value(),
            piano_sf2: self.piano_sf2.value(),
            sample_sf2: self.sample_sf2.value(),
            sf2: engine::sampler::Controles {
                dinamica: self.ss_dyn.value() as u8,
                filtro_vel: self.ss_fvel.value(),
                ataque: self.vf(&self.ss_att),
                decay_release: self.vf(&self.ss_dr),
                sin_ataque: self.ss_skip.value(),
            },
            piano_sel: match self.piano_sel.value() {
                PianoChoice::EPiano => PianoSel::EPiano,
                PianoChoice::Clav => PianoSel::Clav,
                PianoChoice::Upright => PianoSel::Upright,
                PianoChoice::Grand => PianoSel::Grand,
            },
            organ: organ::Settings {
                drawbars: [
                    self.vf(&self.db16),
                    self.vf(&self.db5_3),
                    self.vf(&self.db8),
                    self.vf(&self.db4),
                    self.vf(&self.db2_2_3),
                    self.vf(&self.db2),
                    self.vf(&self.db1_3_5),
                    self.vf(&self.db1_1_3),
                    self.vf(&self.db1),
                ]
                .map(|v| v / 8.0),
                perc_on: self.perc_on.value(),
                perc_third: self.perc_third.value(),
                perc_fast: self.perc_fast.value(),
                perc_soft: self.perc_soft.value(),
                click: self.vf(&self.click),
                leakage: self.vf(&self.leakage),
                vibrato,
                level: self.vf(&self.organ_level),
                gen_shape: self.vf(&self.og_shape),
                gen_cond: self.vf(&self.og_cond),
                crosstalk: self.vf(&self.og_xtalk),
                bounce: self.vf(&self.og_bounce),
                rel_click: self.vf(&self.og_relclk),
                perc_loss: self.vf(&self.og_percloss),
                perc_norm: self.vf(&self.og_pnorm),
                perc_soft_lvl: self.vf(&self.og_psoft),
                perc_fast_t: self.vf(&self.og_pfast),
                perc_slow_t: self.vf(&self.og_pslow),
                perc_drop: self.og_pdrop.value(),
                click_len: self.vf(&self.og_cklen),
                click_color: self.vf(&self.og_ckcol),
            },
            epiano: epiano::Settings {
                kind: self.ep_kind.value() as u8,
                tremolo_depth: self.vf(&self.ep_trem_depth),
                tremolo_rate: self.vf(&self.ep_trem_rate),
                bright: self.vf(&self.pn_bright),
                level: self.vf(&self.piano_level),
                long_release: self.pn_long_release.value(),
            },
            piano: piano::Settings {
                brightness: self.vf(&self.pn_bright),
                sustain_time: self.vf(&self.pn_sustain),
                level: self.vf(&self.piano_level),
                kind: 0,
                string_res: self.vf(&self.pn_string_res) * 2.0,
                long_release: self.pn_long_release.value(),
                touch: self.vf(&self.pn_touch),
            },
            strings: strings::Settings {
                attack: self.vf(&self.st_attack),
                release: self.vf(&self.st_release),
                bright: self.vf(&self.st_bright),
                ensemble: self.vf(&self.st_ensemble),
                level: self.vf(&self.strings_level),
                kind: self.strings_sel.value() as u8,
                reg16: self.vf(&self.st_reg16),
                reg8: self.vf(&self.st_reg8),
                reg4: self.vf(&self.st_reg4),
                reso: self.vf(&self.st_reso),
                feg: self.vf(&self.st_feg),
                vel_filter: self.vf(&self.st_vfilt),
                vib_depth: self.vf(&self.st_vibd),
                vib_rate: self.vf(&self.st_vibr),
                vib_delay: self.vf(&self.st_vibt),
                bow_noise: self.vf(&self.st_noise),
                detune: self.vf(&self.st_detune),
                eq_lo: self.vf(&self.st_eqlo),
                eq_hi: self.vf(&self.st_eqhi),
            },
            synth: engine::synth::Settings {
                wave: self.sy_wave.value() as u8,
                ctrl: self.vf(&self.sy_ctrl),
                coarse: self.vf(&self.sy_coarse),
                fine: self.vf(&self.sy_fine),
                osc_attack: self.vf(&self.sy_oatt),
                osc_decay: self.vf(&self.sy_odec),
                osc_release: self.vf(&self.sy_orel),
                osc_amount: self.vf(&self.sy_oamt) / 100.0,
                osc_to_pitch: self.sy_opitch.value(),
                filter: self.sy_ftype.value() as u8,
                cutoff: self.vf(&self.sy_cutoff),
                reso: self.vf(&self.sy_reso),
                track: self.sy_track.value() as u8,
                drive: self.sy_drive.value() as u8,
                filter_amount: self.vf(&self.sy_famt),
                filter_attack: self.vf(&self.sy_fatt),
                filter_decay: self.vf(&self.sy_fdec),
                filter_release: self.vf(&self.sy_frel),
                filter_vel: self.sy_fvel.value(),
                amp_attack: self.vf(&self.sy_aatt),
                amp_decay: self.vf(&self.sy_adec),
                amp_release: self.vf(&self.sy_arel),
                amp_vel: self.sy_avel.value() as u8,
                lfo_target: self.sy_lfot.value() as u8,
                lfo_shape: self.sy_lfos.value() as u8,
                lfo_rate: self.vf(&self.sy_lfor),
                lfo_amount: self.vf(&self.sy_lfoa),
                vib_mode: self.sy_vibm.value() as u8,
                vib_rate: self.vf(&self.sy_vibr),
                vib_amount: self.vf(&self.sy_viba),
                vib_delay: 0.5,
                glide: self.vf(&self.sy_glide),
                mono: self.sy_mono.value() as u8,
                unison: self.sy_uni.value() as u8,
                arp_on: self.sy_arp.value(),
                arp_dir: self.sy_arpd.value() as u8,
                arp_range: self.sy_arpr.value() as u8,
                arp_bpm: self.vf(&self.sy_bpm),
                level: self.vf(&self.strings_level),
            },
            mold_piano: engine::moldeador::Settings {
                corte: self.vf(&self.mp_cut),
                reso: self.vf(&self.mp_reso),
                drive: self.vf(&self.mp_drive),
                trem: self.vf(&self.mp_trem),
                trem_vel: self.vf(&self.mp_tvel),
                pan: self.vf(&self.mp_pan),
                coro: self.vf(&self.mp_coro),
                eq_lo: self.vf(&self.mp_eqlo),
                eq_hi: self.vf(&self.mp_eqhi),
            },
            mold_sample: engine::moldeador::Settings {
                corte: self.vf(&self.ms_cut),
                reso: self.vf(&self.ms_reso),
                drive: self.vf(&self.ms_drive),
                trem: self.vf(&self.ms_trem),
                trem_vel: self.vf(&self.ms_tvel),
                pan: self.vf(&self.ms_pan),
                coro: self.vf(&self.ms_coro),
                eq_lo: self.vf(&self.ms_eqlo),
                eq_hi: self.vf(&self.ms_eqhi),
            },
            fx: fx::Settings {
                drive: self.vf(&self.fx_drive),
                tone: self.vf(&self.fx_tone),
                level: 1.0,
                rotary: self.rotary.value() as u8,
                mic_spread: self.vf(&self.leslie_spread),
                doppler: self.vf(&self.leslie_doppler),
                dry_leak: self.vf(&self.leslie_dry),
                horn_eq: self.vf(&self.leslie_horn_eq),
                cab_ir: self.vf(&self.og_cab),
                spring_tipo: self.og_sptype.value() as u8,
                spring: self.vf(&self.og_spring),
                spring_decay: self.vf(&self.og_spdec),
                reverb_mix: if self.rev_on.value() { self.vf(&self.rev_mix) } else { 0.0 },
                reverb_size: self.vf(&self.rev_size),
                bass: self.vf(&self.eq_bass),
                treble: self.vf(&self.eq_treble),
                delay_mix: if self.delay_on.value() { self.vf(&self.delay_mix) } else { 0.0 },
                delay_time: self.vf(&self.delay_time),
                delay_feedback: self.vf(&self.delay_feedback),
                delay_pingpong: self.delay_pp.value(),
                reverb_tipo: self.rev_tipo.value().clamp(0, 2) as u8,
                reverb_bright: self.rev_bright.value(),
                mod1: engine::modfx::ModSettings { on: self.fx1_on.value(), kind: self.fx1_kind.value().clamp(0, 5) as u8, rate: self.vf(&self.fx1_rate), deep: false, pedal: -1.0 },
                mod2: engine::modfx::ModSettings { on: self.fx2_on.value(), kind: 6 + self.fx2_kind.value().clamp(0, 5) as u8, rate: self.vf(&self.fx2_rate), deep: self.fx2_deep.value(), pedal: -1.0 },
                mod1_ctrl: self.fx1_ctrl.value(),
                amp: fx::AmpSettings {
                    // Con ROTARY encendido la columna usa el Leslie en lugar del ampli (TWIN / JC / SMALL).
                    on: self.drv_on.value() && !self.amp_rot.value(),
                    kind: self.amp_kind.value().clamp(0, 2) as u8,
                    amount: self.vf(&self.drv_drive),
                    tone: self.vf(&self.drv_tone),
                    level: self.vf(&self.drv_level),
                    comp: self.amp_comp.value(),
                },
                src: [self.fx1_src.value().clamp(1, 7) as u8, self.fx2_src.value().clamp(1, 7) as u8, self.amp_src.value().clamp(1, 7) as u8, self.delay_src.value().clamp(1, 7) as u8],
                // El Leslie del módulo Hammond también sobre las fuentes P / S de SPKR / COMP cuando su botón ROTARY está encendido.
                rot_src: if self.drv_on.value() && self.amp_rot.value() { self.amp_src.value().clamp(1, 7) as u8 & 6 } else { 0 },
                auto_gain: self.vf(&self.auto_gain),
                lib: fx::LibFx { activo: false, age: self.vf(&self.rk_age), wow: self.vf(&self.rk_wow), hum: self.vf(&self.rk_hum), expr: self.vf(&self.rk_expr), pre: self.rk_pre.value().clamp(0, 2) as u8 },
            },
        }
    }
}

// ───────────────────────────── plugin ─────────────────────────────

struct Nordicoe {
    params: Arc<NordicoeParams>,
    engine: engine::Engine,
    keys: Arc<Keys>,
    last_keys: [u8; 128],
    /// Bibliotecas SF2: escaneo y carga en segundo plano (ver `hub`).
    hub: Arc<hub::Hub>,
    /// Bancos que el motor soltó y todavía no se entregaron al hilo que los libera.
    por_soltar: Vec<Arc<engine::sf2::Banco>>,
}

impl Default for Nordicoe {
    fn default() -> Self {
        Self {
            params: {
                let p = Arc::new(NordicoeParams::default());
                p.apr.registrar(p.param_map());
                p
            },
            engine: engine::Engine::new(),
            keys: Arc::new(Keys::new()),
            hub: hub::Hub::nuevo(),
            por_soltar: Vec::with_capacity(8),
            last_keys: [0; 128],
        }
    }
}

impl Plugin for Nordicoe {
    const NAME: &'static str = "NORDICOe";
    const VENDOR: &'static str = "Gustavo Silva (Meteoro)";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let params = self.params.clone();
        let keys = self.keys.clone();
        let hub = self.hub.clone();
        create_egui_editor(self.params.editor_state.clone(), (), |ctx, _| skin::instalar(ctx), move |ctx, setter, _state| {
            ui::draw(ctx, setter, &params, &keys, &hub);
        })
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.engine.set_sample_rate(buffer_config.sample_rate);
        // Resortes por convolución: si están los .wav (Spring_CC0.wav, Accutronics_Type4.wav) en `Resortes` (configuración o fijas), se usan;
        // si no, queda el IR sintético de prueba.
        for (perfil, nombre) in ["Spring_CC0.wav", "Accutronics_Type4.wav"].iter().enumerate() {
            for dir in [self.hub.dir_config().join("Resortes"), self.hub.dir_fijas().join("Resortes")] {
                if let Some((ir, sr)) = std::fs::read(dir.join(nombre)).ok().and_then(|b| engine::convolver::leer_wav(&b)) {
                    self.engine.cargar_resorte(perfil, ir, sr);
                    break;
                }
            }
        }
        // Fuera del audio: se escanean las carpetas y se vuelve a cargar lo que recuerda la sesión.
        self.hub.escanear();
        for (m, guardado) in [
            (engine::MotorSel::Organ, &self.params.lib_organ),
            (engine::MotorSel::Piano, &self.params.lib_piano),
            (engine::MotorSel::Sample, &self.params.lib_sample),
        ] {
            let texto = guardado.lock().map(|t| t.clone()).unwrap_or_default();
            if !texto.is_empty() {
                self.hub.restaurar(m, &texto);
            } else if m == engine::MotorSel::Piano {
                // Sin elección guardada: se precarga el piano de dominio público que viaja con el plugin.
                let fija = self.hub.dir_fijas().join("Steinway B acotado (VCSL).sf2");
                if fija.is_file() {
                    let texto = hub::Hub::texto_de(&fija, 0);
                    if let Ok(mut g) = self.params.lib_piano.lock() {
                        *g = texto.clone();
                    }
                    self.hub.restaurar(m, &texto);
                }
            }
        }
        for (m, capa) in [(engine::MotorSel::Organ, 1), (engine::MotorSel::Organ, 2), (engine::MotorSel::Piano, 1), (engine::MotorSel::Piano, 2), (engine::MotorSel::Sample, 1), (engine::MotorSel::Sample, 2)] {
            let texto = ui::guardado_capa(&self.params, m, capa).lock().map(|t| t.clone()).unwrap_or_default();
            if !texto.is_empty() {
                self.hub.restaurar_capa(m, capa, &texto);
            }
        }
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.last_keys = [0; 128];
        for (v, l) in self.keys.vel.iter().zip(&self.keys.lit) {
            v.store(0, Ordering::Relaxed);
            l.store(0, Ordering::Relaxed);
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Teclas apretadas con el mouse en la interfaz: se convierten en notas al inicio del bloque.
        for m in [engine::MotorSel::Organ, engine::MotorSel::Piano, engine::MotorSel::Sample] {
            let viejo = match self.hub.recoger(m) {
                Some(hub::Entrega::Banco(b, preset)) => self.engine.set_banco(m, Some(b), preset),
                Some(hub::Entrega::Preset(preset)) => {
                    self.engine.set_preset_sf2(m, preset);
                    None
                }
                Some(hub::Entrega::Quitar) => self.engine.set_banco(m, None, 0),
                None => None,
            };
            if let Some(b) = viejo {
                self.por_soltar.push(b);
            }
        }
        for (m, capa) in [(engine::MotorSel::Organ, 1), (engine::MotorSel::Organ, 2), (engine::MotorSel::Piano, 1), (engine::MotorSel::Piano, 2), (engine::MotorSel::Sample, 1), (engine::MotorSel::Sample, 2)] {
            let viejo = match self.hub.recoger_capa(m, capa) {
                Some(hub::Entrega::Banco(b, preset)) => self.engine.set_banco_capa(m, capa, Some(b), preset),
                Some(hub::Entrega::Preset(preset)) => {
                    self.engine.set_preset_capa(m, capa, preset);
                    None
                }
                Some(hub::Entrega::Quitar) => self.engine.set_banco_capa(m, capa, None, 0),
                None => None,
            };
            if let Some(b) = viejo {
                self.por_soltar.push(b);
            }
        }
        self.hub.descartar(&mut self.por_soltar);
        let settings = self.params.settings();
        self.engine.configure(&settings);
        for n in 0..128 {
            let v = self.keys.vel[n].load(Ordering::Relaxed);
            if v != self.last_keys[n] {
                if v > 0 {
                    self.engine.note_on(n as u8, v as f32 / 127.0);
                    self.keys.lit[n].store(v, Ordering::Relaxed);
                } else {
                    self.engine.note_off(n as u8);
                    self.keys.lit[n].store(0, Ordering::Relaxed);
                }
                self.last_keys[n] = v;
            }
        }

        if self.keys.panic.swap(false, Ordering::Relaxed) {
            self.engine.panic();
        }
        let total = buffer.samples();
        let mut next_event = context.next_event();
        let mut start = 0;

        // Se procesa en tramos entre eventos MIDI para respetar su posición exacta en el buffer.
        while start < total {
            let end = match next_event {
                Some(e) => (e.timing() as usize).clamp(start, total),
                None => total,
            };

            if end > start {
                let settings = self.params.settings();
                let gain = match self.params.apr.sobre(self.params.gain.as_ptr()) {
                    Some(n) => self.params.gain.preview_plain(n),
                    None => self.params.gain.smoothed.next_step((end - start) as u32),
                };
                let channels = buffer.as_slice();
                let (left, rest) = channels.split_at_mut(1);
                let (l, r) = (&mut left[0][start..end], &mut rest[0][start..end]);
                l.fill(0.0);
                r.fill(0.0);
                self.engine.render(&settings, l, r);
                l.iter_mut().chain(r.iter_mut()).for_each(|s| *s *= gain);
                start = end;
            }

            while let Some(e) = next_event {
                if e.timing() as usize > start {
                    break;
                }
                if matches!(e, NoteEvent::NoteOn { .. } | NoteEvent::NoteOff { .. } | NoteEvent::MidiCC { .. } | NoteEvent::MidiPitchBend { .. } | NoteEvent::MidiProgramChange { .. } | NoteEvent::MidiChannelPressure { .. }) {
                    self.keys.midi.fetch_add(1, Ordering::Relaxed);
                }
                match e {
                    NoteEvent::NoteOn { note, velocity, .. } if velocity > 0.0 => {
                        let vel = engine::velocity_curve(velocity, self.params.vel_sens.value());
                        self.engine.note_on(note, vel);
                        self.keys.lit[note as usize & 0x7F].store((velocity * 127.0).ceil() as u8, Ordering::Relaxed);
                    }
                    NoteEvent::NoteOn { note, .. } | NoteEvent::NoteOff { note, .. } => {
                        self.engine.note_off(note);
                        self.keys.lit[note as usize & 0x7F].store(0, Ordering::Relaxed);
                    }
                    NoteEvent::MidiCC { cc, value, .. } => {
                        self.params.apr.recibir(cc, value);
                        match cc {
                        64 => self.engine.sustain(value >= 0.5),
                        1 => self.engine.mod_wheel(value),
                        11 => self.engine.ctrl_pedal(value),
                        120 | 123 => self.engine.all_notes_off(),
                        _ => {}
                        }
                    }
                    NoteEvent::MidiPitchBend { value, .. } => self.engine.pitch_bend(value * 2.0 - 1.0),
                    _ => {}
                }
                next_event = context.next_event();
            }
        }

        self.keys.fast.store(self.engine.leslie_fast(), Ordering::Relaxed);
        self.keys.auto_gain_cdb.store((self.engine.auto_gain_db() * 100.0) as i32, Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Nordicoe {
    const CLAP_ID: &'static str = "ar.matias.nordicoe";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Instrumento eléctrico: órgano, pianos y cuerdas en capas");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::Instrument, ClapFeature::Synthesizer, ClapFeature::Stereo];
}

nih_export_clap!(Nordicoe);

#[cfg(feature = "vst3")]
impl Vst3Plugin for Nordicoe {
    const VST3_CLASS_ID: [u8; 16] = *b"NordicoeMatias01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth, Vst3SubCategory::Stereo];
}

#[cfg(feature = "vst3")]
nih_export_vst3!(Nordicoe);

// ───────────────────────────── interfaz ─────────────────────────────

/// Tamaño de la pantalla principal (solo Windows); en otros sistemas no se limita.
mod pantalla {
    #[cfg(windows)]
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(indice: i32) -> i32;
    }

    #[cfg(windows)]
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Punto {
        x: i32,
        y: i32,
    }

    #[cfg(windows)]
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(p: *mut Punto) -> i32;
        fn WindowFromPoint(p: Punto) -> *mut core::ffi::c_void;
        fn GetFocus() -> *mut core::ffi::c_void;
        fn SetFocus(h: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }

    /// Le da el foco de teclado a la ventana que está bajo el mouse (la del plugin). Muchos hosts dejan el foco en su propia
    /// ventana y entonces las flechas y lo que se escribe nunca llegan al plugin; al hacer clic adentro se lo pedimos nosotros.
    #[cfg(windows)]
    pub fn tomar_foco_de_teclado() {
        // SAFETY: llamadas simples de user32 desde el hilo de la ventana del editor; los punteros son locales.
        unsafe {
            let mut c = Punto { x: 0, y: 0 };
            if GetCursorPos(&mut c) == 0 {
                return;
            }
            let h = WindowFromPoint(c);
            if !h.is_null() && GetFocus() != h {
                SetFocus(h);
            }
        }
    }

    #[cfg(not(windows))]
    pub fn tomar_foco_de_teclado() {}

    #[cfg(windows)]
    pub fn tamano() -> Option<(f32, f32)> {
        // SAFETY: GetSystemMetrics no tiene precondiciones.
        let (w, h) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
        if w > 400 && h > 300 { Some((w as f32, h as f32)) } else { None }
    }

    #[cfg(not(windows))]
    pub fn tamano() -> Option<(f32, f32)> {
        None
    }
}

mod ui {
    use super::*;

    include!("foto.rs");
    include!("foto_capas.rs");
    include!("bancos.rs");
    include!("vistas.rs");
    include!("split_y_perillas.rs");
    include!("ayuda_zoom.rs");
    include!("standalone.rs");
    #[cfg(feature = "colabora")]
    include!("colabora.rs");
    use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke};

    const BODY: Color32 = Color32::from_rgb(168, 26, 32);
    const BODY_DARK: Color32 = Color32::from_rgb(120, 16, 22);
    const PANEL: Color32 = Color32::from_rgb(26, 26, 29);
    const PANEL_LINE: Color32 = Color32::from_rgb(62, 62, 68);
    const INK: Color32 = Color32::from_rgb(236, 232, 224);
    const DIM: Color32 = Color32::from_rgb(150, 148, 142);
    const BEIGE: Color32 = Color32::from_rgb(214, 205, 184);
    const BEIGE_DARK: Color32 = Color32::from_rgb(150, 143, 128);
    const LED_ON: Color32 = Color32::from_rgb(255, 54, 40);
    const LED_OFF: Color32 = Color32::from_rgb(70, 24, 22);
    const DISPLAY_BG: Color32 = Color32::from_rgb(9, 13, 24);
    const DISPLAY_INK: Color32 = Color32::from_rgb(208, 238, 255);
    const KEY_WHITE: Color32 = Color32::from_rgb(240, 234, 216);
    const KEY_WHITE_DOWN: Color32 = Color32::from_rgb(236, 176, 86);
    const KEY_BLACK: Color32 = Color32::from_rgb(24, 24, 26);
    const KEY_BLACK_DOWN: Color32 = Color32::from_rgb(190, 120, 40);

    const FIRST_KEY: u8 = 24; // do 1 (73 teclas: do 1 – do 7, como la foto del Nord)
    const LAST_KEY: u8 = 96; // do 7


    // ── paneles ──


    fn sub_title(ui: &mut egui::Ui, text: &str) {
        ui.label(egui::RichText::new(text).font(skin::f_cond(12.0)).color(DIM));
    }


    /// Registraciones de la fila de presets, a la manera de las teclas de colores invertidos de un
    /// Hammond (la primera cancela). Son registraciones clásicas de uso común, **no** la tabla de
    /// fábrica de ningún modelo. Orden de las barras: 16', 5⅓', 8', 4', 2⅔', 2', 1⅗', 1⅓', 1'.
    /// Percusión y vibrato que acompañan a algunas registraciones clásicas: (percusión encendida, 3.ª armónica, rápida, suave, vibrato).
    /// Jimmy Smith: 888000000 con percusión 3.ª, suave y rápida y vibrato C3 (fuentes secundarias coinciden). Reggae y Booker T son estimaciones.
    type ExtrasPreset = (bool, bool, bool, bool, Option<VibMode>);
    const EXTRAS_PRESETS: [Option<ExtrasPreset>; 12] = [
        None,
        None,
        None,
        None,
        None,
        None,
        Some((false, true, true, false, None)),
        Some((true, true, true, true, Some(VibMode::C3))),
        Some((true, false, true, false, None)),
        None,
        None,
        None,
    ];

    /// Aplica la percusión y el vibrato de un preset clásico (si los trae).
    fn aplicar_extras(setter: &ParamSetter, p: &NordicoeParams, idx: usize) {
        if let Some((on, tercera, rapida, suave, vib)) = EXTRAS_PRESETS[idx] {
            set_bool(setter, &p.perc_on, on);
            set_bool(setter, &p.perc_third, tercera);
            set_bool(setter, &p.perc_fast, rapida);
            set_bool(setter, &p.perc_soft, suave);
            match vib {
                Some(m) => {
                    set_bool(setter, &p.vib_on, true);
                    set_enum(setter, &p.vib_mode, m);
                }
                None => set_bool(setter, &p.vib_on, false),
            }
        }
    }

    /// Teclas de preset de fábrica del manual inferior (Great) del B-3, C# a A, según la tabla de
    /// `referencias/especificaciones_hammond_leslie_matias.md` §4.2 (todavía sin confirmar contra otra fuente).
    const LOWER_PRESETS: [(&str, [f32; 9]); 9] = [
        ("CELLO", [0.0, 0.0, 4.0, 5.0, 4.0, 5.0, 4.0, 4.0, 0.0]),
        ("FL+STR", [0.0, 0.0, 4.0, 4.0, 2.0, 3.0, 2.0, 2.0, 0.0]),
        ("CLARINET", [0.0, 0.0, 7.0, 3.0, 7.0, 3.0, 4.0, 3.0, 0.0]),
        ("SALICION", [0.0, 0.0, 4.0, 5.0, 4.0, 4.0, 2.0, 2.0, 0.0]),
        ("GREAT", [0.0, 0.0, 6.0, 6.0, 4.0, 4.0, 3.0, 2.0, 0.0]),
        ("DIAPASON", [0.0, 0.0, 5.0, 6.0, 4.0, 2.0, 2.0, 0.0, 0.0]),
        ("FULL", [0.0, 0.0, 6.0, 8.0, 4.0, 5.0, 4.0, 3.0, 3.0]),
        ("TIBIA", [0.0, 0.0, 8.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.0]),
        ("FULL 16'", [4.0, 2.0, 7.0, 6.0, 5.0, 5.0, 3.0, 2.0, 1.0]),
    ];

    /// Barras (0..1) de la registración LOWER elegida (1–9; 0 = sin LOWER propio).
    pub(crate) fn registracion_lower(i: i32) -> Option<[f32; 9]> {
        (1..=9).contains(&i).then(|| LOWER_PRESETS[i as usize - 1].1.map(|x| x / 8.0))
    }

    const ORGAN_PRESETS: [(&str, [f32; 9]); 12] = [
        ("Cancel", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ("Jazz", [8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ("Blues", [8.0, 8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ("Gospel", [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 0.0, 0.0, 0.0]),
        ("Rock", [8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 8.0]),
        ("Full", [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0]),
        ("Reggae", [0.0, 0.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ("Jimmy", [8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ("Booker T", [8.0, 8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ("User 1", [0.0, 0.0, 8.0, 8.0, 6.0, 8.0, 6.0, 6.0, 0.0]),
        ("User 2", [8.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ("User 3", [0.0, 0.0, 6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ];

    /// Las tres últimas registraciones (USER 1–3) las graba la persona: se guardan en
    /// `%APPDATA%\NORDICOe\user_registraciones.txt` (una línea por registración, nueve valores) y valen para todas las instancias.
    const ID_USER_GRABANDO: &str = "nordicoe-user-grabando";
    const USER_RETENCION_S: f64 = 0.6;

    fn archivo_user() -> std::path::PathBuf {
        std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, std::path::PathBuf::from).join("NORDICOe").join("user_registraciones.txt")
    }

    fn user_regs() -> &'static std::sync::Mutex<[[f32; 9]; 9]> {
        static U: std::sync::OnceLock<std::sync::Mutex<[[f32; 9]; 9]>> = std::sync::OnceLock::new();
        U.get_or_init(|| {
            let mut v: [[f32; 9]; 9] = std::array::from_fn(|i| ORGAN_PRESETS[9 + i % 3].1);
            if let Ok(t) = std::fs::read_to_string(archivo_user()) {
                for (k, l) in t.lines().take(9).enumerate() {
                    let n: Vec<f32> = l.split_whitespace().filter_map(|x| x.parse::<f32>().ok()).collect();
                    if n.len() == 9 {
                        for (d, x) in v[k].iter_mut().zip(n) {
                            *d = x.clamp(0.0, 8.0);
                        }
                    }
                }
            }
            std::sync::Mutex::new(v)
        })
    }

    fn user_guardar(k: usize, valores: [f32; 9]) {
        let mut g = user_regs().lock().unwrap();
        g[k] = valores;
        let t: String = g.iter().map(|r| r.iter().map(|x| format!("{}", *x as u8)).collect::<Vec<_>>().join(" ") + "\n").collect();
        let ruta = archivo_user();
        if let Some(d) = ruta.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(ruta, t);
    }

    fn barras_actuales(p: &NordicoeParams) -> [f32; 9] {
        [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1].map(|b| b.value())
    }

    // ── USER 1–3 de cada panel (Piano y Sample Synth): cada categoría tiene los suyos ──
    // Guardan el sonido del panel (selector, perillas y la biblioteca elegida), no las barras del órgano.

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PanelUser {
        Piano,
        Sample,
    }

    type SlotPanel = (Vec<(String, f32)>, String);

    impl PanelUser {
        fn ids(self) -> &'static [&'static str] {
            match self {
                PanelUser::Piano => &["piano_sel", "ep_kind", "pn_bright", "pn_sustain", "pn_stringres", "pn_longrel", "pn_touch", "ep_trem_d", "ep_trem_r", "piano_sf2", "pn_capa_a", "pn_capa_b", "pn_capa_c", "mp_cut", "mp_reso", "mp_drive", "mp_trem", "mp_tvel", "mp_pan", "mp_coro", "mp_eqlo", "mp_eqhi"],
                PanelUser::Sample => &["strings_sel", "sy_wave", "sy_ctrl", "sy_coarse", "sy_fine", "sy_oatt", "sy_odec", "sy_orel", "sy_oamt", "sy_opitch", "sy_ftype", "sy_cutoff", "sy_reso", "sy_track", "sy_drive", "sy_famt", "sy_fatt", "sy_fdec", "sy_frel", "sy_fvel", "sy_aatt", "sy_adec", "sy_arel", "sy_avel", "sy_lfot", "sy_lfos", "sy_lfor", "sy_lfoa", "sy_vibm", "sy_vibr", "sy_viba", "sy_glide", "sy_mono", "sy_uni", "sy_arp", "sy_arpd", "sy_arpr", "sy_bpm", "st_attack", "st_release", "st_bright", "st_ens", "st_reg16", "st_reg8", "st_reg4", "st_reso", "st_feg", "st_vfilt", "st_vibd", "st_vibr", "st_vibt", "st_noise", "st_detune", "st_eqlo", "st_eqhi", "sample_sf2", "sm_capa_a", "sm_capa_b", "sm_capa_c", "ss_dyn", "ss_fvel", "ss_att", "ss_dr", "ss_skip", "ms_cut", "ms_reso", "ms_drive", "ms_trem", "ms_tvel", "ms_pan", "ms_coro", "ms_eqlo", "ms_eqhi"],
            }
        }
        fn motor(self) -> engine::MotorSel {
            match self {
                PanelUser::Piano => engine::MotorSel::Piano,
                PanelUser::Sample => engine::MotorSel::Sample,
            }
        }
        fn archivo(self) -> std::path::PathBuf {
            let n = match self {
                PanelUser::Piano => "user_piano.txt",
                PanelUser::Sample => "user_sample.txt",
            };
            std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, std::path::PathBuf::from).join("NORDICOe").join(n)
        }
        /// Código de «grabando» en `ID_USER_GRABANDO`: órgano 0–2, piano 10–12, sample 20–22.
        fn base(self) -> i32 {
            match self {
                PanelUser::Piano => 10,
                PanelUser::Sample => 20,
            }
        }
        fn rotulo(self) -> &'static str {
            match self {
                PanelUser::Piano => "PIANO",
                PanelUser::Sample => "SAMPLE SYNTH",
            }
        }
    }

    fn slots_panel(k: PanelUser) -> &'static std::sync::Mutex<[Option<SlotPanel>; 9]> {
        static PIANO: std::sync::OnceLock<std::sync::Mutex<[Option<SlotPanel>; 9]>> = std::sync::OnceLock::new();
        static SAMPLE: std::sync::OnceLock<std::sync::Mutex<[Option<SlotPanel>; 9]>> = std::sync::OnceLock::new();
        let cel = if k == PanelUser::Piano { &PIANO } else { &SAMPLE };
        cel.get_or_init(|| {
            let mut v: [Option<SlotPanel>; 9] = Default::default();
            if let Ok(t) = std::fs::read_to_string(k.archivo()) {
                let mut actual: Option<usize> = None;
                for l in t.lines().map(str::trim) {
                    if let Some(n) = l.strip_prefix('[').and_then(|x| x.strip_suffix(']')).and_then(|x| x.parse::<usize>().ok()) {
                        actual = (1..=9).contains(&n).then(|| n - 1);
                        if let Some(i) = actual {
                            v[i] = Some((Vec::new(), String::new()));
                        }
                    } else if let (Some(i), Some((a, b))) = (actual, l.split_once('=')) {
                        if let Some(slot) = v[i].as_mut() {
                            if a == "@lib" {
                                slot.1 = b.to_string();
                            } else if let Ok(n) = b.trim().parse::<f32>() {
                                slot.0.push((a.to_string(), n));
                            }
                        }
                    }
                }
            }
            std::sync::Mutex::new(v)
        })
    }

    /// Separa, dentro del texto de biblioteca de un USER, la capa A de las B y C (sin capas extra queda solo la A, como antes).
    const SEP_CAPAS: char = '\u{1f}';

    fn libs_de_capas(p: &NordicoeParams, m: engine::MotorSel) -> String {
        let t = |capa: usize| guardado_capa(p, m, capa).lock().map(|g| g.clone()).unwrap_or_default();
        let (a, b, c) = (t(0), t(1), t(2));
        if b.is_empty() && c.is_empty() { a } else { format!("{a}{SEP_CAPAS}{b}{SEP_CAPAS}{c}") }
    }

    fn valores_del_panel(p: &NordicoeParams, k: PanelUser) -> SlotPanel {
        let ids = k.ids();
        let v = p.param_map().into_iter().filter(|(id, _, _)| ids.contains(&id.as_str())).map(|(id, ptr, _)| (id, unsafe { ptr.unmodulated_normalized_value() })).collect();
        let lib = libs_de_capas(p, k.motor());
        (v, lib)
    }

    fn panel_guardar(p: &NordicoeParams, k: PanelUser, i: usize) {
        let ahora = valores_del_panel(p, k);
        let mut g = slots_panel(k).lock().unwrap();
        g[i] = Some(ahora);
        let mut t = String::new();
        for (n, s) in g.iter().enumerate() {
            if let Some((v, lib)) = s {
                t.push_str(&format!("[{}]\n@lib={}\n", n + 1, lib));
                for (id, x) in v {
                    t.push_str(&format!("{id}={x:.6}\n"));
                }
            }
        }
        let ruta = k.archivo();
        if let Some(d) = ruta.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(ruta, t);
    }

    fn panel_cargar(setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, k: PanelUser, i: usize) {
        let Some(slot) = slots_panel(k).lock().unwrap()[i].clone() else { return };
        aplicar_panel(setter, p, hub, k, &slot);
    }

    /// Pone en el panel un sonido guardado (valores de sus perillas y la biblioteca elegida).
    fn aplicar_panel(setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, k: PanelUser, slot: &SlotPanel) {
        let (v, lib) = (&slot.0, slot.1.clone());
        let mapa = p.param_map();
        for (id, n) in v {
            if let Some((_, ptr, _)) = mapa.iter().find(|(m, _, _)| m == id) {
                unsafe {
                    setter.raw_context.raw_begin_set_parameter(*ptr);
                    setter.raw_context.raw_set_parameter_normalized(*ptr, n.clamp(0.0, 1.0));
                    setter.raw_context.raw_end_set_parameter(*ptr);
                }
            }
        }
        let mut partes = lib.split(SEP_CAPAS);
        for capa in 0..3usize {
            let texto = partes.next().unwrap_or("").to_string();
            if let Ok(mut g) = guardado_capa(p, k.motor(), capa).lock() {
                *g = texto.clone();
            }
            if texto.is_empty() {
                hub.quitar_capa(k.motor(), capa);
            } else {
                hub.restaurar_capa(k.motor(), capa, &texto);
            }
        }
    }

    /// ¿El sonido actual del panel es igual al guardado en ese slot?
    fn panel_coincide(p: &NordicoeParams, k: PanelUser, guardado: &SlotPanel) -> bool {
        let (ahora, lib) = valores_del_panel(p, k);
        lib == guardado.1 && guardado.0.iter().all(|(id, n)| ahora.iter().any(|(a, x)| a == id && (x - n).abs() < 2e-3))
    }

    const ID_USER_PAG: &str = "nordicoe-user-pagina";

    /// Página de USER activa (0..2): cada módulo guarda 3 sonidos por página, 9 en total. PAGE ◀ ▶ del medio la cambia.
    fn pagina_user(ctx: &egui::Context) -> usize {
        (ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_USER_PAG))).unwrap_or(0).clamp(0, 2)) as usize
    }

    /// Tres botoncitos USER del panel: clic carga; mantener apretado graba (LED azul, el resto titila en rojo)
    /// y se guarda con el STORE rojo del medio.
    fn user_panel(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, k: PanelUser, x: f32, y: f32) {
        let ctx = ui.ctx().clone();
        let id_grab = egui::Id::new(ID_USER_GRABANDO);
        let g: i32 = ctx.data(|d| d.get_temp(id_grab)).unwrap_or(-1);
        let base = k.base();
        let grabando = if (base..base + 3).contains(&g) { g - base } else { -1 };
        let ahora = ui.input(|i| i.time);
        let titila = (ahora * 3.0) as i64 % 2 == 0;
        if grabando >= 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        let slots = slots_panel(k).lock().unwrap().clone();
        let pag = pagina_user(&ctx);
        // Tres LEDs verdes debajo de los USER: en cuál de las 3 páginas estás (PAGE ◀ ▶ del medio la cambia).
        let ly = y + 3.0 * 15.0 + 12.0;
        for n in 0..3usize {
            led_color(ui, pos2(x + 8.0 + n as f32 * 14.0, ly), if n == pag { 2 } else { 4 });
        }
        rotulo(ui, pos2(x + 54.0, ly), Align2::LEFT_CENTER, "PAGE", 8.5, SERIGRAFIA);
        let zona_pag = Rect::from_min_size(pos2(x, ly - 7.0), vec2(80.0, 14.0));
        ui.interact(zona_pag, egui::Id::new(("user-pagina-led", k.base())), Sense::hover()).ayuda(trf!("PÁGINA de USER: {} de 3. Cada página tiene 3 sonidos (USER 1–3, 4–6 y 7–9); PAGE ◀ ▶ del medio la cambia.", "USER PAGE: {} of 3. Each page has 3 sounds (USER 1–3, 4–6 and 7–9); the middle PAGE ◀ ▶ changes it.", pag + 1));
        for i in 0..3usize {
            let cy = y + i as f32 * 15.0 + 6.5;
            let coincide = slots[pag * 3 + i].as_ref().is_some_and(|s| panel_coincide(p, k, s));
            let color = if grabando >= 0 {
                if grabando == i as i32 { 3 } else if titila { 0 } else { 4 }
            } else if coincide {
                2
            } else {
                4
            };
            led_color(ui, pos2(x + 6.0, cy), color);
            let estado = if slots[pag * 3 + i].is_some() { tr!("clic carga tu sonido guardado", "click loads your saved sound") } else { tr!("vacío: mantené apretado para grabarlo", "empty: hold to record it") };
            tip(ui, &trf!("USER {} de {}: {estado}. Mantené apretado para grabar: su LED se pone azul y el resto titila en rojo; ajustá el sonido y apretá STORE (el botón rojo del medio). Guarda el selector, las perillas y la biblioteca de este panel. Clic de nuevo en el mismo botón cancela.", "USER {} of {}: {estado}. Hold to record: its LED turns blue and the rest blink red; adjust the sound and press STORE (the red button in the middle). Saves this panel's selector, knobs and library. Click the same button again to cancel.", i + 1, k.rotulo()));
            let r = pill(ui, Rect::from_center_size(pos2(x + 26.0, cy), vec2(26.0, 13.0)), Pill::Gris);
            let hid = egui::Id::new(("user-panel-hold", base + i as i32));
            let hecho = egui::Id::new(("user-panel-hecho", base + i as i32));
            let ini: Option<f64> = ctx.data(|d| d.get_temp(hid));
            let abajo = r.is_pointer_button_down_on();
            if abajo {
                ctx.request_repaint();
                match ini {
                    None => ctx.data_mut(|d| d.insert_temp(hid, ahora)),
                    Some(t0) if ahora - t0 >= USER_RETENCION_S && grabando != i as i32 => {
                        ctx.data_mut(|d| {
                            d.insert_temp(id_grab, base + i as i32);
                            d.insert_temp(hecho, true);
                        });
                    }
                    _ => {}
                }
            } else if ini.is_some() {
                ctx.data_mut(|d| d.remove::<f64>(hid));
            }
            let era_retencion: bool = ctx.data(|d| d.get_temp(hecho)).unwrap_or(false);
            if r.clicked() {
                if era_retencion {
                    ctx.data_mut(|d| d.insert_temp(hecho, false));
                } else if grabando == i as i32 {
                    ctx.data_mut(|d| d.insert_temp(id_grab, -1_i32));
                } else if slots[pag * 3 + i].is_some() {
                    panel_cargar(setter, p, hub, k, pag * 3 + i);
                }
            } else if era_retencion && !abajo {
                ctx.data_mut(|d| d.insert_temp(hecho, false));
            }
            rotulo(ui, pos2(x + 42.0, cy), Align2::LEFT_CENTER, &format!("USER {}", pag * 3 + i + 1), 8.5, SERIGRAFIA);
        }
    }

    /// Fila de 12 botones grises: cada uno recarga una registración de las barras; el primero las apaga.
    fn preset_keys(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams) {
        let bars = [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1];
        let current: [f32; 9] = bars.map(|b| b.value());
        ui.horizontal(|ui| {
            for (n, (nombre, v)) in ORGAN_PRESETS.iter().enumerate() {
                let reg: String = v.iter().enumerate().map(|(i, x)| if i == 2 || i == 6 { format!(" {}", *x as u8) } else { format!("{}", *x as u8) }).collect();
                if bt_base(ui, nombre, 35.0, Some(current == ORGAN_PRESETS[n].1), false).ayuda(format!("{nombre}  ({reg})")).clicked() {
                    for (bar, val) in bars.iter().zip(*v) {
                        set_f(setter, bar, val);
                    }
                }
            }
        });
    }

    // ── bibliotecas SF2 ──




    // ── Partes (como la zona de Partes del Nord Electro 5) ──




    // ── display y programas ──



    /// Programas de fábrica: (ubicación corrida: banco × 64 + posición) → nombre del preset. Sin el índice, vacío.
    fn fabrica(ctx: &egui::Context, hub: &Arc<hub::Hub>) -> Arc<std::collections::BTreeMap<usize, String>> {
        let id = egui::Id::new("nordicoe-fabrica");
        if let Some(t) = ctx.data(|d| d.get_temp::<Arc<std::collections::BTreeMap<usize, String>>>(id)) {
            return t;
        }
        let texto = std::fs::read_to_string(dir_presets(hub).join("fabrica.txt")).unwrap_or_default();
        let t = Arc::new(leer_fabrica(&texto));
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    }

    fn leer_fabrica(texto: &str) -> std::collections::BTreeMap<usize, String> {
        texto
            .lines()
            .filter_map(|l| {
                let mut c = l.splitn(3, '\t');
                let (banco, pos, nombre) = (c.next()?.parse::<usize>().ok()?, c.next()?.parse::<usize>().ok()?, c.next()?);
                Some((banco * 64 + pos, nombre.trim().to_string()))
            })
            .collect()
    }

    /// Como lo rotula el Nord: banco, página y programa (A:11 … F:88).
    fn lugar_fabrica(g: usize) -> String {
        format!("{}:{}{}", (b'A' + (g / 64) as u8) as char, g % 64 / 8 + 1, g % 8 + 1)
    }

    const ID_FABRICA_POS: &str = "nordicoe-fabrica-pos";

    fn cargar_fabrica(ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, g: usize) {
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new(ID_FABRICA_POS), g);
            d.insert_temp(egui::Id::new("nordicoe-prog-activo"), (g % 4) as i32 + 1);
        });
        fijar_foco(ctx, None);
        if let Some(n) = fabrica(ctx, hub).get(&g) {
            cargar_preset(setter, p, hub, &dir_presets(hub), n);
        } else {
            inicializar_todo(setter, p);
        }
    }

    fn program_names() -> [&'static str; 4] {
        [tr!("1: B3 jazz con Leslie", "1: B3 jazz with Leslie"), tr!("2: Órgano de rock", "2: Rock organ"), tr!("3: Piano de cola + cuerdas", "3: Grand piano + strings"), tr!("4: Rhodes con trémolo y delay", "4: Rhodes with tremolo and delay")]
    }

    /// Elegir un tipo de cuerdas carga su plantilla (vibrato, EG de filtro, ruido de arco…); desde ahí se retoca en el editor del LCD.
    fn aplicar_tipo(setter: &ParamSetter, p: &NordicoeParams, tipo: StringsChoice) {
        let t = engine::strings::Settings::con_tipo(tipo as u8);
        set_enum(setter, &p.strings_sel, tipo);
        for (par, v) in [
            (&p.st_reso, t.reso),
            (&p.st_feg, t.feg),
            (&p.st_vfilt, t.vel_filter),
            (&p.st_vibd, t.vib_depth),
            (&p.st_vibr, t.vib_rate),
            (&p.st_vibt, t.vib_delay),
            (&p.st_noise, t.bow_noise),
            (&p.st_detune, t.detune),
            (&p.st_eqlo, t.eq_lo),
            (&p.st_eqhi, t.eq_hi),
        ] {
            set_f(setter, par, v);
        }
    }

    fn set_bool(setter: &ParamSetter, p: &BoolParam, v: bool) {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, v);
        setter.end_set_parameter(p);
    }

    fn set_f(setter: &ParamSetter, p: &FloatParam, v: f32) {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, v);
        setter.end_set_parameter(p);
    }

    fn set_enum<T: Enum + PartialEq + Copy + 'static>(setter: &ParamSetter, p: &EnumParam<T>, v: T) {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, v);
        setter.end_set_parameter(p);
    }

    fn set_int(setter: &ParamSetter, p: &IntParam, v: i32) {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, v);
        setter.end_set_parameter(p);
    }

    /// Enciende los canales pedidos (órgano, piano, sample). Los programas de fábrica dejan la zona en
    /// LO, octava en 0, pedal de sustain encendido y KB SPLIT apagado.
    fn set_canales(setter: &ParamSetter, p: &NordicoeParams, organ: bool, piano: bool, sample: bool) {
        for (on, zona, oct, sust, v) in [
            (&p.organ_on, &p.organ_zone, &p.organ_oct, &p.organ_sust, organ),
            (&p.piano_on, &p.piano_zone, &p.piano_oct, &p.piano_sust, piano),
            (&p.sample_on, &p.sample_zone, &p.sample_oct, &p.sample_sust, sample),
        ] {
            set_bool(setter, on, v);
            set_enum(setter, zona, ZonaChoice::Lo);
            set_int(setter, oct, 0);
            set_bool(setter, sust, true);
        }
        set_enum(setter, &p.kb_split, SplitChoice::Off);
    }

    /// Cuatro programas de fábrica: ajustan muchos parámetros de una vez.
    fn apply_program(setter: &ParamSetter, p: &NordicoeParams, n: usize) {
        let bars = |vals: [f32; 9]| {
            for (param, v) in [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1].into_iter().zip(vals) {
                set_f(setter, param, v);
            }
        };
        match n {
            1 => {
                set_canales(setter, p, true, false, false);
                bars([8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
                set_bool(setter, &p.perc_on, false);
                set_bool(setter, &p.vib_on, true);
                set_enum(setter, &p.vib_mode, VibMode::C3);
                set_enum(setter, &p.rotary, RotaryChoice::Slow);
                set_f(setter, &p.fx_drive, 0.3);
                set_f(setter, &p.rev_mix, 0.12);
                set_f(setter, &p.delay_mix, 0.0);
            }
            2 => {
                set_canales(setter, p, true, false, false);
                bars([8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 8.0]);
                set_bool(setter, &p.perc_on, true);
                set_bool(setter, &p.perc_third, true);
                set_bool(setter, &p.perc_fast, true);
                set_bool(setter, &p.perc_soft, false);
                set_bool(setter, &p.vib_on, true);
                set_enum(setter, &p.vib_mode, VibMode::V3);
                set_enum(setter, &p.rotary, RotaryChoice::Fast);
                set_f(setter, &p.fx_drive, 0.65);
                set_f(setter, &p.rev_mix, 0.08);
                set_f(setter, &p.delay_mix, 0.0);
            }
            3 => {
                set_canales(setter, p, false, true, true);
                set_enum(setter, &p.piano_sel, PianoChoice::Grand);
                aplicar_tipo(setter, p, StringsChoice::Ensemble);
                set_f(setter, &p.strings_level, util::db_to_gain(-5.0));
                set_f(setter, &p.rev_mix, 0.25);
                set_f(setter, &p.rev_size, 0.7);
                set_f(setter, &p.delay_mix, 0.0);
            }
            _ => {
                set_canales(setter, p, false, true, false);
                set_enum(setter, &p.piano_sel, PianoChoice::EPiano);
                set_enum(setter, &p.ep_kind, EpKind::Rhodes);
                set_f(setter, &p.ep_trem_depth, 0.45);
                set_f(setter, &p.ep_trem_rate, 4.5);
                set_f(setter, &p.rev_mix, 0.14);
                set_f(setter, &p.delay_mix, 0.18);
                set_f(setter, &p.delay_time, 0.375);
            }
        }
    }

    // ───────────────────────── la cara del instrumento ─────────────────────────
    //
    // Organización tomada del panel real (`renders\panel real.jpg`) y la estética del render favorito:
    // superficie roja con **un panel negro por sección**, cada uno con su cabecera crema; PROGRAM en el
    // centro directamente sobre el rojo; en cada motor la placa crema con LEVEL y KBD ZONE (LO/UP);
    // las columnas de OCTAVE y SUSTPED de cada zona; REVERB en caja roja. Los controles no llevan texto
    // adentro (el rótulo va debajo, los botones con su LED arriba) y las perillas traen su escala 0–10.
    // Los extremos, el labio superior y las tomas traseras son los del render favorito.
    // Lo que no entra en el frente (tonewheel, Leslie fino, escaneo) está en el MENU.

    /// Tamaño de la ventana (px lógicos). La composición se calcula sobre este rectángulo.
    /// Escala de toda la interfaz (zoom de egui): el diseño se dibuja en `DISENO` y la ventana mide eso × ESCALA.
/// Vista del instrumento: bit 0 = modo RACK (solo el panel, sin teclado) y bit 1 = tamaño 120 %.
    static VISTA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
    /// Escala elegida por la persona (f32 en bits); u32::MAX = todavía no se leyó.
    static ESCALA_VISTA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

    fn archivo_vista() -> Option<std::path::PathBuf> {
        std::env::var("APPDATA").ok().map(|d| std::path::Path::new(&d).join("NORDICOe").join("vista.txt"))
    }

    fn texto_vista() -> String {
        archivo_vista().and_then(|r| std::fs::read_to_string(r).ok()).unwrap_or_default()
    }

    /// Abierto suelto (con el cargador `clap-runner`, no dentro de un DAW).
    fn es_standalone() -> bool {
        std::env::current_exe().ok().and_then(|r| r.file_stem().map(|n| n.eq_ignore_ascii_case("clap-runner"))).unwrap_or(false)
    }

    /// Bit 0 = RACK, bit 1 = MINI. Suelto abre siempre en COMPLETO; en un DAW, como quedó.
    fn vista_bits() -> u32 {
        let v = VISTA.load(Ordering::Relaxed);
        if v != u32::MAX {
            return v;
        }
        let t = if es_standalone() { String::new() } else { texto_vista() };
        let leido = (t.contains("rack=1") as u32) | ((t.contains("mini=1") as u32) << 1);
        VISTA.store(leido, Ordering::Relaxed);
        leido
    }

    pub fn es_rack() -> bool {
        vista_bits() & 1 != 0
    }

    pub fn es_mini() -> bool {
        vista_bits() & 2 != 0
    }

    /// El panel de los renders («panel real») es el aspecto del programa; el dibujado fue la beta.
    pub const fn es_foto() -> bool {
        true
    }

    pub fn escala_elegida() -> f32 {
        let v = ESCALA_VISTA.load(Ordering::Relaxed);
        if v != u32::MAX {
            return f32::from_bits(v);
        }
        let t = texto_vista();
        let e = t.lines().find_map(|l| l.strip_prefix("escala=")).and_then(|x| x.trim().parse::<f32>().ok()).unwrap_or(if t.contains("zoom=grande") { 1.2 } else { 1.0 }).clamp(ESC_MIN, ESC_MAX);
        ESCALA_VISTA.store(e.to_bits(), Ordering::Relaxed);
        e
    }

    fn guardar_vista() {
        if let Some(r) = archivo_vista() {
            let _ = std::fs::create_dir_all(r.parent().unwrap_or(std::path::Path::new(".")));
            // Suelto no pisa la vista que recuerda el DAW: solo guarda la escala.
            let [rack, mini] = if es_standalone() {
                let t = texto_vista();
                [t.contains("rack=1"), t.contains("mini=1")]
            } else {
                [es_rack(), es_mini()]
            };
            let _ = std::fs::write(r, format!("rack={}\nmini={}\nescala={:.2}\nmini_escala={:.2}\n", rack as u8, mini as u8, escala_elegida(), escala_mini()));
        }
    }

    fn fijar_modo(rack: bool, mini: bool) {
        VISTA.store((rack as u32) | ((mini as u32) << 1), Ordering::Relaxed);
        MARCADO.store(-1, Ordering::Relaxed);
        LUPA.store(-1, Ordering::Relaxed);
        ZOOM_RACK.store(false, Ordering::Relaxed);
        guardar_vista();
    }

    fn fijar_escala(e: f32) {
        let tope = if es_mini() { 1.0 } else { ESC_MAX };
        let e = (e.clamp(ESC_MIN, tope) * 100.0).round() / 100.0;
        if es_mini() { &ESCALA_MINI } else { &ESCALA_VISTA }.store(e.to_bits(), Ordering::Relaxed);
        guardar_vista();
    }

    fn diseno_completo() -> (f32, f32) {
        let alto = CUERPO_ALTO + 74.0; // arriba queda lugar para los botones de vista
        let alto = alto + zoom_extra();
        (CUERPO_ANCHO + 28.0, alto)
    }

    /// Tamaño del diseño (en unidades del diseño) según el modo: completo con teclado de 73 teclas y costados rojos, o solo panel (rack).
    pub fn diseno() -> (f32, f32) {
        if es_rack() || es_mini() { diseno_compacto() } else { diseno_completo() }
    }

    /// Tamaño de la ventana: el diseño × el zoom elegido (a 100 % el panel ocupa todo el ancho).
    pub fn ventana() -> (u32, u32) {
        let d = diseno();
        // Nunca más grande que la pantalla (con margen para la barra de título y la de tareas).
        let mut z = escala_elegida();
        if let Some((pw, ph)) = pantalla::tamano() {
            // COMPLETO puede llegar de borde a borde del monitor (cuanto más ancho, más se lee); el resto deja margen.
            let ancho = if es_rack() || es_mini() { 0.97 } else { 1.0 };
            z = if es_mini() { pw * escala_mini() / d.0 } else { z.min(pw * ancho / d.0) };
            z = z.min(ph * 0.86 / d.1);
        }
        ((d.0 * z) as u32, (d.1 * z) as u32)
    }

    /// Cambia la ventana al tamaño de la vista elegida, en el momento: se lo pide al host y, si lo acepta,
    /// también se agranda/achica la ventana interna del editor (sin esto la imagen quedaba recortada).
    fn aplicar_vista(ui: &egui::Ui, setter: &ParamSetter, p: &NordicoeParams) {
        let (w, h) = ventana();
        if let Ok(nuevo) = Arc::try_unwrap(EguiState::from_size(w, h)) {
            nih_plug::params::persist::PersistentField::set(&p.editor_state, nuevo);
        }
        if setter.raw_context.request_resize() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w as f32, h as f32)));
        }
    }

    const FONDO: Color32 = Color32::from_rgb(20, 20, 21);
    const NEGRO_PANEL: Color32 = Color32::from_rgb(26, 31, 38);
    const BORDE_PANEL: Color32 = Color32::from_rgb(86, 12, 16);
    const CAJA_OSCURA: Color32 = Color32::from_rgb(32, 37, 45);
    const CAJA_BORDE: Color32 = Color32::from_rgb(104, 104, 108);
    const CAJA_ROJA: Color32 = Color32::from_rgb(202, 22, 44);
    const CREMA: Color32 = Color32::from_rgb(231, 227, 211);
    const SERIGRAFIA: Color32 = Color32::from_rgb(236, 236, 230);
    const TINTA_OSCURA: Color32 = Color32::from_rgb(24, 24, 26);

    /// Alto de la zona de paneles.
    const ALTO_PANEL: f32 = 335.0;
    /// Ancho de los laterales de madera en el modo completo (la proporción de la pieza).
    const TAPA: f32 = 50.0; // la cara de afuera de la madera
    /// Cuánto se ensancha el costado junto a las teclas, para que las de las puntas no toquen afuera.
    const CACHETE: f32 = 25.0;
    /// Medidas del mueble en el modo completo, tomadas de la foto de arriba de un Electro 73: ancho / alto = 3,68,
    /// la chapa mide 1,12 veces el largo visible de las teclas y los controles ocupan la mitad del ancho.
    const CUERPO_ANCHO: f32 = 3234.0;
    const CUERPO_ALTO: f32 = 879.0;
    /// Del borde izquierdo del mueble a los controles, del borde de arriba a los módulos y de estos a las teclas.
    const CONTROLES_X: f32 = 774.0;
    const CONTROLES_Y: f32 = 50.0;
    const BAJO_CONTROLES: f32 = 67.0;
    /// Ancho que se le suma al panel de EFFECTS para que entren las cinco columnas del Nord.
    const FX_EXTRA: f32 = 50.0;

    pub fn draw(ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>) {
        hub.limpiar_basura();
        APR_GUI.with(|a| *a.borrow_mut() = Some(p.apr.clone()));
        for (ptr, n) in p.apr.cuadro() {
            // El mando movió una perilla: pasa al parámetro real (se mueve en pantalla y queda en la sesión).
            unsafe {
                setter.raw_context.raw_begin_set_parameter(ptr);
                setter.raw_context.raw_set_parameter_normalized(ptr, n);
                setter.raw_context.raw_end_set_parameter(ptr);
            }
        }
        // Un clic adentro de la ventana le da el foco de teclado (flechas, escribir nombres).
        if ctx.input(|i| i.pointer.any_pressed()) {
            pantalla::tomar_foco_de_teclado();
        }
        cruceta(ctx, p, hub);
        cargar_pedidos(ctx, setter, p, hub);
        if ctx.data(|d| d.get_temp::<bool>(egui::Id::new(ID_USAR_LIBRERIA))).is_some() {
            ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new(ID_USAR_LIBRERIA)));
            set_bool(setter, &p.organ_sf2, true);
        }
        if ctx.data(|d| d.get_temp::<bool>(egui::Id::new(ID_VOLVER_B3))).is_some() {
            ctx.data_mut(|d| {
                d.remove_temp::<bool>(egui::Id::new(ID_VOLVER_B3));
                d.remove::<SonidoPedido>(id_pedido(engine::MotorSel::Organ));
            });
            set_bool(setter, &p.organ_sf2, false);
        }
        #[cfg(windows)]
        {
            let id = egui::Id::new("nordicoe-captura-aviso");
            let ahora = ctx.input(|i| i.time);
            if let Some(nombre) = crate::captura::revisar_f12() {
                ctx.data_mut(|d| d.insert_temp(id, (nombre, ahora)));
            }
            // el aviso aparece después de la foto, así no sale en ella
            if let Some((nombre, t)) = ctx.data(|d| d.get_temp::<(String, f64)>(id)).filter(|(_, t)| ahora > *t && ahora - *t < 2.5) {
                let _ = t;
                egui::Area::new(id).order(egui::Order::Tooltip).anchor(Align2::CENTER_TOP, vec2(0.0, 8.0)).show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(trf!("Captura guardada en el Escritorio: {nombre}", "Screenshot saved to the Desktop: {nombre}")));
                });
            }
        }
        lib_fx_por_biblioteca(ctx, setter, p, hub);
        ctx.style_mut(|st| st.interaction.tooltip_delay = 0.15);
        let ctx_t = ctx.input(|i| i.time);
        // Para capturas: `NORDICOE_ABRIR=bancos` abre los bancos y un número 0–5 abre ese módulo en MINI.
        let desde: f64 = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(egui::Id::new("abrir-desde"), || ctx_t));
        if ctx_t - desde > 4.0 && ctx.data(|d| d.get_temp::<bool>(egui::Id::new("abrir-hecho"))).is_none() {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("abrir-hecho"), true));
            if let Ok(v) = std::env::var("NORDICOE_ABRIR") {
                if v == "girar" {
                    pasar_sonido(ctx, hub, engine::MotorSel::Piano, 0, 1);
                    for _ in 0..25 {
                        pasar_sonido(ctx, hub, engine::MotorSel::Piano, 1, 0);
                    }
                } else if v == "opcion" {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new(ID_MENU), true);
                        d.insert_temp(egui::Id::new(("g-pag", 99)), 7_usize);
                    });
                } else if v == "guarda" {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new(ID_FOCO), FOCO_BANCOS);
                        d.insert_temp(egui::Id::new(("g-pag", 95)), 2_usize);
                    });
                } else if v == "split" {
                    poner_split(setter, p, SplitChoice::C4);
                } else if v == "rack" {
                    fijar_modo(true, false);
                } else if v == "libreria" {
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), FOCO_INICIO));
                } else if v == "fabrica" {
                    cargar_fabrica(ctx, setter, p, hub, 8);
                } else if v == "farf" {
                    let ruta = hub.ubicar(std::path::Path::new("Farfisa Compact.sf2"));
                    cargar_capa(p, hub, engine::MotorSel::Organ, 0, &ruta, 3);
                    set_bool(setter, &p.organ_sf2, true);
                } else if v == "audio" {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new(ID_MENU), true);
                        d.insert_temp(egui::Id::new(("g-pag", 99)), 9_usize);
                    });
                } else if v == "capas" {
                    // para capturas: las segundas capas de órgano, piano y sample
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_CAPA), 7_u8));
                } else if v == "bancos" {
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), FOCO_BANCOS));
                } else if let Ok(n) = v.parse::<i32>() {
                    MINI_ABIERTO.store(n, Ordering::Relaxed);
                }
            }
        }
        PANTALLA_ABIERTA.store(modo_grande(ctx).is_some(), Ordering::Relaxed);
        let dis = diseno();
        // Tamaño real de la ventana, estable: egui toca el rectángulo de pantalla un frame cuando cambia el zoom,
        // así que solo se acepta un valor cuando se repite en dos frames seguidos.
        let cand = ctx.input(|i| i.raw.screen_rect).map(|r| r.size()).unwrap_or(vec2(dis.0, dis.1));
        let (id_cand, id_ok) = (egui::Id::new("ventana-candidata"), egui::Id::new("ventana-estable"));
        let previa: Option<egui::Vec2> = ctx.data(|d| d.get_temp(id_cand));
        let mut estable: Option<egui::Vec2> = ctx.data(|d| d.get_temp(id_ok));
        if estable.is_none() || previa.is_some_and(|q| (q - cand).length() < 0.5) {
            estable = Some(cand);
        }
        let win = estable.unwrap_or(cand);
        ctx.data_mut(|d| {
            d.insert_temp(id_cand, cand);
            d.insert_temp(id_ok, win);
        });
        // El diseño siempre entra entero en la ventana (se achica o agranda y queda centrado).
        let esc = (win.x / dis.0).min(win.y / dis.1).clamp(0.3, 3.0);
        let desp = vec2((win.x - dis.0 * esc) / 2.0, (win.y - dis.1 * esc) / 2.0);
        // Las letras se rasterizan ya al tamaño final (zoom) y la capa se escala igual: nítido a cualquier tamaño.
        ctx.set_zoom_factor(if modo_grande(ctx).is_some() { escala_pantalla(win) } else { esc });
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("win-actual"), win));
        ctx.set_transform_layer(egui::LayerId::background(), egui::emath::TSTransform::new(desp, esc));
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("esc-actual"), esc));
        // La interfaz se repinta continuamente: así las teclas encendidas por MIDI se ven al instante.
        ctx.request_repaint();
        let t_frame = std::time::Instant::now();
        let ahora = ctx.input(|i| i.time);
        let t0: f64 = match ctx.data(|d| d.get_temp::<f64>(egui::Id::new("t-inicio"))) {
            Some(t) => t,
            None => {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("t-inicio"), ahora));
                ahora
            }
        };
        egui::CentralPanel::default().frame(egui::Frame::default().fill(FONDO)).show(ctx, |ui| {
            let ventana = Rect::from_min_size(pos2(0.0, 0.0), vec2(dis.0, dis.1));
            ui.set_clip_rect(ventana);
            ajustar_ventana(ui, setter, p);
            ui.painter().rect_filled(ventana, 0.0, FONDO);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            if es_rack() || es_mini() {
                vista_compacta(ui, ctx, setter, p, keys, hub, ventana, desp, esc);
                accesos_rapidos(ui, setter, p, keys, ventana, esc);
                controles_vista(ui, ventana, esc);
                #[cfg(feature = "colabora")]
                pantalla_colabora(ui, ctx, desp, esc, ventana);
                return;
            }
            let (cuerpo, x0, y0) = instrumento(ui, ctx, setter, p, keys, hub, ventana, None);
            // Con un módulo agrandado, la pantalla grande se dibuja en su capa (si no, quedaría tapada).
            if zoom_rack() {
                rack_en_zoom(ui, ctx, setter, p, keys, hub, ventana, desp, esc);
            } else {
                if lupa_abierta().is_none() {
                    pantalla_grande(ui, ctx, setter, p, hub, ventana);
                }
                tornillos_y_lupa(ui, ctx, setter, p, keys, hub, ventana, desp, esc, x0, y0);
            }
            pantalla_de_inicio(ui, ctx, hub, ventana, ahora - t0);
            boton_zoom(ui, ventana, esc, x0, y0);
            accesos_rapidos(ui, setter, p, keys, ventana, esc);
            controles_vista(ui, ventana, esc);
            #[cfg(feature = "colabora")]
            pantalla_colabora(ui, ctx, desp, esc, ventana);
            if std::env::var_os("NORDICOE_DEBUG").is_some() {
                let ms = t_frame.elapsed().as_secs_f32() * 1000.0;
                ui.painter().text(pos2(cuerpo.left() + 6.0, cuerpo.top() + 2.0), Align2::LEFT_TOP, format!("dibujo {ms:.2} ms · escala {esc:.2}"), skin::f_cond(11.0), Color32::YELLOW);
            }
        });
        dibujar_ayuda(ctx, desp, esc, Rect::from_min_size(pos2(0.0, 0.0), vec2(dis.0, dis.1)));
    }

    /// El instrumento entero (chasis, módulos y teclado) dentro de `ventana`. `mini` = Some(módulo abierto en la pestaña)
    /// cuando se dibuja al 50 % para la vista MINI. Devuelve el cuerpo y el origen de los módulos.
    #[allow(clippy::too_many_arguments)]
    fn instrumento(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>, ventana: Rect, mini: Option<Option<usize>>) -> (Rect, f32, f32) {
            let cuerpo = Rect::from_min_max(ventana.min + vec2(14.0, 60.0 + zoom_extra()), ventana.max - vec2(14.0, 14.0));
            // La media luna cuelga por debajo: la ventana crece, el mueble no.
            let rack = false;
            // Modo completo: costados rojos a los dos lados del panel (más a la derecha, donde va el logo); rack: solo las orejas.
            // El panel crece alrededor de su centro; en MINI queda como en el real (ahí se elige el módulo por su lugar).
            let aumento = if mini.is_none() { PANEL_K } else { 1.0 };
            let x0 = cuerpo.left() + if rack { 48.0 } else { CONTROLES_X - (1531.0 + FX_EXTRA) * (aumento - 1.0) / 2.0 };
            let y0 = cuerpo.top() + CONTROLES_Y;
            dibujar_cuerpo(ui, ctx, cuerpo, x0, y0, rack, true);
            if !es_foto() {
                conectores(ui, x0 + 130.0, y0 - 17.0);
            }

            // MINI usa el mismo skin que la vista completa: la foto si está elegida, si no los módulos dibujados.
            if es_foto() {
                // 1 = base de MINI, 2 = base tapada por un módulo agrandado: no comparte controles con el de adelante.
                let tapado = mini.is_none() && (lupa_abierta().is_some() || zoom_rack());
                FOTO_SAL.with(|s| s.set(if mini.is_some() { 1 } else if tapado { 2 } else { 0 }));
                FOTO_AUMENTO.with(|a| a.set(aumento));
                vista_foto(ui, ctx, setter, p, keys, hub, x0, y0);
                FOTO_SAL.with(|s| s.set(0));
                if mini.is_none() && !tapado {
                    capas_foto(ui, setter, p, keys, hub);
                }
                FOTO_AUMENTO.with(|a| a.set(1.0));
            } else {
                for (i, (_, x, w)) in MODULOS.into_iter().enumerate() {
                    if mini.flatten() != Some(i) {
                        dibujar_modulo(ui, i, Rect::from_min_size(pos2(x0 + x, y0), vec2(w, ALTO_PANEL)), ctx, setter, p, keys, hub);
                    }
                }
            }
            // Lo que está en la pestaña queda marcado en su lugar.
            if let Some(a) = mini.flatten() {
                let r = lugar_modulo(a, x0, y0);
                ui.painter().rect_filled(r.shrink(3.0), 8.0, Color32::from_black_alpha(170));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, if r.width() < 140.0 { "▶" } else { MODULOS[a].0 }, skin::f_marca(26.0), SERIGRAFIA);
            }

            let fondo_paneles = y0 + ALTO_PANEL;
            if rack {
                creditos(ui, hub, pos2(x0 + 706.0, fondo_paneles + 25.0), 10.0);
            }
            // Logo: en el rojo de la derecha (como «electro 6» en el Nord); en rack, abajo a la derecha.
            if rack {
                logo(ui, pos2(x0 + 1531.0 + FX_EXTRA - 55.0, fondo_paneles + 16.0), 110.0, Color32::from_rgb(236, 222, 218));
            } else {
                let libre = Rect::from_min_max(pos2(x0 + (1531.0 + FX_EXTRA) * aumento + 16.0, y0), pos2(cuerpo.right() - TAPA - 8.0, y0 + ALTO_PANEL));
                let ancho = (libre.width() - 10.0).min(330.0);
                let claro = Color32::from_rgb(240, 226, 222);
                let cy = y0 + ALTO_PANEL * 0.80;
                logo(ui, pos2(libre.center().x, cy), ancho, claro);
                let y = cy + ancho * 0.07 + 12.0;
                ui.painter().line_segment([pos2(libre.center().x - ancho / 2.0, y), pos2(libre.center().x + ancho / 2.0, y)], Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(240, 226, 222, 170)));
                let sk = skin::obtener(ctx);
                let w = ancho * 0.56;
                let h = w * sk.electric.size().y / sk.electric.size().x;
                skin::imagen(ui.painter(), &sk.electric, Rect::from_min_size(pos2(libre.center().x + ancho / 2.0 - w, y + 8.0), vec2(w, h)), claro);
            }

            // Teclado de 73 teclas (no se dibuja en el modo rack).
            if !rack {
                let kw = cuerpo.width() - 2.0 * if rack { 54.0 } else { TAPA + CACHETE };
                let kb = Rect::from_min_size(pos2(cuerpo.center().x - kw / 2.0, fondo_paneles + BAJO_CONTROLES), vec2(kw, kw * teclado73::PROPORCION));
                ui.scope_builder(egui::UiBuilder::new().max_rect(kb), |ui| keyboard(ui, keys));
                marca_split(ui, p, kb);
                dibujar_costados(ui, cuerpo, kb.top(), false);
                canto_chapa(ui, cuerpo.left() + TAPA - 4.0, cuerpo.right() - TAPA + 4.0, kb);
                dibujar_costados(ui, cuerpo, kb.top(), true);
                liston(ui.painter(), Rect::from_min_max(pos2(kb.left() - 1.0, kb.bottom()), pos2(kb.right() + 1.0, cuerpo.bottom() - 7.0)), kb);
                creditos(ui, hub, pos2(ventana.center().x, ventana.bottom() - 3.0), 19.0);
            }

        (cuerpo, x0, y0)
    }

    /// La barra bajo las teclas, como en el Nord: negra, derecha de costado a costado y al nivel de abajo de la
    /// madera; la sombra del teclado arriba, un reflejo suave de cada blanca y el filo de abajo apenas iluminado.
    fn liston(p: &egui::Painter, r: Rect, kb: Rect) {
        const TONOS: [(f32, u8); 7] = [(0.0, 4), (0.18, 16), (0.38, 44), (0.56, 26), (0.8, 18), (0.92, 48), (1.0, 12)];
        let tono = |g: u8| Color32::from_rgb(g, g, g.saturating_add(2));
        for t in TONOS.windows(2) {
            let y = |f: f32| r.top() + r.height() * f;
            grad_v(p, Rect::from_min_max(pos2(r.left(), y(t[0].0)), pos2(r.right(), y(t[1].0))), tono(t[0].1), tono(t[1].1));
        }
        for par in teclado73::BLANCAS.windows(2) {
            let (a, b) = (kb.left() + par[0] * kb.width(), kb.left() + par[1] * kb.width());
            let (y0, y1) = (r.top() + 2.0, r.top() + r.height() * 0.62);
            let mut m = egui::Mesh::default();
            for (x, alfa) in [(a + 2.0, 0), ((a + b) / 2.0, 14), (b - 2.0, 0)] {
                m.colored_vertex(pos2(x, y0), Color32::from_white_alpha(alfa));
                m.colored_vertex(pos2(x, y1), Color32::TRANSPARENT);
            }
            m.indices.extend_from_slice(&[0, 2, 3, 0, 3, 1, 2, 4, 5, 2, 5, 3]);
            p.add(egui::Shape::mesh(m));
        }
    }

    /// Los costados: una sola pieza de cada lado, al ras de la chapa y ensanchada junto a las teclas.
    /// Se dibujan enteros antes del canto (que así pasa por encima del costado) y después se repite solo la
    /// madera, montada sobre todo. `y_kb` es el borde de arriba del teclado.
    fn dibujar_costados(ui: &egui::Ui, cuerpo: Rect, y_kb: f32, solo_madera: bool) {
        let sk = skin::obtener(ui.ctx());
        let ancho = TAPA + CACHETE;
        // Cortes en el sprite (filas de 1000) y dónde caen: las puntas y la junta con el canto no se deforman.
        // Misma escala vertical que la chapa: el canto (fila 523) cae justo donde arrancan las teclas.
        let filas = [0.0, 523.0, 1000.0];
        let ys = [cuerpo.top() - 2.0, y_kb, cuerpo.bottom() + 3.0];
        // Se montan un pelo sobre las teclas de las puntas: que no quede luz entre medio.
        let ancho = ancho + 2.0;
        // En el sprite derecho el costado de las teclas ocupa la primera parte; la junta y la madera, el resto.
        let corte = 46.0 / 136.0;
        for (sp, x, der) in [(&sk.costado_izq, cuerpo.left(), false), (&sk.costado_der, cuerpo.right() - ancho, true)] {
            let (u0, u1) = match (solo_madera, der) {
                (false, _) => (0.0, 1.0),
                (true, true) => (corte, 1.0),
                (true, false) => (0.0, 1.0 - corte),
            };
            for k in 0..2 {
                skin::imagen_parte(ui.painter(), sp, Rect::from_min_max(pos2(x + u0 * ancho, ys[k]), pos2(x + u1 * ancho, ys[k + 1])), u0, u1, filas[k] / 1000.0, filas[k + 1] / 1000.0, Color32::WHITE);
            }
        }
    }

    /// Canto delantero de la chapa: termina redondeado sobre el arranque de las teclas, que quedan
    /// hundidas debajo, reciben su sombra y se reflejan apenas en él. `kb` es el teclado.
    fn canto_chapa(ui: &egui::Ui, izq: f32, der: f32, kb: Rect) {
        let p = ui.painter();
        let y = kb.top();
        // Sombra del canto sobre las teclas y los costados, desde su borde (tapa la fila roja de arriba del teclado).
        p.rect_filled(Rect::from_min_max(pos2(izq, y - 0.5), pos2(der, y + 2.5)), 0.0, Color32::from_rgb(20, 6, 9));
        grad_v(p, Rect::from_min_max(pos2(izq, y + 2.5), pos2(der, y + 28.0)), Color32::from_black_alpha(165), Color32::TRANSPARENT);
        // La ranura en sombra entre las teclas de las puntas y el costado.
        let oscuro = Color32::from_black_alpha(170);
        grad_h(p, Rect::from_min_max(pos2(kb.left() - 7.0, y), pos2(kb.left() + 0.5, kb.bottom())), Color32::TRANSPARENT, oscuro);
        grad_h(p, Rect::from_min_max(pos2(kb.right() - 0.5, y), pos2(kb.right() + 7.0, kb.bottom())), oscuro, Color32::TRANSPARENT);
    }

    /// Dibuja el logo NORDICOe (blanco sobre transparente) centrado en `c` con ese ancho.
    fn logo(ui: &egui::Ui, c: egui::Pos2, ancho: f32, tinte: Color32) {
        // El zoom de egui acá solo sirve para rasterizar las letras: en pantalla manda la escala de la ventana.
        let ppp = ui.ctx().native_pixels_per_point().unwrap_or(1.0);
        let t = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or(egui::emath::TSTransform::IDENTITY);
        let tex = skin::logo_exacto(ui.ctx(), (ancho * t.scaling * ppp).round() as usize);
        let [w, h] = tex.size();
        // Tamaño y esquina en píxeles enteros de pantalla, llevados de vuelta a las medidas del instrumento.
        let lado = vec2(w as f32, h as f32) / ppp;
        let esquina = ((t * c - lado / 2.0).to_vec2() * ppp).round() / ppp;
        let r = Rect::from_min_size(t.inverse() * esquina.to_pos2(), lado / t.scaling);
        ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tinte);
    }

    /// Pantalla de inicio: la placa roja vacía con el logo en el centro, los datos del autor y una barra de carga;
    /// cuando termina (y las bibliotecas ya están escaneadas) se funde y aparece el panel.
    #[allow(clippy::too_many_arguments)]
    fn pantalla_de_inicio(ui: &mut egui::Ui, ctx: &egui::Context, hub: &Arc<hub::Hub>, ventana: Rect, _desde_abrir: f64) {
        const MINIMO: f64 = 5.2;
        // Primero se deja que la ventana termine de abrir; recién ahí entra el texto.
        const ESPERA: f64 = 0.8;
        const FONDO_PRES: (u8, u8, u8) = (0, 0, 0);
        const MAXIMO: f64 = 9.0;
        const FUNDIDO: f64 = 0.7;
        // Reloj propio, cuadro a cuadro: una traba al abrir (decodificar imágenes) no se come la animación.
        let id_reloj = egui::Id::new("t-reloj");
        let reloj = ctx.data(|d| d.get_temp::<f64>(id_reloj)).unwrap_or(0.0) + f64::from(ctx.input(|i| i.unstable_dt).min(0.1));
        ctx.data_mut(|d| d.insert_temp(id_reloj, reloj));
        let t = reloj - ESPERA;
        let id_fin = egui::Id::new("t-listo");
        let ocupado = hub.escaneando() || [engine::MotorSel::Organ, engine::MotorSel::Piano, engine::MotorSel::Sample].into_iter().any(|m| hub.estado(m).cargando);
        let mut fin: Option<f64> = ctx.data(|d| d.get_temp(id_fin));
        let salto = t > 0.4 && ctx.input(|i| i.pointer.any_click());
        if fin.is_none() && ((t >= MINIMO && !ocupado) || t >= MAXIMO || salto) {
            ctx.data_mut(|d| d.insert_temp(id_fin, t));
            fin = Some(t);
        }
        let alfa = match fin {
            Some(f) => (1.0 - (t - f) / FUNDIDO).clamp(0.0, 1.0) as f32,
            None => 1.0,
        };
        if alfa <= 0.0 {
            return;
        }
        // La barra avanza con el tiempo pero no llega al final mientras se escanean bibliotecas.
        let progreso = match fin {
            Some(_) => 1.0,
            None => ((t / MINIMO).clamp(0.0, 1.0) * if ocupado { 0.9 } else { 1.0 }) as f32,
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(ventana), |ui| {
            ui.set_opacity(alfa);
            ui.set_clip_rect(ventana);
            ui.painter().rect_filled(ventana, 0.0, Color32::from_rgb(FONDO_PRES.0, FONDO_PRES.1, FONDO_PRES.2));
            // Cada cosa entra un poco después que la anterior, subiendo apenas.
            let entra = |desde: f64| {
                let x = ((t - desde) / 0.9).clamp(0.0, 1.0) as f32;
                1.0 - (1.0 - x).powi(3)
            };
            // Solo el render isométrico, a la derecha y de alto completo, fundiéndose en el negro.
            let sk = skin::obtener(ctx);
            let w_iso = ventana.height() * 16.0 / 9.0;
            let iso = Rect::from_min_max(pos2(ventana.right() - w_iso, ventana.top()), ventana.right_bottom());
            skin::imagen(ui.painter(), &sk.presentacion, iso, Color32::WHITE);
            grad_h(ui.painter(), Rect::from_min_max(iso.min, pos2(iso.left() + w_iso * 0.30, iso.bottom())), Color32::BLACK, Color32::TRANSPARENT);
            let c = pos2(ventana.left() + (ventana.width() - w_iso * 0.82) / 2.0, ventana.center().y);
            let crema = Color32::from_rgb(244, 232, 228);
            let e = entra(0.0);
            logo(ui, pos2(c.x, c.y - 214.0 + (1.0 - e) * 22.0), 820.0, crema.gamma_multiply(e));
            let w_el = 820.0 * 0.5;
            let h_el = w_el * sk.electric.size().y / sk.electric.size().x;
            skin::imagen(ui.painter(), &sk.electric, Rect::from_min_size(pos2(c.x + 410.0 - w_el, c.y - 126.0 + (1.0 - e) * 22.0), vec2(w_el, h_el)), crema.gamma_multiply(e));
            let p = ui.painter();
            let linea = |i: f64, y: f32, texto: String, tam: f32, opaco: f32| {
                let e = entra(0.9 + i * 0.85);
                let color = Color32::from_rgb(244, 232, 228).gamma_multiply(e * opaco);
                p.text(pos2(c.x, c.y + y + (1.0 - e) * 40.0), Align2::CENTER_CENTER, texto, skin::f_cond(tam), color);
            };
            linea(0.0, 62.0, tr!("Instrumento eléctrico en capas · órgano · piano · cuerdas", "Electric instrument in layers · organ · piano · strings").into(), 46.0, 1.0);
            let trazo = 560.0 * entra(1.3);
            p.line_segment([pos2(c.x - trazo, c.y + 94.0), pos2(c.x + trazo, c.y + 94.0)], Stroke::new(2.5_f32, Color32::from_rgb(202, 22, 44)));
            linea(1.0, 128.0, trf!("Creado por Gustavo Silva (Meteoro) · 2026  ·  versión {}", "Created by Gustavo Silva (Meteoro) · 2026  ·  version {}", env!("CARGO_PKG_VERSION")), 32.0, 0.85);
            linea(2.0, 172.0, tr!("Las bibliotecas de terceros pertenecen a sus autores y no forman parte de NORDICOe.", "Third-party libraries belong to their authors and are not part of NORDICOe.").into(), 26.0, 0.65);
            // Barra de carga, con un brillo que la recorre.
            let barra = Rect::from_center_size(pos2(c.x, c.y + 238.0), vec2(820.0, 14.0));
            p.rect_filled(barra, 7.0, Color32::from_rgba_unmultiplied(120, 10, 18, 230));
            let lleno = barra.width() * progreso;
            p.rect_filled(Rect::from_min_size(barra.min, vec2(lleno, barra.height())), 7.0, Color32::from_rgb(244, 230, 226));
            let brillo = (t * 0.7).fract() as f32 * lleno;
            let b = Rect::from_min_max(pos2(barra.left() + (brillo - 60.0).max(0.0), barra.top()), pos2(barra.left() + (brillo + 60.0).min(lleno), barra.bottom()));
            if b.width() > 0.0 {
                p.rect_filled(b, 7.0, Color32::from_rgba_unmultiplied(255, 190, 90, 110));
            }
            let estado = if progreso >= 1.0 { tr!("Listo", "Ready") } else if ocupado { tr!("Buscando bibliotecas de sonidos…", "Searching sound libraries…") } else { tr!("Cargando…", "Loading…") };
            linea(2.0, 282.0, estado.into(), 27.0, 0.8);
            // Mientras se ve la pantalla, el mouse no toca el panel de abajo.
            ui.interact(ventana, egui::Id::new("inicio-captura"), Sense::click_and_drag());
            ui.ctx().data_mut(|d| d.remove_temp::<String>(egui::Id::new(ID_AYUDA)));
        });
    }

    /// Degradado horizontal (izquierda → derecha), esquinas rectas.
    fn grad_h(p: &egui::Painter, r: Rect, izq: Color32, der: Color32) {
        let mut m = egui::Mesh::default();
        m.colored_vertex(r.left_top(), izq);
        m.colored_vertex(r.right_top(), der);
        m.colored_vertex(r.right_bottom(), der);
        m.colored_vertex(r.left_bottom(), izq);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(m));
    }

    /// Cuerpo: chapa roja entre dos tapas laterales a ras (cada pieza se dibuja una sola vez, sin bordes encimados).
    /// En modo rack las tapas son las «orejas» del rack, con sus tornillos.
    fn dibujar_cuerpo(ui: &mut egui::Ui, ctx: &egui::Context, cuerpo: Rect, x0: f32, y0: f32, rack: bool, con_tornillos: bool) {
        let sk = skin::obtener(ctx);
        let p = ui.painter();
        for (i, a) in [(14.0_f32, 18u8), (9.0, 26), (4.0, 40)] {
            p.rect_filled(cuerpo.expand(i).translate(vec2(0.0, 5.0)), 14.0 + i, Color32::from_black_alpha(a));
        }
        let ancho_tapa = if rack { 40.0 } else { TAPA };
        // Chapa entre las tapas (sus extremos quedan debajo de ellas).
        let chapa_r = Rect::from_min_max(pos2(cuerpo.left() + ancho_tapa - 2.0, cuerpo.top()), pos2(cuerpo.right() - ancho_tapa + 2.0, cuerpo.bottom()));
        // Filo, superficie y canto salen juntos del render: el canto termina justo donde arrancan las teclas.
        let y_kb = y0 + ALTO_PANEL + BAJO_CONTROLES;
        p.rect_filled(Rect::from_min_max(pos2(chapa_r.left(), y_kb - 4.0), chapa_r.right_bottom()), 0.0, Color32::from_rgb(11, 11, 12));
        // La chapa del render, a su escala: cada punta es la del render (la izquierda, espejada) y hacia el medio se
        // repite ida y vuelta, así no hay ni un corte ni se estira la textura.
        const FIN: f32 = 1449.0; // ancho del recorte en píxeles del render
        // La chapa llega justo hasta la cara de la madera (lo que mide la madera dentro del costado), sin montarse.
        let madera = (TAPA + CACHETE + 2.0) * 90.0 / 136.0;
        let (izq, der) = (cuerpo.left() + madera - 0.3, cuerpo.right() - madera + 0.3);
        let medio = (izq + der) / 2.0;
        let k = ((der - izq) / 2.0 / (FIN + 1428.0)).max((y_kb - cuerpo.top() + 2.0) / 832.0);
        let a = ((der - izq) / 2.0 / k - FIN).max(0.0);
        for (x0, x1, s0, s1) in [(izq, medio - a * k, FIN, 0.0), (medio - a * k, medio, 0.0, a), (medio, medio + a * k, a, 0.0), (medio + a * k, der, 0.0, FIN)] {
            skin::imagen_parte(p, &sk.chapa_render, Rect::from_min_max(pos2(x0, cuerpo.top() - 2.0), pos2(x1, y_kb)), s0 / FIN, s1 / FIN, 0.0, 1.0, Color32::WHITE);
        }
        if rack {
        skin::imagen_parte(p, &sk.extremo_izq, Rect::from_min_max(cuerpo.left_top(), pos2(cuerpo.left() + ancho_tapa, cuerpo.bottom())), 2.0 / 64.0, 49.0 / 64.0, 3.0 / 690.0, 671.0 / 690.0, Color32::WHITE);
        skin::imagen_parte(p, &sk.extremo_der, Rect::from_min_max(pos2(cuerpo.right() - ancho_tapa, cuerpo.top()), cuerpo.right_bottom()), 14.0 / 64.0, 62.0 / 64.0, 3.0 / 690.0, 671.0 / 690.0, Color32::WHITE);
        }
        // En la vista FOTO las conexiones, sus rótulos y los tornillos vienen en el render.
        if !es_foto() {
            // Conexiones sobre el borde trasero, como en «panel real»: los dos soportes del atril y las fichas.
            let borde = cuerpo.top() - 1.0;
            let encima = |cx: f32, w: f32, h: f32| Rect::from_min_size(pos2(cx - w / 2.0, borde - h), vec2(w, h));
            for frac in [0.279_f32, 0.742] {
                skin::imagen(p, &sk.soporte, encima(cuerpo.left() + frac * cuerpo.width(), 62.0, 26.0), Color32::WHITE);
            }
            for frac in [0.643_f32, 0.965] {
                skin::imagen(p, &sk.ficha, encima(cuerpo.left() + frac * cuerpo.width(), 34.0, 8.0), Color32::WHITE);
            }
            // Una ficha sobre cada rótulo de conexión (menos HEADPHONES, que en el original no asoma).
            let centros = centros_conectores(p, x0 + 130.0);
            for cx in centros.iter().skip(1) {
                skin::imagen(p, &sk.ficha, encima(*cx, 34.0, 8.0), Color32::WHITE);
            }
            tornillo(p, pos2(centros[0] - 48.0, cuerpo.top() + 30.0), 6.0, 0.9);
        }
        // Tornillos negros entre secciones.
        let (y_alto, y_bajo) = (y0 - 14.0, y0 + ALTO_PANEL + 12.0);
        // Sin los de las esquinas: quedan solo unos pocos, arriba entre módulos y dos abajo.
        for (i, gx) in [646.0_f32, 886.0, 1042.0, 1378.0].iter().enumerate().filter(|_| con_tornillos && !es_foto()) {
            tornillo(p, pos2(x0 + gx, y_alto), 4.6, 0.4 + i as f32 * 0.9);
            if i == 1 || i == 2 {
                tornillo(p, pos2(x0 + gx, y_bajo), 4.6, 1.1 + i as f32 * 0.7);
            }
        }
        // Orejas del rack: dos tornillos en cada lateral.
        if rack {
            for izq in [true, false] {
                let x = if izq { cuerpo.left() + ancho_tapa / 2.0 } else { cuerpo.right() - ancho_tapa / 2.0 };
                for fy in [0.18_f32, 0.82] {
                    tornillo(p, pos2(x, cuerpo.top() + cuerpo.height() * fy), 5.4, 0.6 + fy * 3.0);
                }
            }
        }
    }

    /// Fila de conectores serigrafiados sobre el borde, arriba a la izquierda (como el panel de referencia).
    /// Rótulos del borde de arriba (texto, desplazamiento desde el inicio de la fila). Cada uno tiene su conector
    /// justo encima, en el borde trasero: texto y plug salen de esta misma tabla, así no se pueden desalinear.
    const CONECTORES: [(&str, f32); 5] = [("HEADPHONES", 0.0), ("LEFT OUT", 74.0), ("RIGHT OUT", 124.0), ("CONTROL\nPEDAL", 178.0), ("MONITOR\nIN", 232.0)];

    /// Centro horizontal de cada rótulo (según el ancho real del texto) para una fila que empieza en `x`.
    fn centros_conectores(p: &egui::Painter, x: f32) -> [f32; 5] {
        let mut c = [0.0_f32; 5];
        for (i, (t, dx)) in CONECTORES.iter().enumerate() {
            let ancho = t.split('\n').map(|l| p.layout_no_wrap(l.to_string(), skin::f_titulo(8.5), Color32::WHITE).size().x).fold(0.0_f32, f32::max);
            c[i] = x + dx + ancho / 2.0;
        }
        c
    }

    /// Fila de conectores serigrafiados sobre el borde, arriba a la izquierda (como el panel de referencia); cada texto
    /// va centrado debajo de su plug.
    fn conectores(ui: &mut egui::Ui, x: f32, y: f32) {
        let p = ui.painter();
        let tinta = Color32::from_rgb(246, 232, 226);
        let centros = centros_conectores(p, x);
        for ((t, _), cx) in CONECTORES.iter().zip(centros) {
            for (i, linea) in t.split('\n').enumerate() {
                p.text(pos2(cx, y + i as f32 * 9.0), Align2::CENTER_CENTER, linea, skin::f_titulo(8.5), tinta);
            }
        }
    }

    // ───────────────────────── luz y volumen ─────────────────────────

    /// Rectángulo con degradado vertical (arriba → abajo), esquinas rectas.
    fn grad_v(p: &egui::Painter, r: Rect, arriba: Color32, abajo: Color32) {
        let mut m = egui::Mesh::default();
        m.colored_vertex(r.left_top(), arriba);
        m.colored_vertex(r.right_top(), arriba);
        m.colored_vertex(r.right_bottom(), abajo);
        m.colored_vertex(r.left_bottom(), abajo);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(m));
    }

    /// Rectángulo redondeado con degradado vertical: bandas finas recortadas a las esquinas.
    fn grad_redondo(p: &egui::Painter, r: Rect, rad: f32, arriba: Color32, abajo: Color32) {
        let n = (r.height() / 3.0).ceil().max(2.0) as usize;
        let lerp = |t: f32| {
            let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
            Color32::from_rgba_unmultiplied(f(arriba.r(), abajo.r()), f(arriba.g(), abajo.g()), f(arriba.b(), abajo.b()), f(arriba.a(), abajo.a()))
        };
        p.rect_filled(r, rad, lerp(0.5));
        for i in 0..n {
            let t0 = i as f32 / n as f32;
            let y0 = r.top() + t0 * r.height();
            let y1 = (r.top() + (i + 1) as f32 / n as f32 * r.height()).min(r.bottom());
            // en las puntas se respeta la curva de la esquina
            let d = (rad - (y0 - r.top())).max(rad - (r.bottom() - y1)).max(0.0);
            let inset = if d > 0.0 { rad - (rad * rad - (rad - d).max(0.0).powi(2)).max(0.0).sqrt() } else { 0.0 };
            p.rect_filled(Rect::from_min_max(pos2(r.left() + inset, y0), pos2(r.right() - inset, y1 + 0.5)), 0.0, lerp((t0 + 0.5 / n as f32).min(1.0)));
        }
    }

    /// Sombra suave (capas) debajo de un rectángulo.
    fn sombra_suave(p: &egui::Painter, r: Rect, rad: f32, dy: f32, fuerza: u8) {
        for (e, a) in [(7.0_f32, 0.10_f32), (5.0, 0.16), (3.0, 0.26), (1.5, 0.42)] {
            p.rect_filled(r.expand(e).translate(vec2(0.0, dy)), rad + e, Color32::from_black_alpha((fuerza as f32 * a) as u8));
        }
    }

    /// Tornillo Phillips negro con brillo especular.
    fn tornillo(p: &egui::Painter, c: egui::Pos2, radio: f32, giro: f32) {
        // asiento hundido y, encima, el tornillo de la hoja de botones, cada uno con su giro
        p.circle_filled(c + vec2(0.0, 0.8), radio + 1.6, Color32::from_rgba_unmultiplied(30, 0, 3, 150));
        p.circle_filled(c, radio + 0.8, Color32::from_rgb(8, 8, 9));
        let sk = skin::obtener(p.ctx());
        skin::imagen_girada(p, &sk.tornillo, c, vec2(radio * 2.1, radio * 2.1), giro, Color32::WHITE);
    }

    /// Texto fino con los créditos de las bibliotecas de terceros que están sonando.
    /// Los créditos completos de las bibliotecas cargadas, uno por línea.
    fn creditos_texto(hub: &Arc<hub::Hub>) -> String {
        let mut partes = Vec::new();
        for (nombre, motor) in [("ORGAN", engine::MotorSel::Organ), ("PIANO", engine::MotorSel::Piano), ("SAMPLE", engine::MotorSel::Sample)] {
            let e = hub.estado(motor);
            if !e.credito.is_empty() {
                partes.push(format!("{nombre}: {}", e.credito));
            }
        }
        partes.join("\n")
    }

    /// Aviso corto al filo de abajo; el detalle de cada biblioteca aparece al pasar el mouse.
    fn creditos(ui: &mut egui::Ui, hub: &Arc<hub::Hub>, centro_abajo: egui::Pos2, letra: f32) {
        let detalle = creditos_texto(hub);
        if detalle.is_empty() {
            return;
        }
        // Se muestra un rato al abrir y después se apaga; con el mouse encima vuelve.
        const DURA: f64 = 8.0;
        let ahora = ui.input(|i| i.time);
        let desde: f64 = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(egui::Id::new("creditos-desde"), || ahora));
        let aviso = tr!("Bibliotecas de terceros · uso personal", "Third-party libraries · personal use");
        let medida = ui.painter().layout_no_wrap(aviso.to_string(), skin::f_cond(letra), Color32::WHITE).size();
        let r = Align2::CENTER_BOTTOM.anchor_size(centro_abajo, medida);
        let resp = ui.interact(r, egui::Id::new("creditos"), Sense::hover());
        let queda = DURA - (ahora - desde);
        // el último segundo se desvanece
        let luz = if resp.hovered() { 1.0 } else { queda.clamp(0.0, 1.0) as f32 };
        if luz > 0.0 {
            ui.painter().text(centro_abajo, Align2::CENTER_BOTTOM, aviso, skin::f_cond(letra), Color32::from_rgb(168, 160, 158).gamma_multiply(luz));
        }
        if queda > 0.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((queda - 1.0).max(0.03)));
        }
        resp.ayuda(detalle);
    }

    // ───────────────────────── piezas de la serigrafía ─────────────────────────

    /// Panel negro de una sección con su cabecera crema y el título en Eurostile. Devuelve el interior.
    fn panel_negro(ui: &egui::Ui, r: Rect, titulo: &str) -> Rect {
        let p = ui.painter();
        p.rect_filled(r, 5.0, NEGRO_PANEL);
        p.rect_stroke(r, 5.0, Stroke::new(1.5_f32, BORDE_PANEL), egui::StrokeKind::Inside);
        let banda = Rect::from_min_max(r.left_top() + vec2(1.0, 1.0), pos2(r.right() - 1.0, r.top() + 19.0));
        grad_redondo(p, banda, 3.0, Color32::from_rgb(244, 241, 228), Color32::from_rgb(214, 209, 190));
        p.rect_stroke(banda, 3.0, Stroke::new(1.0_f32, Color32::from_rgb(150, 144, 126)), egui::StrokeKind::Inside);
        p.text(banda.center() + vec2(0.0, 0.5), Align2::CENTER_CENTER, titulo, skin::f_marca(11.5), TINTA_OSCURA);
                Rect::from_min_max(pos2(r.left() + 5.0, r.top() + 23.0), pos2(r.right() - 5.0, r.bottom() - 5.0))
    }

    /// Placa crema (LEVEL + KBD ZONE y otros controles de nivel).
    fn placa_crema(ui: &egui::Ui, r: Rect) -> Rect {
        let p = ui.painter();
        p.rect_filled(r, 4.0, CREMA);
        p.rect_stroke(r, 4.0, Stroke::new(1.0_f32, Color32::from_rgb(168, 164, 150)), egui::StrokeKind::Inside);
        r.shrink(3.0)
    }

    /// Caja de grupo (negra con borde claro, o roja): título impreso con su subrayado. Devuelve el interior.
    fn caja(ui: &egui::Ui, r: Rect, titulo: &str, roja: bool) -> Rect {
        let p = ui.painter();
        let (relleno, borde) = if roja { (CAJA_ROJA, Color32::from_rgb(236, 196, 196)) } else { (CAJA_OSCURA, CAJA_BORDE) };
        p.rect_filled(r, 5.0, relleno);
        p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, borde), egui::StrokeKind::Inside);
        let mut tope = r.top() + 5.0;
        if !titulo.is_empty() {
            p.text(pos2(r.center().x, r.top() + 11.5), Align2::CENTER_CENTER, titulo, skin::f_titulo(10.5), SERIGRAFIA);
            p.line_segment([pos2(r.left() + 8.0, r.top() + 21.0), pos2(r.right() - 8.0, r.top() + 21.0)], Stroke::new(1.0_f32, if roja { Color32::from_rgb(236, 196, 196) } else { CAJA_BORDE }));
            tope = r.top() + 24.0;
        }
        Rect::from_min_max(pos2(r.left() + 5.0, tope), pos2(r.right() - 5.0, r.bottom() - 3.0))
    }

    /// Sub-rectángulo de `base` en coordenadas relativas.
    fn sub(base: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(base.left() + x, base.top() + y), vec2(w, h))
    }

    fn en(ui: &mut egui::Ui, r: Rect, f: impl FnOnce(&mut egui::Ui)) {
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            f(ui)
        });
    }

    /// Botón sin texto: LED arriba (si tiene) y el rótulo impreso debajo.
    fn bt_base(ui: &mut egui::Ui, rotulo: &str, ancho: f32, led: Option<bool>, claro: bool) -> egui::Response {
        let sk = skin::obtener(ui.ctx());
        let (rect, resp) = ui.allocate_exact_size(vec2(ancho, 44.0), Sense::click());
        let p = ui.painter();
        let cx = rect.center().x;
        if let Some(on) = led {
            skin::imagen(p, sk.led_para(if on { 0 } else { 4 }, 18.0 * esc_actual(ui)), Rect::from_center_size(pos2(cx, rect.top() + 5.0), vec2(18.0, 18.0)), Color32::WHITE);
        }
        let mut b = Rect::from_center_size(pos2(cx, rect.top() + 19.0), vec2((ancho - 4.0).min(34.0), 16.0));
        if resp.is_pointer_button_down_on() {
            b = b.translate(vec2(0.0, 1.0));
        }
        sombra_suave(p, b, 4.0, 2.0, 160);
        let sprite = if claro { &sk.btn_negro } else { &sk.btn_gris };
        skin::imagen_9(p, sprite, b, 10.0, 3.5, if resp.hovered() { Color32::WHITE } else { Color32::from_gray(225) });
        p.text(pos2(cx, rect.top() + 35.0), Align2::CENTER_CENTER, rotulo, skin::f_cond(10.5), if claro { TINTA_OSCURA } else { SERIGRAFIA });
        resp
    }

    /// Botón que enciende/apaga un parámetro (su LED muestra el estado).
    fn bt(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, rotulo: &str, ancho: f32) {
        if bt_base(ui, rotulo, ancho, Some(param.value()), false).clicked() {
            set_bool(setter, param, !param.value());
        }
    }

    /// Lista de LEDs con su rótulo al lado (el elegido encendido); tocar un renglón lo elige.
    fn lista_leds<T: Enum + PartialEq + Copy + 'static>(ui: &mut egui::Ui, setter: &ParamSetter, param: &EnumParam<T>, items: &[(T, &str)], ancho: f32, alto: f32) {
        let sk = skin::obtener(ui.ctx());
        let actual = param.value();
        for (valor, rotulo) in items {
            let (rect, resp) = ui.allocate_exact_size(vec2(ancho, alto), Sense::click());
            let activo = actual == *valor;
            let p = ui.painter();
            skin::imagen(p, sk.led_para(if activo { 0 } else { 4 }, 18.0 * esc_actual(ui)), Rect::from_center_size(pos2(rect.left() + 7.0, rect.center().y), vec2(18.0, 18.0)), Color32::WHITE);
            p.text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, rotulo, skin::f_cond(11.5), if activo { SERIGRAFIA } else { Color32::from_rgb(160, 162, 158) });
            if resp.clicked() && !activo {
                set_enum(setter, param, *valor);
            }
        }
    }

    /// Botón que pasa al siguiente valor de un parámetro enumerado (el SELECT del Nord).
    fn ciclar<T: Enum + PartialEq + Copy + 'static>(ui: &mut egui::Ui, setter: &ParamSetter, param: &EnumParam<T>, items: &[(T, &str)], rotulo: &str, ancho: f32) {
        let actual = param.value();
        let i = items.iter().position(|(v, _)| *v == actual).unwrap_or(0);
        if bt_base(ui, rotulo, ancho, None, false).clicked() {
            set_enum(setter, param, items[(i + 1) % items.len()].0);
        }
    }

    fn knob(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str) {
        knob_g(ui, setter, param, label, false, 1.0);
    }

    fn knob_e(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str, e: f32) {
        knob_g(ui, setter, param, label, false, e);
    }

    /// Perilla: la del atlas girando, once marcas y el 0 y el 10 impresos; el rótulo, debajo.
    /// `claro` la dibuja con tinta oscura (sobre la placa crema); `e` la agranda.
    fn knob_g(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str, claro: bool, e: f32) {
        let sk = skin::obtener(ui.ctx());
        let (rect, resp) = ui.allocate_exact_size(vec2(44.0 * e, 58.0 * e), Sense::click_and_drag());
        if resp.drag_started() {
            setter.begin_set_parameter(param);
        }
        if resp.dragged() {
            let n = (param.unmodulated_normalized_value() - resp.drag_delta().y / 160.0).clamp(0.0, 1.0);
            setter.set_parameter_normalized(param, n);
        }
        if resp.drag_stopped() {
            setter.end_set_parameter(param);
        }
        if resp.double_clicked() {
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, param.default_normalized_value());
            setter.end_set_parameter(param);
        }
        let n = param.unmodulated_normalized_value();
        let c = pos2(rect.center().x, rect.top() + 22.0 * e);
        let p = ui.painter();
        let tinta = if claro { TINTA_OSCURA } else { SERIGRAFIA };
        for k in 0..=10 {
            let a = (-135.0 + 270.0 * k as f32 / 10.0).to_radians();
            p.circle_filled(c + vec2(a.sin(), -a.cos()) * 21.5 * e, 0.9 * e.sqrt(), if claro { Color32::from_gray(60) } else { Color32::from_gray(170) });
        }
        let lado = 33.0 * e;
        for (k, a) in [(1.18_f32, 22u8), (1.1, 40), (1.03, 70)] {
            p.circle_filled(c + vec2(1.5, 3.2) * e, lado * 0.5 * k, Color32::from_black_alpha(a));
        }
        skin::imagen_girada(p, &sk.knob, c, vec2(lado, lado * sk.knob.size().y / sk.knob.size().x), (-135.0 + 270.0 * n).to_radians(), Color32::WHITE);
        p.text(c + vec2(-15.0, 20.0) * e, Align2::CENTER_CENTER, "0", skin::f_cond(8.5 * e.sqrt()), tinta);
        p.text(c + vec2(15.0, 20.0) * e, Align2::CENTER_CENTER, "10", skin::f_cond(8.5 * e.sqrt()), tinta);
        p.text(pos2(rect.center().x, rect.bottom() - 6.0 * e), Align2::CENTER_CENTER, label, skin::f_cond(10.5 * e.sqrt()), tinta);
        resp.ayuda(crate::idioma::valor(param.normalized_value_to_string(n, true)));
    }

    /// Capa de una barra, dibujada con formas (nítida a cualquier tamaño). `color`: 0 marrón, 1 blanca, 2 negra.
    /// Barra de órgano como en el Nord: la capa corre por su ranura y **al costado** van las cifras
    /// 1–8 con un testigo rojo por cada posición sacada. Arrastrar, clic o rueda; nueve posiciones.
    /// Como en un Hammond **se tira hacia abajo**: arriba es 0.
    fn drawbar(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str, color: Color32) {
        let (rect, resp) = ui.allocate_exact_size(vec2(51.0, 194.0), Sense::click_and_drag());
        let cx = rect.center().x;
        let color_capa = if color.r() > 200 { 1 } else if color.r() > 70 { 0 } else { 2 };
        let cap = vec2(33.0, 52.0);
        let paso = 12.4_f32;
        let ytop = rect.top() + 24.0;
        // La cifra k está en ytop + k·paso; la capa de la posición v empieza justo debajo de la cifra v.
        let cap_arriba = |v: f32| ytop + paso * v + 6.2;
        let a_valor = |y: f32| ((y - cap.y / 2.0 - ytop - 6.2) / paso).round().clamp(0.0, 8.0);
        let aprendiendo = learn_toma(param, &resp);
        if !aprendiendo && (resp.drag_started() || resp.clicked()) {
            setter.begin_set_parameter(param);
        }
        if !aprendiendo && (resp.dragged() || resp.clicked()) {
            if let Some(pos) = resp.interact_pointer_pos() {
                setter.set_parameter_normalized(param, a_valor(pos.y) / 8.0);
            }
        }
        if !aprendiendo && (resp.drag_stopped() || resp.clicked()) {
            setter.end_set_parameter(param);
        }
        if resp.hovered() && !aprendiendo {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll != 0.0 {
                let step = if scroll > 0.0 { -1.0 } else { 1.0 };
                let n = (param.unmodulated_normalized_value() + step / 8.0).clamp(0.0, 1.0);
                setter.begin_set_parameter(param);
                setter.set_parameter_normalized(param, (n * 8.0).round() / 8.0);
                setter.end_set_parameter(param);
            }
        }
        let v = (param.unmodulated_normalized_value() * 8.0).round();
        learn_anillo(ui, param, rect.center(), 40.0);
        let p = ui.painter();
        p.text(pos2(cx, rect.top() + 9.0), Align2::CENTER_CENTER, label, skin::f_titulo(11.0), SERIGRAFIA);
        // ranura negra por la que corre la capa
        let sx = cx - 7.0;
        let riel = Rect::from_min_max(pos2(sx - 4.5, ytop + 2.0), pos2(sx + 4.5, rect.bottom() - 3.0));
        p.rect_filled(riel, 1.5, Color32::from_rgb(9, 9, 11));
        // columna al costado: cifras sobre gris claro y ventana negra de testigos
        let (y0, y1) = (ytop + 4.0, ytop + paso * 8.0 + 9.0);
        let cifras = Rect::from_min_max(pos2(sx + 6.0, y0), pos2(sx + 17.0, y1));
        p.rect_filled(cifras, 1.0, Color32::from_rgb(197, 200, 208));
        let ventana = Rect::from_min_max(pos2(sx + 17.0, y0), pos2(sx + 31.0, y1));
        p.rect_filled(ventana, 1.5, Color32::from_rgb(12, 9, 10));
        p.rect_stroke(ventana, 1.5, Stroke::new(1.0_f32, Color32::from_rgb(197, 200, 208)), egui::StrokeKind::Outside);
        for k in 1..=8 {
            let y = ytop + paso * k as f32;
            p.text(pos2(cifras.center().x, y), Align2::CENTER_CENTER, k.to_string(), skin::f_titulo(10.0), Color32::from_rgb(24, 27, 34));
            let testigo = Rect::from_center_size(pos2(ventana.center().x, y), vec2(10.0, 9.0));
            if k as f32 <= v {
                p.rect_filled(testigo.expand(2.5), 3.0, Color32::from_rgba_unmultiplied(255, 40, 24, 60));
                p.rect_filled(testigo, 1.0, Color32::from_rgb(235, 38, 30));
                p.rect_filled(testigo.shrink2(vec2(2.0, 2.5)), 2.0, Color32::from_rgb(255, 142, 88));
            } else {
                p.rect_filled(testigo, 1.0, Color32::from_rgb(46, 30, 32));
            }
        }
        let destino = Rect::from_min_size(pos2(sx - cap.x / 2.0, cap_arriba(v)), cap);
        for (d, a) in [(6.0_f32, 35u8), (3.5, 55), (1.5, 80)] {
            p.rect_filled(destino.translate(vec2(d * 0.3, d)), 4.0, Color32::from_black_alpha(a));
        }
        skin::imagen(p, skin::obtener(ui.ctx()).capa_para(color_capa, cap.x * ui.ctx().pixels_per_point()), destino, Color32::WHITE);
        resp.ayuda(trf!("{}\nPosición: {} de 8 (tirá hacia abajo para dar más volumen).", "{}\nPosition: {} of 8 (pull down for more volume).", info_barra(label), v as i32));
    }

    // ───────────────────────── canal de cada motor ─────────────────────────

    /// Parámetros del canal de un motor: (nivel, ON, zona, octava, sustain).
    fn canal_de(p: &NordicoeParams, m: engine::MotorSel) -> (&FloatParam, &BoolParam, &EnumParam<ZonaChoice>, &IntParam, &BoolParam) {
        match m {
            engine::MotorSel::Organ => (&p.organ_level, &p.organ_on, &p.organ_zone, &p.organ_oct, &p.organ_sust),
            engine::MotorSel::Piano => (&p.piano_level, &p.piano_on, &p.piano_zone, &p.piano_oct, &p.piano_sust),
            engine::MotorSel::Sample => (&p.strings_level, &p.sample_on, &p.sample_zone, &p.sample_oct, &p.sample_sust),
        }
    }

    /// ¿Este motor usa biblioteca (LIBRARY encendido)?
    fn usa_biblioteca(p: &NordicoeParams, m: engine::MotorSel) -> bool {
        match m {
            engine::MotorSel::Organ => p.organ_sf2.value(),
            engine::MotorSel::Piano => p.piano_sf2.value(),
            engine::MotorSel::Sample => p.sample_sf2.value(),
        }
    }

    /// Dónde se guarda en la sesión del DAW la biblioteca elegida de cada motor.
    /// Texto guardado de la biblioteca de la capa `capa` (0 = A) de un motor.
    pub(crate) fn guardado_capa(p: &NordicoeParams, m: engine::MotorSel, capa: usize) -> &Arc<Mutex<String>> {
        match (m, capa) {
            (engine::MotorSel::Organ, 1) => &p.lib_organ_b,
            (engine::MotorSel::Organ, 2) => &p.lib_organ_c,
            (engine::MotorSel::Piano, 1) => &p.lib_piano_b,
            (engine::MotorSel::Piano, 2) => &p.lib_piano_c,
            (engine::MotorSel::Sample, 1) => &p.lib_sample_b,
            (engine::MotorSel::Sample, 2) => &p.lib_sample_c,
            _ => guardado_de(p, m),
        }
    }

    fn guardado_de(p: &NordicoeParams, m: engine::MotorSel) -> &Arc<Mutex<String>> {
        match m {
            engine::MotorSel::Organ => &p.lib_organ,
            engine::MotorSel::Piano => &p.lib_piano,
            engine::MotorSel::Sample => &p.lib_sample,
        }
    }

    const ID_FOCO: &str = "nordicoe-lcd-foco";

    /// Qué muestra el LCD en lugar de las zonas: 0–2 = lista de bibliotecas de ese motor, 3 = presets.
    fn foco_crudo(ctx: &egui::Context) -> i32 {
        ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_FOCO))).unwrap_or(-1)
    }

    /// Motor cuya lista de bibliotecas se está mirando en el LCD (si hay).
    fn leer_foco(ctx: &egui::Context) -> Option<engine::MotorSel> {
        match foco_crudo(ctx) {
            0 => Some(engine::MotorSel::Organ),
            1 => Some(engine::MotorSel::Piano),
            2 => Some(engine::MotorSel::Sample),
            3 => Some(engine::MotorSel::Organ),
            _ => None,
        }
    }

    fn fijar_foco(ctx: &egui::Context, m: Option<engine::MotorSel>) {
        let v = m.map_or(-1, |m| m as i32);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), v));
    }

    /// Columna de controles de un canal (66 px): LEVEL en la placa crema y, debajo, ON, ZONE SELECT
    /// (LO/UP), OCTAVE UP/DOWN y SUSTPED.
    fn tira_canal(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, c: Rect, m: engine::MotorSel) {
        let (nivel, on, zona, oct, sust) = canal_de(p, m);
        let placa = placa_crema(ui, sub(c, 0.0, 0.0, 66.0, 76.0));
        en(ui, placa, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                knob_g(ui, setter, nivel, "LEVEL", true, 1.0);
            });
        });
        en(ui, sub(c, 0.0, 80.0, 66.0, 44.0), |ui| bt(ui, setter, on, "ON", 66.0));
        en(ui, sub(c, 0.0, 126.0, 66.0, 50.0), |ui| zona_select(ui, setter, zona));
        let v = oct.value();
        ui.painter().text(pos2(c.center().x - (c.width() - 66.0) / 2.0 - 0.0 + 0.0, c.top() + 184.0), Align2::CENTER_CENTER, format!("OCTAVE {v:+}"), skin::f_titulo(9.5), SERIGRAFIA);
        en(ui, sub(c, 0.0, 190.0, 66.0, 44.0), |ui| {
            ui.horizontal(|ui| {
                if bt_base(ui, "UP", 33.0, None, false).clicked() && v < 2 {
                    set_int(setter, oct, v + 1);
                }
                if bt_base(ui, "DOWN", 33.0, None, false).clicked() && v > -2 {
                    set_int(setter, oct, v - 1);
                }
            });
        });
        en(ui, sub(c, 0.0, 236.0, 66.0, 44.0), |ui| bt(ui, setter, sust, "SUSTPED", 66.0));
    }

    /// ZONE SELECT: dos LEDs (LO y UP) y un botón que pasa de una zona a la otra. LO viene encendida.
    fn zona_select(ui: &mut egui::Ui, setter: &ParamSetter, zona: &EnumParam<ZonaChoice>) {
        let sk = skin::obtener(ui.ctx());
        let actual = zona.value();
        let (rect, resp) = ui.allocate_exact_size(vec2(66.0, 50.0), Sense::click());
        let pt = ui.painter();
        for (i, (rotulo, v)) in [("LO", ZonaChoice::Lo), ("UP", ZonaChoice::Up)].into_iter().enumerate() {
            let x = rect.left() + 12.0 + i as f32 * 31.0;
            skin::imagen(pt, sk.led_para(if actual == v { 1 } else { 4 }, 20.0 * esc_actual(ui)), Rect::from_center_size(pos2(x, rect.top() + 6.0), vec2(20.0, 20.0)), Color32::WHITE);
            pt.text(pos2(x + 7.0, rect.top() + 6.0), Align2::LEFT_CENTER, rotulo, skin::f_titulo(10.0), if actual == v { SERIGRAFIA } else { Color32::from_rgb(160, 162, 158) });
        }
        let mut b = Rect::from_center_size(pos2(rect.center().x, rect.top() + 25.0), vec2(34.0, 16.0));
        if resp.is_pointer_button_down_on() {
            b = b.translate(vec2(0.0, 1.0));
        }
        sombra_suave(pt, b, 4.0, 2.0, 160);
        skin::imagen_9(pt, &sk.btn_gris, b, 10.0, 3.5, if resp.hovered() { Color32::WHITE } else { Color32::from_gray(225) });
        pt.text(pos2(rect.center().x, rect.top() + 42.0), Align2::CENTER_CENTER, "ZONE SELECT", skin::f_cond(9.5), SERIGRAFIA);
        if resp.clicked() {
            set_enum(setter, zona, if actual == ZonaChoice::Lo { ZonaChoice::Up } else { ZonaChoice::Lo });
        }
    }

    /// Caja de fuente de un motor. `sintesis` = rótulo de la síntesis propia (B3…) si el motor la ofrece
    /// como opción junto a LIBRARY. La lista de bibliotecas **no** se ve acá: aparece en el LCD, y solo
    /// si LIBRARY está encendido. Tocar el nombre de la biblioteca vuelve a abrir esa lista en el LCD.
    fn caja_biblioteca(ui: &mut egui::Ui, setter: &ParamSetter, hub: &Arc<hub::Hub>, motor: engine::MotorSel, src: &BoolParam, ancho: f32, sintesis: Option<&str>, alto_nombre: f32) {
        let sk = skin::obtener(ui.ctx());
        let on = src.value();
        let led = |ui: &mut egui::Ui, rotulo: &str, encendido: bool| {
            let (rect, resp) = ui.allocate_exact_size(vec2(ancho, 18.0), Sense::click());
            let p = ui.painter();
            skin::imagen(p, sk.led_para(if !encendido { 4 } else if rotulo == "LIBRARY" { 3 } else { 0 }, 18.0 * esc_actual(ui)), Rect::from_center_size(pos2(rect.left() + 7.0, rect.center().y), vec2(18.0, 18.0)), Color32::WHITE);
            p.text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, rotulo, skin::f_cond(11.5), if encendido { SERIGRAFIA } else { Color32::from_rgb(160, 162, 158) });
            resp.ayuda(info_fila(rotulo))
        };
        if let Some(rotulo) = sintesis {
            if led(ui, rotulo, !on).clicked() && on {
                set_bool(setter, src, false);
                if leer_foco(ui.ctx()) == Some(motor) {
                    fijar_foco(ui.ctx(), None);
                }
            }
        }
        if led(ui, "LIBRARY", on).clicked() {
            set_bool(setter, src, !on);
            if !on {
                fijar_foco(ui.ctx(), Some(motor));
                fijar_expandido(ui.ctx(), true);
            } else if leer_foco(ui.ctx()) == Some(motor) {
                fijar_foco(ui.ctx(), None);
            }
        }
        if on {
            let est = hub.estado(motor);
            let texto = if est.cargando {
                "cargando…".to_string()
            } else if est.nombre.is_empty() {
                tr!("elegí en el LCD", "choose on the LCD").to_string()
            } else {
                est.nombre.clone()
            };
            let (rect, resp) = ui.allocate_exact_size(vec2(ancho, alto_nombre), Sense::click());
            let pt = ui.painter().with_clip_rect(rect);
            let galley = pt.layout(texto, skin::f_cond(10.0), Color32::from_rgb(200, 232, 205), ancho - 4.0);
            pt.galley(rect.left_top() + vec2(3.0, 1.0), galley, Color32::WHITE);
            if resp.ayuda(tr!("Ver la lista en el LCD", "See the list on the LCD")).clicked() {
                fijar_foco(ui.ctx(), Some(motor));
                fijar_expandido(ui.ctx(), true);
            }
            if !est.aviso.is_empty() {
                ui.label(egui::RichText::new(&est.aviso).size(9.0).color(Color32::from_rgb(220, 120, 90)));
            }
        }
    }

    /// Nombre del sonido que toca un motor, para la pantalla.
    fn nombre_motor(p: &NordicoeParams, m: engine::MotorSel) -> &'static str {
        match m {
            engine::MotorSel::Organ => "ORGAN",
            engine::MotorSel::Piano => match p.piano_sel.value() {
                PianoChoice::EPiano => match p.ep_kind.value() {
                    EpKind::Rhodes => "RHODES",
                    EpKind::Wurlitzer => "WURLY",
                },
                PianoChoice::Clav => "CLAV",
                PianoChoice::Upright => "UPRIGHT",
                PianoChoice::Grand => "GRAND",
            },
            engine::MotorSel::Sample => match p.strings_sel.value() {
                StringsChoice::Ensemble => "STRINGS",
                StringsChoice::Synth => "SYNTH",
                StringsChoice::Choir => "CHOIR",
                StringsChoice::Orchestra => "ORCHESTRA",
            },
        }
    }

    /// Pantalla del programa: marco oscuro, marca y un renglón por canal (zona y sonido) o, según el
    /// foco, la lista de bibliotecas de un motor o los presets guardados.
    /// LCD chico: su contenido y, encima, el reflejo del cristal.
    fn display(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, setter: &ParamSetter, ancho: f32, alto: f32) {
        let rect = Rect::from_min_size(ui.cursor().min, vec2(ancho, alto));
        display_contenido(ui, p, hub, setter, ancho, alto);
        lcd_guardado(ui, rect);
        reflejo_cristal(ui.painter(), rect);
    }

    /// Brillo diagonal tenue en la mitad de arriba a la izquierda y un filo de luz en el canto.
    fn reflejo_cristal(p: &egui::Painter, r: Rect) {
        let mut m = egui::Mesh::default();
        let luz = Color32::from_rgba_unmultiplied(215, 232, 255, 16);
        for (pos, color) in [
            (r.left_top(), luz),
            (pos2(r.left() + r.width() * 0.56, r.top()), luz),
            (pos2(r.left() + r.width() * 0.30, r.bottom()), Color32::TRANSPARENT),
            (r.left_bottom(), Color32::TRANSPARENT),
        ] {
            m.colored_vertex(pos, color);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(m));
        p.line_segment([r.left_top() + vec2(2.0, 1.0), r.right_top() + vec2(-2.0, 1.0)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 235, 255, 55)));
    }

    fn display_contenido(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, setter: &ParamSetter, ancho: f32, alto: f32) {
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, alto), Sense::hover());
        let painter = ui.painter();
        // Bisel negro y cristal (sin marco rojo).
        let bisel = rect.expand(4.0);
        grad_redondo(painter, bisel, 4.0, Color32::from_rgb(2, 2, 3), Color32::from_rgb(34, 34, 38));
        painter.rect_stroke(bisel, 4.0, Stroke::new(1.0_f32, Color32::from_rgb(70, 70, 74)), egui::StrokeKind::Inside);
        painter.rect_filled(rect, 2.5, DISPLAY_BG);
        grad_v(painter, rect.shrink(1.0), Color32::from_rgba_unmultiplied(70, 110, 200, 10), Color32::from_rgba_unmultiplied(0, 0, 0, 40));

        if let Some((motor, x)) = pedido_vivo(ui.ctx()) {
            lcd_girando(ui, hub, rect, motor, &x);
            return;
        }
        // Las listas (bibliotecas y presets) se pueden ampliar: botón EXP o doble clic en el LCD.
        let lista_activa = foco_crudo(ui.ctx()) == 3 || leer_foco(ui.ctx()).is_some_and(|m| usa_biblioteca(p, m));
        if lista_activa {
            let doble = ui.interact(rect, egui::Id::new("nordicoe-lcd-doble"), Sense::click());
            if doble.double_clicked() {
                fijar_expandido(ui.ctx(), true);
            }
            if expandido(ui.ctx()) {
                lcd_aviso(ui, rect, tr!("LISTA", "LIST"), if foco_crudo(ui.ctx()) == 3 { tr!("PRESETS", "PRESETS") } else { tr!("BIBLIOTECAS", "LIBRARIES") });
                return;
            }
        }
        if foco_crudo(ui.ctx()) == 3 {
            lcd_presets(ui, p, hub, setter, rect);
            return;
        }
        if foco_crudo(ui.ctx()) == 4 {
            lcd_aviso_edicion(ui, rect, PanelUser::Sample);
            return;
        }
        if foco_crudo(ui.ctx()) == 5 {
            lcd_aviso_edicion(ui, rect, PanelUser::Piano);
            return;
        }
        if foco_crudo(ui.ctx()) == 6 {
            lcd_aviso(ui, rect, "RACK FX", "ORGAN LIBRARY");
            return;
        }
        if let Some(motor) = leer_foco(ui.ctx()).filter(|m| usa_biblioteca(p, *m) || motor_de_vista(mix_vista(ui.ctx())) == Some(*m)) {
            lcd_biblioteca(ui, p, hub, rect, motor);
            return;
        }
        lcd_principal(ui, p, hub, rect);
    }

    /// La vista de programa, como el LCD del Nord: número, nombre, línea y un renglón por canal.
    fn lcd_principal(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, rect: Rect) {
        let split = match if opcion_split::habilitado() { p.kb_split.value() } else { SplitChoice::Off } {
            SplitChoice::Off => "",
            SplitChoice::C3 => "SPLIT C3",
            SplitChoice::F3 => "SPLIT F3",
            SplitChoice::C4 => "SPLIT C4",
            SplitChoice::F4 => "SPLIT F4",
            SplitChoice::C5 => "SPLIT C5",
            SplitChoice::F5 => "SPLIT F5",
        };
        let activo = ui.ctx().data(|d| d.get_temp::<i32>(egui::Id::new("nordicoe-prog-activo"))).unwrap_or(-1);
        let barras = barras_actuales(p);
        let painter = ui.painter().with_clip_rect(rect.shrink(1.0));
        let k_ = rect.height() / 99.0; // crece con la pantalla: al agrandar el módulo la letra acompaña
        let (x, y) = (rect.left() + 8.0 * k_, rect.top());
        let programa = (1..=4).contains(&activo);
        let de_fabrica = fabrica(ui.ctx(), hub);
        let (numero, nombre) = if !programa {
            ("--".to_string(), "MANUAL".to_string())
        } else if de_fabrica.is_empty() {
            (format!("P:{activo}"), program_names()[activo as usize - 1].to_uppercase())
        } else {
            let g: usize = ui.ctx().data(|d| d.get_temp(egui::Id::new(ID_FABRICA_POS))).unwrap_or(0);
            // El nombre del preset empieza con «S4 A »: en la pantalla va el del programa.
            let n = de_fabrica.get(&g).map_or(tr!("(vacío)", "(empty)").to_string(), |n| n.splitn(3, ' ').last().unwrap_or(n).to_string());
            (lugar_fabrica(g), n)
        };
        painter.text(pos2(x, y + 2.0 * k_), Align2::LEFT_TOP, numero, skin::f_px_b(16.0 * k_), DISPLAY_INK);
        painter.text(pos2(rect.right() - 7.0, y + 4.0 * k_), Align2::RIGHT_TOP, split, skin::f_px(10.0 * k_), DISPLAY_INK);
        painter.text(pos2(x, y + 17.0 * k_), Align2::LEFT_TOP, nombre, skin::f_px_b(20.0 * k_), DISPLAY_INK);
        painter.line_segment([pos2(x, y + 40.0 * k_), pos2(rect.right() - 7.0, y + 40.0 * k_)], Stroke::new(1.5_f32, DISPLAY_INK));
        for (i, motor) in [engine::MotorSel::Organ, engine::MotorSel::Piano, engine::MotorSel::Sample].into_iter().enumerate() {
            let fila = y + 44.0 * k_ + i as f32 * 18.0 * k_;
            let (_, on, zona, _, _) = canal_de(p, motor);
            let tinta = if on.value() { DISPLAY_INK } else { DISPLAY_INK.linear_multiply(0.22) };
            let caja = Rect::from_min_size(pos2(x, fila + 1.0 * k_), vec2(20.0 * k_, 14.0 * k_));
            painter.rect_filled(caja, 1.0, tinta);
            match i {
                // órgano: tres tiradores; piano: teclas; samples: forma de onda
                0 => {
                    for (k, largo) in [6.0_f32, 9.0, 5.0].into_iter().enumerate() {
                        let cx = caja.left() + (3.0 + k as f32 * 6.0) * k_;
                        painter.rect_filled(Rect::from_min_size(pos2(cx, caja.top() + 2.0 * k_), vec2(2.0 * k_, largo * k_)), 0.0, DISPLAY_BG);
                        painter.rect_filled(Rect::from_min_size(pos2(cx - 1.0 * k_, caja.top() + largo * k_), vec2(4.0, 3.0) * k_), 0.0, DISPLAY_BG);
                    }
                }
                1 => {
                    for k in 0..4 {
                        painter.rect_filled(Rect::from_min_size(pos2(caja.left() + (3.0 + k as f32 * 4.0) * k_, caja.top() + 2.0 * k_), vec2(2.0 * k_, 7.0 * k_)), 0.0, DISPLAY_BG);
                    }
                }
                _ => {
                    for (k, alto) in [4.0_f32, 8.0, 10.0, 6.0, 9.0, 3.0].into_iter().enumerate() {
                        painter.rect_filled(Rect::from_center_size(pos2(caja.left() + 3.0 + k as f32 * 2.8, caja.center().y), vec2(1.8, alto * k_)), 0.0, DISPLAY_BG);
                    }
                }
            }
            let est = hub.estado(motor);
            // El órgano dice siempre de dónde sale el sonido.
            let sonido = match (motor, usa_biblioteca(p, motor) && !est.nombre.is_empty()) {
                (engine::MotorSel::Organ, true) => format!("SMP {}", est.nombre),
                (engine::MotorSel::Organ, false) if usa_biblioteca(p, motor) => tr!("SMP (elegí una)", "SMP (choose one)").to_string(),
                (engine::MotorSel::Organ, false) => tr!("MOTOR B3", "B3 ENGINE").to_string(),
                (_, true) => est.nombre.clone(),
                (_, false) => nombre_motor(p, motor).to_string(),
            };
            // el órgano de síntesis deja lugar a sus tiradores a la derecha
            let graficos = motor == engine::MotorSel::Organ && !usa_biblioteca(p, motor);
            let tope = rect.right() - k_ * if graficos { 62.0 } else if split.is_empty() { 4.0 } else { 24.0 };
            painter.with_clip_rect(Rect::from_min_max(pos2(x + 24.0 * k_, fila), pos2(tope, fila + 18.0 * k_))).text(pos2(x + 25.0 * k_, fila), Align2::LEFT_TOP, sonido, skin::f_px(15.0 * k_), tinta);
            if on.value() && !split.is_empty() {
                painter.text(pos2(rect.right() - 6.0, fila + 3.0 * k_), Align2::RIGHT_TOP, if zona.value() == ZonaChoice::Lo { "LO" } else { "UP" }, skin::f_px(10.0 * k_), tinta);
            }
            if graficos {
                for (k, v) in barras.iter().enumerate() {
                    let bx = rect.right() + k_ * (-58.0 + k as f32 * 4.6 - if split.is_empty() { -6.0 } else { 6.0 });
                    painter.rect_filled(Rect::from_min_size(pos2(bx, y + 41.0 * k_), vec2(3.2 * k_, (2.0 + *v as f32 * 1.7) * k_)), 0.0, tinta);
                }
            }
        }
    }

    /// Estilo de los widgets dentro del LCD (verde sobre negro).
    fn estilo_lcd(ui: &mut egui::Ui) {
        let v = ui.visuals_mut();
        v.extreme_bg_color = Color32::from_rgb(4, 7, 14);
        v.override_text_color = Some(DISPLAY_INK);
        v.selection.bg_fill = DISPLAY_INK.linear_multiply(0.28);
        v.widgets.hovered.weak_bg_fill = DISPLAY_INK.linear_multiply(0.14);
        v.widgets.hovered.bg_fill = DISPLAY_INK.linear_multiply(0.14);
    }

    /// Botoncito de texto con borde dentro del LCD.
    fn lcd_boton(ui: &mut egui::Ui, rect: Rect, id: egui::Id, texto: &str) -> bool {
        let resp = ui.interact(rect, id, Sense::click());
        let painter = ui.painter();
        painter.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, DISPLAY_INK.linear_multiply(if resp.hovered() { 0.9 } else { 0.5 })), egui::StrokeKind::Inside);
        painter.text(rect.center(), Align2::CENTER_CENTER, texto, skin::f_px(12.0), DISPLAY_INK.linear_multiply(0.85));
        resp.clicked()
    }

    /// Tecla roja (como las del Nord) para el botón EXP del LCD, visible sobre el fondo del display.
    fn lcd_tecla_roja(ui: &mut egui::Ui, rect: Rect, id: egui::Id, texto: &str) -> bool {
        let resp = ui.interact(rect, id, Sense::click());
        let painter = ui.painter();
        let base = if resp.is_pointer_button_down_on() { Color32::from_rgb(150, 20, 20) } else if resp.hovered() { Color32::from_rgb(226, 52, 44) } else { Color32::from_rgb(196, 34, 30) };
        painter.rect_filled(rect, 3.0, base);
        painter.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, Color32::from_rgb(90, 8, 8)), egui::StrokeKind::Inside);
        painter.text(rect.center(), Align2::CENTER_CENTER, texto, skin::f_cond(10.0), Color32::from_rgb(250, 236, 228));
        resp.clicked()
    }

    thread_local! {
        static APR_GUI: std::cell::RefCell<Option<Arc<midi_learn::Aprendiz>>> = const { std::cell::RefCell::new(None) };
    }

    /// En modo MIDI LEARN: ¿este clic sobre el control se usa para elegirlo (y no para moverlo)?
    fn learn_toma(param: &impl Param, resp: &egui::Response) -> bool {
        APR_GUI.with(|a| {
            let a = a.borrow();
            let Some(a) = a.as_ref() else { return false };
            if !a.encendido() {
                return false;
            }
            if resp.clicked() || resp.drag_started() {
                a.interceptar(param.as_ptr());
            }
            true
        })
    }

    /// Anillo del control mientras se aprende: amarillo = esperando mando, celeste = ya tiene mando.
    fn learn_anillo(ui: &egui::Ui, param: &impl Param, centro: egui::Pos2, radio: f32) {
        let e = APR_GUI.with(|a| a.borrow().as_ref().filter(|a| a.encendido()).and_then(|a| a.estado_de(param.as_ptr())));
        match e {
            Some(0) => { ui.painter().circle_stroke(centro, radio, Stroke::new(2.0_f32, Color32::from_rgb(255, 214, 40))); }
            Some(_) => { ui.painter().circle_stroke(centro, radio, Stroke::new(1.5_f32, Color32::from_rgb(90, 190, 255))); }
            None => {}
        }
    }

    const ID_ULTIMO_LIB: &str = "nordicoe-ultimo-lib";

    /// Cruceta de la computadora: ← → pasan al sonido anterior o siguiente **de la misma clase** (GRAND, UPRIGHT, E-PIANO, CLAV…;
    /// las clases del motor, no el orden crudo del SF2) y ↑ ↓ saltan a la clase anterior o siguiente. Actúa sobre el motor de la
    /// lista abierta en el LCD (o el del MIXER en capas) y sobre su capa elegida. No actúa mientras se escribe en el buscador.
    fn cruceta(ctx: &egui::Context, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
        // Solo se calla si el foco está en un campo de texto (buscador, nombre); un botón enfocado no debe tragarse las flechas.
        let escribiendo = ctx.memory(|m| m.focused()).is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        if escribiendo {
            return;
        }
        let (izq, der, arr, aba) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::PageDown),
            )
        });
        if !(izq || der || arr || aba) {
            return;
        }
        let ultimo = ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_ULTIMO_LIB)));
        let motor = motor_de_vista(mix_vista(ctx)).or_else(|| leer_foco(ctx)).unwrap_or(match ultimo {
            Some(0) => engine::MotorSel::Organ,
            Some(2) => engine::MotorSel::Sample,
            _ => engine::MotorSel::Piano,
        });
        let capa = capa_activa(ctx, motor);
        if capa == 0 && !usa_biblioteca(p, motor) {
            return;
        }
        let ops = hub.opciones(motor);
        if ops.is_empty() {
            return;
        }
        let clases: Vec<String> = ops.iter().map(|(f, pr, _)| hub.clase_de_sonido(motor, f, *pr)).collect();
        let est = hub.estado_capa(motor, capa);
        let n = ops.len();
        let actual = ops.iter().position(|(f, pr, _)| est.ficha.as_ref().is_some_and(|e| e.ruta == f.ruta) && est.preset == *pr);
        let nuevo = match actual {
            None => if izq || der || aba { 0 } else { n - 1 },
            Some(a) => {
                let clase = clases[a].clone();
                if izq || der {
                    // Dentro de la misma clase, con vuelta al principio.
                    let misma: Vec<usize> = (0..n).filter(|&j| clases[j] == clase).collect();
                    let pos = misma.iter().position(|&j| j == a).unwrap_or(0);
                    let m = misma.len();
                    misma[if der { (pos + 1) % m } else { (pos + m - 1) % m }]
                } else if aba {
                    // Primer sonido de la clase siguiente.
                    (1..n).map(|k| (a + k) % n).find(|&j| clases[j] != clase).unwrap_or(a)
                } else {
                    // Primer sonido de la clase anterior.
                    match (1..n).map(|k| (a + n - k) % n).find(|&j| clases[j] != clase) {
                        Some(mut j) => {
                            let c = clases[j].clone();
                            while j > 0 && clases[j - 1] == c {
                                j -= 1;
                            }
                            j
                        }
                        None => a,
                    }
                }
            }
        };
        let (ficha, preset, _) = &ops[nuevo];
        cargar_capa(p, hub, motor, capa, &ficha.ruta, *preset);
        if capa == 0 {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_PIDIO_LIB), motor as i32));
        }
    }

    /// Dentro del LCD: buscador y lista de las bibliotecas del motor en foco. Elegir un renglón la carga.
    /// Lo que se lleva el mouse al arrastrar un sonido de la lista del LCD.
    struct SonidoArrastrado {
        /// Dónde estaba la fila en el LCD: de ahí sale el cable.
        origen: egui::Pos2,
        motor: engine::MotorSel,
        ruta: std::path::PathBuf,
        preset: usize,
        nombre: String,
    }

    /// Qué motor muestra el MIXER como capas: 0 = los tres motores de siempre, 1 = capas A/B/C del Piano, 2 = las del Sample.
    const ID_MIX_VISTA: &str = "nordicoe-mix-vista";

    fn mix_vista(ctx: &egui::Context) -> i32 {
        ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_MIX_VISTA))).unwrap_or(0)
    }

    fn fijar_mix_vista(ctx: &egui::Context, v: i32) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_MIX_VISTA), v));
    }

    fn motor_de_vista(v: i32) -> Option<engine::MotorSel> {
        match v {
            1 => Some(engine::MotorSel::Piano),
            2 => Some(engine::MotorSel::Sample),
            _ => None,
        }
    }

    /// Capa elegida del MIXER en capas (0 = A): a esa capa va lo que se elija en la lista o con la cruceta.
    const ID_CAPA_SEL: &str = "nordicoe-capa-sel";
    /// Motor al que hay que encenderle LIB porque se le cargó un sonido a su capa A desde la lista.
    const ID_PIDIO_LIB: &str = "nordicoe-pidio-lib";

    fn fijar_capa_sel(ctx: &egui::Context, capa: usize) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_CAPA_SEL), capa as i32));
    }

    /// Capa a la que le toca el próximo sonido: la elegida si el MIXER muestra las capas de ese motor; si no, la A.
    fn capa_activa(ctx: &egui::Context, m: engine::MotorSel) -> usize {
        if motor_de_vista(mix_vista(ctx)) == Some(m) {
            (ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_CAPA_SEL))).unwrap_or(0).clamp(0, 2)) as usize
        } else {
            0
        }
    }

    /// Carga un sonido en una capa (sin tocar parámetros) y lo anota para que lo recuerde la sesión.
    fn cargar_capa(p: &NordicoeParams, hub: &Arc<hub::Hub>, motor: engine::MotorSel, capa: usize, ruta: &std::path::Path, preset: usize) {
        if capa == 0 {
            hub.elegir(motor, ruta, preset);
        } else {
            hub.elegir_capa(motor, capa, ruta, preset);
        }
        if let Ok(mut g) = guardado_capa(p, motor, capa).lock() {
            *g = hub::Hub::texto_de(ruta, preset);
        }
    }

    /// Elegir un sonido de la lista: va a la capa elegida del MIXER (o a la A si el MIXER está normal).
    fn elegir_sonido(ctx: &egui::Context, p: &NordicoeParams, hub: &Arc<hub::Hub>, motor: engine::MotorSel, ruta: &std::path::Path, preset: usize) {
        let capa = capa_activa(ctx, motor);
        cargar_capa(p, hub, motor, capa, ruta, preset);
        if capa == 0 {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_PIDIO_LIB), motor as i32));
        }
    }

    /// Parámetro de nivel de la capa `capa` (0 = A) del motor.
    fn nivel_de_capa(p: &NordicoeParams, m: engine::MotorSel, capa: usize) -> &FloatParam {
        match (m, capa) {
            (engine::MotorSel::Organ, 0) => &p.og_capa_a,
            (engine::MotorSel::Organ, 1) => &p.og_capa_b,
            (engine::MotorSel::Organ, _) => &p.og_capa_c,
            (engine::MotorSel::Piano, 0) => &p.pn_capa_a,
            (engine::MotorSel::Piano, 1) => &p.pn_capa_b,
            (engine::MotorSel::Piano, _) => &p.pn_capa_c,
            (_, 0) => &p.sm_capa_a,
            (_, 1) => &p.sm_capa_b,
            (_, _) => &p.sm_capa_c,
        }
    }

    /// Carga el sonido arrastrado en la capa `capa` del motor del que salió y deja la biblioteca como fuente de esa capa.
    fn soltar_sonido_en_capa(setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, a: &SonidoArrastrado, capa: usize) {
        cargar_capa(p, hub, a.motor, capa, &a.ruta, a.preset);
        if capa == 0 {
            let src = match a.motor {
                engine::MotorSel::Organ => &p.organ_sf2,
                engine::MotorSel::Piano => &p.piano_sf2,
                engine::MotorSel::Sample => &p.sample_sf2,
            };
            set_bool(setter, src, true);
        } else {
            // Una capa nueva no tiene que quedar muda por un fader que se había dejado abajo.
            let f = nivel_de_capa(p, a.motor, capa);
            if f.value() < 0.05 {
                set_f(setter, f, 1.0);
            }
        }
    }

    fn lcd_biblioteca(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, rect: Rect, motor: engine::MotorSel) {
        let ctx = ui.ctx().clone();
        let titulo = match motor {
            engine::MotorSel::Organ => "ORGAN",
            engine::MotorSel::Piano => "PIANO",
            engine::MotorSel::Sample => "SAMPLE",
        };
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_ULTIMO_LIB), motor as i32));
        // Filtro por clase (GRAND · UPRIGHT · E-PIANO · CLAV…): el botón del encabezado la va cambiando.
        let clases = hub.clases(motor);
        let id_clase = egui::Id::new(("nordicoe-lib-clase", motor as u8));
        let mut sel_clase: usize = ctx.data(|d| d.get_temp::<usize>(id_clase)).unwrap_or(0).min(clases.len());
        let opciones = hub.opciones_clase(motor, if sel_clase == 0 { None } else { Some(clases[sel_clase - 1]) });
        let est = hub.estado(motor);
        ui.painter().text(rect.left_top() + vec2(6.0, 3.0), Align2::LEFT_TOP, titulo, skin::f_px(12.6), DISPLAY_INK.linear_multiply(0.75));
        if lcd_tecla_roja(ui, Rect::from_min_size(pos2(rect.right() - 74.0, rect.top() + 3.0), vec2(32.0, 13.0)), egui::Id::new(("nordicoe-lcd-exp", motor as u8)), "EXP") {
            fijar_expandido(&ctx, true);
        }
        if lcd_boton(ui, Rect::from_min_size(pos2(rect.right() - 136.0, rect.top() + 3.0), vec2(58.0, 13.0)), egui::Id::new(("nordicoe-lcd-clase", motor as u8)), if sel_clase == 0 { "ALL" } else { crate::idioma::categoria(clases[sel_clase - 1]) }) {
            sel_clase = (sel_clase + 1) % (clases.len() + 1);
            ctx.data_mut(|d| d.insert_temp(id_clase, sel_clase));
        }
        if lcd_boton(ui, Rect::from_min_size(pos2(rect.right() - 38.0, rect.top() + 3.0), vec2(34.0, 13.0)), egui::Id::new(("nordicoe-lcd-volver", motor as u8)), "BACK") {
            fijar_foco(&ctx, None);
        }
        let id_busca = egui::Id::new(("nordicoe-busca", motor as u8));
        let mut busca: String = ctx.data(|d| d.get_temp::<String>(id_busca)).unwrap_or_default();
        let campo = Rect::from_min_size(pos2(rect.left() + 5.0, rect.top() + 18.0), vec2(rect.width() - 10.0, 18.0));
        let area = Rect::from_min_max(pos2(rect.left() + 5.0, rect.top() + 39.0), pos2(rect.right() - 5.0, rect.bottom() - 2.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(campo), |ui| {
            estilo_lcd(ui);
            ui.add_sized(campo.size(), egui::TextEdit::singleline(&mut busca).hint_text(tr!("buscar…", "search…")).font(skin::f_px(14.4)).margin(egui::Margin::symmetric(4, 1)));
        });
        ctx.data_mut(|d| d.insert_temp(id_busca, busca.clone()));
        let filtro = busca.trim().to_lowercase();
        let visibles: Vec<usize> = opciones.iter().enumerate().filter(|(_, (_, _, e))| filtro.is_empty() || e.to_lowercase().contains(&filtro)).map(|(i, _)| i).collect();
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.set_clip_rect(area);
            estilo_lcd(ui);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.spacing_mut().interact_size.y = 15.0;
            if opciones.is_empty() {
                ui.label(egui::RichText::new(tr!("No hay bibliotecas de esta\ncategoría (carpeta Bibliotecas).", "No libraries in this\ncategory (Bibliotecas folder).")).font(skin::f_px(12.0)));
            } else if visibles.is_empty() {
                ui.label(egui::RichText::new(tr!("sin resultados", "no results")).font(skin::f_px(13.2)));
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(area.height()).show_rows(ui, 15.0, visibles.len(), |ui, rango| {
                    for k in rango {
                        let (ficha, preset, etiqueta) = &opciones[visibles[k]];
                        let es_actual = est.ficha.as_ref().is_some_and(|f| f.ruta == ficha.ruta) && est.preset == *preset;
                        let fila = ui.selectable_label(es_actual, egui::RichText::new(etiqueta).font(skin::f_px(13.8)));
                        // Clic = elegirlo; arrastrar (Piano y Sample) = soltarlo sobre un pote del MIXER para cargarlo en esa capa.
                        let sentido = Sense::click_and_drag();
                        let toma = ui.interact(fila.rect, egui::Id::new(("nordicoe-lib-fila", motor as u8, k)), sentido);
                        toma.clone().on_hover_cursor(egui::CursorIcon::Grab);
                        if toma.drag_started() {
                            egui::DragAndDrop::set_payload(&ctx, SonidoArrastrado { origen: fila.rect.left_center() + vec2(4.0, 0.0), motor, ruta: ficha.ruta.clone(), preset: *preset, nombre: etiqueta.clone() });
                        }
                        if fila.clicked() || toma.clicked() {
                            elegir_sonido(ui.ctx(), p, hub, motor, &ficha.ruta, *preset);
                        }
                    }
                });
            }
        });
    }

    // ───────────────────────── presets del usuario (guardar y cargar) ─────────────────────────

    const ID_NOMBRE_PRESET: &str = "nordicoe-preset-nombre";

    fn dir_presets(hub: &Arc<hub::Hub>) -> std::path::PathBuf {
        hub.dir_config().join("Presets")
    }

    fn nombre_limpio(n: &str) -> String {
        let s: String = n.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')')).collect();
        let s = s.trim().to_string();
        if s.is_empty() { "Preset".to_string() } else { s }
    }

    fn listar_presets(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| rd.flatten().filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.strip_suffix(".nrp").map(|s| s.to_string())
            }).collect())
            .unwrap_or_default();
        v.sort_by_key(|s| s.to_lowercase());
        v
    }

    /// Guarda todos los parámetros (valor normalizado por id) y las bibliotecas elegidas.
    fn guardar_preset(p: &NordicoeParams, dir: &std::path::Path, nombre: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut t = String::from("# NORDICOe preset\n");
        for (id, ptr, _) in p.param_map() {
            let v = unsafe { ptr.unmodulated_normalized_value() };
            t.push_str(&format!("{id}={v:.6}\n"));
        }
        for (k, g) in [("lib-organ", &p.lib_organ), ("lib-piano", &p.lib_piano), ("lib-sample", &p.lib_sample), ("lib-piano-b", &p.lib_piano_b), ("lib-piano-c", &p.lib_piano_c), ("lib-sample-b", &p.lib_sample_b), ("lib-sample-c", &p.lib_sample_c), ("lib-organ-b", &p.lib_organ_b), ("lib-organ-c", &p.lib_organ_c)] {
            if let Ok(g) = g.lock() {
                t.push_str(&format!("@{k}={}\n", g));
            }
        }
        std::fs::write(dir.join(format!("{}.nrp", nombre_limpio(nombre))), t)
    }

    fn cargar_preset(setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, dir: &std::path::Path, nombre: &str) {
        let Ok(t) = std::fs::read_to_string(dir.join(format!("{nombre}.nrp"))) else { return };
        let mapa = p.param_map();
        for linea in t.lines() {
            // `@init`: partir de los valores de fábrica (presets generados, que solo traen lo que cambia).
            if linea.trim() == "@init" {
                inicializar_todo(setter, p);
                continue;
            }
            let Some((k, v)) = linea.split_once('=') else { continue };
            // `id:=valor` usa el valor en sus unidades (ganancia, 0..8, índice de lista) en vez del normalizado.
            let (k, plano) = k.strip_suffix(':').map_or((k, false), |k| (k, true));
            if let Some(lib) = k.strip_prefix('@') {
                let (guardado, motor, capa) = match lib {
                    "lib-organ" => (&p.lib_organ, engine::MotorSel::Organ, 0),
                    "lib-piano" => (&p.lib_piano, engine::MotorSel::Piano, 0),
                    "lib-sample" => (&p.lib_sample, engine::MotorSel::Sample, 0),
                    "lib-piano-b" => (&p.lib_piano_b, engine::MotorSel::Piano, 1),
                    "lib-piano-c" => (&p.lib_piano_c, engine::MotorSel::Piano, 2),
                    "lib-sample-b" => (&p.lib_sample_b, engine::MotorSel::Sample, 1),
                    "lib-sample-c" => (&p.lib_sample_c, engine::MotorSel::Sample, 2),
                    "lib-organ-b" => (&p.lib_organ_b, engine::MotorSel::Organ, 1),
                    "lib-organ-c" => (&p.lib_organ_c, engine::MotorSel::Organ, 2),
                    _ => continue,
                };
                if let Ok(mut g) = guardado.lock() {
                    // Si el archivo del preset ya no está, queda guardada la biblioteca que lo reemplaza.
                    *g = v.rsplit_once('|').and_then(|(r, n)| n.parse().ok().map(|n| hub::Hub::texto_de(&hub.ubicar(std::path::Path::new(r)), n))).unwrap_or_else(|| v.to_string());
                }
                if v.is_empty() {
                    hub.quitar_capa(motor, capa);
                } else {
                    hub.restaurar_capa(motor, capa, v);
                }
            } else if let (Some((_, ptr, _)), Ok(n)) = (mapa.iter().find(|(id, _, _)| id == k), v.trim().parse::<f32>()) {
                unsafe {
                    let n = if plano { ptr.preview_normalized(n) } else { n };
                    setter.raw_context.raw_begin_set_parameter(*ptr);
                    setter.raw_context.raw_set_parameter_normalized(*ptr, n.clamp(0.0, 1.0));
                    setter.raw_context.raw_end_set_parameter(*ptr);
                }
            }
        }
    }

    /// Todo a los valores de fábrica (INIT).
    fn inicializar_todo(setter: &ParamSetter, p: &NordicoeParams) {
        for (_, ptr, _) in p.param_map() {
            unsafe {
                let d = ptr.default_normalized_value();
                setter.raw_context.raw_begin_set_parameter(ptr);
                setter.raw_context.raw_set_parameter_normalized(ptr, d);
                setter.raw_context.raw_end_set_parameter(ptr);
            }
        }
    }

    /// Dentro del LCD: nombre (y filtro) más SAVE, y la lista de presets guardados; tocar uno lo carga.
    fn lcd_presets(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, setter: &ParamSetter, rect: Rect) {
        let ctx = ui.ctx().clone();
        let dir = dir_presets(hub);
        let lista = listar_presets(&dir);
        ui.painter().text(rect.left_top() + vec2(6.0, 3.0), Align2::LEFT_TOP, format!("PRESETS · {}", lista.len()), skin::f_px(12.6), DISPLAY_INK.linear_multiply(0.75));
        if lcd_tecla_roja(ui, Rect::from_min_size(pos2(rect.right() - 74.0, rect.top() + 3.0), vec2(32.0, 13.0)), egui::Id::new("nordicoe-lcd-exp-presets"), "EXP") {
            fijar_expandido(&ctx, true);
        }
        if lcd_boton(ui, Rect::from_min_size(pos2(rect.right() - 38.0, rect.top() + 3.0), vec2(34.0, 13.0)), egui::Id::new("nordicoe-lcd-volver-presets"), "BACK") {
            fijar_foco(&ctx, None);
        }
        let id = egui::Id::new(ID_NOMBRE_PRESET);
        let mut nombre: String = ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        let campo = Rect::from_min_size(pos2(rect.left() + 5.0, rect.top() + 18.0), vec2(rect.width() - 52.0, 18.0));
        let area = Rect::from_min_max(pos2(rect.left() + 5.0, rect.top() + 39.0), pos2(rect.right() - 5.0, rect.bottom() - 2.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(campo), |ui| {
            estilo_lcd(ui);
            ui.add_sized(campo.size(), egui::TextEdit::singleline(&mut nombre).hint_text("nombre…").font(skin::f_px(14.4)).margin(egui::Margin::symmetric(4, 1)));
        });
        ctx.data_mut(|d| d.insert_temp(id, nombre.clone()));
        if lcd_boton(ui, Rect::from_min_size(pos2(rect.right() - 44.0, rect.top() + 19.0), vec2(39.0, 16.0)), egui::Id::new("nordicoe-lcd-guardar"), tr!("SAVE", "SAVE")) {
            let n = if nombre.trim().is_empty() { format!("Preset {}", lista.len() + 1) } else { nombre.clone() };
            if guardar_preset(p, &dir, &n).is_ok() {
                ctx.data_mut(|d| d.insert_temp(id, nombre_limpio(&n)));
            }
        }
        let filtro = nombre.trim().to_lowercase();
        let visibles: Vec<&String> = lista.iter().filter(|n| filtro.is_empty() || n.to_lowercase().contains(&filtro)).collect();
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.set_clip_rect(area);
            estilo_lcd(ui);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.spacing_mut().interact_size.y = 15.0;
            if lista.is_empty() {
                ui.label(egui::RichText::new(tr!("Sin presets: poné un nombre\ny tocá SAVE.", "No presets: type a name\nand press SAVE.")).font(skin::f_px(12.0)));
            } else if visibles.is_empty() {
                ui.label(egui::RichText::new(tr!("sin resultados", "no results")).font(skin::f_px(13.2)));
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(area.height()).show_rows(ui, 15.0, visibles.len(), |ui, rango| {
                    for k in rango {
                        let n = visibles[k];
                        if ui.selectable_label(false, egui::RichText::new(n.as_str()).font(skin::f_px(13.8))).clicked() {
                            cargar_preset(setter, p, hub, &dir, n);
                            ctx.data_mut(|d| d.insert_temp(id, n.clone()));
                        }
                    }
                });
            }
        });
    }

    // ───────────────────────── pantalla grande: editor de sonido y menú de ajustes ─────────────────────────
    //
    // Al apretar EDIT (Sample Synth o Piano) o MENU, el LCD pasa a primer plano como un LCD ampliado: el resto del
    // instrumento se atenúa y el texto es más grande y entran más renglones (dos columnas, ayuda de cada parámetro, pestañas).
    // Sirve para la síntesis propia y para cualquier biblioteca de muestras (Rhodes, Wurlitzer, Steinway, cuerdas…), que pasan
    // por el mismo moldeador (filtro, saturación, trémolo/autopan, coro, EQ).

    const ID_MENU: &str = "nordicoe-menu";
    const FILA_G: f32 = 44.0;

    /// Categorías en que se clasifica un sonido guardado, según el panel.
    fn categorias_sonido(k: PanelUser) -> &'static [&'static str] {
        match k {
            PanelUser::Sample => &["CUERDAS", "ORQUESTA", "VOCES", "PADS", "SYNTH", "OTROS"],
            PanelUser::Piano => &["PIANO", "E-PIANO", "CLAV", "PADS", "OTROS"],
        }
    }

    fn dir_sonidos(hub: &Arc<hub::Hub>, k: PanelUser) -> std::path::PathBuf {
        hub.dir_config().join(match k {
            PanelUser::Sample => "Sonidos",
            PanelUser::Piano => "SonidosPiano",
        })
    }

    /// Guarda el sonido actual del panel (perillas, tipo y biblioteca) con su nombre y categoría.
    fn guardar_sonido(p: &NordicoeParams, dir: &std::path::Path, nombre: &str, cat: &str, k: PanelUser) -> std::io::Result<String> {
        std::fs::create_dir_all(dir)?;
        let (vals, lib) = valores_del_panel(p, k);
        let limpio = nombre_limpio(nombre);
        let mut t = format!("@nombre={limpio}\n@cat={cat}\n@lib={lib}\n");
        for (id, x) in vals {
            t.push_str(&format!("{id}={x:.6}\n"));
        }
        std::fs::write(dir.join(format!("{limpio}.nsd")), t)?;
        Ok(limpio)
    }

    /// Lee un sonido guardado: (nombre, categoría, valores y biblioteca).
    fn leer_sonido(ruta: &std::path::Path) -> Option<(String, String, SlotPanel)> {
        let t = std::fs::read_to_string(ruta).ok()?;
        let (mut nombre, mut cat, mut lib, mut v) = (String::new(), String::from("OTROS"), String::new(), Vec::new());
        for l in t.lines().map(str::trim) {
            if let Some((a, b)) = l.split_once('=') {
                match a {
                    "@nombre" => nombre = b.to_string(),
                    "@cat" => cat = b.to_string(),
                    "@lib" => lib = b.to_string(),
                    _ => {
                        if let Ok(n) = b.trim().parse::<f32>() {
                            v.push((a.to_string(), n));
                        }
                    }
                }
            }
        }
        if nombre.is_empty() {
            nombre = ruta.file_stem()?.to_string_lossy().to_string();
        }
        Some((nombre, cat, (v, lib)))
    }

    /// (nombre, categoría, archivo) de cada sonido guardado, por categoría y nombre.
    fn listar_sonidos(dir: &std::path::Path, cats: &[&str]) -> Vec<(String, String, std::path::PathBuf)> {
        let mut v: Vec<(String, String, std::path::PathBuf)> = std::fs::read_dir(dir)
            .map(|rd| rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "nsd")).filter_map(|e| leer_sonido(&e.path()).map(|(n, c, _)| (n, c, e.path()))).collect())
            .unwrap_or_default();
        v.sort_by_key(|(n, c, _)| (cats.iter().position(|x| x == c).unwrap_or(99), n.to_lowercase()));
        v
    }

    /// Los parámetros del moldeador (filtro, saturación, trémolo, coro, EQ) del panel `k`.
    fn moldeador_params(p: &NordicoeParams, k: PanelUser) -> [&FloatParam; 9] {
        match k {
            PanelUser::Piano => [&p.mp_cut, &p.mp_reso, &p.mp_drive, &p.mp_trem, &p.mp_tvel, &p.mp_pan, &p.mp_coro, &p.mp_eqlo, &p.mp_eqhi],
            PanelUser::Sample => [&p.ms_cut, &p.ms_reso, &p.ms_drive, &p.ms_trem, &p.ms_tvel, &p.ms_pan, &p.ms_coro, &p.ms_eqlo, &p.ms_eqhi],
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum ModoG {
        /// Rack FX del órgano en modo LIBRARY.
        OrganFx,
        Editor(PanelUser),
        Menu,
        /// Lista de bibliotecas de un motor, ampliada.
        Lista(engine::MotorSel),
        /// Lista de presets, ampliada.
        Presets,
        Guia,
        /// Lo primero que abre el display: librerías y bancos; ajustes y guía al costado.
        Inicio,
        /// Bancos USER (STORE mantenido).
        Bancos,
    }

    const FOCO_INICIO: i32 = 9;
    const ID_EXPANDIDO: &str = "nordicoe-lcd-expandido";

    fn expandido(ctx: &egui::Context) -> bool {
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new(ID_EXPANDIDO))).unwrap_or(false)
    }

    fn fijar_expandido(ctx: &egui::Context, v: bool) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_EXPANDIDO), v));
    }

    fn modo_grande(ctx: &egui::Context) -> Option<ModoG> {
        if ctx.data(|d| d.get_temp::<bool>(egui::Id::new(ID_MENU))).unwrap_or(false) {
            return Some(ModoG::Menu);
        }
        match foco_crudo(ctx) {
            4 => Some(ModoG::Editor(PanelUser::Sample)),
            5 => Some(ModoG::Editor(PanelUser::Piano)),
            6 => Some(ModoG::OrganFx),
            7 => Some(ModoG::Guia),
            FOCO_INICIO => Some(ModoG::Inicio),
            FOCO_BANCOS => Some(ModoG::Bancos),
            3 if expandido(ctx) => Some(ModoG::Presets),
            _ if expandido(ctx) => leer_foco(ctx).map(ModoG::Lista),
            _ => None,
        }
    }

    /// Aviso que queda en el LCD chico mientras la pantalla grande está abierta.
    fn lcd_aviso_edicion(ui: &mut egui::Ui, rect: Rect, k: PanelUser) {
        lcd_aviso(ui, rect, "EDIT", match k { PanelUser::Sample => "SAMPLE SYNTH", PanelUser::Piano => "PIANO" });
    }

    fn lcd_aviso(ui: &mut egui::Ui, rect: Rect, titulo: &str, sub: &str) {
        let pn = ui.painter();
        pn.text(rect.left_top() + vec2(8.0, 8.0), Align2::LEFT_TOP, titulo, skin::f_px(18.0), DISPLAY_INK);
        pn.text(rect.left_top() + vec2(8.0, 28.0), Align2::LEFT_TOP, sub, skin::f_px(20.4), DISPLAY_INK);
        pn.text(rect.left_top() + vec2(8.0, 56.0), Align2::LEFT_TOP, tr!("pantalla ampliada abierta", "enlarged screen open"), skin::f_px(13.2), DISPLAY_INK.linear_multiply(0.6));
    }

    /// Cursor de una columna de renglones.
    struct Cur {
        x: f32,
        y: f32,
        w: f32,
    }

    impl Cur {
        fn fila(&mut self) -> Rect {
            let r = Rect::from_min_size(pos2(self.x, self.y), vec2(self.w, FILA_G));
            self.y += FILA_G;
            r
        }
    }

    fn g_ayuda(ui: &egui::Ui, texto: &str) {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("g-ayuda"), texto.to_string()));
    }

    /// Título de una sección dentro de una columna.
    fn g_seccion(ui: &mut egui::Ui, cur: &mut Cur, titulo: &str) {
        let pn = ui.painter();
        let letras = pn.layout_no_wrap(titulo.to_string(), skin::f_lcd(19.0), DISPLAY_BG);
        let chapa = Rect::from_min_size(pos2(cur.x, cur.y + 2.0), letras.size() + vec2(16.0, 4.0));
        pn.rect_filled(chapa, 6.0, DISPLAY_INK);
        pn.galley(chapa.min + vec2(8.0, 2.0), letras, DISPLAY_BG);
        pn.line_segment([pos2(cur.x, cur.y + 28.0), pos2(cur.x + cur.w, cur.y + 28.0)], Stroke::new(1.0_f32, DISPLAY_INK.linear_multiply(0.3)));
        cur.y += 34.0;
    }

    /// Un parámetro continuo: nombre, barra que se arrastra y valor. Doble clic = valor de fábrica.
    fn g_barra(ui: &mut egui::Ui, setter: &ParamSetter, cur: &mut Cur, param: &FloatParam, etiqueta: &str, ayuda: &str) {
        let zona = cur.fila();
        let barra = Rect::from_min_max(pos2(zona.left() + 168.0, zona.center().y - 9.0), pos2(zona.right() - 118.0, zona.center().y + 9.0));
        let id = egui::Id::new(("g-barra", etiqueta, zona.min.x as i32, zona.min.y as i32));
        let resp = ui.interact(Rect::from_min_max(pos2(barra.left() - 8.0, zona.top()), pos2(barra.right() + 8.0, zona.bottom())), id, Sense::click_and_drag());
        if resp.double_clicked() {
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, param.default_normalized_value());
            setter.end_set_parameter(param);
        } else if resp.dragged() || resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                setter.begin_set_parameter(param);
                setter.set_parameter_normalized(param, ((pos.x - barra.left()) / barra.width()).clamp(0.0, 1.0));
                setter.end_set_parameter(param);
            }
        }
        if resp.hovered() || resp.dragged() {
            g_ayuda(ui, ayuda);
        }
        let n = param.unmodulated_normalized_value();
        let pn = ui.painter();
        if resp.hovered() {
            pn.rect_filled(zona, 3.0, DISPLAY_INK.linear_multiply(0.07));
        }
        pn.text(pos2(zona.left() + 6.0, zona.center().y), Align2::LEFT_CENTER, etiqueta, skin::f_lcd(23.0), if resp.hovered() { Color32::WHITE } else { DISPLAY_INK });
        pn.rect_stroke(barra, 3.0, Stroke::new(1.5_f32, DISPLAY_INK.linear_multiply(0.6)), egui::StrokeKind::Inside);
        pn.rect_filled(Rect::from_min_max(barra.min + vec2(2.5, 2.5), pos2(barra.left() + 2.5 + (barra.width() - 5.0) * n, barra.bottom() - 2.5)), 2.0, DISPLAY_INK.linear_multiply(0.8));
        pn.text(pos2(zona.right() - 4.0, zona.center().y), Align2::RIGHT_CENTER, crate::idioma::valor(param.normalized_value_to_string(n, true)), skin::f_lcd(22.0), Color32::WHITE);
    }

    /// Renglón con un valor de texto que cambia con un clic (tipo, interruptores, pasos).
    fn g_texto(ui: &mut egui::Ui, cur: &mut Cur, etiqueta: &str, valor: &str, ayuda: &str) -> bool {
        let zona = cur.fila();
        let id = egui::Id::new(("g-texto", etiqueta, zona.min.x as i32, zona.min.y as i32));
        let resp = ui.interact(zona, id, Sense::click());
        if resp.hovered() {
            g_ayuda(ui, ayuda);
        }
        let pn = ui.painter();
        if resp.hovered() {
            pn.rect_filled(zona, 3.0, DISPLAY_INK.linear_multiply(0.12));
        }
        pn.text(pos2(zona.left() + 6.0, zona.center().y), Align2::LEFT_CENTER, etiqueta, skin::f_lcd(23.0), if resp.hovered() { Color32::WHITE } else { DISPLAY_INK });
        pn.with_clip_rect(zona).text(pos2(zona.left() + 168.0, zona.center().y), Align2::LEFT_CENTER, valor, skin::f_lcd(23.0), Color32::WHITE);
        pn.text(pos2(zona.right() - 6.0, zona.center().y), Align2::RIGHT_CENTER, "<  >", skin::f_lcd(18.0), DISPLAY_INK.linear_multiply(0.45));
        resp.clicked()
    }

    /// Parámetro de pocos valores: un clic pasa al siguiente y después del último vuelve al primero.
    fn g_entero(ui: &mut egui::Ui, setter: &ParamSetter, cur: &mut Cur, param: &IntParam, etiqueta: &str, ayuda: &str) {
        let valor = crate::idioma::valor(param.normalized_value_to_string(param.unmodulated_normalized_value(), true));
        if g_texto(ui, cur, etiqueta, &valor, ayuda) {
            let IntRange::Linear { min, max } = param.range() else { return };
            set_int(setter, param, if param.value() >= max { min } else { param.value() + 1 });
        }
    }

    /// Renglón de solo lectura.
    fn g_info(ui: &mut egui::Ui, cur: &mut Cur, etiqueta: &str, valor: &str) {
        let zona = cur.fila();
        let pn = ui.painter();
        pn.text(pos2(zona.left() + 6.0, zona.center().y), Align2::LEFT_CENTER, etiqueta, skin::f_lcd(23.0), DISPLAY_INK.linear_multiply(0.6));
        pn.with_clip_rect(zona).text(pos2(zona.left() + 168.0, zona.center().y), Align2::LEFT_CENTER, valor, skin::f_lcd(23.0), DISPLAY_INK);
    }

    /// Botón con borde dentro del LCD grande.
    fn g_boton(ui: &mut egui::Ui, rect: Rect, id: &str, texto: &str, activo: bool) -> bool {
        let resp = ui.interact(rect, egui::Id::new(("g-boton", id)), Sense::click());
        let pn = ui.painter();
        if activo {
            pn.rect_filled(rect, 9.0, DISPLAY_INK.linear_multiply(0.85));
        } else if resp.hovered() {
            pn.rect_filled(rect, 9.0, DISPLAY_INK.linear_multiply(0.16));
        }
        pn.rect_stroke(rect, 9.0, Stroke::new(1.5_f32, DISPLAY_INK.linear_multiply(if resp.hovered() || activo { 0.95 } else { 0.55 })), egui::StrokeKind::Inside);
        pn.text(rect.center(), Align2::CENTER_CENTER, texto, skin::f_lcd(21.0), if activo { DISPLAY_BG } else { DISPLAY_INK });
        resp.clicked()
    }

    /// «Acerca de…»: el equipo que NORDICOe reúne y su ficha técnica.
    #[cfg(feature = "colabora")]
    fn p_boton(p: &egui::Painter, r: Rect, color: Color32) {
        p.rect_filled(r, 6.0, color);
        p.text(r.center(), Align2::CENTER_CENTER, tr!("COLABORAR", "SUPPORT"), skin::f_lcd(22.0), Color32::WHITE);
    }

    fn g_acerca(ui: &mut egui::Ui, ctx: &egui::Context, area: Rect) {
        let ficha: [(&str, &str); 7] = [
            (tr!("ÓRGANO PROPIO", "OWN ORGAN"), tr!("Motor tonewheel: drawbars, percusión, vibrato / chorus y Leslie", "Tonewheel engine: drawbars, percussion, vibrato / chorus and Leslie")),
            (tr!("SINTETIZADOR PROPIO", "OWN SYNTHESIZER"), tr!("Filtro, envolventes, LFO, arpegiador, unísono y FM", "Filter, envelopes, LFO, arpeggiator, unison and FM")),
            (tr!("PIANOS PROPIOS", "OWN PIANOS"), tr!("Acústico modal y eléctricos, más las bibliotecas", "Modal acoustic and electrics, plus the libraries")),
            (tr!("BIBLIOTECAS SF2", "SF2 LIBRARIES"), tr!("SoundFont, cada una a nombre de su autor", "SoundFonts, each one credited to its author")),
            (tr!("PANEL Y CONTROLES 1:1", "1:1 PANEL AND CONTROLS"), tr!("Como en el instrumento, con efectos propios", "As on the instrument, with its own effects")),
            (tr!("DINÁMICA Y PESO", "DYNAMICS AND WEIGHT"), tr!("Calibrados para acercarse a un piano real", "Calibrated to get close to a real piano")),
            (tr!("PARA EL VIVO", "FOR PLAYING LIVE"), tr!("Split, MIDI learn, uso standalone, CLAP y VST3 (Rust)", "Split, MIDI learn, standalone use, CLAP and VST3 (Rust)")),
        ];
        let sk = skin::obtener(ctx);
        let w = (area.width() * 0.48).min(area.height() * 16.0 / 9.0);
        let foto = Rect::from_min_size(area.min, vec2(w, w * 9.0 / 16.0));
        skin::imagen(ui.painter(), &sk.acerca, foto, Color32::WHITE);
        let p = ui.painter();
        p.rect_stroke(foto, 6.0, Stroke::new(1.5_f32, DISPLAY_INK.linear_multiply(0.5)), egui::StrokeKind::Outside);
        #[cfg(feature = "colabora")]
        {
            let b = Rect::from_min_size(pos2(foto.center().x + 6.0, foto.bottom() + 54.0), vec2(foto.width() / 2.0 - 6.0, 34.0));
            let resp = ui.interact(b, egui::Id::new("acerca-colaborar"), Sense::click());
            p_boton(ui.painter(), b, if resp.hovered() { Color32::from_rgb(226, 52, 44) } else { Color32::from_rgb(196, 34, 30) });
            if resp.clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(COL_ABIERTA), true));
            }
        }
        // Los botones van debajo del texto, sin tapar el dibujo.
        let b = Rect::from_min_size(pos2(foto.left(), foto.bottom() + 54.0), vec2(foto.width() / 2.0 - 6.0, 34.0));
        if g_boton(ui, b, "idioma", if crate::idioma::ingles() { "LANGUAGE: ENGLISH" } else { "IDIOMA: ESPAÑOL" }, false) {
            crate::idioma::poner(!crate::idioma::ingles());
            ui.ctx().request_repaint();
        }
        let p = ui.painter();
        let x = foto.right() + 18.0;
        let ancho = area.right() - x;
        let mut y = area.top();
        p.text(pos2(x, y), Align2::LEFT_TOP, format!("NORDICOe electric  ·  v{}", env!("CARGO_PKG_VERSION")), skin::f_lcd(23.0), DISPLAY_INK);
        y += 34.0;
        for (titulo, texto) in ficha {
            p.text(pos2(x, y), Align2::LEFT_TOP, titulo, skin::f_lcd(16.0), DISPLAY_INK.linear_multiply(0.6));
            y += 17.0;
            let g = p.layout(texto.to_string(), skin::f_lcd(17.0), DISPLAY_INK, ancho);
            let alto = g.size().y;
            p.galley(pos2(x, y), g, DISPLAY_INK);
            y += alto + 6.0;
        }
        p.text(pos2(area.left(), foto.bottom() + 12.0), Align2::LEFT_TOP, tr!("Órgano, pianos y sintetizador en un solo instrumento.\nCreado por Gustavo Silva (Meteoro) · 2026 · uso personal", "Organ, pianos and synthesizer in one instrument.\nCreated by Gustavo Silva (Meteoro) · 2026 · personal use"), skin::f_lcd(18.0), DISPLAY_INK.linear_multiply(0.75));
    }

    /// La pantalla grande: editor del Sample Synth / Piano o menú de ajustes.
    fn pantalla_contenido(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, ventana: Rect) {
        let Some(modo) = modo_grande(ctx) else { return };
        let ancho = (ventana.width() - 80.0).min(1240.0);
        let alto = (ventana.height() - 60.0).min(500.0);
        // Se corre agarrando la barra del título; se acuerda de dónde la dejaste.
        let id_mov = egui::Id::new("nordicoe-pantalla-grande-pos");
        let mut desp: egui::Vec2 = ctx.data(|d| d.get_temp::<egui::Vec2>(id_mov)).unwrap_or(egui::Vec2::ZERO);
        let base = Rect::from_center_size(ventana.center() + vec2(0.0, -6.0), vec2(ancho, alto));
        // No se la puede sacar de la ventana: queda al menos la barra a la vista.
        desp.x = desp.x.clamp(-(ventana.width() - 120.0) / 2.0 - ancho / 2.0 + 120.0, (ventana.width() - 120.0) / 2.0 + ancho / 2.0 - 120.0);
        desp.y = desp.y.clamp(-(base.top() - ventana.top()) + 4.0, ventana.bottom() - base.top() - 40.0);
        let r = base.translate(desp);
        // Menú y editores atenúan el resto y lo bloquean; las listas (bibliotecas y presets) no, para poder arrastrar sonidos al MIXER.
        let modal = !matches!(modo, ModoG::Lista(_) | ModoG::Presets);
        if modal {
            ui.painter().rect_filled(ventana, 0.0, Color32::from_black_alpha(190));
            ui.interact(ventana, egui::Id::new("g-bloqueo"), Sense::click_and_drag());
        }
        // Marco y cristal.
        let bisel = r.expand(16.0);
        sombra_suave(ui.painter(), bisel, 12.0, 8.0, 90);
        grad_redondo(ui.painter(), bisel, 12.0, Color32::from_rgb(4, 4, 5), Color32::from_rgb(40, 40, 44));
        ui.painter().rect_stroke(bisel, 12.0, Stroke::new(1.5_f32, Color32::from_rgb(86, 86, 92)), egui::StrokeKind::Inside);
        ui.painter().rect_filled(r, 6.0, DISPLAY_BG);
        grad_v(ui.painter(), r.shrink(1.0), Color32::from_rgba_unmultiplied(70, 110, 200, 8), Color32::from_rgba_unmultiplied(0, 0, 0, 40));
        ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::new("g-ayuda")));
        {
            let barra = Rect::from_min_max(pos2(r.left(), r.top() - 12.0), pos2(r.right() - 300.0, r.top() + 60.0));
            let agarre = ui.interact(barra, egui::Id::new("nordicoe-pantalla-grande-barra"), Sense::drag());
            agarre.clone().on_hover_cursor(egui::CursorIcon::Grab);
            if agarre.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                desp += agarre.drag_delta();
                ctx.data_mut(|d| d.insert_temp(id_mov, desp));
            }
            // Asa visible: tres rayitas a la derecha del título.
            for k in 0..3 {
                ui.painter().line_segment([pos2(r.right() - 326.0, r.top() + 22.0 + k as f32 * 6.0), pos2(r.right() - 306.0, r.top() + 22.0 + k as f32 * 6.0)], Stroke::new(1.5_f32, DISPLAY_INK.linear_multiply(0.45)));
            }
        }

        let (titulo, tabs): (&str, Vec<&str>) = match modo {
            ModoG::Editor(PanelUser::Sample) if !usa_biblioteca(p, engine::MotorSel::Sample) && p.strings_sel.value() == StringsChoice::Synth => ("SYNTH  ·  EDIT", vec!["SOUND", "ENVELOPES", "SAVE", "LFO · ARP"]),
            ModoG::Editor(PanelUser::Sample) => ("SAMPLE SYNTH  ·  EDIT", vec!["SOUND", "MOD · FX", "SAVE"]),
            ModoG::Editor(PanelUser::Piano) => ("PIANO  ·  EDIT", vec!["SOUND", "MOD · FX", "SAVE"]),
            ModoG::Menu => {
                let mut t = vec!["ORGAN", "PERC · CLICK", "ROTARY · EQ", "MIDI LEARN", "LIBRARIES", "SORT", "DISPLAY", "SPLIT", tr!("CATEGORÍAS", "CATEGORIES")];
                // Solo suelto: dentro de un DAW el audio y el MIDI los maneja el DAW.
                if en_standalone() {
                    t.push("AUDIO · MIDI");
                }
                (tr!("MENU  ·  AJUSTES", "MENU  ·  SETTINGS"), t)
            }
            ModoG::Lista(m) => {
                let mut t = vec!["ALL"];
                t.extend(hub.clases(m).iter().copied());
                (match m { engine::MotorSel::Organ => tr!("ORGAN  ·  BIBLIOTECAS", "ORGAN  ·  LIBRARIES"), engine::MotorSel::Piano => tr!("PIANO  ·  BIBLIOTECAS", "PIANO  ·  LIBRARIES"), engine::MotorSel::Sample => tr!("SAMPLE SYNTH  ·  BIBLIOTECAS", "SAMPLE SYNTH  ·  LIBRARIES") }, t)
            }
            ModoG::Presets => (tr!("PRESETS  ·  CARGAR Y GUARDAR", "PRESETS  ·  LOAD AND SAVE"), vec!["PRESETS"]),
            ModoG::OrganFx => ("ORGAN LIBRARY  ·  RACK FX", vec!["AGING", "PREAMP", "LESLIE", "SPRING"]),
            ModoG::Bancos => (tr!("BANCOS USER", "USER BANKS"), vec![tr!("GUARDAR", "SAVE"), tr!("CARGAR", "LOAD"), tr!("QUÉ GUARDA", "WHAT IS SAVED")]),
            ModoG::Inicio => (tr!("NORDICOe  ·  LIBRERÍAS Y BANCOS", "NORDICOe  ·  LIBRARIES AND BANKS"), vec![tr!("LIBRERÍAS", "LIBRARIES"), tr!("BANCOS USER", "USER BANKS"), tr!("CARGAR", "LOAD"), tr!("ACOMODAR", "ARRANGE"), tr!("AJUSTES", "SETTINGS"), tr!("GUÍA", "GUIDE"), tr!("ACERCA DE", "ABOUT")]),
            ModoG::Guia => (tr!("NORDICOe  ·  GUÍA", "NORDICOe  ·  GUIDE"), vec!["ORGAN", "PIANO", "SAMPLE", "EFFECTS", "PROGRAM", tr!("GUARDAR", "SAVE"), tr!("AJUSTES", "SETTINGS")]),
        };
        let cabeza = Rect::from_min_max(r.left_top() + vec2(20.0, 12.0), pos2(r.right() - 340.0, r.top() + 50.0));
        ui.painter().rect_filled(cabeza, 2.0, DISPLAY_INK);
        ui.painter().with_clip_rect(cabeza).text(cabeza.center(), Align2::CENTER_CENTER, titulo, skin::f_lcd(30.0), DISPLAY_BG);
        ui.painter().line_segment([pos2(r.left() + 16.0, r.top() + 60.0), pos2(r.right() - 16.0, r.top() + 60.0)], Stroke::new(1.0_f32, DISPLAY_INK.linear_multiply(0.35)));
        // La guía, a mano desde cualquier pantalla.
        if !matches!(modo, ModoG::Guia) && g_boton(ui, Rect::from_min_size(pos2(r.right() - 288.0, r.top() + 12.0), vec2(126.0, 38.0)), "guia", tr!("GUÍA", "GUIDE"), false) {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_MENU), false));
            fijar_expandido(ctx, false);
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 7_i32));
        }
        if g_boton(ui, Rect::from_min_size(pos2(r.right() - 150.0, r.top() + 12.0), vec2(126.0, 38.0)), "back", "BACK", false) {
            match modo {
                ModoG::Menu => ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_MENU), false)),
                ModoG::Editor(_) | ModoG::OrganFx | ModoG::Guia | ModoG::Inicio | ModoG::Bancos => fijar_foco(ctx, None),
                // Las listas ampliadas se cierran (el botón EXP del LCD chico las vuelve a abrir).
                ModoG::Lista(_) | ModoG::Presets => {
                    fijar_expandido(ctx, false);
                    fijar_foco(ctx, None);
                }
            }
        }
        // Pestañas (columna de la izquierda).
        // En las listas de bibliotecas la pestaña es el filtro por clase y se comparte con el LCD chico.
        let id_pag = match modo {
            ModoG::Menu => egui::Id::new(("g-pag", 99)),
            ModoG::Editor(k) => egui::Id::new(("g-pag", k.base())),
            ModoG::Lista(m) => egui::Id::new(("nordicoe-lib-clase", m as u8)),
            ModoG::Presets => egui::Id::new(("g-pag", 98)),
            ModoG::OrganFx => egui::Id::new(("g-pag", 97)),
            ModoG::Guia => egui::Id::new(("g-pag", 96)),
            ModoG::Inicio => egui::Id::new(("g-pag", 94)),
            ModoG::Bancos => egui::Id::new(("g-pag", 95)),
        };
        let mut pag: usize = ctx.data(|d| d.get_temp::<usize>(id_pag)).unwrap_or(0).min(tabs.len() - 1);
        for (i, t) in tabs.iter().enumerate() {
            // Con muchas pestañas se achica el paso para que entren arriba del pie.
            let paso = (56.0f32).min((r.height() - 78.0 - 54.0) / tabs.len() as f32);
            let rt = Rect::from_min_size(pos2(r.left() + 20.0, r.top() + 78.0 + i as f32 * paso), vec2(176.0, (paso - 8.0).min(48.0)));
            if g_boton(ui, rt, &format!("tab{i}"), t, i == pag) {
                pag = i;
            }
        }
        ctx.data_mut(|d| d.insert_temp(id_pag, pag));
        let area = Rect::from_min_max(pos2(r.left() + 222.0, r.top() + 76.0), pos2(r.right() - 24.0, r.bottom() - 62.0));
        let col_w = (area.width() - 44.0) / 2.0;
        let mut a = Cur { x: area.left(), y: area.top(), w: col_w };
        let mut b = Cur { x: area.left() + col_w + 44.0, y: area.top(), w: col_w };
        match modo {
            ModoG::Editor(k) => g_pagina_editor(ui, setter, p, hub, k, pag, area, &mut a, &mut b),
            ModoG::Lista(m) => g_lista(ui, p, hub, m, area, pag),
            ModoG::Presets => g_presets(ui, p, hub, setter, area),
            ModoG::Bancos => g_bancos(ui, setter, p, hub, pag, area),
            ModoG::OrganFx => g_organ_fx(ui, setter, p, hub, pag, &mut a, &mut b),
            ModoG::Menu if pag == 5 => g_clasificar(ui, hub, area),
            ModoG::Menu if pag == 8 => g_categorias(ui, p, hub, area),
            ModoG::Menu if pag == 9 => g_audio_midi(ui, area),
            ModoG::Menu => g_pagina_menu(ui, setter, p, hub, pag, area, &mut a, &mut b),
            ModoG::Guia if pag == 5 => guia_guardar(ui, ctx, area),
            ModoG::Guia if pag == 6 => {
                // AJUSTES: el menú de siempre
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new(("g-pag", 96)), 0_usize);
                    d.insert_temp(egui::Id::new(ID_MENU), true);
                });
                fijar_foco(ctx, None);
            }
            ModoG::Guia => guia_foto(ui, ctx, p, pag, area),
            ModoG::Inicio => match pag {
                0 => g_categorias(ui, p, hub, area),
                1 => {
                    let id = egui::Id::new("g-inicio-banco");
                    let sub: usize = ctx.data(|d| d.get_temp(id)).unwrap_or(1);
                    for (i, nombre) in [tr!("GUARDAR", "SAVE"), tr!("CARGAR", "LOAD"), tr!("QUÉ GUARDA", "WHAT IS SAVED")].into_iter().enumerate() {
                        let rb = Rect::from_min_size(pos2(area.left() + i as f32 * 208.0, area.top()), vec2(200.0, 36.0));
                        if g_boton(ui, rb, &format!("ini-banco{i}"), nombre, i == sub) {
                            ctx.data_mut(|d| d.insert_temp(id, i));
                        }
                    }
                    g_bancos(ui, setter, p, hub, sub, Rect::from_min_max(area.min + vec2(0.0, 48.0), area.max));
                }
                2 => g_pagina_menu(ui, setter, p, hub, 4, area, &mut a, &mut b),
                3 => g_clasificar(ui, hub, area),
                6 => g_acerca(ui, ctx, area),
                _ => {
                    // AJUSTES y GUÍA llevan a sus pantallas; al volver a abrir se arranca en LIBRERÍAS.
                    ctx.data_mut(|d| d.insert_temp(id_pag, 0_usize));
                    if pag == 4 {
                        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_MENU), true));
                        fijar_foco(ctx, None);
                    } else {
                        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 7_i32));
                    }
                }
            },
        }
        // Pie: ayuda del renglón señalado y tipografía.
        let pie_y = r.bottom() - 46.0;
        ui.painter().line_segment([pos2(r.left() + 16.0, pie_y - 6.0), pos2(r.right() - 16.0, pie_y - 6.0)], Stroke::new(1.0_f32, DISPLAY_INK.linear_multiply(0.25)));
        let ayuda: String = ctx.data(|d| d.get_temp::<String>(egui::Id::new("g-ayuda"))).unwrap_or_default();
        ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left() + 20.0, pie_y), pos2(r.right() - 330.0, r.bottom()))).text(pos2(r.left() + 24.0, pie_y + 20.0), Align2::LEFT_CENTER, if ayuda.is_empty() && matches!(modo, ModoG::Guia) { tr!("Pasá el mouse por el dibujo o elegí un control", "Move the mouse over the drawing or choose a control").to_string() } else if ayuda.is_empty() { tr!("Arrastrá una barra · doble clic = valor de fábrica", "Drag a bar · double click = factory value").to_string() } else { ayuda }, skin::f_lcd(19.0), DISPLAY_INK.linear_multiply(0.7));
        if g_boton(ui, Rect::from_min_size(pos2(r.right() - 306.0, pie_y + 2.0), vec2(282.0, 36.0)), "fuente", &format!("FONT: {}", skin::FUENTES_LCD[skin::fuente_lcd()].1), false) {
            skin::fijar_fuente_lcd(skin::fuente_lcd() + 1);
        }
    }

    /// Contenido de cada página del editor.
    #[allow(clippy::too_many_arguments)]
    fn g_pagina_editor(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, k: PanelUser, pag: usize, area: Rect, a: &mut Cur, b: &mut Cur) {
        if pag == 2 {
            g_guardar_sonido(ui, p, hub, setter, area, k);
            return;
        }
        let motor = k.motor();
        let lib = usa_biblioteca(p, motor);
        let m = moldeador_params(p, k);
        let est = hub.estado(motor);
        let nombre_lib = if est.nombre.is_empty() { "—".to_string() } else { est.nombre.clone() };
        match (k, pag) {
            (PanelUser::Sample, 3) if !lib && p.strings_sel.value() == StringsChoice::Synth => {
                g_seccion(ui, a, "LFO");
                g_entero(ui, setter, a, &p.sy_lfot, "TARGET", tr!("TARGET: qué mueve el LFO: el timbre, el filtro o la altura.", "TARGET: what the LFO moves: timbre, filter or pitch."));
                g_entero(ui, setter, a, &p.sy_lfos, "SHAPE", tr!("SHAPE: forma del LFO.", "SHAPE: LFO waveform."));
                g_barra(ui, setter, a, &p.sy_lfor, "RATE", tr!("RATE: velocidad del LFO.", "RATE: LFO speed."));
                g_barra(ui, setter, a, &p.sy_lfoa, "AMOUNT", tr!("AMOUNT: cuánto mueve el destino.", "AMOUNT: how much it moves the target."));
                g_entero(ui, setter, a, &p.sy_vibm, "VIBRATO", tr!("VIBRATO: apagado, siempre, con retardo o con la rueda de modulación.", "VIBRATO: off, always, delayed or with the mod wheel."));
                g_barra(ui, setter, a, &p.sy_vibr, "VIB RATE", tr!("Velocidad del vibrato.", "Vibrato speed."));
                g_barra(ui, setter, a, &p.sy_viba, "VIB DEPTH", tr!("Profundidad del vibrato.", "Vibrato depth."));
                g_seccion(ui, b, "VOICE");
                g_entero(ui, setter, b, &p.sy_mono, "MODE", tr!("MODE: polifónico, mono (reataca) o legato (no reataca).", "MODE: poly, mono (retriggers) or legato (does not retrigger)."));
                g_barra(ui, setter, b, &p.sy_glide, "GLIDE", tr!("GLIDE: cuánto tarda en llegar a la nota nueva.", "GLIDE: how long it takes to reach the new note."));
                g_entero(ui, setter, b, &p.sy_uni, "UNISON", tr!("UNISON: voces desafinadas y abiertas en estéreo (0 a 3).", "UNISON: detuned voices spread in stereo (0 to 3)."));
                g_seccion(ui, b, "ARPEGGIATOR");
                let actual = if p.sy_arp.value() { engine::synth::ARP_DIRECCIONES[p.sy_arpd.value() as usize] } else { "OFF" };
                if g_texto(ui, b, "ARP", actual, tr!("ARP: apagado, sube, baja, sube y baja o al azar.", "ARP: off, up, down, up and down or random.")) {
                    let ultima = engine::synth::ARP_DIRECCIONES.len() as i32 - 1;
                    if !p.sy_arp.value() {
                        set_int(setter, &p.sy_arpd, 0);
                        set_bool(setter, &p.sy_arp, true);
                    } else if p.sy_arpd.value() < ultima {
                        set_int(setter, &p.sy_arpd, p.sy_arpd.value() + 1);
                    } else {
                        set_bool(setter, &p.sy_arp, false);
                    }
                }
                g_entero(ui, setter, b, &p.sy_arpr, "RANGE", tr!("RANGE: octavas que recorre el arpegio.", "RANGE: octaves the arpeggio covers."));
                g_barra(ui, setter, b, &p.sy_bpm, "TEMPO", tr!("TEMPO: una nota por semicorchea.", "TEMPO: one note per sixteenth."));
            }
            (PanelUser::Sample, 0) if !lib && p.strings_sel.value() == StringsChoice::Synth => {
                g_seccion(ui, a, "OSCILLATOR");
                if g_texto(ui, a, "TYPE", "SYNTH", tr!("TYPE: Ensemble, Synth, Choir u Orchestra.", "TYPE: Ensemble, Synth, Choir or Orchestra.")) {
                    aplicar_tipo(setter, p, StringsChoice::Choir);
                }
                g_entero(ui, setter, a, &p.sy_wave, "WAVE", tr!("WAVE: forma de onda del oscilador.", "WAVE: oscillator waveform."));
                g_barra(ui, setter, a, &p.sy_ctrl, "CTRL", tr!("CTRL: timbre. Ancho del pulso, relación del sync, desafinación del super o forma de la onda.", "CTRL: timbre. Pulse width, sync ratio, super detune or wave shape."));
                g_barra(ui, setter, a, &p.sy_coarse, "PITCH", tr!("PITCH: transporte en semitonos.", "PITCH: transpose in semitones."));
                g_barra(ui, setter, a, &p.sy_fine, "FINE", tr!("FINE: afinación fina en cents.", "FINE: fine tuning in cents."));
                g_barra(ui, setter, a, &p.sy_oamt, "OSC ENV", tr!("OSC ENV: cuánto mueve la envolvente del oscilador (negativo = al revés).", "OSC ENV: how much the oscillator envelope moves (negative = inverted)."));
                if g_texto(ui, a, "ENV TO", if p.sy_opitch.value() { "PITCH" } else { "CTRL" }, tr!("A dónde va la envolvente del oscilador: a la altura o al timbre.", "Where the oscillator envelope goes: to pitch or to timbre.")) {
                    set_bool(setter, &p.sy_opitch, !p.sy_opitch.value());
                }
                g_seccion(ui, b, "FILTER");
                g_entero(ui, setter, b, &p.sy_ftype, "TYPE", tr!("TYPE: LP12, LP24, escalera, pasabajos+pasaaltos, pasabanda o pasaaltos.", "TYPE: LP12, LP24, ladder, low+high pass, band pass or high pass."));
                g_barra(ui, setter, b, &p.sy_cutoff, "CUTOFF", tr!("CUTOFF: frecuencia de corte.", "CUTOFF: cutoff frequency."));
                g_barra(ui, setter, b, &p.sy_reso, "RESO", tr!("RESO: resonancia. En LP+HP mueve el pasaaltos.", "RESO: resonance. In LP+HP it moves the high pass."));
                g_entero(ui, setter, b, &p.sy_track, "KB TRACK", tr!("KB TRACK: cuánto sigue el corte a la altura de la nota.", "KB TRACK: how much the cutoff follows the note pitch."));
                g_entero(ui, setter, b, &p.sy_drive, "DRIVE", tr!("DRIVE: saturación antes del filtro.", "DRIVE: saturation before the filter."));
                g_barra(ui, setter, b, &p.sy_famt, "ENV AMT", tr!("ENV AMT: cuánto abre el filtro su envolvente.", "ENV AMT: how much its envelope opens the filter."));
            }
            (PanelUser::Sample, 1) if !lib && p.strings_sel.value() == StringsChoice::Synth => {
                g_seccion(ui, a, "AMP ENVELOPE");
                g_barra(ui, setter, a, &p.sy_aatt, "ATTACK", tr!("ATTACK: tiempo hasta el volumen pleno.", "ATTACK: time to full volume."));
                g_barra(ui, setter, a, &p.sy_adec, "DECAY", tr!("DECAY: cuánto tarda en apagarse con la tecla apretada; INF = se sostiene.", "DECAY: how long it takes to fade with the key held; INF = sustains."));
                g_barra(ui, setter, a, &p.sy_arel, "RELEASE", tr!("RELEASE: cuánto tarda en apagarse al soltar.", "RELEASE: how long it takes to fade after release."));
                g_entero(ui, setter, a, &p.sy_avel, "VELOCITY", tr!("VELOCITY: cuánto pesa la fuerza de la tecla en el volumen (0 a 3).", "VELOCITY: how much key strength affects volume (0 to 3)."));
                g_barra(ui, setter, a, &p.strings_level, "LEVEL", tr!("LEVEL: volumen del Sample Synth en la mezcla.", "LEVEL: Sample Synth volume in the mix."));
                g_seccion(ui, b, "FILTER ENVELOPE");
                g_barra(ui, setter, b, &p.sy_fatt, "ATTACK", tr!("Ataque de la envolvente del filtro.", "Attack of the filter envelope."));
                g_barra(ui, setter, b, &p.sy_fdec, "DECAY", tr!("Caída de la envolvente del filtro; INF = se queda abierto.", "Decay of the filter envelope; INF = stays open."));
                g_barra(ui, setter, b, &p.sy_frel, "RELEASE", tr!("Suelta de la envolvente del filtro.", "Release of the filter envelope."));
                if g_texto(ui, b, "VELOCITY", if p.sy_fvel.value() { "ON" } else { "OFF" }, tr!("VELOCITY: tocar más fuerte abre más el filtro.", "VELOCITY: playing harder opens the filter more.")) {
                    set_bool(setter, &p.sy_fvel, !p.sy_fvel.value());
                }
                g_seccion(ui, b, "OSC ENVELOPE");
                g_barra(ui, setter, b, &p.sy_oatt, "ATTACK", tr!("Ataque de la envolvente del oscilador.", "Attack of the oscillator envelope."));
                g_barra(ui, setter, b, &p.sy_odec, "DECAY", tr!("Caída de la envolvente del oscilador.", "Decay of the oscillator envelope."));
            }
            (PanelUser::Sample, 0) if !lib => {
                g_seccion(ui, a, "OSCILLATOR");
                let tipos = [StringsChoice::Ensemble, StringsChoice::Synth, StringsChoice::Choir, StringsChoice::Orchestra];
                let nombres = ["ENSEMBLE", "SYNTH", "CHOIR", "ORCHESTRA"];
                let i = tipos.iter().position(|t| *t == p.strings_sel.value()).unwrap_or(0);
                if g_texto(ui, a, "TYPE", nombres[i], tr!("TYPE: Ensemble, Synth, Choir u Orchestra. Cargar un tipo trae su plantilla (vibrato, filtro, ruido de arco) y después se retoca.", "TYPE: Ensemble, Synth, Choir or Orchestra. Loading a type brings its template (vibrato, filter, bow noise) which you can then tweak.")) {
                    aplicar_tipo(setter, p, tipos[(i + 1) % tipos.len()]);
                }
                g_barra(ui, setter, a, &p.st_reg16, "16'", tr!("16': nivel de la sierra una octava abajo.", "16': level of the saw one octave down."));
                g_barra(ui, setter, a, &p.st_reg8, "8'", tr!("8': nivel de la sierra principal.", "8': level of the main saw."));
                g_barra(ui, setter, a, &p.st_reg4, "4'", tr!("4': nivel de la sierra una octava arriba.", "4': level of the saw one octave up."));
                g_barra(ui, setter, a, &p.st_detune, "DETUNE", tr!("DETUNE: desafinación entre las sierras de cada registro (más = sección más ancha).", "DETUNE: detuning between the saws of each register (more = wider section)."));
                g_seccion(ui, b, "FILTER");
                g_barra(ui, setter, b, &p.st_bright, "CUTOFF", tr!("CUTOFF: frecuencia de corte del pasabajos.", "CUTOFF: low-pass cutoff frequency."));
                g_barra(ui, setter, b, &p.st_reso, "RESO", tr!("RESO: resonancia, un pico en la frecuencia de corte.", "RESO: resonance, a peak at the cutoff frequency."));
                g_barra(ui, setter, b, &p.st_feg, "ENV AMT", tr!("ENV AMT: cuánto se abre el filtro después del ataque (el timbre «florece»).", "ENV AMT: how much the filter opens after the attack (the timbre «blooms»)."));
                g_barra(ui, setter, b, &p.st_vfilt, "VEL>FLT", tr!("VEL>FLT: cuánto abre el brillo tocar más fuerte.", "VEL>FLT: how much playing harder opens the brightness."));
            }
            (PanelUser::Sample, 1) if !lib => {
                g_seccion(ui, a, "AMP · ENSEMBLE · EQ");
                g_barra(ui, setter, a, &p.st_attack, "ATTACK", tr!("ATTACK: tiempo que tarda en llegar al volumen pleno.", "ATTACK: time to reach full volume."));
                g_barra(ui, setter, a, &p.st_release, "RELEASE", tr!("RELEASE: cuánto tarda en apagarse al soltar la tecla.", "RELEASE: how long it takes to fade after releasing the key."));
                g_barra(ui, setter, a, &p.strings_level, "LEVEL", tr!("LEVEL: volumen del Sample Synth en la mezcla.", "LEVEL: Sample Synth volume in the mix."));
                g_barra(ui, setter, a, &p.st_ensemble, "ENSEMBLE", tr!("ENSEMBLE: coro de tres líneas de retardo que ensancha la sección.", "ENSEMBLE: three delay-line chorus that widens the section."));
                g_barra(ui, setter, a, &p.st_eqlo, "EQ LOW", tr!("EQ LOW: graves (±9 dB).", "EQ LOW: bass (±9 dB)."));
                g_barra(ui, setter, a, &p.st_eqhi, "EQ HIGH", tr!("EQ HIGH: agudos (±9 dB).", "EQ HIGH: treble (±9 dB)."));
                g_seccion(ui, b, "VIBRATO");
                g_barra(ui, setter, b, &p.st_vibd, "VIB DEPTH", tr!("VIB DEPTH: profundidad del vibrato de la sección.", "VIB DEPTH: depth of the section vibrato."));
                g_barra(ui, setter, b, &p.st_vibr, "VIB RATE", tr!("VIB RATE: velocidad del vibrato.", "VIB RATE: vibrato speed."));
                g_barra(ui, setter, b, &p.st_vibt, "VIB DELAY", tr!("VIB DELAY: cuánto tarda en aparecer el vibrato después del ataque.", "VIB DELAY: how long the vibrato takes to appear after the attack."));
                g_barra(ui, setter, b, &p.st_noise, "BOW NOISE", tr!("BOW NOISE: ruido de arco al empezar la nota.", "BOW NOISE: bow noise at the start of the note."));
            }
            (PanelUser::Sample, 0) => {
                g_seccion(ui, a, "SOURCE");
                g_info(ui, a, "LIBRARY", &nombre_lib);
                let dyn_txt = if p.ss_dyn.value() == 0 { "OFF".to_string() } else { p.ss_dyn.value().to_string() };
                if g_texto(ui, a, "DYNAMICS", &dyn_txt, tr!("DYNAMICS: respuesta a la fuerza con que se toca (apagado y tres grados).", "DYNAMICS: response to playing strength (off and three grades).")) {
                    set_int(setter, &p.ss_dyn, (p.ss_dyn.value() + 1) % 4);
                }
                if g_texto(ui, a, "FILTER VEL", if p.ss_fvel.value() { "ON" } else { "OFF" }, tr!("FILTER VEL: la fuerza también abre o cierra el brillo de las muestras.", "FILTER VEL: strength also opens or closes the brightness of the samples.")) {
                    set_bool(setter, &p.ss_fvel, !p.ss_fvel.value());
                }
                if g_texto(ui, a, tr!("SIN ATAQUE", "NO ATTACK"), if p.ss_skip.value() { "ON" } else { "OFF" }, tr!("SIN ATAQUE: cada nota arranca pasado el ataque, como un colchón. No disponible en esta versión.", "NO ATTACK: each note starts past its attack, like a pad. Not available in this version.")) {
                    set_bool(setter, &p.ss_skip, !p.ss_skip.value());
                }
                g_barra(ui, setter, a, &p.strings_level, "LEVEL", tr!("LEVEL: volumen del Sample Synth en la mezcla.", "LEVEL: Sample Synth volume in the mix."));
                g_seccion(ui, b, "FILTER");
                g_barra(ui, setter, b, m[0], "CUTOFF", tr!("CUTOFF: pasabajos sobre las muestras (todo a la derecha = abierto).", "CUTOFF: low-pass on the samples (fully right = open)."));
                g_barra(ui, setter, b, m[1], "RESO", tr!("RESO: resonancia en la frecuencia de corte.", "RESO: resonance at the cutoff frequency."));
                g_barra(ui, setter, b, m[2], "DRIVE", tr!("DRIVE: saturación suave, calor de válvula o cinta.", "DRIVE: soft saturation, tube or tape warmth."));
            }
            (PanelUser::Sample, _) => {
                g_seccion(ui, a, "AMP");
                g_barra(ui, setter, a, &p.ss_att, "ATTACK", tr!("ATTACK: 0 = el de la muestra; hacia la derecha se alarga el ataque.", "ATTACK: 0 = the sample's own; to the right the attack gets longer."));
                g_barra(ui, setter, a, &p.ss_dr, "DEC/REL", tr!("DEC/REL: al medio = sostiene; a la izquierda decae aunque sigas apretando; a la derecha alarga la caída al soltar.", "DEC/REL: center = sustains; left, it decays even while you hold; right, longer fade on release."));
                g_seccion(ui, a, "EQ · CHORUS");
                g_barra(ui, setter, a, m[6], "CHORUS", tr!("CHORUS: coro que ensancha y mueve el sonido.", "CHORUS: chorus that widens and moves the sound."));
                g_barra(ui, setter, a, m[7], "EQ LOW", tr!("EQ LOW: graves (±9 dB).", "EQ LOW: bass (±9 dB)."));
                g_barra(ui, setter, a, m[8], "EQ HIGH", tr!("EQ HIGH: agudos (±9 dB).", "EQ HIGH: treble (±9 dB)."));
                g_seccion(ui, b, "MODULATION");
                g_barra(ui, setter, b, m[3], "TREMOLO", tr!("TREMOLO: cuánto sube y baja el volumen.", "TREMOLO: how much the volume goes up and down."));
                g_barra(ui, setter, b, m[4], "RATE", tr!("RATE: velocidad del trémolo y del autopan.", "RATE: tremolo and autopan speed."));
                g_barra(ui, setter, b, m[5], "AUTOPAN", tr!("AUTOPAN: el sonido va de un parlante al otro (el trémolo estéreo del Rhodes).", "AUTOPAN: the sound moves from one speaker to the other (the Rhodes stereo tremolo)."));
            }
            (PanelUser::Piano, 0) => {
                g_seccion(ui, a, "SOURCE");
                let fuente = if lib { format!("LIB  {nombre_lib}") } else { format!("SINT  {}", nombre_motor(p, engine::MotorSel::Piano)) };
                g_info(ui, a, "SOUND", &fuente);
                g_barra(ui, setter, a, &p.pn_touch, "TOUCH", tr!("TOUCH: curva de velocidad del teclado (KBD TOUCH).", "TOUCH: keyboard velocity curve (KBD TOUCH)."));
                if !lib {
                    g_barra(ui, setter, a, &p.pn_bright, "BRIGHT", tr!("BRIGHT: brillo del piano sintetizado.", "BRIGHT: brightness of the synthesized piano."));
                    g_barra(ui, setter, a, &p.pn_sustain, "DECAY", tr!("DECAY: cuánto dura la nota con la tecla apretada (síntesis propia).", "DECAY: how long the note lasts with the key held (own synthesis)."));
                    g_barra(ui, setter, a, &p.pn_string_res, "STR RES", tr!("STR RES: resonancia de las cuerdas con el pedal (síntesis propia).", "STR RES: string resonance with the pedal (own synthesis)."));
                }
                if g_texto(ui, a, "LONG REL", if p.pn_long_release.value() { "ON" } else { "OFF" }, tr!("LONG REL: el sonido sigue un rato al soltar la tecla.", "LONG REL: the sound carries on a while after release.")) {
                    set_bool(setter, &p.pn_long_release, !p.pn_long_release.value());
                }
                g_seccion(ui, b, "FILTER");
                g_barra(ui, setter, b, m[0], "CUTOFF", tr!("CUTOFF: pasabajos sobre el piano (todo a la derecha = abierto).", "CUTOFF: low-pass on the piano (fully right = open)."));
                g_barra(ui, setter, b, m[1], "RESO", tr!("RESO: resonancia en la frecuencia de corte.", "RESO: resonance at the cutoff frequency."));
                g_barra(ui, setter, b, m[2], "DRIVE", tr!("DRIVE: saturación suave, calor de válvula o cinta.", "DRIVE: soft saturation, tube or tape warmth."));
            }
            (PanelUser::Piano, _) => {
                g_seccion(ui, a, "MODULATION");
                g_barra(ui, setter, a, m[3], "TREMOLO", tr!("TREMOLO: cuánto sube y baja el volumen.", "TREMOLO: how much the volume goes up and down."));
                g_barra(ui, setter, a, m[4], "RATE", tr!("RATE: velocidad del trémolo y del autopan.", "RATE: tremolo and autopan speed."));
                g_barra(ui, setter, a, m[5], "AUTOPAN", tr!("AUTOPAN: el sonido va de un parlante al otro (el trémolo estéreo del Rhodes).", "AUTOPAN: the sound moves from one speaker to the other (the Rhodes stereo tremolo)."));
                g_seccion(ui, b, "EFFECTS");
                g_barra(ui, setter, b, m[6], "CHORUS", tr!("CHORUS: coro que ensancha y mueve el sonido.", "CHORUS: chorus that widens and moves the sound."));
                g_barra(ui, setter, b, m[7], "EQ LOW", tr!("EQ LOW: graves (±9 dB).", "EQ LOW: bass (±9 dB)."));
                g_barra(ui, setter, b, m[8], "EQ HIGH", tr!("EQ HIGH: agudos (±9 dB).", "EQ HIGH: treble (±9 dB)."));
            }
        }
    }

    /// Página SAVE: nombre, categoría y lista de los sonidos guardados del panel (tocar uno lo carga).
    fn g_guardar_sonido(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, setter: &ParamSetter, area: Rect, k: PanelUser) {
        let ctx = ui.ctx().clone();
        let dir = dir_sonidos(hub, k);
        let cats = categorias_sonido(k);
        let id_lista = egui::Id::new(("nordicoe-sonidos-lista", k.base()));
        let mut lista: Vec<(String, String, std::path::PathBuf)> = match ctx.data(|d| d.get_temp::<Vec<(String, String, std::path::PathBuf)>>(id_lista)) {
            Some(l) => l,
            None => {
                let l = listar_sonidos(&dir, cats);
                ctx.data_mut(|d| d.insert_temp(id_lista, l.clone()));
                l
            }
        };
        let (id_nom, id_cat) = (egui::Id::new(("nordicoe-sonido-nombre", k.base())), egui::Id::new(("nordicoe-sonido-cat", k.base())));
        let mut nombre: String = ctx.data(|d| d.get_temp::<String>(id_nom)).unwrap_or_default();
        let mut cat: usize = ctx.data(|d| d.get_temp::<usize>(id_cat)).unwrap_or(0).min(cats.len() - 1);
        let campo = Rect::from_min_size(area.left_top(), vec2(area.width() - 420.0, 42.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(campo), |ui| {
            estilo_lcd(ui);
            ui.add_sized(campo.size(), egui::TextEdit::singleline(&mut nombre).hint_text(tr!("nombre del sonido…", "sound name…")).font(skin::f_lcd(24.0)).margin(egui::Margin::symmetric(8, 6)));
        });
        if g_boton(ui, Rect::from_min_size(pos2(campo.right() + 14.0, area.top()), vec2(250.0, 42.0)), "cat", &format!("CAT: {}", crate::idioma::categoria(cats[cat])), false) {
            cat = (cat + 1) % cats.len();
        }
        if g_boton(ui, Rect::from_min_size(pos2(campo.right() + 276.0, area.top()), vec2(130.0, 42.0)), "save", "SAVE", false) {
            let n = if nombre.trim().is_empty() { trf!("Sonido {}", "Sound {}", lista.len() + 1) } else { nombre.clone() };
            if let Ok(limpio) = guardar_sonido(p, &dir, &n, cats[cat], k) {
                nombre = limpio;
                lista = listar_sonidos(&dir, cats);
                ctx.data_mut(|d| d.insert_temp(id_lista, lista.clone()));
            }
        }
        ctx.data_mut(|d| {
            d.insert_temp(id_nom, nombre.clone());
            d.insert_temp(id_cat, cat);
        });
        g_ayuda(ui, tr!("Poné un nombre, elegí la categoría con CAT y tocá SAVE. Tocá un sonido de la lista para cargarlo.", "Type a name, pick the category with CAT and press SAVE. Click a sound in the list to load it."));
        let filtro = nombre.trim().to_lowercase();
        let visibles: Vec<&(String, String, std::path::PathBuf)> = lista.iter().filter(|(n, _, _)| filtro.is_empty() || n.to_lowercase().contains(&filtro)).collect();
        let lista_r = Rect::from_min_max(pos2(area.left(), area.top() + 56.0), area.right_bottom());
        ui.scope_builder(egui::UiBuilder::new().max_rect(lista_r), |ui| {
            ui.set_clip_rect(lista_r);
            estilo_lcd(ui);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.spacing_mut().interact_size.y = 34.0;
            if lista.is_empty() {
                ui.label(egui::RichText::new(tr!("Todavía no hay sonidos guardados de este panel.", "No saved sounds for this panel yet.")).font(skin::f_lcd(22.0)));
            } else if visibles.is_empty() {
                ui.label(egui::RichText::new(tr!("sin resultados", "no results")).font(skin::f_lcd(22.0)));
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(lista_r.height()).show_rows(ui, 34.0, visibles.len(), |ui, rango| {
                    for i in rango {
                        let (n, c, ruta) = visibles[i];
                        if ui.selectable_label(false, egui::RichText::new(format!("{n}    [{}]", crate::idioma::categoria(c))).font(skin::f_lcd(23.0))).clicked() {
                            if let Some((_, _, slot)) = leer_sonido(ruta) {
                                aplicar_panel(setter, p, hub, k, &slot);
                                ctx.data_mut(|d| d.insert_temp(id_nom, n.clone()));
                                if let Some(j) = cats.iter().position(|x| x == c) {
                                    ctx.data_mut(|d| d.insert_temp(id_cat, j));
                                }
                            }
                        }
                    }
                });
            }
        });
    }

    /// Lista de bibliotecas ampliada: cada BANCO (archivo de la biblioteca) es un encabezado y sus sonidos cuelgan debajo; el banco
    /// y el sonido actuales se ven resaltados y la lista se acomoda sola cuando se cambia con las flechas del teclado (arriba y abajo = banco, izquierda y derecha = sonido).
    /// MENU > CATEGORÍAS: las bibliotecas de cada módulo ordenadas por banco (GRAND, UPRIGHT…), con cuántos sonidos trae cada uno.
    fn g_categorias(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, area: Rect) {
        use engine::MotorSel::{Organ, Piano, Sample};
        let ctx = ui.ctx().clone();
        let (id_m, id_c) = (egui::Id::new("g-cat-motor"), egui::Id::new("g-cat-clase"));
        let m_i: usize = ctx.data(|d| d.get_temp(id_m)).unwrap_or(1);
        let motores = [(Organ, "ORGAN"), (Piano, "PIANO"), (Sample, "SAMPLE SYNTH")];
        let motor = motores[m_i.min(2)].0;
        let ancho = (area.width() - 16.0) / 3.0;
        for (i, (m, nombre)) in motores.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(area.left() + i as f32 * (ancho + 8.0), area.top()), vec2(ancho, 36.0));
            if g_boton(ui, r, &format!("cat-m{i}"), &format!("{nombre}  ({})", hub.opciones_clase(m, None).len()), i == m_i) {
                ctx.data_mut(|d| {
                    d.insert_temp(id_m, i);
                    d.insert_temp(id_c, 0_usize);
                });
            }
        }
        let clases = hub.clases(motor);
        let sel: usize = ctx.data(|d| d.get_temp(id_c)).unwrap_or(0).min(clases.len());
        let por_fila = 5;
        let ancho = (area.width() - 8.0 * (por_fila - 1) as f32) / por_fila as f32;
        for i in 0..=clases.len() {
            let (nombre, clase) = if i == 0 { (tr!("TODOS", "ALL"), None) } else { (crate::idioma::categoria(clases[i - 1]), Some(clases[i - 1])) };
            let r = Rect::from_min_size(pos2(area.left() + (i % por_fila) as f32 * (ancho + 8.0), area.top() + 46.0 + (i / por_fila) as f32 * 38.0), vec2(ancho, 32.0));
            if g_boton(ui, r, &format!("cat-c{i}"), &format!("{nombre}  ({})", hub.opciones_clase(motor, clase).iter().filter(|(f, _, _)| pasa_filtro_nord(ui.ctx(), f)).count()), i == sel) {
                ctx.data_mut(|d| d.insert_temp(id_c, i));
            }
        }
        let filas = (clases.len() + 1).div_ceil(por_fila);
        let resto = Rect::from_min_max(pos2(area.left(), area.top() + 52.0 + filas as f32 * 38.0), area.max);
        g_lista(ui, p, hub, motor, resto, sel);
    }

    const ID_SOLO_NORD: &str = "galeria-solo-nord";

    fn solo_nord(ctx: &egui::Context) -> bool {
        cfg!(feature = "colabora") && ctx.data(|d| d.get_temp(egui::Id::new(ID_SOLO_NORD))).unwrap_or(false)
    }

    fn pasa_filtro_nord(ctx: &egui::Context, _f: &engine::biblioteca::Ficha) -> bool {
        #[cfg(feature = "colabora")]
        if solo_nord(ctx) {
            return es_nord(_f);
        }
        let _ = ctx;
        true
    }

    const ID_VOLVER_B3: &str = "organo-volver-b3";
    const ID_USAR_LIBRERIA: &str = "organo-usar-libreria";

    /// Las muestras tipo Hammond avisan que el motor propio las hace mejor.
    fn rotulo_clase(motor: engine::MotorSel, clase: String) -> String {
        if motor == engine::MotorSel::Organ && clase == "B3" { tr!("B3 · mejor el motor propio", "B3 · the built-in engine is better").to_string() } else { crate::idioma::categoria(&clase).to_string() }
    }

    fn g_lista(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, motor: engine::MotorSel, area: Rect, sel_clase: usize) {
        let ctx = ui.ctx().clone();
        let clases = hub.clases(motor);
        let opciones = hub.opciones_clase(motor, if sel_clase == 0 { None } else { clases.get(sel_clase - 1).copied() });
        let est = hub.estado(motor);
        let id_busca = egui::Id::new(("nordicoe-busca", motor as u8));
        let mut busca: String = ctx.data(|d| d.get_temp::<String>(id_busca)).unwrap_or_default();
        let campo = Rect::from_min_size(area.left_top(), vec2(area.width() - if cfg!(feature = "colabora") { 510.0 } else { 330.0 }, 42.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(campo), |ui| {
            estilo_lcd(ui);
            ui.add_sized(campo.size(), egui::TextEdit::singleline(&mut busca).hint_text(tr!("buscar…", "search…")).font(skin::f_lcd(24.0)).margin(egui::Margin::symmetric(8, 6)));
        });
        ctx.data_mut(|d| d.insert_temp(id_busca, busca.clone()));
        #[cfg(feature = "colabora")]
        {
            let activo = solo_nord(&ctx);
            let r = Rect::from_min_size(pos2(campo.right() + 10.0, area.top()), vec2(170.0, 42.0));
            if g_boton(ui, r, "solo-nord", if activo { tr!("SOLO NORD: SI", "NORD ONLY: YES") } else { tr!("SOLO NORD: NO", "NORD ONLY: NO") }, activo) {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_SOLO_NORD), !activo));
            }
            if ui.rect_contains_pointer(r) {
                g_ayuda(ui, tr!("SOLO NORD: deja a la vista los bancos de Nord Electro y Stage 4. La gran mayoría de los sonidos del Electro ya vienen en los del Stage 4, por eso no se repiten.", "NORD ONLY: shows only the Nord Electro and Stage 4 banks. Most Electro sounds already come with the Stage 4 ones, so they are not repeated."));
            }
        }
        let opciones: Vec<_> = opciones.iter().filter(|(f, _, _)| pasa_filtro_nord(&ctx, f)).cloned().collect();
        let filtro = busca.trim().to_lowercase();
        // Agrupar por banco (opciones ya viene ordenada por biblioteca).
        struct Fila<'a> {
            ficha: &'a engine::biblioteca::Ficha,
            preset: Option<usize>, // None = encabezado del banco
            texto: String,
        }
        let mut filas: Vec<Fila> = Vec::new();
        let mut n_sonidos = 0usize;
        let mut k = 0;
        while k < opciones.len() {
            let ruta = &opciones[k].0.ruta;
            let mut fin = k;
            while fin < opciones.len() && opciones[fin].0.ruta == *ruta {
                fin += 1;
            }
            let ficha = &opciones[k].0;
            let banco = ficha.archivo.trim_end_matches(".sf2").trim_end_matches(".SF2").to_string();
            let coincide = |t: &str| filtro.is_empty() || t.to_lowercase().contains(&filtro);
            let sonidos: Vec<&(Arc<engine::biblioteca::Ficha>, usize, String)> = opciones[k..fin].iter().filter(|(_, pr, _)| {
                let nom = ficha.sonidos.iter().find(|s| s.preset == *pr).map_or("", |s| s.nombre.as_str());
                coincide(&banco) || coincide(nom)
            }).collect();
            if !sonidos.is_empty() {
                n_sonidos += sonidos.len();
                if fin - k > 1 {
                    filas.push(Fila { ficha, preset: None, texto: banco.clone() });
                    for (_, pr, _) in sonidos {
                        let nom = ficha.sonidos.iter().find(|s| s.preset == *pr).map_or(String::new(), |s| s.nombre.clone());
                        filas.push(Fila { ficha, preset: Some(*pr), texto: nom });
                    }
                } else {
                    filas.push(Fila { ficha, preset: Some(sonidos[0].1), texto: banco });
                }
            }
            k = fin;
        }
        let n_bancos = filas.iter().map(|f| f.ficha.ruta.clone()).collect::<std::collections::BTreeSet<_>>().len();
        ui.painter().text(pos2(area.right() - 4.0, area.top() + 21.0), Align2::RIGHT_CENTER, trf!("{n_bancos} bancos · {n_sonidos} sonidos", "{n_bancos} banks · {n_sonidos} sounds"), skin::f_lcd(21.0), DISPLAY_INK.linear_multiply(0.7));
        g_ayuda(ui, tr!("Flechas ARRIBA y ABAJO del teclado: pasan de BANCO. IZQUIERDA y DERECHA: pasan de sonido. Clic en un sonido o banco para cargarlo. Las pestañas filtran por clase; si está mal clasificada, corregila en MENU > SORT.", "Keyboard UP and DOWN arrows: change BANK. LEFT and RIGHT: change sound. Click a sound or bank to load it. Tabs filter by class; if something is misclassified, fix it in MENU > SORT."));
        let mut lista_r = Rect::from_min_max(pos2(area.left(), area.top() + 54.0), area.right_bottom());
        if solo_nord(&ctx) {
            ui.painter().text(pos2(area.left() + 2.0, lista_r.top() + 9.0), Align2::LEFT_CENTER, tr!("Solo Nord (Electro y Stage 4). La gran mayoría de los del Electro ya vienen en el Stage 4: no se repiten.", "Nord only (Electro and Stage 4). Most Electro sounds already come with the Stage 4: not repeated."), skin::f_lcd(18.0), DISPLAY_INK.linear_multiply(0.8));
            lista_r.min.y += 26.0;
        }
        // Órgano: el mismo interruptor del panel, arriba de la lista.
        if motor == engine::MotorSel::Organ {
            let en_libreria = usa_biblioteca(p, motor);
            let ancho = (lista_r.width() - 38.0 - 10.0) / 2.0;
            for (libreria, texto) in [(false, tr!("MOTOR B3 propio (Hammond) · recomendado", "Built-in B3 ENGINE (Hammond) · recommended")), (true, tr!("LIBRERÍA (la lista de abajo)", "LIBRARY (the list below)"))] {
                let r = Rect::from_min_size(lista_r.left_top() + vec2(if libreria { ancho + 10.0 } else { 0.0 }, 0.0), vec2(ancho, 40.0));
                let marca = if en_libreria == libreria { "● " } else { "○ " };
                if g_boton(ui, r, if libreria { "org-lib" } else { "org-b3" }, &format!("{marca}{texto}"), en_libreria == libreria) {
                    let id = egui::Id::new(if libreria { ID_USAR_LIBRERIA } else { ID_VOLVER_B3 });
                    ui.ctx().data_mut(|d| d.insert_temp(id, true));
                }
            }
            lista_r.min.y += 46.0;
        }
        // Cuando cambia el sonido elegido (flechas, clic), la lista se acomoda para que se vea.
        let actual_idx = filas.iter().position(|f| est.ficha.as_ref().is_some_and(|e| e.ruta == f.ficha.ruta) && f.preset == Some(est.preset));
        let id_visto = egui::Id::new(("nordicoe-lista-vista", motor as u8));
        let visto: Option<(std::path::PathBuf, usize)> = ctx.data(|d| d.get_temp(id_visto));
        let actual_clave = est.ficha.as_ref().map(|f| (f.ruta.clone(), est.preset));
        let mut area_scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(lista_r.height());
        if actual_clave != visto {
            if let (Some(i), Some(c)) = (actual_idx, actual_clave.clone()) {
                area_scroll = area_scroll.vertical_scroll_offset((i as f32 - 2.0).max(0.0) * 38.0);
                ctx.data_mut(|d| d.insert_temp(id_visto, c));
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(lista_r), |ui| {
            ui.set_clip_rect(lista_r);
            estilo_lcd(ui);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.spacing_mut().interact_size.y = 38.0;
            // Barra siempre a la vista y ancha, para ir de punta a punta; la rueda, cuatro renglones por muesca.
            ui.spacing_mut().scroll = egui::style::ScrollStyle { bar_width: 26.0, handle_min_length: 60.0, ..egui::style::ScrollStyle::solid() };
            ui.ctx().options_mut(|o| o.line_scroll_speed = 160.0);
            if opciones.is_empty() {
                ui.label(egui::RichText::new(tr!("No hay bibliotecas de esta clase.\nCopiá SF2 a la carpeta Bibliotecas o cambiá el filtro.", "No libraries of this class.\nCopy SF2 files to the Bibliotecas folder or change the filter.")).font(skin::f_lcd(22.0)));
            } else if filas.is_empty() {
                ui.label(egui::RichText::new(tr!("sin resultados", "no results")).font(skin::f_lcd(22.0)));
            } else {
                area_scroll.show_rows(ui, 38.0, filas.len(), |ui, rango| {
                    for i in rango {
                        let f = &filas[i];
                        let banco_actual = est.ficha.as_ref().is_some_and(|e| e.ruta == f.ficha.ruta);
                        match f.preset {
                            None => {
                                // Encabezado del banco: franja con el nombre, la clase y el peso; clic = primer sonido del banco.
                                let (r, resp) = ui.allocate_exact_size(vec2(lista_r.width() - 38.0, 38.0), Sense::click());
                                let pn = ui.painter();
                                pn.rect_filled(r, 3.0, DISPLAY_INK.linear_multiply(if banco_actual { 0.28 } else { 0.10 }));
                                pn.text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, f.texto.clone(), skin::f_lcd(23.0), if banco_actual { Color32::WHITE } else { DISPLAY_INK });
                                let clase = f.ficha.sonidos.first().map_or(String::new(), |sn| f.ficha.clase_de(sn));
                                let _al_lado = pn.text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, format!("{} · {:.0} MB", rotulo_clase(motor, clase), f.ficha.tam_mb), skin::f_lcd(18.0), DISPLAY_INK.linear_multiply(0.6));
                                #[cfg(feature = "colabora")]
                                marcador_origen(pn, pos2(_al_lado.left() - 10.0, r.center().y), f.ficha);
                                if resp.hovered() {
                                    g_ayuda(ui, &trf!("Banco «{}»: {} sonidos. Clic carga el primero.", "Bank «{}»: {} sounds. Click loads the first one.", f.texto, f.ficha.sonidos.len()));
                                }
                                if resp.clicked() {
                                    if let Some(s0) = f.ficha.sonidos_de(match motor { engine::MotorSel::Organ => engine::biblioteca::Motor::Organ, engine::MotorSel::Piano => engine::biblioteca::Motor::Piano, engine::MotorSel::Sample => engine::biblioteca::Motor::SampleSynth }).next() {
                                        elegir_sonido(ui.ctx(), p, hub, motor, &f.ficha.ruta, s0.preset);
                                    }
                                }
                            }
                            Some(preset) => {
                                let es_actual = banco_actual && est.preset == preset;
                                let hijo = f.ficha.sonidos.len() > 1;
                                let sangria = if hijo { "      " } else { "" };
                                let r = ui.selectable_label(es_actual, egui::RichText::new(format!("{sangria}{}", f.texto)).font(skin::f_lcd(23.0)));
                                if let Some(sn) = f.ficha.sonidos.iter().find(|s| s.preset == preset) {
                                    if !hijo {
                                        let _al_lado = ui.painter().text(pos2(lista_r.right() - 48.0, r.rect.center().y), Align2::RIGHT_CENTER, rotulo_clase(motor, f.ficha.clase_de(sn)), skin::f_lcd(18.0), DISPLAY_INK.linear_multiply(0.55));
                                        #[cfg(feature = "colabora")]
                                        marcador_origen(ui.painter(), pos2(_al_lado.left() - 10.0, r.rect.center().y), f.ficha);
                                    }
                                    if r.hovered() {
                                        g_ayuda(ui, &f.ficha.credito(&sn.nombre));
                                    }
                                }
                                let toma = ui.interact(r.rect, egui::Id::new(("nordicoe-glib-fila", motor as u8, i)), Sense::click_and_drag());
                                toma.clone().on_hover_cursor(egui::CursorIcon::Grab);
                                if toma.drag_started() {
                                    egui::DragAndDrop::set_payload(&ctx, SonidoArrastrado { origen: r.rect.left_center() + vec2(40.0, 0.0), motor, ruta: f.ficha.ruta.clone(), preset, nombre: f.texto.clone() });
                                }
                                if r.clicked() || toma.clicked() {
                                    elegir_sonido(ui.ctx(), p, hub, motor, &f.ficha.ruta, preset);
                                }
                            }
                        }
                    }
                });
            }
        });
    }

    /// Rack FX del órgano en modo LIBRARY: cuatro bloques en serie (AGING → PREAMP → LESLIE → SPRING).
    /// Solo actúa cuando el órgano suena con una biblioteca; el B3 sintetizado no se toca (pero comparte los controles del preamp, el Leslie y el resorte).
    fn g_organ_fx(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, pag: usize, a: &mut Cur, b: &mut Cur) {
        let est = hub.estado(engine::MotorSel::Organ);
        let activa = usa_biblioteca(p, engine::MotorSel::Organ) && est.ficha.is_some();
        let nombre = if activa { est.nombre.clone() } else { tr!("sin biblioteca: apretá LIBRARY y elegí una", "no library: press LIBRARY and choose one").to_string() };
        match pag {
            0 => {
                g_seccion(ui, a, tr!("AGING · VIDA MECÁNICA", "AGING · MECHANICAL LIFE"));
                g_barra(ui, setter, a, &p.rk_age, "AGE / WEAR", tr!("AGE / WEAR: perilla maestra. Sube juntas la deriva de afinación, el zumbido de fondo y un poco de saturación.", "AGE / WEAR: master knob. Raises together tuning drift, background hum and a bit of saturation."));
                g_barra(ui, setter, a, &p.rk_wow, "WOW / DRIFT", tr!("WOW / DRIFT: el motor síncrono no es perfecto: la afinación de todo el órgano flota muy despacio (hasta unos 9 cents).", "WOW / DRIFT: the synchronous motor is not perfect: the tuning of the whole organ drifts very slowly (up to about 9 cents)."));
                g_barra(ui, setter, a, &p.rk_hum, "HUM / LEAKAGE", tr!("HUM / LEAKAGE: zumbido de fondo a 60 Hz y armónicos más un soplido, de −58 a −46 dB. Es sintético: una muestra no trae la fuga entre ruedas.", "HUM / LEAKAGE: 60 Hz background hum and harmonics plus hiss, from −58 to −46 dB. It is synthetic: a sample does not carry the leakage between wheels."));
                g_seccion(ui, b, tr!("BIBLIOTECA", "LIBRARY"));
                g_info(ui, b, tr!("SONANDO", "PLAYING"), &nombre);
                g_info(ui, b, tr!("ALCANCE", "SCOPE"), tr!("solo LIBRARY", "LIBRARY only"));
                g_info(ui, b, tr!("GUARDADO", "SAVED"), tr!("por biblioteca", "per library"));
            }
            1 => {
                g_seccion(ui, a, "PREAMP · AO-28");
                let t = p.rk_pre.value().clamp(0, 2) as usize;
                let tipos = [tr!("AMP (el de siempre)", "AMP (the usual one)"), "TUBE / CREAM", "MOSFET / EDGE"];
                if g_texto(ui, a, "TYPE", tipos[t], tr!("TYPE: AMP = el ampli del órgano. TUBE / CREAM = doble triodo asimétrico (2.º armónico, cálido). MOSFET / EDGE = recorte duro tipo pedal boutique (impares, medios punzantes). Los dos usan ADAA, sin sobremuestreo.", "TYPE: AMP = the organ amp. TUBE / CREAM = asymmetric double triode (2nd harmonic, warm). MOSFET / EDGE = hard clipping like a boutique pedal (odd harmonics, biting mids). Both use ADAA, no oversampling.")) {
                    set_int(setter, &p.rk_pre, ((t + 1) % 3) as i32);
                }
                g_barra(ui, setter, a, &p.fx_drive, "DRIVE", tr!("DRIVE: cuánto se calienta el preamp (el mismo del órgano).", "DRIVE: how hot the preamp runs (same as the organ's)."));
                g_barra(ui, setter, a, &p.fx_tone, "TONE", tr!("TONE: brillo del preamp (el mismo del órgano).", "TONE: preamp brightness (same as the organ's)."));
                g_seccion(ui, b, tr!("EXPRESIÓN · SWELL", "EXPRESSION · SWELL"));
                g_barra(ui, setter, b, &p.rk_expr, "PEDAL", tr!("PEDAL: el volumen del Hammond. Al bajarlo cae la señal y se oscurece, pero los graves se conservan más que los agudos, así no queda delgado. Se puede aprender con MIDI learn (pedal de expresión).", "PEDAL: the Hammond volume. Lowering it, the signal drops and gets darker, but bass is kept more than treble so it does not get thin. It can be learned with MIDI learn (expression pedal)."));
            }
            2 => {
                g_seccion(ui, a, "LESLIE");
                let tipos = [(RotaryChoice::Off, "OFF"), (RotaryChoice::Stop, "STOP"), (RotaryChoice::Slow, tr!("CHORALE (lento)", "CHORALE (slow)")), (RotaryChoice::Fast, tr!("TREMOLO (rápido)", "TREMOLO (fast)"))];
                let i = tipos.iter().position(|(v, _)| *v == p.rotary.value()).unwrap_or(0);
                if g_texto(ui, a, "SPEED", tipos[i].1, tr!("SPEED: OFF / STOP / CHORALE / TREMOLO. Cambia con la inercia mecánica real de la bocina y el tambor. También con la rueda de modulación.", "SPEED: OFF / STOP / CHORALE / TREMOLO. Changes with the real mechanical inertia of horn and drum. Also with the mod wheel.")) {
                    set_enum(setter, &p.rotary, tipos[(i + 1) % tipos.len()].0);
                }
                g_barra(ui, setter, a, &p.leslie_spread, "MIC SPREAD", tr!("MIC SPREAD: ángulo entre los micrófonos de la bocina (más abierto = más estéreo).", "MIC SPREAD: angle between the horn microphones (wider = more stereo)."));
                g_barra(ui, setter, a, &p.leslie_doppler, "DOPPLER", tr!("DOPPLER: cuánto cambia la afinación al girar la bocina.", "DOPPLER: how much the pitch changes as the horn spins."));
                g_seccion(ui, b, tr!("GABINETE", "CABINET"));
                g_barra(ui, setter, b, &p.og_cab, "CAB IR", tr!("CAB IR: coloración del gabinete de madera según el ángulo de la bocina (8 respuestas medidas).", "CAB IR: coloration of the wooden cabinet according to the horn angle (8 measured responses)."));
                g_barra(ui, setter, b, &p.leslie_dry, "DRY LEAK", tr!("DRY LEAK: sonido directo que se cuela sin pasar por los rotores.", "DRY LEAK: direct sound that slips through without passing the rotors."));
                g_barra(ui, setter, b, &p.leslie_horn_eq, "HORN EQ", tr!("HORN EQ: brillo de la bocina.", "HORN EQ: horn brightness."));
            }
            _ => {
                g_seccion(ui, a, "SPRING REVERB");
                let tipos = ["MODEL", tr!("TANQUE 1", "TANK 1"), tr!("TANQUE 2", "TANK 2")];
                let t = (p.og_sptype.value().max(0) as usize).min(2);
                if g_texto(ui, a, "TYPE", tipos[t], tr!("TYPE: MODEL = resorte por modelo; TANQUE 1 / TANQUE 2 = convolución con un tanque real (carpeta Resortes).", "TYPE: MODEL = modelled spring; TANK 1 / TANK 2 = convolution with a real tank (Resortes folder).")) {
                    set_int(setter, &p.og_sptype, ((t + 1) % 3) as i32);
                }
                g_barra(ui, setter, a, &p.og_spring, "MIX", tr!("MIX: cantidad de resorte (va entre el preamp y el Leslie, como en el B3).", "MIX: amount of spring (sits between preamp and Leslie, as on the B3)."));
                g_barra(ui, setter, a, &p.og_spdec, "DECAY", tr!("DECAY: duración y color del resorte (más largo y más oscuro).", "DECAY: spring length and color (longer and darker)."));
                g_seccion(ui, b, tr!("RECORRIDO", "SIGNAL PATH"));
                g_info(ui, b, "1", tr!("AGING (deriva + zumbido)", "AGING (drift + hum)"));
                g_info(ui, b, "2", tr!("PREAMP + pedal de expresión", "PREAMP + expression pedal"));
                g_info(ui, b, "3", "SPRING");
                g_info(ui, b, "4", tr!("LESLIE + gabinete", "LESLIE + cabinet"));
            }
        }
    }

    /// Los valores del rack se guardan por biblioteca: `rack_organo.txt` = «ruta<TAB>age,wow,hum,expr,pre».
    fn leer_lib_fx(hub: &Arc<hub::Hub>, ruta: &str) -> Option<[f32; 5]> {
        let t = std::fs::read_to_string(hub.dir_config().join("rack_organo.txt")).ok()?;
        t.lines().find_map(|l| {
            let (r, v) = l.split_once('\t')?;
            if r != ruta {
                return None;
            }
            let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (n.len() == 5).then(|| [n[0], n[1], n[2], n[3], n[4]])
        })
    }

    fn escribir_lib_fx(hub: &Arc<hub::Hub>, ruta: &str, v: [f32; 5]) {
        let arch = hub.dir_config().join("rack_organo.txt");
        let previo = std::fs::read_to_string(&arch).unwrap_or_default();
        let mut t: String = previo.lines().filter(|l| l.split_once('\t').is_none_or(|(r, _)| r != ruta)).map(|l| format!("{l}\n")).collect();
        t.push_str(&format!("{ruta}\t{:.4},{:.4},{:.4},{:.4},{:.0}\n", v[0], v[1], v[2], v[3], v[4]));
        let _ = std::fs::write(arch, t);
    }

    /// Cada biblioteca de órgano recuerda su propio rack (AGE, WOW, HUM, EXPR y tipo de preamp): al cambiar de biblioteca se
    /// cargan los suyos (o los de fábrica) y los cambios se guardan solos.
    fn lib_fx_por_biblioteca(ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
        let ruta = hub.estado(engine::MotorSel::Organ).ficha.map(|f| f.ruta.to_string_lossy().to_string()).unwrap_or_default();
        let (id_r, id_s, id_e) = (egui::Id::new("lib-fx-ruta"), egui::Id::new("lib-fx-snap"), egui::Id::new("lib-fx-espera"));
        let ahora = [p.rk_age.value(), p.rk_wow.value(), p.rk_hum.value(), p.rk_expr.value(), p.rk_pre.value() as f32];
        let anterior: Option<String> = ctx.data(|d| d.get_temp(id_r));
        if anterior.as_deref() != Some(ruta.as_str()) {
            ctx.data_mut(|d| d.insert_temp(id_r, ruta.clone()));
            if !ruta.is_empty() {
                let v = leer_lib_fx(hub, &ruta).unwrap_or([0.0, 0.0, 0.0, 1.0, 0.0]);
                set_f(setter, &p.rk_age, v[0]);
                set_f(setter, &p.rk_wow, v[1]);
                set_f(setter, &p.rk_hum, v[2]);
                set_f(setter, &p.rk_expr, v[3]);
                set_int(setter, &p.rk_pre, v[4] as i32);
                // El anfitrión tarda unos cuadros en devolver los valores nuevos: hasta entonces no se guarda nada.
                ctx.data_mut(|d| {
                    d.insert_temp(id_s, v);
                    d.insert_temp(id_e, 30_i32);
                });
            }
            return;
        }
        if ruta.is_empty() {
            return;
        }
        let espera: i32 = ctx.data(|d| d.get_temp(id_e)).unwrap_or(0);
        if espera > 0 {
            ctx.data_mut(|d| d.insert_temp(id_e, espera - 1));
            return;
        }
        let snap: Option<[f32; 5]> = ctx.data(|d| d.get_temp(id_s));
        if snap.is_none_or(|s| s.iter().zip(ahora).any(|(a, b)| (a - b).abs() > 1e-3)) {
            escribir_lib_fx(hub, &ruta, ahora);
            ctx.data_mut(|d| d.insert_temp(id_s, ahora));
        }
    }

    /// Presets ampliados: nombre, SAVE y la lista de los guardados (clic = cargar).
    fn g_presets(ui: &mut egui::Ui, p: &NordicoeParams, hub: &Arc<hub::Hub>, setter: &ParamSetter, area: Rect) {
        let ctx = ui.ctx().clone();
        let dir = dir_presets(hub);
        let lista = listar_presets(&dir);
        let id = egui::Id::new(ID_NOMBRE_PRESET);
        let mut nombre: String = ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        let campo = Rect::from_min_size(area.left_top(), vec2(area.width() - 170.0, 42.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(campo), |ui| {
            estilo_lcd(ui);
            ui.add_sized(campo.size(), egui::TextEdit::singleline(&mut nombre).hint_text(tr!("nombre del preset…", "preset name…")).font(skin::f_lcd(24.0)).margin(egui::Margin::symmetric(8, 6)));
        });
        if g_boton(ui, Rect::from_min_size(pos2(campo.right() + 14.0, area.top()), vec2(150.0, 42.0)), "preset-save", "SAVE", false) {
            let n = if nombre.trim().is_empty() { format!("Preset {}", lista.len() + 1) } else { nombre.clone() };
            if guardar_preset(p, &dir, &n).is_ok() {
                nombre = nombre_limpio(&n);
            }
        }
        ctx.data_mut(|d| d.insert_temp(id, nombre.clone()));
        g_ayuda(ui, tr!("SAVE guarda todo el estado del instrumento con ese nombre. Clic en un preset de la lista para cargarlo.", "SAVE stores the whole instrument state with that name. Click a preset in the list to load it."));
        let filtro = nombre.trim().to_lowercase();
        let visibles: Vec<&String> = lista.iter().filter(|n| filtro.is_empty() || n.to_lowercase().contains(&filtro)).collect();
        let lista_r = Rect::from_min_max(pos2(area.left(), area.top() + 54.0), area.right_bottom());
        ui.scope_builder(egui::UiBuilder::new().max_rect(lista_r), |ui| {
            ui.set_clip_rect(lista_r);
            estilo_lcd(ui);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.spacing_mut().interact_size.y = 38.0;
            if lista.is_empty() {
                ui.label(egui::RichText::new(tr!("Todavía no hay presets guardados.", "No saved presets yet.")).font(skin::f_lcd(22.0)));
            } else if visibles.is_empty() {
                ui.label(egui::RichText::new(tr!("sin resultados", "no results")).font(skin::f_lcd(22.0)));
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(lista_r.height()).show_rows(ui, 38.0, visibles.len(), |ui, rango| {
                    for k in rango {
                        let n = visibles[k];
                        if ui.selectable_label(false, egui::RichText::new(n.as_str()).font(skin::f_lcd(23.0))).clicked() {
                            cargar_preset(setter, p, hub, &dir, n);
                            ctx.data_mut(|d| d.insert_temp(id, n.clone()));
                        }
                    }
                });
            }
        });
    }

    fn cat_corta(c: engine::biblioteca::Categoria) -> &'static str {
        use engine::biblioteca::Categoria;
        match c {
            Categoria::Organo => "ORGAN",
            Categoria::Piano => "PIANO",
            Categoria::Cuerdas => "STRINGS",
            Categoria::Orquestal => "ORCH",
            Categoria::Voces => "VOICES",
        }
    }

    /// Página SORT: cada biblioteca con su categoría (motor) y su clase (GRAND, E-PIANO…). Un clic cambia una u otra; si NORDICOe
    /// la clasificó mal se corrige acá y queda guardado en `clasificacion.ini`. También aparecen las que quedaron afuera, para rescatarlas.
    fn g_clasificar(ui: &mut egui::Ui, hub: &Arc<hub::Hub>, area: Rect) {
        let esc = hub.escaneo();
        let usuario = hub.clasificaciones_usuario();
        const CATS: [&str; 5] = ["organo", "piano", "cuerdas", "orquestal", "voces"];
        let cab = |ui: &mut egui::Ui, x: f32, t: &str| {
            ui.painter().text(pos2(x, area.top() + 4.0), Align2::LEFT_TOP, t, skin::f_lcd(17.0), DISPLAY_INK.linear_multiply(0.55));
        };
        cab(ui, area.left() + 6.0, tr!("BIBLIOTECA", "LIBRARY"));
        cab(ui, area.right() - 396.0, tr!("CATEGORÍA", "CATEGORY"));
        cab(ui, area.right() - 196.0, tr!("CLASE", "CLASS"));
        ui.painter().line_segment([pos2(area.left(), area.top() + 30.0), pos2(area.right(), area.top() + 30.0)], Stroke::new(1.0_f32, DISPLAY_INK.linear_multiply(0.3)));
        g_ayuda(ui, tr!("CATEGORÍA: a qué motor va. CLASE: GRAND, UPRIGHT, E-PIANO… Un asterisco (*) = elegido a mano. Los (—) quedaron afuera: asignales categoría.", "CATEGORY: which engine it goes to. CLASS: GRAND, UPRIGHT, E-PIANO… An asterisk (*) = chosen by hand. Those with (—) were left out: give them a category."));
        let lista_r = Rect::from_min_max(pos2(area.left(), area.top() + 36.0), area.right_bottom());
        // (archivo, categoría efectiva, clase efectiva, motor para las clases, ¿aceptada?)
        let mut filas: Vec<(String, String, String, Option<engine::biblioteca::Motor>, bool)> = Vec::new();
        for f in esc.fichas.iter() {
            let (cat, motor) = f.sonidos.first().map_or(("—", None), |s| (cat_corta(s.categoria), Some(s.categoria.motor())));
            let clase = f.sonidos.first().map_or(String::new(), |s| f.clase_de(s));
            filas.push((f.archivo.clone(), cat.to_string(), clase, motor, true));
        }
        for (ruta, _pendiente) in esc.rechazadas.iter() {
            let archivo = ruta.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            filas.push((archivo, "—".to_string(), "—".to_string(), None, false));
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(lista_r), |ui| {
            ui.set_clip_rect(lista_r);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(lista_r.height()).show_rows(ui, 40.0, filas.len(), |ui, rango| {
                for i in rango {
                    let (archivo, cat, clase, motor, aceptada) = &filas[i];
                    let (r, _) = ui.allocate_exact_size(vec2(lista_r.width() - 14.0, 40.0), Sense::hover());
                    let (cat_forz, clase_forz) = usuario.get(&archivo.to_lowercase()).cloned().unwrap_or((None, None));
                    let nombre = archivo.trim_end_matches(".sf2").trim_end_matches(".SF2");
                    ui.painter().with_clip_rect(Rect::from_min_max(r.left_top(), pos2(r.right() - 410.0, r.bottom()))).text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, nombre, skin::f_lcd(21.0), if *aceptada { DISPLAY_INK } else { DISPLAY_INK.linear_multiply(0.5) });
                    // Categoría: AUTO → ORGAN → PIANO → STRINGS → ORCH → VOICES → AUTO.
                    let txt_cat = format!("{}{}", cat, if cat_forz.is_some() { " *" } else { "" });
                    if g_boton(ui, Rect::from_min_size(pos2(r.right() - 400.0, r.top() + 2.0), vec2(190.0, 36.0)), &format!("sort-cat-{i}-{archivo}"), &txt_cat, false) {
                        let actual = cat_forz.as_deref().and_then(|c| CATS.iter().position(|x| *x == c));
                        let sig = match actual {
                            None if cat_forz.is_none() => Some(0),
                            Some(n) if n + 1 < CATS.len() => Some(n + 1),
                            _ => None,
                        };
                        hub.clasificar(archivo, sig.map(|n| CATS[n]), None);
                    }
                    // Clase: AUTO → las del motor → AUTO.
                    let txt_clase = format!("{}{}", crate::idioma::categoria(clase), if clase_forz.is_some() { " *" } else { "" });
                    if g_boton(ui, Rect::from_min_size(pos2(r.right() - 200.0, r.top() + 2.0), vec2(190.0, 36.0)), &format!("sort-clase-{i}-{archivo}"), &txt_clase, false) {
                        if let Some(m) = motor {
                            let clases = engine::biblioteca::clases_de_motor(*m);
                            let sig = match clase_forz.as_deref().and_then(|c| clases.iter().position(|x| *x == c)) {
                                None if clase_forz.is_none() => Some(0),
                                Some(n) if n + 1 < clases.len() => Some(n + 1),
                                _ => None,
                            };
                            hub.clasificar(archivo, cat_forz.as_deref(), sig.map(|n| clases[n]));
                        }
                    }
                }
            });
        });
    }

    /// Contenido de cada página del menú de ajustes.
    #[allow(clippy::too_many_arguments)]
    fn g_pagina_menu(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, pag: usize, area: Rect, a: &mut Cur, b: &mut Cur) {
        match pag {
            7 => g_menu_split(ui, setter, p, a),
            0 => {
                g_seccion(ui, a, tr!("FUENTE DEL ÓRGANO", "ORGAN SOURCE"));
                let lib = p.organ_sf2.value();
                if g_texto(ui, a, tr!("SUENA", "PLAYS"), if lib { tr!("LIBRERÍA", "LIBRARY") } else { tr!("MOTOR B3", "B3 ENGINE") }, tr!("MOTOR B3: el órgano propio; todo lo de esta página es de él. LIBRERÍA: órganos grabados. Clic para cambiar.", "B3 ENGINE: the built-in organ; everything on this page belongs to it. LIBRARY: recorded organs. Click to switch.")) {
                    set_bool(setter, &p.organ_sf2, !lib);
                }
                g_seccion(ui, a, "TONEWHEEL");
                g_barra(ui, setter, a, &p.leakage, "LEAKAGE", tr!("LEAKAGE: fuga entre ruedas vecinas (el «fantasma» del órgano real).", "LEAKAGE: leakage between neighbouring wheels (the «ghost» of the real organ)."));
                g_barra(ui, setter, a, &p.og_xtalk, "CROSSTALK", tr!("CROSSTALK: cada tecla deja pasar un poco de las nueve ruedas aunque las barras estén en cero (VB3: «un elemento muy importante del sonido»).", "CROSSTALK: each key lets through a bit of all nine wheels even with the drawbars at zero (VB3: «a very important element of the sound»)."));
                g_barra(ui, setter, a, &p.og_shape, "GEN SHAPE", tr!("GEN SHAPE: los discos reales no son senoides perfectas: agrega 2.º y 3.er armónico, más en las ruedas graves.", "GEN SHAPE: real discs are not perfect sine waves: adds 2nd and 3rd harmonics, more on the low wheels."));
                g_barra(ui, setter, a, &p.og_cond, "GEN COND", tr!("GEN COND: estado del generador (nuevo, gastado, sucio): wow & flutter del motor síncrono. La afinación de las 91 ruedas ya es la real de los engranajes del Hammond.", "GEN COND: generator condition (new, worn, dirty): wow & flutter of the synchronous motor. The tuning of the 91 wheels is already that of the real Hammond gears."));
                g_seccion(ui, b, "SPRING REVERB");
                let tipos = ["MODEL", tr!("TANQUE 1", "TANK 1"), tr!("TANQUE 2", "TANK 2")];
                let nombres_wav = ["", "Spring_CC0.wav", "Accutronics_Type4.wav"];
                let t = (p.og_sptype.value().max(0) as usize).min(2);
                let hay = t == 0 || hub.dir_config().join("Resortes").join(nombres_wav[t]).is_file() || hub.dir_fijas().join("Resortes").join(nombres_wav[t]).is_file();
                let valor = if hay { tipos[t].to_string() } else { trf!("{} (sintético)", "{} (synthetic)", tipos[t]) };
                if g_texto(ui, b, "TYPE", &valor, tr!("TYPE: MODEL = resorte por modelo de dispersión; TANQUE 1 / TANQUE 2 = convolución con la captura de un tanque real (carpeta Resortes: Spring_CC0.wav, Accutronics_Type4.wav); sin el archivo suena un IR sintético de prueba.", "TYPE: MODEL = dispersive spring model; TANK 1 / TANK 2 = convolution with a capture of a real tank (Resortes folder: Spring_CC0.wav, Accutronics_Type4.wav); without the file a synthetic test IR plays.")) {
                    set_int(setter, &p.og_sptype, ((t + 1) % 3) as i32);
                }
                g_barra(ui, setter, b, &p.og_spring, "MIX", tr!("MIX: reverb de resorte del órgano (va entre el preamp y el Leslie, como en el B3).", "MIX: organ spring reverb (sits between preamp and Leslie, as on the B3)."));
                g_barra(ui, setter, b, &p.og_spdec, "DECAY", tr!("DECAY: duración y color del resorte (más largo y más oscuro).", "DECAY: spring length and color (longer and darker)."));
            }
            1 => {
                g_seccion(ui, a, "PERCUSSION");
                g_barra(ui, setter, a, &p.og_pnorm, "NORM LEVEL", tr!("NORM LEVEL: volumen de la percusión cuando el interruptor está en NORMAL (el de fábrica es 62).", "NORM LEVEL: percussion volume with the switch on NORMAL (factory is 62)."));
                g_barra(ui, setter, a, &p.og_psoft, "SOFT LEVEL", tr!("SOFT LEVEL: volumen de la percusión cuando está en SOFT (el de fábrica es 28).", "SOFT LEVEL: percussion volume on SOFT (factory is 28)."));
                g_barra(ui, setter, a, &p.og_pfast, "FAST DECAY", tr!("FAST DECAY: cuánto dura la percusión con el interruptor en FAST (de 0,05 a 0,8 s; de fábrica 0,3 s).", "FAST DECAY: how long percussion lasts with the switch on FAST (0.05 to 0.8 s; factory 0.3 s)."));
                g_barra(ui, setter, a, &p.og_pslow, "SLOW DECAY", tr!("SLOW DECAY: cuánto dura la percusión con el interruptor en SLOW (de 0,3 a 3 s; de fábrica 1 s).", "SLOW DECAY: how long percussion lasts with the switch on SLOW (0.3 to 3 s; factory 1 s)."));
                g_barra(ui, setter, a, &p.og_percloss, "PERC LOSS", tr!("PERC LOSS: cuánto bajan las barras cuando la percusión está en NORMAL (el VB3-II la llama «loudness loss»; 100 = 6 dB). En SOFT no pierden nada.", "PERC LOSS: how much the drawbars drop when percussion is on NORMAL (VB3-II calls it «loudness loss»; 100 = 6 dB). On SOFT they lose nothing."));
                if g_texto(ui, a, "1' DROPOUT", if p.og_pdrop.value() { "ON" } else { "OFF" }, tr!("1' DROPOUT: con ON la percusión silencia la barra de 1' (como el B-3); con OFF la barra de 1' sigue sonando.", "1' DROPOUT: ON, percussion mutes the 1' drawbar (like the B-3); OFF, the 1' drawbar keeps sounding.")) {
                    set_bool(setter, &p.og_pdrop, !p.og_pdrop.value());
                }
                g_seccion(ui, b, "KEY CLICK");
                g_barra(ui, setter, b, &p.click, "CLICK LEVEL", tr!("CLICK LEVEL: el golpecito al cerrar los contactos (cuanto más, más seco).", "CLICK LEVEL: the little knock as the contacts close (the more, the sharper)."));
                g_barra(ui, setter, b, &p.og_cklen, "CLICK LENGTH", tr!("CLICK LENGTH: cuánto dura el click (de 0,5 a 6 ms).", "CLICK LENGTH: how long the click lasts (0.5 to 6 ms)."));
                g_barra(ui, setter, b, &p.og_ckcol, "CLICK COLOR", tr!("CLICK COLOR: del click oscuro y de madera al brillante y metálico.", "CLICK COLOR: from dark, woody click to bright and metallic."));
                g_barra(ui, setter, b, &p.og_relclk, "REL CLICK", tr!("REL CLICK: cuanto más alto, más seco el corte al soltar la tecla (click de suelta).", "REL CLICK: the higher, the sharper the cut when releasing the key (release click)."));
                g_barra(ui, setter, b, &p.og_bounce, "BOUNCE", tr!("BOUNCE: los contactos rebotan un instante al cerrarse (micro-cortes en los primeros milisegundos).", "BOUNCE: contacts bounce for an instant as they close (micro-cuts in the first milliseconds)."));
            }
            2 => {
                g_seccion(ui, a, "ROTARY");
                g_barra(ui, setter, a, &p.leslie_dry, "DRY LEAK", tr!("DRY LEAK: cuánto sonido directo se escapa del cajón del Leslie.", "DRY LEAK: how much direct sound escapes the Leslie cabinet."));
                g_barra(ui, setter, a, &p.leslie_horn_eq, "HORN EQ", tr!("HORN EQ: color de la bocina del Leslie.", "HORN EQ: color of the Leslie horn."));
                g_barra(ui, setter, a, &p.leslie_spread, "SPREAD", tr!("SPREAD: separación de los micrófonos del Leslie.", "SPREAD: separation of the Leslie microphones."));
                g_barra(ui, setter, a, &p.leslie_doppler, "DOPPLER", tr!("DOPPLER: cuánto cambia la altura con el giro de la bocina.", "DOPPLER: how much the pitch changes with the horn rotation."));
                g_barra(ui, setter, a, &p.og_cab, "CAB IR", tr!("CAB IR: filtra la bocina con 8 respuestas medidas de un parlante rotatorio (N, NE, E…), mezcladas según hacia dónde mira la bocina. 0 = apagado. IR de Conner (IR-Library, MIT).", "CAB IR: filters the horn with 8 measured responses of a rotary speaker (N, NE, E…), blended by where the horn points. 0 = off. IR by Conner (IR-Library, MIT)."));
                g_seccion(ui, b, "EQUALIZER");
                g_barra(ui, setter, b, &p.eq_bass, "BASS", tr!("BASS: graves del equalizador de efectos.", "BASS: low end of the effects equalizer."));
                g_barra(ui, setter, b, &p.eq_treble, "TREBLE", tr!("TREBLE: agudos del equalizador de efectos.", "TREBLE: high end of the effects equalizer."));
                g_seccion(ui, b, "SPKR · DELAY · REVERB");
                g_barra(ui, setter, b, &p.drv_tone, "AMP TONE", tr!("AMP TONE: inclina el timbre del ampli de SPKR / COMP (izquierda cálido, derecha brillante).", "AMP TONE: tilts the SPKR / COMP amp tone (left warm, right bright)."));
                g_barra(ui, setter, b, &p.drv_level, "AMP LEVEL", tr!("AMP LEVEL: volumen de salida del ampli de SPKR / COMP (centro = sin cambio, ±12 dB).", "AMP LEVEL: SPKR / COMP amp output volume (center = unchanged, ±12 dB)."));
                g_barra(ui, setter, b, &p.delay_time, "DELAY TIME", tr!("DELAY TIME: tiempo del eco, ajuste fino (TEMPO TAP en el panel lo fija a golpes).", "DELAY TIME: echo time, fine adjust (TEMPO TAP on the panel sets it by tapping)."));
                g_barra(ui, setter, b, &p.rev_size, "REVERB SIZE", tr!("REVERB SIZE: ajuste fino del tamaño; se suma al tipo elegido (HALL es más grande que STAGE y ROOM).", "REVERB SIZE: fine adjust of the size; added to the chosen type (HALL is bigger than STAGE and ROOM)."));
            }
            3 => {
                let apr = p.apr.clone();
                g_seccion(ui, a, "MIDI LEARN");
                let y = a.y;
                if g_boton(ui, Rect::from_min_size(pos2(a.x, y), vec2(210.0, 40.0)), "learn", if apr.encendido() { "LEARN: ON" } else { "LEARN: OFF" }, apr.encendido()) {
                    apr.alternar();
                }
                if g_boton(ui, Rect::from_min_size(pos2(a.x + 224.0, y), vec2(210.0, 40.0)), "borrar", tr!("BORRAR TODO", "CLEAR ALL"), false) {
                    apr.borrar_todo();
                }
                a.y += 52.0;
                g_ayuda(ui, tr!("LEARN ON: tocá una perilla o barra y mové el mando de tu controlador: queda enlazado. Los enlaces se guardan solos.", "LEARN ON: click a knob or drawbar and move the control on your controller: they get linked. Links are saved automatically."));
                let msg = apr.mensaje.lock().map(|m| m.clone()).unwrap_or_default();
                if !msg.is_empty() {
                    ui.painter().text(pos2(a.x, a.y), Align2::LEFT_TOP, msg, skin::f_lcd(21.0), Color32::from_rgb(255, 214, 40));
                }
                g_seccion(ui, b, tr!("ENLACES", "LINKS"));
                for (i, l) in apr.lista().into_iter().take(8).enumerate() {
                    ui.painter().with_clip_rect(Rect::from_min_size(pos2(b.x, b.y + i as f32 * 30.0), vec2(b.w, 30.0))).text(pos2(b.x + 6.0, b.y + i as f32 * 30.0 + 4.0), Align2::LEFT_TOP, l, skin::f_lcd(20.0), DISPLAY_INK);
                }
            }
            4 => {
                let esc = hub.escaneo();
                g_seccion(ui, a, tr!("BIBLIOTECAS", "LIBRARIES"));
                g_info(ui, a, tr!("ENCONTRADAS", "FOUND"), &format!("{}", esc.fichas.len()));
                g_info(ui, a, tr!("SIN CLASIFICAR", "UNCLASSIFIED"), &format!("{}", esc.pendientes));
                g_info(ui, a, tr!("FUERA DE ALCANCE", "OUT OF SCOPE"), &format!("{}", esc.afuera));
                let y = a.y + 6.0;
                if g_boton(ui, Rect::from_min_size(pos2(a.x, y), vec2(300.0, 42.0)), "escanear", if hub.escaneando() { "ESCANEANDO…" } else { tr!("ESCANEAR CARPETAS", "SCAN FOLDERS") }, hub.escaneando()) {
                    hub.escanear();
                }
                g_seccion(ui, b, tr!("CARPETA DE CONFIGURACIÓN", "SETTINGS FOLDER"));
                ui.painter().text(pos2(b.x + 6.0, b.y + 2.0), Align2::LEFT_TOP, format!("{}", hub.dir_config().display()), skin::f_lcd(19.0), DISPLAY_INK);
                ui.painter().text(pos2(b.x + 6.0, b.y + 40.0), Align2::LEFT_TOP, "Bibliotecas\\  carpetas.txt\n nordicoe_bibliotecas.ini\n Sonidos\\  SonidosPiano\\  Presets\\", skin::f_lcd(19.0), DISPLAY_INK.linear_multiply(0.65));
            }
            _ => {
                g_seccion(ui, a, tr!("TIPOGRAFÍA DEL LCD", "LCD TYPEFACE"));
                g_ayuda(ui, tr!("Tocá una tipografía para probarla: cambia todo este LCD (editor y menú). Queda guardada.", "Click a typeface to try it: it changes this whole LCD (editor and menu). It is remembered."));
                let n = skin::FUENTES_LCD.len();
                for (i, (familia, nombre, k)) in skin::FUENTES_LCD.iter().enumerate() {
                    let col = if i < n / 2 { &mut *a } else { &mut *b };
                    if i == n / 2 {
                        g_seccion(ui, col, "");
                    }
                    let zona = col.fila();
                    let resp = ui.interact(zona, egui::Id::new(("g-fuente", i)), Sense::click());
                    let elegida = i == skin::fuente_lcd();
                    let pn = ui.painter();
                    if elegida {
                        pn.rect_filled(zona, 3.0, DISPLAY_INK.linear_multiply(0.85));
                    } else if resp.hovered() {
                        pn.rect_filled(zona, 3.0, DISPLAY_INK.linear_multiply(0.14));
                    }
                    let tinta = if elegida { DISPLAY_BG } else { DISPLAY_INK };
                    let fuente = FontId::new(23.0 * k, egui::FontFamily::Name((*familia).into()));
                    pn.text(pos2(zona.left() + 8.0, zona.center().y), Align2::LEFT_CENTER, format!("{}  Aa 0123 %±", nombre), fuente, tinta);
                    if resp.clicked() {
                        skin::fijar_fuente_lcd(i);
                    }
                }
            }
        }
        let _ = area;
    }

    // ───────────────────────── widgets estilo Nord ─────────────────────────

    const CREMA_CAB: Color32 = Color32::from_rgb(238, 235, 222);

    #[derive(Clone, Copy, PartialEq)]
    enum Pill {
        Negro,
        Gris,
        Crema, Blanco,
        Rojo,
    }

    // ───────────────────────── ayudas al pasar el mouse ─────────────────────────

    /// Deja un texto de ayuda pendiente: lo toma el próximo botón, fila o perilla que se dibuje.
    fn tip(ui: &egui::Ui, texto: &str) {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("tip-pendiente"), texto.to_string()));
    }

    fn tomar_tip(ui: &egui::Ui) -> Option<String> {
        ui.ctx().data_mut(|d| {
            let id = egui::Id::new("tip-pendiente");
            let t = d.get_temp::<String>(id);
            d.remove_temp::<String>(id);
            t
        })
    }

    /// Qué hace cada parámetro (por su nombre en el plugin).
    fn info_param(nombre: &str) -> &'static str {
        match crate::idioma::nombre_es(nombre) {
            "Master" => tr!("MASTER LEVEL: volumen general de todo el instrumento.", "MASTER LEVEL: overall volume of the whole instrument."),
            "Órgano: nivel" => tr!("LEVEL del órgano: volumen del órgano en la mezcla.", "Organ LEVEL: organ volume in the mix."),
            "Piano: nivel" => tr!("LEVEL del piano: volumen del piano en la mezcla.", "Piano LEVEL: piano volume in the mix."),
            "Cuerdas: nivel" => tr!("LEVEL del sample synth: volumen de las cuerdas/muestras en la mezcla.", "Sample synth LEVEL: strings/samples volume in the mix."),
            "Saturación" => tr!("DRIVE: cuánto se calienta el ampli del órgano (más = más saturación).", "DRIVE: how hot the organ amp runs (more = more saturation)."),
            "Tono" => tr!("TONE: brillo del ampli del órgano.", "TONE: organ amp brightness."),
            "Click" => tr!("KEY CLICK: nivel del golpe de contacto al tocar una tecla del órgano.", "KEY CLICK: level of the contact knock when pressing an organ key."),
            "Fuga" => tr!("LEAKAGE: fuga de las otras ruedas fónicas, el zumbido de fondo del órgano real.", "LEAKAGE: leakage from the other tonewheels, the background hum of the real organ."),
            "Graves" => tr!("BASS: realza o recorta los graves de toda la mezcla.", "BASS: boosts or cuts the low end of the whole mix."),
            "Agudos" => tr!("TREBLE: realza o recorta los agudos de toda la mezcla.", "TREBLE: boosts or cuts the high end of the whole mix."),
            "Delay: tiempo" => tr!("TIME: separación entre una repetición y la siguiente.", "TIME: gap between one repeat and the next."),
            "Delay: repeticiones" => tr!("FEEDBACK: cuántas veces se repite el eco.", "FEEDBACK: how many times the echo repeats."),
            "Delay: mezcla" => tr!("DRY / WET del delay: cuánto eco se mezcla con el sonido seco.", "Delay DRY / WET: how much echo is mixed with the dry sound."),
            "Reverb: tamaño" => tr!("SIZE: tamaño de la sala del reverb (más grande = cola más larga).", "SIZE: reverb room size (bigger = longer tail)."),
            "Reverb: mezcla" => tr!("DRY / WET del reverb: cuánta reverberación se mezcla con el sonido seco.", "Reverb DRY / WET: how much reverb is mixed with the dry sound."),
            "Auto gain" => tr!("AUTO GAIN: iguala el volumen entre sonidos. Apagado a la izquierda; al subirla lleva con calma lo que tocás hacia ese nivel.", "AUTO GAIN: evens out volume between sounds. Off at the left; raising it gently brings what you play towards that level."),
            "Velocity" => tr!("VELOCITY: sensibilidad de las teclas (5 = normal; 0 = todas con la misma fuerza; 10 = más contraste).", "VELOCITY: key sensitivity (5 = normal; 0 = all the same strength; 10 = more contrast)."),
            "Efecto 1: velocidad" => tr!("SPEED de EFFECT 1.", "EFFECT 1 SPEED."),
            "Efecto 2: velocidad" => tr!("SPEED de EFFECT 2.", "EFFECT 2 SPEED."),
            "Drive: ganancia" => tr!("DRIVE: cuánto se empuja la señal contra la saturación (escala logarítmica, con compensación de volumen).", "DRIVE: how hard the signal is pushed into saturation (logarithmic, with volume compensation)."),
            "Drive: tono" => tr!("TONE: inclina el espectro alrededor de 1 kHz. Izquierda = cálido, derecha = brillante.", "TONE: tilts the spectrum around 1 kHz. Left = warm, right = bright."),
            "Drive: nivel" => tr!("LEVEL: volumen de salida del drive (centro = sin cambio, ±12 dB).", "LEVEL: drive output volume (center = unchanged, ±12 dB)."),
            "Ataque" => tr!("ATTACK de las cuerdas: qué tan rápido entra el sonido.", "Strings ATTACK: how fast the sound comes in."),
            "Suelta" => tr!("RELEASE: cuánto tarda en apagarse al soltar la tecla.", "RELEASE: how long it takes to fade after releasing the key."),
            "Brillo" => tr!("BRIGHT: brillo del timbre de las cuerdas.", "BRIGHT: brightness of the strings tone."),
            "Ensemble" => tr!("ENSEMBLE: grosor del efecto coro de las cuerdas.", "ENSEMBLE: thickness of the strings chorus."),
            "Sample: attack" => tr!("ATTACK de la biblioteca: 0 respeta el ataque original de la muestra; más hace que entre más lento.", "Library ATTACK: 0 keeps the sample's own attack; more makes it come in slower."),
            "Sample: decay/release" => tr!("DECAY / RELEASE: a la izquierda el sonido decae aunque mantengas la tecla; al centro sostiene; a la derecha alarga la caída al soltar.", "DECAY / RELEASE: left, the sound decays even while you hold the key; center sustains; right, longer fade on release."),
            "Piano: brillo" => tr!("BRIGHT: brillo del timbre del piano.", "BRIGHT: brightness of the piano tone."),
            "Piano: duración" => tr!("DECAY: cuánto tarda en apagarse la nota con la tecla apretada.", "DECAY: how long the note takes to fade with the key held."),
            "Piano: resonancia de cuerdas" => tr!("STR RES: resonancia por simpatía de las otras cuerdas del piano.", "STR RES: sympathetic resonance of the other piano strings."),
            "Piano: toque" => tr!("TOUCH (KBD TOUCH): curva de respuesta a la fuerza; más alto = llega a las notas fuertes con menos fuerza.", "TOUCH (KBD TOUCH): strength response curve; higher = reaches loud notes with less force."),
            "Trémolo" => tr!("TREM: profundidad del trémolo del piano eléctrico.", "TREM: electric piano tremolo depth."),
            "Trémolo: velocidad" => tr!("RATE: velocidad del trémolo del piano eléctrico.", "RATE: electric piano tremolo speed."),
            _ => "",
        }
    }

    /// Ayuda de las filas con LED, por su rótulo.
    fn info_fila(texto: &str) -> &'static str {
        match texto {
            "SUSTPED" => tr!("SUSTPED: el pedal de sustain (CC 64) actúa sobre este canal.", "SUSTPED: the sustain pedal (CC 64) acts on this channel."),
            "OFF" => tr!("ROTARY apagado: el órgano suena sin Leslie.", "ROTARY off: the organ plays without Leslie."),
            "STOP" => tr!("Leslie parado (los rotores quietos).", "Leslie stopped (rotors still)."),
            "SLOW" => tr!("Leslie lento (efecto coro).", "Leslie slow (chorale effect)."),
            "FAST" => tr!("Leslie rápido (efecto trémolo). También se cambia con la rueda de modulación.", "Leslie fast (tremolo effect). Also changes with the mod wheel."),
            "B3" => tr!("Órgano tonewheel propio (rueda fónica sintetizada).", "Built-in tonewheel organ (synthesized)."),
            "LIBRARY" => tr!("Usa una biblioteca SF2 en lugar de la síntesis propia. La lista aparece en el LCD.", "Uses an SF2 library instead of the built-in synthesis. The list shows on the LCD."),
            "ENSEMBLE" => tr!("Cuerdas tipo ensemble (sintetizadas).", "Ensemble strings (synthesized)."),
            "SYNTH" => tr!("Cuerdas de sintetizador (sintetizadas).", "Synth strings (synthesized)."),
            "CHOIR" => tr!("Coro (sintetizado).", "Choir (synthesized)."),
            "ORCHESTRA" => tr!("Orquesta (sintetizada).", "Orchestra (synthesized)."),
            "E PIANO" => tr!("Piano eléctrico (Rhodes o Wurlitzer).", "Electric piano (Rhodes or Wurlitzer)."),
            "CLAV" => tr!("Clavinet.", "Clavinet."),
            "UPRIGHT" => tr!("Piano vertical.", "Upright piano."),
            "GRAND" => tr!("Piano de cola.", "Grand piano."),
            "RHODES" => tr!("Modelo Rhodes del piano eléctrico.", "Rhodes model of the electric piano."),
            "WURLY" => tr!("Modelo Wurlitzer del piano eléctrico.", "Wurlitzer model of the electric piano."),
            "LONG REL" => tr!("LONG RELEASE: alarga la caída al soltar la tecla para tocar más ligado.", "LONG RELEASE: longer fade on release, to play more legato."),
            _ => "",
        }
    }

    fn info_barra(rotulo: &str) -> &'static str {
        match rotulo {
            "16'" => tr!("Barra 16': una octava por debajo de la nota (graves, cuerpo).", "Drawbar 16': one octave below the note (bass, body)."),
            "5⅓'" => tr!("Barra 5⅓': una quinta por encima de la nota 16' (graves con carácter).", "Drawbar 5⅓': a fifth above the 16' note (bass with character)."),
            "8'" => tr!("Barra 8': la nota tal cual (fundamental).", "Drawbar 8': the note itself (fundamental)."),
            "4'" => tr!("Barra 4': una octava arriba (brillo).", "Drawbar 4': one octave up (brightness)."),
            "2⅔'" => tr!("Barra 2⅔': octava y quinta arriba (cuerpo nasal).", "Drawbar 2⅔': octave and fifth up (nasal body)."),
            "2'" => tr!("Barra 2': dos octavas arriba (brillo).", "Drawbar 2': two octaves up (brightness)."),
            "1⅗'" => tr!("Barra 1⅗': dos octavas y tercera arriba (color).", "Drawbar 1⅗': two octaves and a third up (color)."),
            "1⅓'" => tr!("Barra 1⅓': dos octavas y quinta arriba (color).", "Drawbar 1⅓': two octaves and a fifth up (color)."),
            "1'" => tr!("Barra 1': tres octavas arriba (aire, brillo extremo).", "Drawbar 1': three octaves up (air, extreme brightness)."),
            _ => "",
        }
    }

    /// Escala con la que se está dibujando (para elegir la resolución de cada sprite).
    fn esc_actual(ui: &egui::Ui) -> f32 {
        ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new("esc-actual"))).unwrap_or(1.0)
    }

    /// Botón de pastilla del Nord: marco negro con la pastilla adentro (horizontal o vertical, según el rectángulo).
    fn pill(ui: &mut egui::Ui, rect: Rect, estilo: Pill) -> egui::Response {
        let id = egui::Id::new(("pill", (rect.min.x * 10.0) as i32, (rect.min.y * 10.0) as i32));
        let resp = ui.interact(rect, id, Sense::click());
        let p = ui.painter();
        let menor = rect.height().min(rect.width());
        let abajo = resp.is_pointer_button_down_on();
        let sk = skin::obtener(ui.ctx());
        let r = if abajo { rect.translate(vec2(0.0, 1.0)) } else { rect };
        let idx = match estilo {
            Pill::Negro => 0,
            Pill::Gris => 1,
            Pill::Rojo => 2,
            Pill::Crema => 3,
            Pill::Blanco => 4,
        };
        let sp = sk.pill_para(idx, rect.width().max(rect.height()) * esc_actual(ui));
        // Botón del render con su marco negro; al apretarlo se hunde. Los verticales tienen su propio sprite.
        let sp = if rect.height() > rect.width() * 1.3 && idx == 0 { &sk.pill_vert } else { sp };
        let tinte = if abajo { Color32::from_gray(190) } else if resp.hovered() { Color32::WHITE } else { Color32::from_gray(240) };
        skin::imagen(p, sp, r.expand(menor * 0.07), tinte);
        match tomar_tip(ui) {
            Some(t) => resp.ayuda(t),
            None => resp,
        }
    }

    /// LED redondo del instrumento.
    fn led(ui: &egui::Ui, c: egui::Pos2, on: bool, amarillo: bool) {
        let sk = skin::obtener(ui.ctx());
        let s = sk.led_para(if on { if amarillo { 1 } else { 0 } } else { 4 }, 19.0 * esc_actual(ui));
        skin::imagen(ui.painter(), s, Rect::from_center_size(c, vec2(19.0, 19.0)), Color32::WHITE);
    }

    /// LED de un color del atlas (0 rojo, 1 amarillo, 2 verde, 3 azul, 4 apagado).
    fn led_color(ui: &egui::Ui, c: egui::Pos2, color: u8) {
        let sk = skin::obtener(ui.ctx());
        skin::imagen(ui.painter(), sk.led_para(color, 19.0 * esc_actual(ui)), Rect::from_center_size(c, vec2(19.0, 19.0)), Color32::WHITE);
    }

    /// Perilla SELECT sin fin: girarla (arrastrar o rueda) pasa de sonido, el clic pasa de banco (derecho: el anterior).
    /// Devuelve los pasos de sonido y de banco; la tapa queda girada lo que se la movió.
    fn perilla_select(ui: &mut egui::Ui, motor: engine::MotorSel, c: egui::Pos2, diam: f32, ayuda: &str) -> (i32, i32) {
        let sk = skin::obtener(ui.ctx());
        let id = egui::Id::new(("perilla-select", motor as u8));
        let r = ui.interact(Rect::from_center_size(c, vec2(diam + 6.0, diam + 6.0)), id, Sense::click_and_drag());
        let (sonido, banco) = gesto_select(ui, &r);
        r.ayuda(ayuda);
        let pasos = ui.ctx().data(|d| d.get_temp::<i32>(id)).unwrap_or(0) + sonido + banco;
        ui.ctx().data_mut(|d| d.insert_temp(id, pasos));
        let spr = &sk.knob;
        skin::imagen_girada(ui.painter(), spr, c, vec2(diam, diam * spr.size().y / spr.size().x), (pasos as f32 * 24.0).to_radians(), Color32::WHITE);
        (sonido, banco)
    }

    /// LED con su rótulo a la derecha; toda la fila responde al clic.
    fn fila_led(ui: &mut egui::Ui, x: f32, y: f32, w: f32, on: bool, amarillo: bool, texto: &str) -> egui::Response {
        let r = Rect::from_min_size(pos2(x, y - 7.0), vec2(w, 14.0));
        let resp = ui.interact(r, egui::Id::new(("fila", (x * 10.0) as i32, (y * 10.0) as i32)), Sense::click());
        if on && matches!(texto, "FAST" | "LONG REL" | "BRIGHT" | "PING PONG" | "DEEP" | "WURLY") {
            led_color(ui, pos2(x + 5.0, y), 3);
        } else {
            led(ui, pos2(x + 5.0, y), on, amarillo);
        }
        ui.painter().text(pos2(x + 13.0, y), Align2::LEFT_CENTER, texto, skin::f_cond(10.5), if on { SERIGRAFIA } else { Color32::from_rgb(196, 196, 190) });
        let explicita = tomar_tip(ui);
        match explicita {
            Some(t) => resp.ayuda(t),
            None if !info_fila(texto).is_empty() => resp.ayuda(info_fila(texto)),
            None => resp,
        }
    }

    fn rotulo(ui: &egui::Ui, pos: egui::Pos2, al: Align2, texto: &str, tam: f32, col: Color32) {
        ui.painter().text(pos, al, texto, skin::f_cond(tam), col);
    }

    /// Perilla del Nord: cuerpo del atlas girando, escala 0–10 impresa alrededor (o solo marcas) y rótulo debajo.
    fn knob_n(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str, c: egui::Pos2, diam: f32, claro: bool, numeros: bool) {
        let sk = skin::obtener(ui.ctx());
        let zona = Rect::from_center_size(c, vec2(diam + 26.0, diam + 26.0));
        let resp = ui.interact(zona, egui::Id::new(("knob", param.name())), Sense::click_and_drag());
        let aprendiendo = learn_toma(param, &resp);
        if !aprendiendo {
            if resp.drag_started() {
                setter.begin_set_parameter(param);
            }
            if resp.dragged() {
                let n = (param.unmodulated_normalized_value() - resp.drag_delta().y / 160.0).clamp(0.0, 1.0);
                setter.set_parameter_normalized(param, n);
            }
            if resp.drag_stopped() {
                setter.end_set_parameter(param);
            }
            if resp.double_clicked() {
                setter.begin_set_parameter(param);
                setter.set_parameter_normalized(param, param.default_normalized_value());
                setter.end_set_parameter(param);
            }
        }
        learn_anillo(ui, param, c, diam / 2.0 + 6.0);
        let n = param.unmodulated_normalized_value();
        let r = diam / 2.0;
        let esc = esc_actual(ui);
        let p = ui.painter();
        let tinta = if claro { TINTA_OSCURA } else { SERIGRAFIA };
        for k in 0..=10 {
            let a = (-135.0 + 27.0 * k as f32).to_radians();
            let dir = vec2(a.sin(), -a.cos());
            if numeros {
                p.text(c + dir * (r + 7.5), Align2::CENTER_CENTER, k.to_string(), skin::f_cond(8.0), tinta);
            } else {
                p.circle_filled(c + dir * (r + 4.5), 1.0, if claro { Color32::from_gray(60) } else { Color32::from_gray(190) });
            }
        }
        for (k, a) in [(1.18_f32, 22u8), (1.1, 40), (1.03, 70)] {
            p.circle_filled(c + vec2(1.2, 2.6), r * k, Color32::from_black_alpha(a));
        }
        let spr = sk.knob_para(diam * esc);
        skin::imagen_girada(p, spr, c, vec2(diam, diam * spr.size().y / spr.size().x), (-135.0 + 270.0 * n).to_radians(), Color32::WHITE);
        if !label.is_empty() {
            p.text(c + vec2(0.0, r + 15.0), Align2::CENTER_CENTER, label, skin::f_cond(10.0), tinta);
        }
        let valor = crate::idioma::valor(param.normalized_value_to_string(n, true));
        let explicita = tomar_tip(ui);
        let desc = explicita.unwrap_or_else(|| info_param(param.name()).to_string());
        resp.ayuda(if desc.is_empty() { valor } else { format!("{desc}\nValor: {valor}") });
    }

    /// Módulo del panel: cuerpo negro con sombra, cabecera crema con el título y (opcional) la placa crema
    /// de LEVEL + KBD ZONE que cuelga de la cabecera.
    fn modulo(ui: &egui::Ui, r: Rect, titulo: &str, placa: Option<egui::Vec2>) {
        let p = ui.painter();
        p.rect_filled(r, 6.0, NEGRO_PANEL);
        let cab = Rect::from_min_size(r.min, vec2(r.width(), 15.0));
        p.rect_filled(cab, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, CREMA_CAB);
        if let Some(sz) = placa {
            let pr = Rect::from_min_size(pos2(r.left(), r.top() + 15.0), sz);
            p.rect_filled(pr, egui::CornerRadius { nw: 0, ne: 0, sw: 0, se: 9 }, CREMA);
        }
        p.text(cab.center() + vec2(0.0, 0.5), Align2::CENTER_CENTER, titulo, skin::f_marca(11.0), TINTA_OSCURA);
    }

    /// Un recorte de la chapa martillada, para que las zonas rojas del panel sean la misma pintura.
    fn rect_chapa(p: &egui::Painter, r: Rect, radio: f32) {
        let chapa = skin::chapa(p.ctx());
        let tex = chapa.size_vec2();
        let uv = Rect::from_min_size(pos2(r.left() / tex.x * 2.0, 0.4), vec2(r.width() / tex.x * 2.0, r.height() / tex.y / 2.0));
        p.add(egui::epaint::RectShape::filled(r, radio, Color32::WHITE).with_texture(chapa.id(), uv));
    }

    /// Caja negra (o roja) con sombra y título en una o dos líneas.
    fn caja_negra(ui: &egui::Ui, r: Rect, titulo: &str, roja: bool) {
        let p = ui.painter();
        p.rect_filled(r, 6.0, NEGRO_PANEL);
        if roja {
            // Marco del módulo y, adentro, la misma chapa del instrumento (REVERB en el Electro 6).
            rect_chapa(p, Rect::from_min_max(pos2(r.left() + 3.0, r.top() + 17.0), pos2(r.right() - 3.0, r.bottom() - 3.0)), 4.0);
        }
        for (i, linea) in titulo.split('\n').enumerate() {
            if !linea.is_empty() {
                p.text(pos2(r.center().x, r.top() + 10.0 + i as f32 * 10.0), Align2::CENTER_CENTER, linea, skin::f_titulo(10.0), SERIGRAFIA);
            }
        }
    }

    fn separador_v(ui: &egui::Ui, x: f32, y0: f32, y1: f32) {
        ui.painter().line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(1.0_f32, Color32::from_rgb(70, 70, 74)));
    }

    /// Triángulo de selector (◀ o ▶), encendido en rojo.
    fn flecha(ui: &egui::Ui, c: egui::Pos2, derecha: bool, on: bool) {
        let d = if derecha { 1.0 } else { -1.0 };
        let pts = vec![pos2(c.x - 3.0 * d, c.y - 4.5), pos2(c.x - 3.0 * d, c.y + 4.5), pos2(c.x + 3.5 * d, c.y)];
        ui.painter().add(egui::Shape::convex_polygon(pts, if on { Color32::from_rgb(255, 64, 44) } else { Color32::from_rgb(54, 54, 58) }, Stroke::NONE));
    }

    /// Placa crema de un canal: LEVEL, ON, KBD ZONE y ZONE SELECT. `c` es el rectángulo del módulo.
    fn placa_canal(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, m: engine::MotorSel, c: Rect, w: f32) {
        let (nivel, on, zona, _, _) = canal_de(p, m);
        let o = pos2(c.left(), c.top() + 15.0);
        let t = TINTA_OSCURA;
        rotulo(ui, o + vec2(31.0, 8.0), Align2::CENTER_CENTER, "LEVEL", 10.0, t);
        knob_n(ui, setter, nivel, "", o + vec2(31.0, 43.0), 28.0, true, true);
        // ON / OFF del canal.
        led(ui, o + vec2(70.0, 21.0), on.value(), true);
        tip(ui, tr!("ON: enciende o apaga este canal. Los canales encendidos suenan juntos y se mezclan con su LEVEL.", "ON: turns this channel on or off. Channels that are on play together and are mixed with their LEVEL."));
        if pill(ui, Rect::from_min_size(o + vec2(59.0, 30.0), vec2(22.0, 15.0)), Pill::Negro).clicked() {
            set_bool(setter, on, !on.value());
        }
        rotulo(ui, o + vec2(70.0, 54.0), Align2::CENTER_CENTER, "ON", 9.5, t);
        // KBD ZONE: LEDs LO y UP y ZONE SELECT (cambia de zona).
        let zx = o.x + w - 54.0;
        let actual = zona.value();
        rotulo(ui, pos2(zx + 26.0, o.y + 8.0), Align2::CENTER_CENTER, "KBD ZONE", 10.0, t);
        for (i, (rot, v)) in [("LO", ZonaChoice::Lo), ("UP", ZonaChoice::Up)].into_iter().enumerate() {
            let x = zx + 7.0 + i as f32 * 26.0;
            led(ui, pos2(x, o.y + 22.0), if opcion_split::habilitado() { actual == v } else { on.value() }, true);
            rotulo(ui, pos2(x + 6.0, o.y + 22.0), Align2::LEFT_CENTER, rot, 10.0, t);
        }
        tip(ui, tr!("ZONE SELECT: elige si el canal suena en la zona LO (izquierda del KB SPLIT) o UP (derecha). Con KB SPLIT apagado suena en todo el teclado.", "ZONE SELECT: chooses whether the channel plays on the LO zone (left of the KB SPLIT) or UP (right). With KB SPLIT off it plays on the whole keyboard."));
        if pill(ui, Rect::from_min_size(pos2(zx + 3.0, o.y + 31.0), vec2(46.0, 18.0)), Pill::Crema).clicked() {
            if opcion_split::habilitado() {
                elegir_zona(setter, p, zona, if actual == ZonaChoice::Lo { ZonaChoice::Up } else { ZonaChoice::Lo });
            } else {
                set_bool(setter, on, !on.value());
            }
        }
        rotulo(ui, pos2(zx + 26.0, o.y + 59.0), Align2::CENTER_CENTER, "ZONE SELECT", 9.0, t);
    }

    /// Columna OCTAVE UP / SUSTPED / OCTAVE DOWN de un canal. Devuelve el y donde termina.
    fn botones_octava(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, m: engine::MotorSel, x: f32, y0: f32) -> f32 {
        let (_, _, _, oct, sust) = canal_de(p, m);
        let v = oct.value();
        rotulo(ui, pos2(x + 24.0, y0), Align2::CENTER_CENTER, "OCTAVE UP", 9.5, SERIGRAFIA);
        tip(ui, tr!("OCTAVE UP: sube este canal una octava (hasta +2).", "OCTAVE UP: raises this channel one octave (up to +2)."));
        if pill(ui, Rect::from_min_size(pos2(x + 2.0, y0 + 7.0), vec2(44.0, 19.0)), Pill::Gris).clicked() && v < 2 {
            set_int(setter, oct, v + 1);
        }
        rotulo(ui, pos2(x + 54.0, y0 + 16.0), Align2::CENTER_CENTER, &format!("{v:+}"), 10.0, Color32::from_rgb(255, 214, 90));
        if fila_led(ui, x + 2.0, y0 + 38.0, 60.0, sust.value(), false, "SUSTPED").clicked() {
            set_bool(setter, sust, !sust.value());
        }
        rotulo(ui, pos2(x + 24.0, y0 + 58.0), Align2::CENTER_CENTER, "OCTAVE DOWN", 9.5, SERIGRAFIA);
        tip(ui, tr!("OCTAVE DOWN: baja este canal una octava (hasta -2).", "OCTAVE DOWN: lowers this channel one octave (down to -2)."));
        if pill(ui, Rect::from_min_size(pos2(x + 2.0, y0 + 65.0), vec2(44.0, 19.0)), Pill::Gris).clicked() && v > -2 {
            set_int(setter, oct, v - 1);
        }
        y0 + 86.0
    }

    // ───────────────────────── columna izquierda sobre el rojo: MASTER, ORGAN MODEL, ROTARY ─────────────────────────

    fn columna_izq(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, fast: bool) {
        let c = ui.max_rect();
        rotulo(ui, pos2(c.center().x, c.top() + 22.0), Align2::CENTER_CENTER, "MASTER LEVEL", 11.0, SERIGRAFIA);
        let aro = Rect::from_center_size(pos2(c.center().x, c.top() + 58.0), vec2(50.0, 50.0));
        skin::imagen(ui.painter(), &skin::obtener(ui.ctx()).aro_master, aro, Color32::WHITE);
        knob_n(ui, setter, &p.gain, "", pos2(c.center().x, c.top() + 58.0), 36.0, false, false);
        // ORGAN MODEL: síntesis (B3) o biblioteca (la lista se ve en el LCD).
        let caja = Rect::from_min_size(pos2(c.left() + 16.0, c.top() + 89.0), vec2(76.0, 111.0));
        caja_negra(ui, caja, "ORGAN\nMODEL", false);
        en(ui, Rect::from_min_size(caja.min + vec2(5.0, 28.0), vec2(68.0, 68.0)), |ui| caja_biblioteca(ui, setter, hub, engine::MotorSel::Organ, &p.organ_sf2, 66.0, Some("B3"), 24.0));
        // RACK FX: abre en la pantalla grande el rack del órgano en modo LIBRARY (aging, preamp, Leslie, resorte).
        let fx_abierto = foco_crudo(ui.ctx()) == 6;
        tip(ui, tr!("RACK FX: abre el rack de efectos del órgano para las bibliotecas (LIBRARY): aging, preamp con expresión, Leslie y resorte. Cada biblioteca recuerda el suyo.", "RACK FX: opens the organ effects rack for libraries (LIBRARY): aging, preamp with expression, Leslie and spring. Each library remembers its own."));
        if pill(ui, Rect::from_min_size(caja.min + vec2(8.0, 94.0), vec2(26.0, 14.0)), if fx_abierto { Pill::Crema } else { Pill::Gris }).clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), if fx_abierto { -1_i32 } else { 6 }));
        }
        rotulo(ui, caja.min + vec2(40.0, 101.0), Align2::LEFT_CENTER, "RACK FX", 9.0, SERIGRAFIA);
        // ROTARY (cajón del Leslie).
        let caja = Rect::from_min_size(pos2(c.left() + 16.0, c.top() + 205.0), vec2(76.0, 119.0));
        caja_negra(ui, caja, "", false);
        let chip = Rect::from_center_size(pos2(caja.center().x, caja.top() + 12.0), vec2(48.0, 14.0));
        ui.painter().rect_filled(chip, 3.0, CREMA_CAB);
        ui.painter().text(chip.center(), Align2::CENTER_CENTER, "ROTARY", skin::f_titulo(10.0), TINTA_OSCURA);
        let tipos = [(RotaryChoice::Off, "OFF"), (RotaryChoice::Stop, "STOP"), (RotaryChoice::Slow, "SLOW"), (RotaryChoice::Fast, "FAST")];
        for (i, (v, t)) in tipos.iter().enumerate() {
            if fila_led(ui, caja.left() + 8.0, caja.top() + 34.0 + i as f32 * 16.0, 62.0, p.rotary.value() == *v, false, t).clicked() {
                set_enum(setter, &p.rotary, *v);
            }
        }
        let i = tipos.iter().position(|(v, _)| *v == p.rotary.value()).unwrap_or(0);
        tip(ui, tr!("SELECT: pasa al siguiente modo del Leslie (apagado, parado, lento, rápido).", "SELECT: moves to the next Leslie mode (off, stopped, slow, fast)."));
        if pill(ui, Rect::from_min_size(pos2(caja.center().x - 23.0, caja.top() + 91.0), vec2(46.0, 18.0)), Pill::Negro).clicked() {
            set_enum(setter, &p.rotary, tipos[(i + 1) % tipos.len()].0);
        }
        let corre = matches!(p.rotary.value(), RotaryChoice::Slow | RotaryChoice::Fast);
        let estado = if corre { if fast { "SELECT · FAST" } else { "SELECT · SLOW" } } else { "SELECT" };
        rotulo(ui, pos2(caja.center().x, caja.top() + 113.0), Align2::CENTER_CENTER, estado, 9.0, SERIGRAFIA);
    }

    // ───────────────────────── ORGAN ─────────────────────────

    /// Sección de presets bajo las barras: registraciones clásicas (botón gris, LED y nombre).
    fn registraciones(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, x: f32, y: f32) {
        // (el índice del preset se pasa a aplicar_extras para sumar percusión y vibrato de las registraciones clásicas)
        let bars = [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1];
        let actual: [f32; 9] = bars.map(|b| b.value());
        let ctx = ui.ctx().clone();
        let id_grab = egui::Id::new(ID_USER_GRABANDO);
        let grabando: i32 = ctx.data(|d| d.get_temp(id_grab)).unwrap_or(-1);
        let grabando = if (0..3).contains(&grabando) { grabando } else { -1 }; // 10–12 y 20–22 son de los paneles Piano y Sample
        let ahora = ui.input(|i| i.time);
        // Mientras se graba, el LED del botón elegido es azul y el resto de la tira titila en rojo.
        let titila = (ahora * 3.0) as i64 % 2 == 0;
        if grabando >= 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        let usuario = *user_regs().lock().unwrap();
        let pag = pagina_user(&ctx);
        for (i, (nombre, base)) in ORGAN_PRESETS.iter().enumerate() {
            let slot = i.checked_sub(9);
            let val = slot.map_or(*base, |k| usuario[pag * 3 + k]);
            let nombre: String = slot.map_or_else(|| nombre.to_string(), |k| format!("User {}", pag * 3 + k + 1));
            let nombre = nombre.as_str();
            let cx = x + 22.0 + i as f32 * 38.0;
            let color = if grabando >= 0 {
                if slot == Some(grabando as usize) { 3 } else if titila { 0 } else { 4 }
            } else if actual == val {
                2
            } else {
                4
            };
            led_color(ui, pos2(cx, y + 6.0), color);
            let reg: String = val.iter().enumerate().map(|(k, v)| if k == 2 || k == 6 { format!(" {}", *v as u8) } else { format!("{}", *v as u8) }).collect();
            if slot.is_some() {
                tip(ui, &trf!("{}: clic carga tu registración ({reg}). Mantené apretado para grabarla: su LED se pone azul y el resto titila en rojo; mové las barras y apretá STORE (el botón rojo del medio). Clic de nuevo en este botón cancela.", "{}: click loads your registration ({reg}). Hold to record it: its LED turns blue and the rest blink red; move the drawbars and press STORE (the red button in the middle). Click this button again to cancel.", nombre.to_uppercase()));
            } else {
                let extra = if EXTRAS_PRESETS[i].is_some() { tr!(" También ajusta percusión y vibrato (Jimmy: percusión 3.ª suave y rápida y vibrato C3).", " Also sets percussion and vibrato (Jimmy: soft fast 3rd percussion and vibrato C3).") } else { "" };
                tip(ui, &trf!("PRESET {nombre}: carga la registración de barras {reg}. Son registraciones clásicas, no la tabla de fábrica de ningún modelo.{extra}", "PRESET {nombre}: loads the drawbar registration {reg}. These are classic registrations, not the factory chart of any model.{extra}"));
            }
            let r = pill(ui, Rect::from_center_size(pos2(cx, y + 21.0), vec2(34.0, 17.0)), if slot.is_some() { Pill::Crema } else { Pill::Gris });
            if let Some(k) = slot {
                let hid = egui::Id::new(("user-hold", k));
                let hecho = egui::Id::new(("user-hold-hecho", k));
                let ini: Option<f64> = ctx.data(|d| d.get_temp(hid));
                let abajo = r.is_pointer_button_down_on();
                if abajo {
                    ctx.request_repaint();
                    match ini {
                        None => ctx.data_mut(|d| d.insert_temp(hid, ahora)),
                        Some(t0) if ahora - t0 >= USER_RETENCION_S && grabando != k as i32 => {
                            ctx.data_mut(|d| {
                                d.insert_temp(id_grab, k as i32);
                                d.insert_temp(hecho, true);
                            });
                        }
                        _ => {}
                    }
                } else if ini.is_some() {
                    ctx.data_mut(|d| d.remove::<f64>(hid));
                }
                let era_retencion: bool = ctx.data(|d| d.get_temp(hecho)).unwrap_or(false);
                if r.clicked() {
                    if era_retencion {
                        ctx.data_mut(|d| d.insert_temp(hecho, false));
                    } else if grabando == k as i32 {
                        ctx.data_mut(|d| d.insert_temp(id_grab, -1_i32));
                    } else {
                        for (bar, v) in bars.iter().zip(val) {
                            set_f(setter, bar, v);
                        }
                    }
                } else if era_retencion && !abajo {
                    ctx.data_mut(|d| d.insert_temp(hecho, false));
                }
            } else if r.clicked() {
                for (bar, v) in bars.iter().zip(val) {
                    set_f(setter, bar, v);
                }
                aplicar_extras(setter, p, i);
            }
            rotulo(ui, pos2(cx, y + 37.0), Align2::CENTER_CENTER, nombre, 8.5, SERIGRAFIA);
        }
    }

    fn seccion_organ(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams) {
        let c = ui.max_rect();
        modulo(ui, c, "ORGAN", Some(vec2(136.0, 74.0)));
        placa_canal(ui, setter, p, engine::MotorSel::Organ, c, 136.0);
        // DRIVE y TONE del ampli (donde el Nord tiene el manual inferior).
        knob_n(ui, setter, &p.fx_drive, "DRIVE", c.min + vec2(160.0, 48.0), 26.0, false, false);
        knob_n(ui, setter, &p.fx_tone, "TONE", c.min + vec2(194.0, 48.0), 26.0, false, false);

        // VIBRATO / CHORUS: selector con flechas (V2·C2 / C1·V3 / V1·C3), ON vertical.
        let vx = c.left() + 214.0;
        separador_v(ui, vx - 4.0, c.top() + 22.0, c.top() + 86.0);
        rotulo(ui, pos2(vx + 66.0, c.top() + 23.0), Align2::CENTER_CENTER, "VIBRATO / CHORUS", 11.0, SERIGRAFIA);
        led(ui, pos2(vx + 12.0, c.top() + 35.0), p.vib_on.value(), true);
        tip(ui, tr!("VIBRATO ON: enciende el vibrato o chorus del órgano (scanner).", "VIBRATO ON: turns on the organ vibrato or chorus (scanner)."));
        if pill(ui, Rect::from_min_size(pos2(vx + 1.0, c.top() + 42.0), vec2(22.0, 42.0)), Pill::Negro).clicked() {
            set_bool(setter, &p.vib_on, !p.vib_on.value());
        }
        let filas = [(VibMode::V2, "V2", VibMode::C2, "C2"), (VibMode::C1, "C1", VibMode::V3, "V3"), (VibMode::V1, "V1", VibMode::C3, "C3")];
        let modo = p.vib_mode.value();
        for (i, (vl, tl, vr, tr)) in filas.into_iter().enumerate() {
            let y = c.top() + 47.0 + i as f32 * 15.0;
            rotulo(ui, pos2(vx + 62.0, y), Align2::RIGHT_CENTER, tl, 10.5, if modo == vl { SERIGRAFIA } else { Color32::from_rgb(190, 190, 184) });
            rotulo(ui, pos2(vx + 90.0, y), Align2::LEFT_CENTER, tr, 10.5, if modo == vr { SERIGRAFIA } else { Color32::from_rgb(190, 190, 184) });
            ui.painter().rect_filled(Rect::from_center_size(pos2(vx + 76.0, y), vec2(22.0, 13.0)), 2.0, Color32::from_rgb(20, 20, 22));
            flecha(ui, pos2(vx + 70.0, y), false, modo == vl);
            flecha(ui, pos2(vx + 82.0, y), true, modo == vr);
            let fila = Rect::from_min_max(pos2(vx + 28.0, y - 7.5), pos2(vx + 118.0, y + 7.5));
            let r = ui.interact(fila, egui::Id::new(("vib-fila", i)), Sense::click()).ayuda(tr!("V1–V3: vibrato de profundidad creciente. C1–C3: chorus (vibrato mezclado con el sonido directo).", "V1–V3: vibrato of increasing depth. C1–C3: chorus (vibrato mixed with the direct sound)."));
            if r.clicked() {
                let izq = r.interact_pointer_pos().is_some_and(|q| q.x < vx + 76.0);
                set_enum(setter, &p.vib_mode, if izq { vl } else { vr });
            }
        }

        // PERCUSSION.
        let px = c.left() + 342.0;
        separador_v(ui, px - 4.0, c.top() + 22.0, c.top() + 86.0);
        rotulo(ui, pos2(px + 90.0, c.top() + 23.0), Align2::CENTER_CENTER, "PERCUSSION", 11.0, SERIGRAFIA);
        let botones: [(&BoolParam, &str, Pill, &str); 4] = [
            (&p.perc_soft, "SOFT", Pill::Negro, tr!("SOFT: percusión suave (más baja).", "SOFT: soft percussion (quieter).")),
            (&p.perc_fast, "FAST", Pill::Negro, tr!("FAST: percusión rápida (decae antes).", "FAST: fast percussion (decays sooner).")),
            (&p.perc_third, "THIRD", Pill::Negro, tr!("THIRD: la percusión suena en la 3.ª armónica; apagado, en la 2.ª.", "THIRD: percussion sounds on the 3rd harmonic; off, on the 2nd.")),
            (&p.perc_on, "ON", Pill::Crema, tr!("ON: enciende la percusión (el golpe de la armónica al tocar).", "ON: turns on percussion (the harmonic attack when playing).")),
        ];
        for (i, (param, nombre, estilo, ayuda)) in botones.into_iter().enumerate() {
            let x = px + 4.0 + i as f32 * 46.0;
            // azul para lo que elige un segundo modo (percusión rápida, tercera armónica)
            let color = if !param.value() { 4 } else if matches!(nombre, "FAST" | "THIRD") { 3 } else { 0 };
            led_color(ui, pos2(x + 8.0, c.top() + 41.0), color);
            rotulo(ui, pos2(x + 15.0, c.top() + 41.0), Align2::LEFT_CENTER, nombre, 10.0, SERIGRAFIA);
            tip(ui, ayuda);
            if pill(ui, Rect::from_min_size(pos2(x, c.top() + 50.0), vec2(40.0, 22.0)), estilo).clicked() {
                set_bool(setter, param, !param.value());
            }
        }

        // Octava y sustain, y los ajustes finos del órgano.
        let x = c.left() + 6.0;
        botones_octava(ui, setter, p, engine::MotorSel::Organ, x, c.top() + 98.0);
        knob_n(ui, setter, &p.click, "CLICK", pos2(x + 27.0, c.top() + 216.0), 26.0, false, false);
        knob_n(ui, setter, &p.leakage, "LEAK", pos2(x + 27.0, c.top() + 282.0), 26.0, false, false);

        // Barras de armado: cifras que la capa tapa al pasar, como en el instrumento.
        en(ui, Rect::from_min_size(pos2(c.left() + 68.0, c.top() + 92.0), vec2(9.0 * 51.0, 194.0)), |ui| {
            ui.horizontal(|ui| {
                let marron = Color32::from_rgb(104, 58, 34);
                let blanco = Color32::from_rgb(236, 230, 216);
                let negro = Color32::from_rgb(30, 28, 28);
                let barras: [(&FloatParam, &str, Color32); 9] = [
                    (&p.db16, "16'", marron),
                    (&p.db5_3, "5⅓'", marron),
                    (&p.db8, "8'", blanco),
                    (&p.db4, "4'", blanco),
                    (&p.db2_2_3, "2⅔'", negro),
                    (&p.db2, "2'", blanco),
                    (&p.db1_3_5, "1⅗'", negro),
                    (&p.db1_1_3, "1⅓'", negro),
                    (&p.db1, "1'", blanco),
                ];
                for (param, rotulo, color) in barras {
                    drawbar(ui, setter, param, rotulo, color);
                }
            });
        });
        // Sección de presets, debajo de las barras.
        registraciones(ui, setter, p, c.left() + 68.0, c.top() + 290.0);
    }

    // ───────────────────────── PROGRAM (sobre el rojo, al medio) ─────────────────────────

    fn pagina_preset(setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, ctx: &egui::Context, delta: i32) {
        let dir = dir_presets(hub);
        let lista = listar_presets(&dir);
        if lista.is_empty() {
            return;
        }
        let id = egui::Id::new("nordicoe-preset-idx");
        let idx = ctx.data(|d| d.get_temp::<i32>(id)).unwrap_or(-1);
        let n = lista.len() as i32;
        let nuevo = if idx < 0 { if delta > 0 { 0 } else { n - 1 } } else { (idx + delta).rem_euclid(n) };
        cargar_preset(setter, p, hub, &dir, &lista[nuevo as usize]);
        ctx.data_mut(|d| d.insert_temp(id, nuevo));
    }

    fn seccion_program(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, ctx: &egui::Context) {
        let c = ui.max_rect();
        let enfocado = foco_crudo(ctx) == 3;
        rotulo(ui, pos2(c.center().x, c.top() + 10.0), Align2::CENTER_CENTER, "", 10.0, SERIGRAFIA);
        ui.painter().text(pos2(c.center().x, c.top() + 10.0), Align2::CENTER_CENTER, "PROGRAM", skin::f_marca(13.0), SERIGRAFIA);

        // STORE · LOAD · KBD SPLIT.
        let fila_y = c.top() + 31.0;
        let id_grab = egui::Id::new(ID_USER_GRABANDO);
        let grabando: i32 = ctx.data(|d| d.get_temp(id_grab)).unwrap_or(-1);
        led(ui, pos2(c.left() + 17.0, fila_y), enfocado || grabando >= 0, true);
        rotulo(ui, pos2(c.left() + 25.0, fila_y), Align2::LEFT_CENTER, "STORE", 10.5, SERIGRAFIA);
        tip(ui, tr!("STORE MANTENIDO: abre los bancos USER para guardar o cargar. Clic corto: guarda el sonido actual como preset propio. Escribí el nombre en el LCD y tocá SAVE (o STORE otra vez). Si estás grabando un USER (mantené apretado uno de sus botones en el órgano, el Piano o el Sample Synth), guarda ahí lo de ese panel.", "STORE HELD: opens the USER banks to save or load. Short click: saves the current sound as your own preset. Type the name on the LCD and press SAVE (or STORE again). If you are recording a USER (hold one of its buttons on the organ, Piano or Sample Synth), it saves that panel there."));
        let store = pill(ui, Rect::from_min_size(pos2(c.left() + 12.0, fila_y + 8.0), vec2(50.0, 24.0)), Pill::Rojo);
        if store_corto(ctx, &store) {
            if grabando >= 0 {
                match grabando {
                    0..=2 => user_guardar(grabando as usize + 3 * pagina_user(ctx), barras_actuales(p)),
                    10..=12 => panel_guardar(p, PanelUser::Piano, (grabando - 10) as usize + 3 * pagina_user(ctx)),
                    20..=22 => panel_guardar(p, PanelUser::Sample, (grabando - 20) as usize + 3 * pagina_user(ctx)),
                    _ => {}
                }
                ctx.data_mut(|d| d.insert_temp(id_grab, -1_i32));
            } else if enfocado {
                let id = egui::Id::new(ID_NOMBRE_PRESET);
                let nombre: String = ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
                let dir = dir_presets(hub);
                let n = if nombre.trim().is_empty() { format!("Preset {}", listar_presets(&dir).len() + 1) } else { nombre };
                let _ = guardar_preset(p, &dir, &n);
            } else {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 3_i32));
                fijar_expandido(ctx, true);
            }
        }
        led(ui, pos2(c.left() + 85.0, fila_y), enfocado, true);
        rotulo(ui, pos2(c.left() + 93.0, fila_y), Align2::LEFT_CENTER, "LOAD", 10.5, SERIGRAFIA);
        tip(ui, tr!("LOAD: muestra en el LCD tus presets guardados; tocá uno para cargarlo.", "LOAD: shows your saved presets on the LCD; click one to load it."));
        if pill(ui, Rect::from_min_size(pos2(c.left() + 80.0, fila_y + 8.0), vec2(50.0, 24.0)), Pill::Negro).clicked() {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), if enfocado { -1_i32 } else { 3_i32 }));
            fijar_expandido(ctx, !enfocado);
        }
        let items = [(SplitChoice::Off, "OFF"), (SplitChoice::C3, "C3"), (SplitChoice::F3, "F3"), (SplitChoice::C4, "C4"), (SplitChoice::F4, "F4"), (SplitChoice::C5, "C5"), (SplitChoice::F5, "F5")];
        let i = items.iter().position(|(v, _)| *v == p.kb_split.value()).unwrap_or(0);
        led(ui, pos2(c.left() + 153.0, fila_y), opcion_split::habilitado() && p.kb_split.value() != SplitChoice::Off, true);
        rotulo(ui, pos2(c.left() + 161.0, fila_y), Align2::LEFT_CENTER, &if i == 0 { "KBD SPLIT".to_string() } else { format!("SPLIT {}", items[i].1) }, 10.5, SERIGRAFIA);
        tip(ui, tr!("KBD SPLIT: parte el teclado en dos zonas (LO a la izquierda, UP a la derecha) en el punto elegido: C3, F3, C4, F4, C5, F5 u OFF.", "KBD SPLIT: splits the keyboard into two zones (LO left, UP right) at the chosen point: C3, F3, C4, F4, C5, F5 or OFF."));
        if pill(ui, Rect::from_min_size(pos2(c.left() + 148.0, fila_y + 8.0), vec2(50.0, 24.0)), Pill::Negro).clicked() {
            pulsar_split(ctx, setter, p, items[(i + 1) % items.len()].0);
        }

        // VELOCITY: sensibilidad de las teclas (en el Nord, ahí va el knob LIST / VALUE).
        tip(ui, tr!("VELOCITY: sensibilidad de las teclas. 5 = tal cual toca tu teclado; hacia 0 todas las notas salen con casi la misma fuerza; hacia 10 hace falta tocar más fuerte para llegar a lo fuerte (más contraste).", "VELOCITY: key sensitivity. 5 = exactly as your keyboard plays; towards 0 all notes come out with nearly the same strength; towards 10 you have to play harder to get loud (more contrast)."));
        knob_n(ui, setter, &p.vel_sens, "", pos2(c.right() - 21.0, c.top() + 46.0), 24.0, false, false);

        // LCD.
        let ancho_lcd = c.width() - 24.0;
        en(ui, Rect::from_min_size(pos2(c.left() + 12.0, c.top() + 80.0), vec2(ancho_lcd, 99.0)), |ui| display(ui, p, hub, setter, ancho_lcd, 99.0));

        rotulo(ui, pos2(c.right() - 14.0, c.top() + 72.0), Align2::CENTER_CENTER, "VELOCITY", 8.0, SERIGRAFIA);

        // Serigrafía de programas: marcas, barra con los LEDs 1–4 y los cuatro botones.
        let activo = ctx.data(|d| d.get_temp::<i32>(egui::Id::new("nordicoe-prog-activo"))).unwrap_or(-1);
        let cx = |k: usize| c.left() + 28.0 + 178.0 * (k as f32 + 0.5) / 4.0;
        for k in 0..4 {
            ui.painter().line_segment([pos2(cx(k), c.top() + 182.0), pos2(cx(k), c.top() + 190.0)], Stroke::new(1.5_f32, Color32::from_rgb(246, 232, 226)));
        }
        let barra = Rect::from_min_max(pos2(c.left() + 14.0, c.top() + 191.0), pos2(c.right() - 14.0, c.top() + 215.0));
        ui.painter().rect_filled(barra, 3.0, Color32::from_rgb(214, 210, 206));
        rect_chapa(ui.painter(), Rect::from_min_max(pos2(barra.left() + 2.0, barra.top() + 11.0), barra.right_bottom() - vec2(2.0, 2.0)), 2.0);
        ui.painter().text(pos2(barra.center().x, barra.top() + 6.0), Align2::CENTER_CENTER, "PROGRAM", skin::f_titulo(9.5), TINTA_OSCURA);
        let nombres = ["JAZZ B3", "ROCK", "GRAND+STR", "RHODES"];
        for k in 0..4 {
            led(ui, pos2(cx(k) - 8.0, barra.top() + 17.0), activo == k as i32 + 1, true);
            rotulo(ui, pos2(cx(k) + 1.0, barra.top() + 17.0), Align2::LEFT_CENTER, &(k + 1).to_string(), 10.5, Color32::WHITE);
            tip(ui, &trf!("PROGRAMA {}: {}", "PROGRAM {}: {}", k + 1, program_names()[k]));
            if pill(ui, Rect::from_center_size(pos2(cx(k), c.top() + 230.0), vec2(40.0, 22.0)), Pill::Negro).clicked() {
                apply_program(setter, p, k + 1);
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("nordicoe-prog-activo"), k as i32 + 1));
            }
            rotulo(ui, pos2(cx(k), c.top() + 249.0), Align2::CENTER_CENTER, nombres[k], 8.5, SERIGRAFIA);
        }

        // Fila de abajo: INIT, PAGE ◀ ▶ (presets anterior y siguiente, botones verticales) y MENU.
        let y = c.top() + 270.0;
        led(ui, pos2(c.left() + 17.0, y), false, false);
        rotulo(ui, pos2(c.left() + 25.0, y), Align2::LEFT_CENTER, "INIT", 10.5, SERIGRAFIA);
        tip(ui, tr!("INIT: lleva todos los controles a sus valores de fábrica.", "INIT: sets all controls to their factory values."));
        if pill(ui, Rect::from_min_size(pos2(c.left() + 12.0, y + 8.0), vec2(50.0, 24.0)), Pill::Negro).clicked() {
            inicializar_todo(setter, p);
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("nordicoe-prog-activo"), -1_i32));
        }
        // EXP: tecla roja que amplía (o cierra) la lista que muestra el LCD; sin lista, abre la de la última biblioteca usada.
        tip(ui, tr!("EXP: amplía el LCD con la lista de bibliotecas o de presets; otra vez la cierra.", "EXP: enlarges the LCD with the list of libraries or presets; again closes it."));
        if pill(ui, Rect::from_min_size(pos2(c.left() + 12.0, y + 38.0), vec2(50.0, 18.0)), Pill::Rojo).clicked() {
            if expandido(ctx) {
                fijar_expandido(ctx, false);
            } else {
                let activa = foco_crudo(ctx) == 3 || leer_foco(ctx).is_some_and(|m| usa_biblioteca(p, m));
                if !activa {
                    let m = match ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_ULTIMO_LIB))) {
                        Some(0) => engine::MotorSel::Organ,
                        Some(2) => engine::MotorSel::Sample,
                        _ => engine::MotorSel::Piano,
                    };
                    fijar_foco(ctx, Some(m));
                }
                fijar_expandido(ctx, true);
            }
        }
        rotulo(ui, pos2(c.left() + 37.0, y + 63.0), Align2::CENTER_CENTER, "EXP", 9.0, SERIGRAFIA);
        rotulo(ui, pos2(c.left() + 105.0, y - 2.0), Align2::CENTER_CENTER, "PAGE", 10.0, SERIGRAFIA);
        tip(ui, tr!("PAGE ◀: página anterior de USER (3 páginas de 3 sonidos en Piano y Sample Synth; el LED de cada módulo marca la página).", "PAGE ◀: previous USER page (3 pages of 3 sounds on Piano and Sample Synth; each module's LED marks the page)."));
        let mut cambio: i32 = 0;
        if pill(ui, Rect::from_min_size(pos2(c.left() + 80.0, y + 6.0), vec2(22.0, 42.0)), Pill::Negro).clicked() {
            cambio = -1;
        }
        tip(ui, tr!("PAGE ▶: página siguiente de USER (3 páginas de 3 sonidos en Piano y Sample Synth; el LED de cada módulo marca la página).", "PAGE ▶: next USER page (3 pages of 3 sounds on Piano and Sample Synth; each module's LED marks the page)."));
        if pill(ui, Rect::from_min_size(pos2(c.left() + 108.0, y + 6.0), vec2(22.0, 42.0)), Pill::Negro).clicked() {
            cambio = 1;
        }
        if cambio != 0 {
            let nueva = (pagina_user(ctx) as i32 + cambio).rem_euclid(3);
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new(ID_USER_PAG), nueva);
                // Una grabación de USER a medias se cancela al cambiar de página (la del órgano sigue igual).
                let g: i32 = d.get_temp(egui::Id::new(ID_USER_GRABANDO)).unwrap_or(-1);
                if g >= 0 {
                    d.insert_temp(egui::Id::new(ID_USER_GRABANDO), -1_i32);
                }
            });
        }
        rotulo(ui, pos2(c.left() + 91.0, y + 57.0), Align2::CENTER_CENTER, "◀", 10.0, SERIGRAFIA);
        rotulo(ui, pos2(c.left() + 119.0, y + 57.0), Align2::CENTER_CENTER, "▶", 10.0, SERIGRAFIA);
        let caja = Rect::from_min_size(pos2(c.left() + 146.0, y - 8.0), vec2(74.0, 56.0));
        ui.painter().rect_filled(caja, 6.0, Color32::from_rgb(240, 236, 230));
        rotulo(ui, pos2(caja.center().x, caja.top() + 9.0), Align2::CENTER_CENTER, "MENU", 10.5, TINTA_OSCURA);
        tip(ui, tr!("MENU: ajustes finos (tonewheel, Leslie, ecualizador y bibliotecas).", "MENU: fine settings (tonewheel, Leslie, equalizer and libraries)."));
        if pill(ui, Rect::from_min_size(pos2(caja.left() + 12.0, caja.top() + 17.0), vec2(50.0, 22.0)), Pill::Blanco).clicked() {
            let id = egui::Id::new("nordicoe-menu");
            let abierto = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            ctx.data_mut(|d| d.insert_temp(id, !abierto));
        }
        rotulo(ui, pos2(caja.center().x, caja.bottom() - 8.0), Align2::CENTER_CENTER, tr!("AJUSTES", "SETTINGS"), 9.0, TINTA_OSCURA);
    }

    // ───────────────────────── SAMPLE SYNTH ─────────────────────────

    fn seccion_strings(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
        let c = ui.max_rect();
        modulo(ui, c, "SAMPLE SYNTH", Some(vec2(c.width(), 74.0)));
        placa_canal(ui, setter, p, engine::MotorSel::Sample, c, c.width());
        let x = c.left() + 6.0;
        let y = botones_octava(ui, setter, p, engine::MotorSel::Sample, x, c.top() + 98.0);
        // Biblioteca y lista de sonidos propios.
        let _ = y;
        en(ui, Rect::from_min_size(pos2(x, c.top() + 196.0), vec2(60.0, 52.0)), |ui| caja_biblioteca(ui, setter, hub, engine::MotorSel::Sample, &p.sample_sf2, 58.0, None, 22.0));
        let tipos = [(StringsChoice::Ensemble, "ENSEMBLE"), (StringsChoice::Synth, "SYNTH"), (StringsChoice::Choir, "CHOIR"), (StringsChoice::Orchestra, "ORCHESTRA")];
        // Con una biblioteca cargada, el LED azul marca su clase (CUERDAS = ENSEMBLE, VOCES = CHOIR, ORQUESTA = ORCHESTRA).
        let clase_lib = hub.clase_activa(engine::MotorSel::Sample);
        for (i, (v, t)) in tipos.iter().enumerate() {
            let y_fila = c.top() + 262.0 + i as f32 * 14.0;
            let es_clase = clase_lib.as_deref().is_some_and(|k| matches!((k, *t), ("CUERDAS", "ENSEMBLE") | ("VOCES", "CHOIR") | ("ORQUESTA", "ORCHESTRA")));
            let on = clase_lib.is_none() && p.strings_sel.value() == *v;
            if fila_led(ui, x + 1.0, y_fila, 62.0, on, false, t).clicked() {
                aplicar_tipo(setter, p, *v);
            }
            if es_clase {
                led_color(ui, pos2(x + 6.0, y_fila), 3);
            }
        }
        rotulo(ui, pos2(x + 30.0, c.top() + 252.0), Align2::CENTER_CENTER, "SAMPLE SELECT", 9.0, SERIGRAFIA);
        // Perillas de la derecha.
        let (x1, x2) = (c.left() + 88.0, c.left() + 124.0);
        if p.sample_sf2.value() {
            knob_n(ui, setter, &p.ss_att, "ATTACK", pos2(x1, c.top() + 118.0), 28.0, false, false);
            knob_n(ui, setter, &p.ss_dr, "DEC/REL", pos2(x2, c.top() + 118.0), 28.0, false, false);
            let v = p.ss_dyn.value();
            led(ui, pos2(x1 - 6.0, c.top() + 168.0), v > 0, false);
            rotulo(ui, pos2(x1, c.top() + 168.0), Align2::LEFT_CENTER, &format!("DYN {}", if v == 0 { "OFF".to_string() } else { v.to_string() }), 9.5, SERIGRAFIA);
            tip(ui, tr!("DYNAMICS: respuesta a la fuerza de la biblioteca (apagado y 3 grados).", "DYNAMICS: response of the library to playing strength (off and 3 grades)."));
            if pill(ui, Rect::from_min_size(pos2(x1 - 14.0, c.top() + 176.0), vec2(40.0, 20.0)), Pill::Gris).clicked() {
                set_int(setter, &p.ss_dyn, (v + 1) % 4);
            }
            led_color(ui, pos2(x2 - 2.0, c.top() + 168.0), if p.ss_fvel.value() { 3 } else { 4 });
            rotulo(ui, pos2(x2 + 5.0, c.top() + 168.0), Align2::LEFT_CENTER, "FILTER", 9.5, SERIGRAFIA);
            tip(ui, tr!("FILTER VEL: la fuerza también abre o cierra el brillo de la biblioteca.", "FILTER VEL: strength also opens or closes the library's brightness."));
            if pill(ui, Rect::from_min_size(pos2(x2 - 8.0, c.top() + 176.0), vec2(40.0, 20.0)), Pill::Gris).clicked() {
                set_bool(setter, &p.ss_fvel, !p.ss_fvel.value());
            }
            led_color(ui, pos2(x1 - 6.0, c.top() + 212.0), if p.ss_skip.value() { 3 } else { 4 });
            rotulo(ui, pos2(x1, c.top() + 212.0), Align2::LEFT_CENTER, tr!("SIN ATAQUE", "NO ATTACK"), 9.5, SERIGRAFIA);
            // Se toca el propio rótulo: debajo está EDIT y no entra otro botón.
            let fila = Rect::from_min_size(pos2(x1 - 12.0, c.top() + 205.0), vec2(68.0, 14.0));
            let toque = ui.interact(fila, egui::Id::new("ss-sin-ataque"), Sense::click());
            if toque.ayuda(tr!("SIN ATAQUE: cada nota arranca pasado el ataque, como un colchón. No disponible en esta versión.", "NO ATTACK: each note starts past its attack, like a pad. Not available in this version.")).clicked() {
                set_bool(setter, &p.ss_skip, !p.ss_skip.value());
            }
        } else if p.strings_sel.value() == StringsChoice::Synth {
            knob_n(ui, setter, &p.sy_aatt, "ATTACK", pos2(x1, c.top() + 118.0), 28.0, false, false);
            knob_n(ui, setter, &p.sy_arel, "REL", pos2(x2, c.top() + 118.0), 28.0, false, false);
            knob_n(ui, setter, &p.sy_reso, "RESO", pos2(x1, c.top() + 193.0), 28.0, false, false);
            knob_n(ui, setter, &p.sy_cutoff, "CUTOFF", pos2(x2, c.top() + 193.0), 28.0, false, false);
        } else {
            knob_n(ui, setter, &p.st_attack, "ATTACK", pos2(x1, c.top() + 118.0), 28.0, false, false);
            knob_n(ui, setter, &p.st_release, "REL", pos2(x2, c.top() + 118.0), 28.0, false, false);
            knob_n(ui, setter, &p.st_ensemble, "ENSEMBLE", pos2(x1 - 4.0, c.top() + 193.0), 28.0, false, false);
            knob_n(ui, setter, &p.st_bright, "BRIGHT", pos2(x2 + 3.0, c.top() + 193.0), 28.0, false, false);
        }
        // EDIT: abre el editor de sonido en el LCD (síntesis propia o ajustes de la biblioteca).
        let editando = foco_crudo(ui.ctx()) == 4;
        tip(ui, tr!("EDIT: el LCD pasa a ser el editor de sonido (oscilador, filtro, envolvente, vibrato, efectos). En la última página se guarda con nombre y categoría.", "EDIT: the LCD becomes the sound editor (oscillator, filter, envelope, vibrato, effects). The last page saves with name and category."));
        let r_edit = pill(ui, Rect::from_min_size(pos2(c.left() + 101.0, c.top() + 236.0), vec2(22.0, 16.0)), if editando { Pill::Crema } else { Pill::Gris });
        rotulo(ui, pos2(c.left() + 126.0, c.top() + 244.0), Align2::LEFT_CENTER, "EDIT", 9.5, SERIGRAFIA);
        let (sonido, banco) = perilla_select(ui, engine::MotorSel::Sample, pos2(c.left() + 87.0, c.top() + 244.0), 22.0, tr!("SAMPLE SELECT: girar pasa de sonido; clic pasa de banco (clic derecho: el anterior). Sin biblioteca recorre ENSEMBLE → SYNTH → CHOIR → ORCHESTRA.", "SAMPLE SELECT: turning changes sound; click changes bank (right click: previous). With no library it goes through ENSEMBLE → SYNTH → CHOIR → ORCHESTRA."));
        if !p.sample_sf2.value() {
            if sonido + banco != 0 {
                let i = tipos.iter().position(|(v, _)| *v == p.strings_sel.value()).unwrap_or(0) as i32;
                aplicar_tipo(setter, p, tipos[(i + sonido + banco).rem_euclid(4) as usize].0);
            }
        } else if sonido != 0 || banco != 0 {
            pasar_sonido(ui.ctx(), hub, engine::MotorSel::Sample, sonido, banco);
        }
        if r_edit.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), if editando { -1_i32 } else { 4 }));
        }
        user_panel(ui, setter, p, hub, PanelUser::Sample, c.left() + 76.0, c.top() + 262.0);
    }

    // ───────────────────────── EFFECTS ─────────────────────────

    fn seccion_effects(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, keys: &Keys) {
        let c = ui.max_rect();
        let ctx = ui.ctx().clone();
        // Solo la cabecera crema: el mezclador y cada columna van directo sobre el rojo de la placa (como en el Nord real).
        let cab = Rect::from_min_size(c.min, vec2(c.width(), 15.0));
        ui.painter().rect_filled(cab, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, CREMA_CAB);
        ui.painter().text(cab.center() + vec2(0.0, 0.5), Align2::CENTER_CENTER, "EFFECTS", skin::f_marca(11.0), TINTA_OSCURA);
        // Al arrastrar un sonido del Piano o del Sample, el MIXER pasa solo a las capas A/B/C de ese motor.
        let arrastre = egui::DragAndDrop::payload::<SonidoArrastrado>(&ctx);
        if let Some(a) = &arrastre {
            fijar_mix_vista(&ctx, match a.motor { engine::MotorSel::Piano => 1, engine::MotorSel::Sample => 2, engine::MotorSel::Organ => 3 });
        }
        let vista = mix_vista(&ctx);
        let motor_capas = motor_de_vista(vista);
        let puntero = ui.input(|i| i.pointer.interact_pos()).unwrap_or(pos2(-1.0, -1.0));
        // Mezclador de canales: una perilla por canal, o por capa si hay un motor en vista MIX.
        let mix = Rect::from_min_size(c.min + vec2(0.0, 15.0), vec2(c.width(), 85.0));
        let titulo = match motor_capas {
            Some(engine::MotorSel::Piano) => "MIXER · PIANO",
            Some(engine::MotorSel::Sample) => "MIXER · SAMPLE",
            Some(engine::MotorSel::Organ) => "MIXER · ORGAN",
            None => "MIXER",
        };
        caja_negra(ui, mix, titulo, false);
        let centro = |i: usize| pos2(mix.left() + mix.width() * (i as f32 + 0.5) / 4.0, mix.top() + 43.0);
        let corto = |t: &str| t.chars().take(11).collect::<String>().to_uppercase();
        // Si se cargó un sonido en la capa A desde la lista, esa capa pasa a tocar la biblioteca.
        if let Some(mi) = ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_PIDIO_LIB))) {
            ctx.data_mut(|d| d.remove::<i32>(egui::Id::new(ID_PIDIO_LIB)));
            match mi {
                0 => set_bool(setter, &p.organ_sf2, true),
                1 => set_bool(setter, &p.piano_sf2, true),
                2 => set_bool(setter, &p.sample_sf2, true),
                _ => {}
            }
        }
        if let Some(m) = motor_capas {
            let sel = capa_activa(&ctx, m);
            for capa in 0..3usize {
                let est = hub.estado_capa(m, capa);
                // El rótulo es el nombre de lo que tiene cargado cada pote.
                let nombre = if est.cargando {
                    "CARGANDO…".to_string()
                } else if est.ficha.is_some() && !est.nombre.is_empty() {
                    corto(&est.nombre)
                } else if capa == 0 {
                    nombre_motor(p, m).to_string()
                } else {
                    tr!("VACÍA", "EMPTY").to_string()
                };
                knob_n(ui, setter, nivel_de_capa(p, m, capa), &nombre, centro(capa), 30.0, false, true);
                // LED de la capa elegida: ahí cae lo que se elija en la lista o con las flechas.
                led(ui, pos2(centro(capa).x - 30.0, centro(capa).y - 24.0), sel == capa, false);
                let etiqueta = Rect::from_center_size(pos2(centro(capa).x, centro(capa).y + 30.0), vec2(mix.width() / 4.0 - 12.0, 14.0));
                tip(ui, tr!("Clic en el nombre: elige esta capa; lo que elijas en la lista del LCD (o con las flechas del teclado) cae acá. Clic derecho en B o C la vacía.", "Click the name: selects this layer; what you choose in the LCD list (or with the keyboard arrows) lands here. Right click on B or C empties it."));
                if ui.interact(etiqueta, egui::Id::new(("nordicoe-mix-etq", capa)), Sense::click()).clicked() {
                    fijar_capa_sel(&ctx, capa);
                }
                let zona = Rect::from_center_size(centro(capa), vec2(mix.width() / 4.0 - 6.0, 76.0));
                if arrastre.is_some() {
                    let encima = zona.contains(puntero);
                    if encima {
                        ui.painter().rect_filled(zona, 6.0, Color32::from_rgba_unmultiplied(255, 196, 64, 40));
                    }
                    ui.painter().rect_stroke(zona, 6.0, Stroke::new(if encima { 3.0_f32 } else { 1.2_f32 }, if encima { Color32::from_rgb(255, 196, 64) } else { Color32::from_rgba_unmultiplied(255, 196, 64, 110) }), egui::StrokeKind::Inside);
                    ui.painter().text(zona.center_top() + vec2(0.0, 5.0), Align2::CENTER_CENTER, if encima { tr!("SOLTAR", "DROP") } else { ["A", "B", "C"][capa] }, skin::f_cond(10.0), Color32::from_rgb(255, 196, 64));
                }
                // Soltar un sonido sobre el pote lo carga en esa capa.
                if let Some(a) = &arrastre {
                    if ui.input(|i| i.pointer.any_released()) && a.motor == m && zona.contains(puntero) {
                        soltar_sonido_en_capa(setter, p, hub, a, capa);
                        fijar_capa_sel(&ctx, capa);
                    }
                }
                // Clic derecho sobre una capa B o C la vacía.
                if capa > 0 && est.ficha.is_some() && ui.input(|i| i.pointer.secondary_clicked()) && zona.contains(puntero) {
                    hub.quitar_capa(m, capa);
                    if let Ok(mut g) = guardado_capa(p, m, capa).lock() {
                        g.clear();
                    }
                }
            }
        } else {
            for (i, (param, m)) in [(&p.organ_level, engine::MotorSel::Organ), (&p.piano_level, engine::MotorSel::Piano), (&p.strings_level, engine::MotorSel::Sample)].into_iter().enumerate() {
                let est = hub.estado(m);
                let nombre = if usa_biblioteca(p, m) && !est.nombre.is_empty() { corto(&est.nombre) } else { nombre_motor(p, m).to_string() };
                knob_n(ui, setter, param, &nombre, centro(i), 30.0, false, true);
            }
        }
        // MIX: recorre normal → capas del Piano → capas del Sample → normal.
        tip(ui, tr!("MIX: el MIXER pasa a las capas A/B/C del Piano, después a las del Sample y vuelve al normal. También pasa solo cuando arrastrás un sonido del LCD: soltalo sobre un pote para cargarlo en esa capa (A es la del panel). Clic derecho en B o C la vacía.", "MIX: the MIXER goes to the Piano A/B/C layers, then to the Sample ones and back to normal. It also happens when you drag a sound from the LCD: drop it on a knob to load it into that layer (A is the panel's). Right click on B or C empties it."));
        let boton = pill(ui, Rect::from_center_size(pos2(mix.right() - 24.0, mix.top() + 10.0), vec2(30.0, 13.0)), if vista == 0 { Pill::Gris } else { Pill::Crema });
        rotulo(ui, pos2(mix.right() - 24.0, mix.top() + 10.0), Align2::CENTER_CENTER, "MIX", 9.0, if vista == 0 { SERIGRAFIA } else { TINTA_OSCURA });
        if boton.clicked() {
            let nueva = (vista + 1) % 4;
            fijar_mix_vista(&ctx, nueva);
            fijar_capa_sel(&ctx, 0);
            // Con un motor en capas, el LCD muestra su lista para elegir ahí los sonidos.
            if let Some(m) = motor_de_vista(nueva) {
                fijar_foco(&ctx, Some(m));
                fijar_expandido(&ctx, false);
            }
        }
        // Mientras se arrastra: cable desde la fila del LCD hasta el mouse, mano que agarra y cartel TRASLADANDO.
        if let (Some(a), Some(pos)) = (&arrastre, ui.input(|i| i.pointer.hover_pos())) {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            let capa = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("nordicoe-fantasma")));
            let (ini, fin) = (a.origen, pos);
            // Cable con una curva que cuelga, como un patch de sintetizador modular.
            let cuelga = ((fin - ini).length() * 0.25).clamp(10.0, 60.0);
            let (c1, c2) = (ini + vec2(40.0, cuelga), fin + vec2(-40.0, cuelga));
            let color = Color32::from_rgb(255, 196, 64);
            capa.add(egui::epaint::CubicBezierShape::from_points_stroke([ini, c1, c2, fin], false, Color32::TRANSPARENT, Stroke::new(5.0_f32, Color32::from_black_alpha(150))));
            capa.add(egui::epaint::CubicBezierShape::from_points_stroke([ini, c1, c2, fin], false, Color32::TRANSPARENT, Stroke::new(2.5_f32, color)));
            capa.circle_filled(ini, 4.5, color);
            capa.circle_stroke(ini, 4.5, Stroke::new(1.0_f32, Color32::BLACK));
            capa.circle_filled(fin, 6.0, color);
            capa.circle_stroke(fin, 6.0, Stroke::new(1.5_f32, Color32::BLACK));
            let r = Rect::from_min_size(pos + vec2(14.0, 10.0), vec2(176.0, 30.0));
            capa.rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(0, 0, 0, 220));
            capa.rect_stroke(r, 5.0, Stroke::new(1.5_f32, color), egui::StrokeKind::Inside);
            capa.text(r.left_top() + vec2(8.0, 4.0), Align2::LEFT_TOP, tr!("TRASLADANDO ▸ soltalo en un pote", "DRAGGING ▸ drop it on a knob"), skin::f_cond(9.5), color);
            capa.text(r.left_top() + vec2(8.0, 16.0), Align2::LEFT_TOP, a.nombre.chars().take(28).collect::<String>(), skin::f_cond(11.5), CREMA);
            ctx.request_repaint();
        }
        // ── Cuarta perilla del MIXER: AUTO GAIN (iguala el volumen entre sonidos). ──
        tip(ui, tr!("AUTO GAIN: iguala el volumen entre sonidos. A la izquierda está apagado; al subirla, el instrumento lleva con calma lo que toca hacia ese nivel (sube lo flojo y baja lo fuerte, hasta ±18 dB). Mientras no tocás nada la ganancia se queda quieta. Arriba se ve cuánto está aplicando.", "AUTO GAIN: evens out volume between sounds. Off at the left; raising it, the instrument gently brings what it plays towards that level (lifts quiet, lowers loud, up to ±18 dB). While you are not playing the gain stays still. Above you see how much is applied."));
        knob_n(ui, setter, &p.auto_gain, "AUTO GAIN", centro(3), 30.0, false, true);
        let ag = keys.auto_gain_cdb.load(Ordering::Relaxed) as f32 / 100.0;
        let ag_txt = if p.auto_gain.value() <= 0.001 { "OFF".to_string() } else { format!("{ag:+.1} dB") };
        rotulo(ui, pos2(centro(3).x, mix.top() + 12.0), Align2::CENTER_CENTER, &ag_txt, 9.0, Color32::from_rgb(255, 214, 90));

        // ── Efectos por columnas: EFFECT 1, EFFECT 2, SPKR / COMP, DELAY y REVERB (roja), como en el Nord. ──
        let sep = 4.0;
        let ancho = (c.width() - 4.0 * sep) / 5.0;
        let top = c.top() + 106.0;
        let alto = c.bottom() - top;
        let col = |i: usize| Rect::from_min_size(pos2(c.left() + i as f32 * (ancho + sep), top), vec2(ancho, alto));
        let ctx = ui.ctx().clone();

        // EFFECT 1: PAN1 PAN2 TREM1 TREM2 WAH RM.
        let r = col(0);
        caja_negra(ui, r, "EFFECT 1", false);
        knob_n(ui, setter, &p.fx1_rate, "", pos2(r.center().x, r.top() + 46.0), 30.0, false, true);
        tip(ui, tr!("SPEED de EFFECT 1: velocidad del autopan, del trémolo o del wah; en RM, la frecuencia de la portadora.", "EFFECT 1 SPEED: speed of the autopan, tremolo or wah; in RM, the carrier frequency."));
        selector_tipo(ui, setter, &p.fx1_kind, r.center().x, r.top() + 86.0, [(0, "PAN1", 1, "PAN2"), (3, "TREM2", 4, "WAH"), (2, "TREM1", 5, "RM")]);
        if fila_led(ui, r.left() + 8.0, r.top() + 154.0, r.width() - 8.0, p.fx1_ctrl.value(), false, "CTRLPED").clicked() {
            set_bool(setter, &p.fx1_ctrl, !p.fx1_ctrl.value());
        }
        bloque_fuente(ui, setter, &p.fx1_on, Some(&p.fx1_src), r);

        // EFFECT 2: FLANG PHAS1 PHAS2 CHOR1 CHOR2 VIBE.
        let r = col(1);
        caja_negra(ui, r, "EFFECT 2", false);
        knob_n(ui, setter, &p.fx2_rate, "", pos2(r.center().x, r.top() + 46.0), 30.0, false, true);
        tip(ui, tr!("SPEED de EFFECT 2: velocidad del flanger, el faser, el coro o el vibe.", "EFFECT 2 SPEED: speed of the flanger, phaser, chorus or vibe."));
        selector_tipo(ui, setter, &p.fx2_kind, r.center().x, r.top() + 86.0, [(0, "FLANG", 3, "CHOR1"), (2, "PHAS2", 4, "CHOR2"), (1, "PHAS1", 5, "VIBE")]);
        tip(ui, tr!("DEEP: el efecto actúa con más profundidad (más realimentación en flanger y faser, más barrido en coro y vibe).", "DEEP: the effect acts deeper (more feedback on flanger and phaser, more sweep on chorus and vibe)."));
        if fila_led(ui, r.left() + 8.0, r.top() + 154.0, r.width() - 8.0, p.fx2_deep.value(), false, "DEEP").clicked() {
            set_bool(setter, &p.fx2_deep, !p.fx2_deep.value());
        }
        bloque_fuente(ui, setter, &p.fx2_on, Some(&p.fx2_src), r);

        // SPKR / COMP: ampli y parlante (TWIN, JC, SMALL), con el Leslie y el compresor al costado.
        let r = col(2);
        caja_negra(ui, r, "SPKR / COMP", false);
        knob_n(ui, setter, &p.drv_drive, "", pos2(r.center().x, r.top() + 46.0), 30.0, false, true);
        tip(ui, tr!("DRIVE / COMP: cuánto se empuja el ampli (y, con COMP encendido, cuánto comprime). TONE y LEVEL del ampli están en el MENU.", "DRIVE / COMP: how hard the amp is pushed (and, with COMP on, how much it compresses). The amp TONE and LEVEL are in the MENU."));
        led(ui, pos2(r.left() + 9.0, r.top() + 80.0), p.drv_on.value(), true);
        rotulo(ui, pos2(r.center().x + 3.0, r.top() + 80.0), Align2::CENTER_CENTER, "DRIVE/COMP", 8.5, SERIGRAFIA);
        for (i, (k, t)) in [(0, "TWIN"), (1, "JC"), (2, "SMALL")].into_iter().enumerate() {
            let y = r.top() + 96.0 + i as f32 * 15.0;
            tip(ui, match k {
                0 => tr!("TWIN: ampli de válvulas limpio, grande y con cuerpo.", "TWIN: clean, big, full-bodied tube amp."),
                1 => tr!("JC: ampli de transistores limpio y brillante (el del chorus de los 80).", "JC: clean, bright solid-state amp (the 80s chorus one)."),
                _ => tr!("SMALL: ampli chico, más cerrado y con medios.", "SMALL: small amp, more closed and with mids."),
            });
            if fila_led(ui, r.left() + 3.0, y, 38.0, p.amp_kind.value() == k, false, t).clicked() {
                set_int(setter, &p.amp_kind, k);
            }
        }
        // ROTARY: el Leslie del módulo Hammond (el mismo, con su velocidad de la caja ROTARY de la izquierda) sobre las fuentes P / S de esta columna.
        let chip = Rect::from_center_size(pos2(r.right() - 15.5, r.top() + 98.0), vec2(28.0, 12.0));
        if chip_toggle(ui, chip, "ROTARY", p.amp_rot.value(), tr!("ROTARY: usa el Leslie del órgano (el mismo, con su velocidad: caja ROTARY de la izquierda y rueda de modulación) también sobre el piano y/o el sample, según los O / P / S de esta columna (el órgano ya lo tiene en su módulo). Con ROTARY encendido la columna no usa el ampli TWIN / JC / SMALL.", "ROTARY: uses the organ Leslie (the same one, with its speed: ROTARY box on the left and mod wheel) also on the piano and/or sample, according to the O / P / S of this column (the organ already has it in its module). With ROTARY on, the column does not use the TWIN / JC / SMALL amp.")) {
            let enc = !p.amp_rot.value();
            set_bool(setter, &p.amp_rot, enc);
            if enc && p.rotary.value() == RotaryChoice::Off {
                set_enum(setter, &p.rotary, RotaryChoice::Slow);
            }
        }
        let chip = Rect::from_center_size(pos2(r.right() - 15.5, r.top() + 113.0), vec2(28.0, 12.0));
        if chip_toggle(ui, chip, "COMP", p.amp_comp.value(), tr!("COMP: compresor, que usa la misma perilla DRIVE / COMP para decidir cuánto comprime.", "COMP: compressor, which uses the same DRIVE / COMP knob to decide how much to compress.")) {
            set_bool(setter, &p.amp_comp, !p.amp_comp.value());
        }
        let tipos = ["TWIN", "JC", "SMALL"];
        tip(ui, &trf!("Cambia de ampli: {}.", "Changes amp: {}.", tipos.join(" → ")));
        if pill(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 150.0), vec2(40.0, 16.0)), Pill::Negro).clicked() {
            set_int(setter, &p.amp_kind, (p.amp_kind.value() + 1) % 3);
        }
        bloque_fuente(ui, setter, &p.drv_on, Some(&p.amp_src), r);

        // DELAY: DRY / WET, FEEDBACK (3 niveles), TEMPO TAP y PING PONG.
        let r = col(3);
        caja_negra(ui, r, "DELAY", false);
        knob_n(ui, setter, &p.delay_mix, "", pos2(r.center().x, r.top() + 46.0), 30.0, false, true);
        rotulo(ui, pos2(r.left() + 13.0, r.top() + 75.0), Align2::CENTER_CENTER, "DRY", 8.5, SERIGRAFIA);
        rotulo(ui, pos2(r.right() - 13.0, r.top() + 75.0), Align2::CENTER_CENTER, "WET", 8.5, SERIGRAFIA);
        let niveles = [0.25f32, 0.45, 0.65];
        let fb = p.delay_feedback.value();
        let nivel_fb = niveles.iter().enumerate().min_by(|a, b| (a.1 - fb).abs().total_cmp(&(b.1 - fb).abs())).map(|(i, _)| i).unwrap_or(0);
        rotulo(ui, pos2(r.center().x, r.top() + 84.0), Align2::CENTER_CENTER, "FEEDBACK", 8.5, SERIGRAFIA);
        tip(ui, tr!("FEEDBACK: cuántas veces se repite el eco. Cada toque pasa al siguiente de 3 niveles (1, 2, 3).", "FEEDBACK: how many times the echo repeats. Each press moves to the next of 3 levels (1, 2, 3)."));
        if pill(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 97.0), vec2(48.0, 15.0)), Pill::Negro).clicked() {
            set_f(setter, &p.delay_feedback, niveles[(nivel_fb + 1) % 3]);
        }
        for i in 0..3 {
            let x = r.center().x - 17.0 + i as f32 * 17.0;
            led(ui, pos2(x, r.top() + 112.0), nivel_fb == i, false);
            rotulo(ui, pos2(x + 7.0, r.top() + 112.0), Align2::LEFT_CENTER, &(i + 1).to_string(), 8.5, SERIGRAFIA);
        }
        // TEMPO TAP: el tiempo del eco es el promedio de los últimos toques; el LED late a ese ritmo.
        let ahora = ui.input(|i| i.time);
        let tiempo = p.delay_time.value().max(0.05) as f64;
        led(ui, pos2(r.left() + 9.0, r.top() + 124.0), (ahora % tiempo) < 0.09, false);
        rotulo(ui, pos2(r.center().x + 6.0, r.top() + 124.0), Align2::CENTER_CENTER, "TEMPO TAP", 8.5, SERIGRAFIA);
        tip(ui, tr!("TEMPO TAP: tocá al ritmo que quieras (2 o más veces): el tiempo del eco se iguala al intervalo. El LED late con el tempo. El tiempo también se ajusta fino en el MENU.", "TEMPO TAP: tap the rhythm you want (2 or more times): the echo time matches the interval. The LED beats with the tempo. Time can also be fine adjusted in the MENU."));
        if pill(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 137.0), vec2(48.0, 15.0)), Pill::Negro).clicked() {
            let id = egui::Id::new("nordicoe-tap");
            let mut taps: Vec<f64> = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
            if taps.last().is_some_and(|t| ahora - t > 2.0) {
                taps.clear();
            }
            taps.push(ahora);
            if taps.len() > 5 {
                taps.remove(0);
            }
            if taps.len() >= 2 {
                let media = (taps[taps.len() - 1] - taps[0]) / (taps.len() - 1) as f64;
                set_f(setter, &p.delay_time, media.clamp(0.05, 1.0) as f32);
            }
            ctx.data_mut(|d| d.insert_temp(id, taps));
        }
        tip(ui, tr!("PING PONG: cada repetición rebota entre el canal izquierdo y el derecho; apagado, el eco queda en el canal de origen.", "PING PONG: each repeat bounces between left and right channels; off, the echo stays on its source channel."));
        if fila_led(ui, r.left() + 4.0, r.top() + 153.0, r.width() - 4.0, p.delay_pp.value(), false, "PING PONG").clicked() {
            set_bool(setter, &p.delay_pp, !p.delay_pp.value());
        }
        bloque_fuente(ui, setter, &p.delay_on, Some(&p.delay_src), r);

        // REVERB (caja roja): DRY / WET, HALL / STAGE / ROOM y BRIGHT; ON y PANIC.
        let r = col(4);
        caja_negra(ui, r, "REVERB", true);
        knob_n(ui, setter, &p.rev_mix, "", pos2(r.center().x, r.top() + 46.0), 30.0, false, true);
        rotulo(ui, pos2(r.left() + 13.0, r.top() + 75.0), Align2::CENTER_CENTER, "DRY", 8.5, SERIGRAFIA);
        rotulo(ui, pos2(r.right() - 13.0, r.top() + 75.0), Align2::CENTER_CENTER, "WET", 8.5, SERIGRAFIA);
        for (i, (k, t)) in [(2, "HALL"), (1, "STAGE"), (0, "ROOM")].into_iter().enumerate() {
            tip(ui, match k {
                2 => tr!("HALL: sala de conciertos, cola larga.", "HALL: concert hall, long tail."),
                1 => tr!("STAGE: escenario, cola media.", "STAGE: stage, medium tail."),
                _ => tr!("ROOM: cuarto chico, cola corta.", "ROOM: small room, short tail."),
            });
            if fila_led(ui, r.left() + 8.0, r.top() + 93.0 + i as f32 * 15.0, r.width() - 8.0, p.rev_tipo.value() == k, false, t).clicked() {
                set_int(setter, &p.rev_tipo, k);
            }
        }
        tip(ui, tr!("Cambia el tipo de reverb: HALL → STAGE → ROOM.", "Changes the reverb type: HALL → STAGE → ROOM."));
        if pill(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 150.0), vec2(40.0, 16.0)), Pill::Gris).clicked() {
            let v = p.rev_tipo.value();
            set_int(setter, &p.rev_tipo, if v == 0 { 2 } else { v - 1 });
        }
        tip(ui, tr!("BRIGHT: la cola del reverb conserva más agudos.", "BRIGHT: the reverb tail keeps more treble."));
        if fila_led(ui, r.left() + 8.0, r.top() + 170.0, r.width() - 8.0, p.rev_bright.value(), false, "BRIGHT").clicked() {
            set_bool(setter, &p.rev_bright, !p.rev_bright.value());
        }
        led(ui, pos2(r.left() + 10.0, r.bottom() - 46.0), p.rev_on.value(), true);
        rotulo(ui, pos2(r.left() + 17.0, r.bottom() - 46.0), Align2::LEFT_CENTER, "ON", 8.5, SERIGRAFIA);
        tip(ui, tr!("ON / OFF del reverb.", "Reverb ON / OFF."));
        if pill(ui, Rect::from_center_size(pos2(r.center().x, r.bottom() - 30.0), vec2(42.0, 20.0)), Pill::Gris).clicked() {
            set_bool(setter, &p.rev_on, !p.rev_on.value());
        }
        let panico = Rect::from_center_size(pos2(r.center().x, r.bottom() - 12.0), vec2(r.width() - 6.0, 14.0));
        let resp = ui.interact(panico, egui::Id::new("nordicoe-panic"), Sense::click()).ayuda(tr!("PANIC: corta todas las notas colgadas y vacía las colas de los efectos.", "PANIC: stops all hanging notes and empties the effect tails."));
        rotulo(ui, panico.center(), Align2::CENTER_CENTER, "PANIC", 9.5, if resp.hovered() { Color32::WHITE } else { SERIGRAFIA });
        if resp.clicked() {
            keys.panic.store(true, Ordering::Relaxed);
        }
    }

    /// Selector de seis tipos (dos columnas de tres, con flechas entre medio) de EFFECT 1 y EFFECT 2.
    fn selector_tipo(ui: &mut egui::Ui, setter: &ParamSetter, kind: &IntParam, cx: f32, y0: f32, filas: [(i32, &str, i32, &str); 3]) {
        let v = kind.value();
        for (i, (a, ta, b, tb)) in filas.into_iter().enumerate() {
            let y = y0 + i as f32 * 14.0;
            for (lado, (k, t)) in [(a, ta), (b, tb)].into_iter().enumerate() {
                let izq = lado == 0;
                let rect = if izq { Rect::from_min_max(pos2(cx - 35.0, y - 7.0), pos2(cx - 0.5, y + 7.0)) } else { Rect::from_min_max(pos2(cx + 0.5, y - 7.0), pos2(cx + 35.0, y + 7.0)) };
                let resp = ui.interact(rect, egui::Id::new(("fxsel", kind.name(), k)), Sense::click()).ayuda(info_fila(t));
                let sel = v == k;
                flecha(ui, pos2(cx + if izq { -4.0 } else { 4.0 }, y), !izq, sel);
                let col = if sel { SERIGRAFIA } else { Color32::from_rgb(176, 176, 170) };
                ui.painter().text(pos2(cx + if izq { -9.0 } else { 9.0 }, y), if izq { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, t, skin::f_cond(8.5), col);
                if resp.clicked() {
                    set_int(setter, kind, k);
                }
            }
        }
        // El botón de abajo recorre los seis.
        tip(ui, tr!("Pasa al siguiente efecto de la lista.", "Moves to the next effect in the list."));
        if pill(ui, Rect::from_center_size(pos2(cx, y0 + 46.0), vec2(40.0, 16.0)), Pill::Negro).clicked() {
            set_int(setter, kind, (v + 1) % 6);
        }
    }

    /// Chip de texto con LED (los rótulos ROTARY y COMP de SPKR / COMP). Devuelve `true` si se tocó.
    fn chip_toggle(ui: &mut egui::Ui, r: Rect, texto: &str, on: bool, ayuda: &str) -> bool {
        let resp = ui.interact(r, egui::Id::new(("chip", texto)), Sense::click()).ayuda(ayuda);
        ui.painter().rect_filled(r, 6.0, if on { Color32::from_rgb(56, 18, 20) } else { Color32::from_rgb(30, 30, 33) });
        ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0_f32, if on { Color32::from_rgb(255, 64, 44) } else { Color32::from_rgb(70, 70, 74) }), egui::StrokeKind::Inside);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, texto, skin::f_cond(8.0), if on { SERIGRAFIA } else { Color32::from_rgb(176, 176, 170) });
        resp.clicked()
    }

    /// Parte baja de una columna de efecto: fuentes O / P / S, el botón ON / OFF y SOURCE (que recorre O → P → S → todas).
    fn bloque_fuente(ui: &mut egui::Ui, setter: &ParamSetter, on: &BoolParam, src: Option<&IntParam>, r: Rect) {
        let activo = on.value();
        if let Some(src) = src {
            let v = src.value();
            for (i, letra) in ["O", "P", "S"].into_iter().enumerate() {
                let bit = 1 << i;
                let x = r.left() + 11.0 + i as f32 * 22.0;
                let y = r.bottom() - 58.0;
                let rect = Rect::from_min_max(pos2(x - 6.0, y - 7.0), pos2(x + 15.0, y + 7.0));
                let resp = ui.interact(rect, egui::Id::new(("ops", src.name(), i)), Sense::click()).ayuda(tr!("O = órgano, P = piano, S = sample: el efecto actúa solo sobre las fuentes encendidas. Con el efecto apagado los LED no se encienden.", "O = organ, P = piano, S = sample: the effect acts only on the sources that are on. With the effect off the LEDs do not light."));
                led(ui, pos2(x, y), activo && v & bit != 0, false);
                ui.painter().text(pos2(x + 6.0, y), Align2::LEFT_CENTER, letra, skin::f_cond(9.5), if v & bit != 0 { SERIGRAFIA } else { Color32::from_rgb(150, 150, 146) });
                if resp.clicked() {
                    let nuevo = v ^ bit;
                    set_int(setter, src, if nuevo == 0 { v } else { nuevo });
                }
            }
        }
        rotulo(ui, pos2(r.left() + 8.0, r.bottom() - 36.0), Align2::CENTER_CENTER, "ON", 8.5, SERIGRAFIA);
        rotulo(ui, pos2(r.left() + 8.0, r.bottom() - 26.0), Align2::CENTER_CENTER, "OFF", 8.5, SERIGRAFIA);
        tip(ui, tr!("ON / OFF de la columna.", "Column ON / OFF."));
        if pill(ui, Rect::from_center_size(pos2(r.center().x + 8.0, r.bottom() - 30.0), vec2(40.0, 20.0)), Pill::Gris).clicked() {
            set_bool(setter, on, !on.value());
        }
        let etiqueta = Rect::from_center_size(pos2(r.center().x, r.bottom() - 12.0), vec2(r.width() - 6.0, 14.0));
        let resp = ui.interact(etiqueta, egui::Id::new(("source", on.name())), Sense::click()).ayuda(tr!("SOURCE: recorre las fuentes del efecto: órgano → piano → sample → las tres.", "SOURCE: goes through the effect sources: organ → piano → sample → all three."));
        rotulo(ui, etiqueta.center(), Align2::CENTER_CENTER, "SOURCE", 9.5, if resp.hovered() { Color32::WHITE } else { SERIGRAFIA });
        if resp.clicked() {
            if let Some(src) = src {
                let v = src.value();
                set_int(setter, src, match v {
                    1 => 2,
                    2 => 4,
                    4 => 7,
                    _ => 1,
                });
            }
        }
    }

    // ───────────────────────── PIANO ─────────────────────────

    fn seccion_piano(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
        let c = ui.max_rect();
        modulo(ui, c, "PIANO", Some(vec2(c.width(), 74.0)));
        placa_canal(ui, setter, p, engine::MotorSel::Piano, c, c.width());
        let epiano = p.piano_sel.value() == PianoChoice::EPiano;
        let x = c.left() + 6.0;
        let y = botones_octava(ui, setter, p, engine::MotorSel::Piano, x, c.top() + 98.0);
        en(ui, Rect::from_min_size(pos2(x, y + 6.0), vec2(60.0, 52.0)), |ui| caja_biblioteca(ui, setter, hub, engine::MotorSel::Piano, &p.piano_sf2, 58.0, None, 26.0));
        if fila_led(ui, x + 1.0, y + 74.0, 62.0, p.pn_long_release.value(), false, "LONG REL").clicked() {
            set_bool(setter, &p.pn_long_release, !p.pn_long_release.value());
        }
        if epiano {
            for (i, (v, t)) in [(EpKind::Rhodes, "RHODES"), (EpKind::Wurlitzer, "WURLY")].into_iter().enumerate() {
                if fila_led(ui, x + 1.0, y + 94.0 + i as f32 * 14.0, 62.0, p.ep_kind.value() == v, false, t).clicked() {
                    set_enum(setter, &p.ep_kind, v);
                }
            }
        }
        let tipos = [(PianoChoice::EPiano, "E PIANO"), (PianoChoice::Clav, "CLAV"), (PianoChoice::Upright, "UPRIGHT"), (PianoChoice::Grand, "GRAND")];
        let xl = c.left() + 76.0;
        rotulo(ui, pos2(xl + 34.0, c.top() + 246.0), Align2::CENTER_CENTER, "PIANO SELECT", 9.0, SERIGRAFIA);
        // Si hay una biblioteca cargada, el LED azul marca su clase (GRAND, E-PIANO…); si no, el LED común marca la elegida.
        let clase_lib = hub.clase_activa(engine::MotorSel::Piano);
        for (i, (v, t)) in tipos.iter().enumerate() {
            let y_fila = c.top() + 262.0 + i as f32 * 15.0;
            let es_clase = clase_lib.as_deref().is_some_and(|k| k == t.replace(' ', "-"));
            let on = clase_lib.is_none() && p.piano_sel.value() == *v;
            if fila_led(ui, xl, y_fila, 68.0, on, false, t).clicked() {
                set_enum(setter, &p.piano_sel, *v);
            }
            if es_clase {
                led_color(ui, pos2(xl + 5.0, y_fila), 3);
            }
        }
        let (x1, x2) = (c.left() + 88.0, c.left() + 124.0);
        knob_n(ui, setter, &p.pn_bright, "BRIGHT", pos2(x1, c.top() + 118.0), 28.0, false, false);
        if epiano {
            knob_n(ui, setter, &p.ep_trem_depth, "TREM", pos2(x2, c.top() + 118.0), 28.0, false, false);
            knob_n(ui, setter, &p.ep_trem_rate, "RATE", pos2(x1, c.top() + 180.0), 28.0, false, false);
        } else {
            knob_n(ui, setter, &p.pn_sustain, "DECAY", pos2(x2, c.top() + 118.0), 28.0, false, false);
            knob_n(ui, setter, &p.pn_string_res, "STR RES", pos2(x1, c.top() + 180.0), 28.0, false, false);
        }
        knob_n(ui, setter, &p.pn_touch, "TOUCH", pos2(x2, c.top() + 180.0), 28.0, false, false);
        let editando = foco_crudo(ui.ctx()) == 5;
        tip(ui, tr!("EDIT: el LCD pasa a ser el editor de sonido del piano (filtro, saturación, trémolo/autopan, coro, EQ). Sirve para Rhodes, Wurlitzer, pianos y cualquier biblioteca. La última página guarda con nombre y categoría.", "EDIT: the LCD becomes the piano sound editor (filter, saturation, tremolo/autopan, chorus, EQ). Works for Rhodes, Wurlitzer, pianos and any library. The last page saves with name and category."));
        let r_edit = pill(ui, Rect::from_min_size(pos2(c.left() + 101.0, c.top() + 224.0), vec2(22.0, 13.0)), if editando { Pill::Crema } else { Pill::Gris });
        rotulo(ui, pos2(c.left() + 126.0, c.top() + 230.5), Align2::LEFT_CENTER, "EDIT", 9.5, SERIGRAFIA);
        let (sonido, banco) = perilla_select(ui, engine::MotorSel::Piano, pos2(c.left() + 87.0, c.top() + 230.0), 22.0, tr!("PIANO SELECT: girar pasa de sonido; clic pasa de banco (clic derecho: el anterior).", "PIANO SELECT: turning changes sound; click changes bank (right click: previous)."));
        if sonido != 0 || banco != 0 {
            pasar_sonido(ui.ctx(), hub, engine::MotorSel::Piano, sonido, banco);
        }
        if r_edit.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), if editando { -1_i32 } else { 5 }));
        }
        user_panel(ui, setter, p, hub, PanelUser::Piano, c.left() + 6.0, c.top() + 272.0);
    }

    // ───────────────────────── MENÚ (ajustes finos y bibliotecas) ─────────────────────────

    fn menu(ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
        let id = egui::Id::new("nordicoe-menu");
        let mut abierto = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if !abierto {
            return;
        }
        egui::Window::new("MENU").collapsible(false).resizable(false).open(&mut abierto).default_pos(pos2(620.0, 140.0)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            sub_title(ui, "ORGAN · TONEWHEEL");
            mini_slider(ui, setter, "KEY CLICK", &p.click);
            mini_slider(ui, setter, "LEAKAGE", &p.leakage);
            ui.add_space(4.0);
            sub_title(ui, "ORGAN · ROTARY");
            mini_slider(ui, setter, "DRY LEAK", &p.leslie_dry);
            mini_slider(ui, setter, "HORN EQ", &p.leslie_horn_eq);
            ui.horizontal(|ui| {
                knob(ui, setter, &p.leslie_spread, "SPREAD");
                knob(ui, setter, &p.leslie_doppler, "DOPPLER");
            });
            ui.add_space(4.0);
            sub_title(ui, "EQUALIZER");
            mini_slider(ui, setter, "BASS", &p.eq_bass);
            mini_slider(ui, setter, "TREBLE", &p.eq_treble);
            ui.add_space(4.0);
            sub_title(ui, "MIDI LEARN");
            let apr = p.apr.clone();
            ui.horizontal(|ui| {
                if small_button_w(ui, if apr.encendido() { "LEARN: ON" } else { "LEARN: OFF" }, 90.0, apr.encendido()).clicked() {
                    apr.alternar();
                }
                if small_button_w(ui, tr!("BORRAR TODO", "CLEAR ALL"), 90.0, false).clicked() {
                    apr.borrar_todo();
                }
            });
            let msg = apr.mensaje.lock().map(|m| m.clone()).unwrap_or_default();
            if !msg.is_empty() {
                ui.label(egui::RichText::new(msg).font(skin::f_cond(11.5)).color(Color32::from_rgb(255, 214, 40)));
            }
            for l in apr.lista() {
                ui.label(egui::RichText::new(l).font(skin::f_cond(11.0)).color(DIM));
            }
            ui.add_space(4.0);
            sub_title(ui, tr!("BIBLIOTECAS", "LIBRARIES"));
            let esc = hub.escaneo();
            ui.label(egui::RichText::new(trf!("{} bibliotecas · {} sin clasificar · {} fuera de alcance", "{} libraries · {} unclassified · {} out of scope", esc.fichas.len(), esc.pendientes, esc.afuera)).font(skin::f_cond(12.0)).color(DIM));
            ui.label(egui::RichText::new(trf!("Carpeta de configuración: {}", "Settings folder: {}", hub.dir_config().display())).font(skin::f_cond(11.0)).color(DIM));
            if small_button_w(ui, if hub.escaneando() { "ESCANEANDO…" } else { tr!("ESCANEAR CARPETAS", "SCAN FOLDERS") }, 150.0, false).clicked() {
                hub.escanear();
            }
        });
        ctx.data_mut(|d| d.insert_temp(id, abierto));
    }

    // ── controles ──






    /// Botón chico de tu render: gris claro si está elegido, negro si no.
    fn small_button_w(ui: &mut egui::Ui, label: &str, width: f32, active: bool) -> egui::Response {
        let sk = skin::obtener(ui.ctx());
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click());
        let painter = ui.painter();
        let r = if resp.is_pointer_button_down_on() { rect.translate(vec2(0.0, 1.0)) } else { rect };
        skin::imagen_9(painter, if active { &sk.btn_gris } else { &sk.btn_negro_chico }, r, 10.0, 4.0, Color32::WHITE);
        painter.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(11.0), if active { Color32::from_gray(25) } else { Color32::from_gray(190) });
        resp
    }



    fn mini_slider(ui: &mut egui::Ui, setter: &ParamSetter, label: &str, param: &FloatParam) {
        ui.label(egui::RichText::new(label).size(10.0).color(DIM));
        ui.add(widgets::ParamSlider::for_param(param, setter).with_width(70.0));
    }


    // ── teclado ──

    fn is_black(note: u8) -> bool {
        matches!(note % 12, 1 | 3 | 6 | 8 | 10)
    }

    /// Teclado de 61 notas: clic o arrastre para tocar (más abajo en la tecla = más fuerte);
    /// también se encienden las teclas que llegan por MIDI.
    fn keyboard(ui: &mut egui::Ui, keys: &Keys) {
        let white_count = (FIRST_KEY..=LAST_KEY).filter(|n| !is_black(*n)).count();
        let width = ui.available_width();
        let alto = ui.available_height().min(width * 212.0 / 1306.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, alto), Sense::click_and_drag());
        debug_assert_eq!(white_count + 1, teclado73::BLANCAS.len());
        let bh = rect.height() * teclado73::ALTO_NEGRA;
        let en_x = |f: f32| rect.left() + f * rect.width();

        // Geometría de cada tecla: las posiciones reales medidas sobre la foto (en un piano las negras no están centradas).
        let (mut white_idx, mut black_idx) = (0usize, 0usize);
        let mut layout: Vec<(u8, Rect, bool)> = Vec::new();
        for n in FIRST_KEY..=LAST_KEY {
            if is_black(n) {
                let (centro, ancho) = teclado73::NEGRAS[black_idx];
                layout.push((n, Rect::from_min_max(pos2(en_x(centro - ancho / 2.0), rect.top()), pos2(en_x(centro + ancho / 2.0), rect.top() + bh)), true));
                black_idx += 1;
            } else {
                let (x0, x1) = (en_x(teclado73::BLANCAS[white_idx]), en_x(teclado73::BLANCAS[white_idx + 1]));
                layout.push((n, Rect::from_min_max(pos2(x0, rect.top()), pos2(x1, rect.bottom())), false));
                white_idx += 1;
            }
        }

        // Entrada del mouse: primero las negras (están encima).
        let id = ui.id().with("kbd-current");
        let current: i32 = ui.data(|d| d.get_temp::<i32>(id)).unwrap_or(-1);
        let pressing = resp.dragged() || resp.is_pointer_button_down_on();
        let mut target: Option<(u8, u8)> = None;
        if pressing {
            if let Some(pos) = resp.interact_pointer_pos().or(resp.hover_pos()) {
                let hit = layout.iter().filter(|k| k.2).chain(layout.iter().filter(|k| !k.2)).find(|k| k.1.contains(pos));
                if let Some((n, r, _)) = hit {
                    let t = ((pos.y - r.top()) / r.height()).clamp(0.0, 1.0);
                    target = Some((*n, (40.0 + 87.0 * t) as u8));
                }
            }
        }
        let target_note = target.map_or(-1, |t| t.0 as i32);
        if target_note != current {
            if current >= 0 {
                keys.vel[current as usize].store(0, Ordering::Relaxed);
            }
            if let Some((n, v)) = target {
                keys.vel[n as usize].store(v, Ordering::Relaxed);
            }
            ui.data_mut(|d| d.insert_temp(id, target_note));
        }

        // Dibujo: la foto del teclado de tu render y, encima, lo que está apretado.
        let sk = skin::obtener(ui.ctx());
        let painter = ui.painter();
        painter.rect_filled(rect.expand2(vec2(2.0, 2.0)), 2.0, Color32::from_rgb(22, 8, 8));
        skin::imagen(painter, &sk.teclado73, rect, Color32::WHITE);
        // Tecla apretada como en los renders: suave, apenas se acorta; fuerte, además queda en sombra.
        let fuerza = |n: u8| match keys.lit[n as usize].load(Ordering::Relaxed) {
            0 => None,
            v => Some(v as f32 / 127.0),
        };
        let hueco = Color32::from_rgb(22, 8, 8);
        for (i, (n, r, black)) in layout.iter().enumerate() {
            let Some(f) = fuerza(*n).filter(|_| !*black) else { continue };
            let tinte = Color32::from_white_alpha((70.0 + 185.0 * f) as u8);
            let izq = if i > 0 && layout[i - 1].2 { (layout[i - 1].1.right() - r.left()).max(0.0) } else { 0.0 };
            let der = if i + 1 < layout.len() && layout[i + 1].2 { (r.right() - layout[i + 1].1.left()).max(0.0) } else { 0.0 };
            if izq == 0.0 && der == 0.0 {
                // sin negras al lado (la última): una sola pieza, sin la raya del corte
                skin::imagen(painter, &sk.sombra_tecla, Rect::from_min_max(pos2(r.left() + 0.5, r.top()), pos2(r.right() - 0.5, r.bottom())), tinte);
                painter.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * (0.012 + 0.014 * f)), r.right_bottom()), 0.0, hueco);
                continue;
            }
            skin::imagen(painter, &sk.sombra_cuello, Rect::from_min_max(pos2(r.left() + izq + 0.5, r.top()), pos2(r.right() - der - 0.5, r.top() + bh)), tinte);
            skin::imagen(painter, &sk.sombra_tecla, Rect::from_min_max(pos2(r.left() + 0.5, r.top() + bh), pos2(r.right() - 0.5, r.bottom())), tinte);
            painter.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * (0.012 + 0.014 * f)), r.right_bottom()), 0.0, hueco);
        }
        for (n, r, black) in &layout {
            let Some(f) = fuerza(*n).filter(|_| *black) else { continue };
            // La negra baja: se redibuja un poco corrida, y con ella se corre su reflejo.
            let baja = r.height() * (0.005 + 0.007 * f);
            let uv = |x: f32, y: f32| ((x - rect.left()) / rect.width(), (y - rect.top()) / rect.height());
            let (u0, v0) = uv(r.left(), r.top());
            let (u1, v1) = uv(r.right(), r.bottom());
            painter.rect_filled(*r, 0.0, hueco);
            skin::imagen_parte(painter, &sk.teclado73, r.translate(vec2(0.0, baja)), u0, u1, v0, v1, Color32::from_gray((250.0 - 22.0 * f) as u8));
        }
    }
}
