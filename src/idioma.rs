//! Idioma de los menús y los textos de ayuda: español (de fábrica) o inglés.
//! La serigrafía del panel no cambia. Cada frase lleva su par en el mismo lugar: `tr!("es", "en")`.
use std::sync::atomic::{AtomicU8, Ordering};

static IDIOMA: AtomicU8 = AtomicU8::new(u8::MAX);

fn archivo() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("NORDICOe").join("idioma.txt"))
}

pub fn ingles() -> bool {
    // las pruebas no dependen de lo que tenga elegido esta PC
    if cfg!(test) {
        return false;
    }
    match IDIOMA.load(Ordering::Relaxed) {
        u8::MAX => {
            let en = archivo().and_then(|a| std::fs::read_to_string(a).ok()).is_some_and(|t| t.trim() == "en");
            IDIOMA.store(en as u8, Ordering::Relaxed);
            en
        }
        v => v == 1,
    }
}

pub fn poner(en: bool) {
    IDIOMA.store(en as u8, Ordering::Relaxed);
    if let Some(a) = archivo() {
        if let Some(dir) = a.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(a, if en { "en" } else { "es" });
    }
}

macro_rules! tr {
    ($es:literal, $en:literal) => {
        if $crate::idioma::ingles() { $en } else { $es }
    };
}

macro_rules! trf {
    ($es:literal, $en:literal $(, $($a:tt)*)?) => {
        if $crate::idioma::ingles() { format!($en $(, $($a)*)?) } else { format!($es $(, $($a)*)?) }
    };
}

/// Los parámetros toman su nombre en el idioma con el que se cargó el plugin; esto lo devuelve
/// al nombre en español, que es la clave de sus textos de ayuda.
pub fn nombre_es(nombre: &str) -> &str {
    match nombre {
        "Sample: layer C" => "Sample: capa C",
        "Sample: layer B" => "Sample: capa B",
        "Sample: layer A" => "Sample: capa A",
        "Piano: layer C" => "Piano: capa C",
        "Piano: layer B" => "Piano: capa B",
        "Piano: layer A" => "Piano: capa A",
        "Organ: layer C" => "Órgano: capa C",
        "Organ: layer B" => "Órgano: capa B",
        "Organ: layer A" => "Órgano: capa A",
        "Rack: preamp type" => "Rack: EXPR",
        "Amp: rotary" => "Ampli: rotary",
        "Reverb: type" => "Reverb: tipo",
        "Delay: source" => "Delay: fuente",
        "Effect 2: source" => "Efecto 2: fuente",
        "Effect 2: deep" => "Efecto 2: profundo",
        "Effect 2: speed" => "Efecto 2: velocidad",
        "Effect 2: type" => "Efecto 2: tipo",
        "Effect 1: source" => "Efecto 1: fuente",
        "Effect 1: control pedal" => "Efecto 1: pedal de control",
        "Effect 1: speed" => "Efecto 1: velocidad",
        "Effect 1: type" => "Efecto 1: tipo",
        "Effect 1: on" => "Efecto 1: on",
        "Amp: source" => "Ampli: fuente",
        "Amp: compressor" => "Ampli: compresor",
        "Amp: model" => "Ampli: modelo",
        "Drive: level" => "Drive: nivel",
        "Drive: tone" => "Drive: tono",
        "Drive: gain" => "Drive: ganancia",
        "Reverb: size" => "Reverb: tamaño",
        "Reverb: mix" => "Reverb: mezcla",
        "Delay: repeats" => "Delay: repeticiones",
        "Delay: time" => "Delay: tiempo",
        "Delay: mix" => "Delay: mezcla",
        "Treble" => "Agudos",
        "Bass" => "Graves",
        "Strings: EQ high" => "Cuerdas: EQ agudos",
        "Strings: EQ low" => "Cuerdas: EQ graves",
        "Strings: detune" => "Cuerdas: desafinación",
        "Strings: bow noise" => "Cuerdas: ruido de arco",
        "Strings: vibrato delay" => "Cuerdas: vibrato retardo",
        "Strings: vibrato rate" => "Cuerdas: vibrato velocidad",
        "Strings: vibrato" => "Cuerdas: vibrato",
        "Strings: velocity to filter" => "Cuerdas: fuerza al filtro",
        "Strings: filter EG" => "Cuerdas: EG de filtro",
        "Strings: resonance" => "Cuerdas: resonancia",
        "Strings: 4'" => "Cuerdas: 4'",
        "Strings: 8'" => "Cuerdas: 8'",
        "Strings: 16'" => "Cuerdas: 16'",
        "Synth: arpeggio tempo" => "Synth: arpegio tempo",
        "Synth: arpeggio octaves" => "Synth: arpegio octavas",
        "Synth: arpeggio direction" => "Synth: arpegio dirección",
        "Synth: arpeggiator" => "Synth: arpegiador",
        "Synth: unison" => "Synth: unísono",
        "Synth: keyboard" => "Synth: teclado",
        "Synth: vibrato depth" => "Synth: vibrato cantidad",
        "Synth: vibrato rate" => "Synth: vibrato velocidad",
        "Synth: LFO amount" => "Synth: LFO cantidad",
        "Synth: LFO rate" => "Synth: LFO velocidad",
        "Synth: LFO shape" => "Synth: LFO forma",
        "Synth: LFO target" => "Synth: LFO destino",
        "Synth: velocity to volume" => "Synth: fuerza al volumen",
        "Synth: release" => "Synth: suelta",
        "Synth: decay" => "Synth: caída",
        "Synth: attack" => "Synth: ataque",
        "Synth: velocity to filter" => "Synth: fuerza al filtro",
        "Synth: filter release" => "Synth: filtro suelta",
        "Synth: filter decay" => "Synth: filtro caída",
        "Synth: filter attack" => "Synth: filtro ataque",
        "Synth: filter envelope" => "Synth: filtro envolvente",
        "Synth: key tracking" => "Synth: seguimiento",
        "Synth: resonance" => "Synth: resonancia",
        "Synth: cutoff" => "Synth: corte",
        "Synth: filter type" => "Synth: tipo de filtro",
        "Synth: envelope to pitch" => "Synth: envolvente a la altura",
        "Synth: osc envelope" => "Synth: osc envolvente",
        "Synth: osc release" => "Synth: osc suelta",
        "Synth: osc decay" => "Synth: osc caída",
        "Synth: osc attack" => "Synth: osc ataque",
        "Synth: semitones" => "Synth: semitonos",
        "Synth: wave" => "Synth: onda",
        "Organ: spring decay" => "Órgano: resorte duración",
        "Organ: spring" => "Órgano: resorte",
        "Organ: release click" => "Órgano: click de suelta",
        "Organ: contact bounce" => "Órgano: rebote de contactos",
        "Organ: crosstalk" => "Órgano: crosstalk",
        "Organ: generator condition" => "Órgano: condición del generador",
        "Organ: generator shape" => "Órgano: forma del generador",
        "Organ: percussion loudness loss" => "Órgano: pérdida con percusión",
        "Organ: measured cabinet (CAB IR)" => "Órgano: gabinete medido (CAB IR)",
        "Organ: spring type" => "Órgano: tipo de resorte",
        "Organ: click color" => "Órgano: color del click",
        "Organ: click length" => "Órgano: duración del click",
        "Organ: percussion mutes the 1'" => "Órgano: la percusión anula el 1'",
        "Organ: percussion slow time" => "Órgano: percusión tiempo lento",
        "Organ: percussion fast time" => "Órgano: percusión tiempo rápido",
        "Organ: percussion level SOFT" => "Órgano: percusión nivel SOFT",
        "Organ: percussion level NORMAL" => "Órgano: percusión nivel NORMAL",
        "Sample: EQ high" => "Sample: EQ agudos",
        "Sample: EQ low" => "Sample: EQ graves",
        "Sample: Chorus" => "Sample: Coro",
        "Sample: Tremolo speed" => "Sample: Trémolo velocidad",
        "Sample: Tremolo" => "Sample: Trémolo",
        "Sample: Saturation" => "Sample: Saturación",
        "Sample: Resonance" => "Sample: Resonancia",
        "Sample: Cutoff" => "Sample: Corte",
        "Piano: EQ high" => "Piano: EQ agudos",
        "Piano: EQ low" => "Piano: EQ graves",
        "Piano: Chorus" => "Piano: Coro",
        "Piano: Tremolo speed" => "Piano: Trémolo velocidad",
        "Piano: Tremolo" => "Piano: Trémolo",
        "Piano: Saturation" => "Piano: Saturación",
        "Piano: Resonance" => "Piano: Resonancia",
        "Piano: Cutoff" => "Piano: Corte",
        "Brightness" => "Brillo",
        "Release" => "Suelta",
        "Attack" => "Ataque",
        "Strings: type" => "Cuerdas: tipo",
        "Strings: level" => "Cuerdas: nivel",
        "Tremolo: speed" => "Trémolo: velocidad",
        "Tremolo" => "Trémolo",
        "Piano: touch" => "Piano: toque",
        "Piano: long release" => "Piano: release largo",
        "Piano: string resonance" => "Piano: resonancia de cuerdas",
        "Piano: decay" => "Piano: duración",
        "Piano: brightness" => "Piano: brillo",
        "E. Piano: model" => "E. Piano: modelo",
        "Piano: type" => "Piano: tipo",
        "Piano: level" => "Piano: nivel",
        "Tone" => "Tono",
        "Saturation" => "Saturación",
        "Leslie: horn brightness" => "Leslie: brillo de bocina",
        "Leslie: dry leak" => "Leslie: fuga del seco",
        "Leslie: mic spread" => "Leslie: separación de micrófonos",
        "Leakage" => "Fuga",
        "Soft percussion" => "Percusión suave",
        "Fast percussion" => "Percusión rápida",
        "Percussion 3rd" => "Percusión 3ª",
        "Percussion" => "Percusión",
        "Vibrato: mode" => "Vibrato: modo",
        "Organ: level" => "Órgano: nivel",
        "Sample: no attack" => "Sample: sin ataque",
        "Sample: use library" => "Sample: usar biblioteca",
        "Piano: use library" => "Piano: usar biblioteca",
        "Organ: use library" => "Órgano: usar biblioteca",
        "Organ: LOWER" => "Órgano: LOWER",
        "Sample: sustain pedal" => "Sample: pedal de sustain",
        "Sample: octave" => "Sample: octava",
        "Sample: zone" => "Sample: zona",
        "Piano: sustain pedal" => "Piano: pedal de sustain",
        "Piano: octave" => "Piano: octava",
        "Piano: zone" => "Piano: zona",
        "Organ: sustain pedal" => "Órgano: pedal de sustain",
        "Organ: octave" => "Órgano: octava",
        "Organ: zone" => "Órgano: zona",
        "Organ: on" => "Órgano: on",
        _ => nombre,
    }
}

/// Categorías de los sonidos guardados: en el archivo van en español; esto es solo lo que se ve.
pub fn categoria(c: &str) -> &str {
    if !ingles() {
        return c;
    }
    match c {
        "CUERDAS" => "STRINGS",
        "ORQUESTA" => "ORCHESTRA",
        "VOCES" => "VOICES",
        "OTROS" => "OTHER",
        _ => c,
    }
}

/// Valores de parámetros que se muestran en la ayuda: sus nombres se fijan al compilar, en español.
pub fn valor(v: String) -> String {
    if !ingles() {
        return v;
    }
    match v.as_str() {
        "Apagado" => "Off",
        "Parado" => "Stopped",
        "Lento" => "Slow",
        "Rápido" => "Fast",
        "Vertical" => "Upright",
        "Cola" => "Grand",
        _ => return v,
    }
    .to_string()
}
