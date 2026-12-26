//! Bibliotecas SF2 de terceros: qué se acepta y a nombre de quién.
//!
//! NORDICOe solo **reproduce** lo que la persona carga; no incluye ni redistribuye bibliotecas.
//! Cada biblioteca cargada se muestra con su creador y se aclara que **no forma parte de NORDICOe**.
//!
//! ## Criterio: los tres motores del Nord Electro 5
//!
//! El Nord Electro 5 tiene tres motores por parte (manual, cap. 3): **Organ**, **Piano** y
//! **Sample Synth**. Las bibliotecas se ubican en el motor al que pertenecerían ahí:
//!
//! | Categoría | Motor Nord | Ejemplos |
//! |---|---|---|
//! | `Organo` | Organ | Hammond, Vox, Farfisa, órgano de tubos |
//! | `Piano` | Piano | cola, vertical, eléctricos (púas/lengüetas), clavinet, clavecín |
//! | `Cuerdas` | Sample Synth | cuerdas, ensambles, Mellotron/Chamberlin de cuerdas |
//! | `Orquestal` | Sample Synth | metales y maderas/flautas (Mellotron, Chamberlin, orquesta) |
//! | `Voces` | Sample Synth | coros y voces (el Mellotron de coros) |
//!
//! Lo que **queda afuera**: percusión sin altura (baterías, platillos), efectos y ruidos, otros
//! instrumentos (guitarras, bajos) y, por decisión de Matías, la percusión afinada (marimba,
//! vibráfono, campanas) y los sintetizadores, aunque la biblioteca de muestras de Nord los incluya.
//!
//! ## Licencias: tres grupos
//!
//! Cada biblioteca cae en `Uso::DominioPublico`, `Uso::DarCredito` o `Uso::UsoPersonal` (ver `Uso`).
//! Solo las dos primeras podrían ir nativas en un instalador; las de uso personal dependen de lo que
//! cargue cada persona. El grupo sale del registro o se deduce del texto de la licencia, y ante la
//! duda es uso personal.
//!
//! **Nunca se descarta por una palabra suelta**: un nombre sin pistas (p. ej. «Vintage Nord 3») no
//! es «rechazado» sino **pendiente de clasificar**; se asigna en el registro de bibliotecas
//! (archivo `nordicoe_bibliotecas.ini`). Los SF2 casi nunca traen autor ni licencia adentro, por eso
//! el registro es un texto simple editable a mano:
//!
//! ```text
//! [Nord Black Upright.sf2]
//! categoria = piano
//! creador   = Nombre de quien hizo la biblioteca
//! fuente    = https://...
//! licencia  = CC BY 4.0
//! ```

use super::sf2::{Banco, Preset};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Categoria {
    Organo,
    Piano,
    Cuerdas,
    Orquestal,
    Voces,
}

/// Motor del Nord al que pertenece una categoría.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motor {
    Organ,
    Piano,
    SampleSynth,
}

impl Categoria {
    pub fn nombre(self) -> &'static str {
        match self {
            Categoria::Organo => tr!("ÓRGANO", "ORGAN"),
            Categoria::Piano => "PIANO",
            Categoria::Cuerdas => tr!("CUERDAS", "STRINGS"),
            Categoria::Orquestal => tr!("ORQUESTAL", "ORCHESTRAL"),
            Categoria::Voces => tr!("VOCES", "VOICES"),
        }
    }

    pub fn motor(self) -> Motor {
        match self {
            Categoria::Organo => Motor::Organ,
            Categoria::Piano => Motor::Piano,
            _ => Motor::SampleSynth,
        }
    }

    pub fn desde_texto(t: &str) -> Option<Self> {
        match t.trim().to_lowercase().as_str() {
            "organo" | "órgano" | "organ" => Some(Self::Organo),
            "piano" | "pianos" => Some(Self::Piano),
            "cuerdas" | "strings" | "cuerda" => Some(Self::Cuerdas),
            "orquestal" | "orchestral" | "mellotron" | "metales" | "maderas" => Some(Self::Orquestal),
            "voces" | "voz" | "coro" | "choir" | "voice" => Some(Self::Voces),
            _ => None,
        }
    }
}

/// Por qué algo queda afuera.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Afuera {
    /// Percusión sin altura, efectos, ruidos u otros instrumentos.
    NoManejado,
    /// Percusión afinada (marimba, vibráfono, campanas): afuera por decisión de Matías.
    PercusionAfinada,
    /// Sintetizadores: afuera por decisión de Matías.
    Sintetizador,
}

/// Resultado de mirar un nombre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lectura {
    Es(Categoria),
    /// Palabras de una categoría aceptada y de algo que queda afuera (p. ej. «Organs-Bells Synth»).
    Ambigua,
    Fuera(Afuera),
    /// Ninguna palabra conocida: pendiente de clasificar (no se descarta).
    Desconocida,
}

const ORGANO: &[&str] = &["organ", "hammond", "b3", "farfisa", "leslie", "drawbar", "church", "tonewheel", "vox continental"];
const PIANO: &[&str] = &["piano", "rhodes", "wurli", "clav", "harpsichord", "clavecin", "epiano", "e.piano", "e-piano", "upright", "fender"];
const CUERDAS: &[&str] = &["string", "violin", "viola", "cello", "contrabass", "quartet", "pizz", "cuerda"];
const ORQUESTAL: &[&str] = &[
    "mellotron", "chamberlin", "orchestra", "orquesta", "brass", "trumpet", "trombone", "horn", "flute", "oboe", "clarinet", "sax", "bassoon", "woodwind", "metales", "maderas",
];
const VOCES: &[&str] = &["choir", "coro", "vocal", "aah", "ooh", "vox humana", "boys"];
/// Palabras de sintetizador fuertes (con una categoría aceptada, el nombre se vuelve ambiguo).
const SINTE_FUERTE: &[&str] = &["synth", "lead", "arp"];
/// Formas de onda y similares: solas indican sintetizador, pero acompañando a «organ» no cambian nada.
const SINTE_DEBIL: &[&str] = &["saw", "square", "sine", "triangle", "pad", "fm "];
const AFINADA: &[&str] = &["marimba", "vibra", "xylo", "glock", "bell", "chime", "celesta", "tonal perc", "kalimba"];
const NO_MANEJADO: &[&str] = &["drum", "kit", "perc", "snare", "kick", "cymbal", "conga", "bongo", "timp", "noise", "fx", "guitar", "bass guitar", "harp "];

fn contiene(t: &str, palabras: &[&str]) -> bool {
    palabras.iter().any(|p| t.contains(p))
}

/// Lee un nombre (de archivo, de biblioteca o de preset) y lo ubica según los motores del Nord.
pub fn leer_nombre(texto: &str) -> Lectura {
    let t = format!("{} ", texto.to_lowercase());
    let cats = [
        (contiene(&t, ORGANO), Categoria::Organo),
        (contiene(&t, PIANO), Categoria::Piano),
        (contiene(&t, CUERDAS), Categoria::Cuerdas),
        (contiene(&t, ORQUESTAL), Categoria::Orquestal),
        (contiene(&t, VOCES), Categoria::Voces),
    ];
    let hay: Vec<Categoria> = cats.iter().filter(|(h, _)| *h).map(|(_, c)| *c).collect();
    let (afinada, no_manejado) = (contiene(&t, AFINADA), contiene(&t, NO_MANEJADO));
    let (sinte_fuerte, sinte_debil) = (contiene(&t, SINTE_FUERTE), contiene(&t, SINTE_DEBIL));
    let otra_cosa = afinada || no_manejado || sinte_fuerte;
    match hay.len() {
        0 if no_manejado => Lectura::Fuera(Afuera::NoManejado),
        0 if afinada => Lectura::Fuera(Afuera::PercusionAfinada),
        0 if sinte_fuerte || sinte_debil => Lectura::Fuera(Afuera::Sintetizador),
        0 => Lectura::Desconocida,
        1 if !otra_cosa => Lectura::Es(hay[0]),
        _ => Lectura::Ambigua,
    }
}

/// Categoría de un programa del General MIDI (solo vale para bancos tipo GM).
fn por_programa_gm(p: u16) -> Option<Categoria> {
    match p {
        0..=7 => Some(Categoria::Piano),               // pianos, eléctricos, clavecín, clavinet
        16..=20 => Some(Categoria::Organo),            // órganos (no acordeón ni armónica)
        40..=45 | 48..=51 => Some(Categoria::Cuerdas), // cuerdas frotadas, pizzicato, ensambles
        52 | 53 => Some(Categoria::Voces),             // coro «aah», voz «ooh»
        56..=71 | 73..=79 => Some(Categoria::Orquestal), // metales, lengüetas, flautas (no el piccolo suelto de efectos)
        _ => None,
    }
}

/// En qué grupo de licencia cae una biblioteca. Define qué se puede hacer con ella.
///
/// | Grupo | Típicamente | Incluirla en el instalador / repo | Mostrar el crédito |
/// |---|---|---|---|
/// | `DominioPublico` | CC0, dominio público | sí | no la exige la licencia (igual se muestra) |
/// | `DarCredito` | CC BY, CC BY-SA, MIT… | sí, **con** el crédito del autor | obligatorio |
/// | `UsoPersonal` | CC BY-NC, «uso personal», sin licencia clara | **no** | se muestra igual |
///
/// Ante la duda (sin licencia registrada o texto que no se entiende) se toma **uso personal**: es
/// el grupo más restrictivo, así que nunca se redistribuye por error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Uso {
    DominioPublico,
    DarCredito,
    UsoPersonal,
}

impl Uso {
    pub fn nombre(self) -> &'static str {
        match self {
            Uso::DominioPublico => tr!("DOMINIO PÚBLICO", "PUBLIC DOMAIN"),
            Uso::DarCredito => tr!("DAR CRÉDITO", "GIVE CREDIT"),
            Uso::UsoPersonal => tr!("USO PERSONAL", "PERSONAL USE"),
        }
    }

    /// ¿Se puede incluir en un instalador o repositorio público?
    pub fn redistribuible(self) -> bool {
        self != Uso::UsoPersonal
    }

    /// ¿La licencia obliga a nombrar al autor?
    pub fn exige_credito(self) -> bool {
        self == Uso::DarCredito
    }

    pub fn desde_texto(t: &str) -> Option<Self> {
        match t.trim().to_lowercase().replace(['_', '-'], " ").as_str() {
            "dominio publico" | "dominio público" | "public domain" | "cc0" | "pd" => Some(Self::DominioPublico),
            "dar credito" | "dar crédito" | "give credit" | "credito" | "crédito" | "attribution" | "by" => Some(Self::DarCredito),
            "uso personal" | "personal" | "personal use" | "nc" => Some(Self::UsoPersonal),
            _ => None,
        }
    }

    /// Deduce el grupo del texto de una licencia (p. ej. «CC BY-NC 4.0»). Lo restrictivo manda.
    pub fn de_licencia(licencia: &str) -> Self {
        let t = format!(" {} ", licencia.to_lowercase().replace(['-', '_', '.', ','], " "));
        let tiene = |palabras: &[&str]| palabras.iter().any(|p| t.contains(p));
        if licencia.trim().is_empty()
            || tiene(&[" nc ", "noncommercial", "non commercial", "no comercial", "personal", "no redistribution", "all rights reserved", "unknown", "desconocid"])
        {
            Uso::UsoPersonal
        } else if tiene(&["cc0", "public domain", "dominio publico", "dominio público", "unlicense"]) {
            Uso::DominioPublico
        } else if tiene(&[" cc by", "attribution", "atribucion", "atribución", "credit", "crédito", " mit ", "apache", "bsd", "ofl"]) {
            Uso::DarCredito
        } else {
            Uso::UsoPersonal
        }
    }
}

/// Registro de bibliotecas (archivo `nordicoe_bibliotecas.ini`).
#[derive(Clone, Debug, Default)]
pub struct Entrada {
    pub categoria: Option<Categoria>,
    /// Grupo de licencia declarado (`uso = dominio_publico|dar_credito|uso_personal`); si falta se deduce de `licencia`.
    pub uso: Option<Uso>,
    pub creador: String,
    pub fuente: String,
    pub licencia: String,
    /// Clase (subcategoría) elegida a mano: GRAND, UPRIGHT, E-PIANO, CLAV, B3, etc. Si falta se deduce del nombre.
    pub clase: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Registro {
    entradas: HashMap<String, Entrada>,
}

/// Prefijo de las secciones que valen para todos los archivos de una carpeta: `[carpeta:Nombre]`.
const PREFIJO_CARPETA: &str = "carpeta:";

impl Registro {
    pub fn desde_texto(texto: &str) -> Self {
        let mut r = Registro::default();
        let mut actual: Option<String> = None;
        for linea in texto.lines() {
            let l = linea.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
                continue;
            }
            if l.starts_with('[') && l.ends_with(']') {
                let nombre = l[1..l.len() - 1].trim().to_lowercase();
                let nombre = if let Some(resto) = nombre.strip_prefix(PREFIJO_CARPETA) { format!("{PREFIJO_CARPETA}{}", resto.trim()) } else { nombre };
                r.entradas.entry(nombre.clone()).or_default();
                actual = Some(nombre);
            } else if let (Some(a), Some((k, v))) = (actual.as_ref(), l.split_once('=')) {
                let (k, v) = (k.trim().to_lowercase(), v.trim().to_string());
                let e = r.entradas.get_mut(a).unwrap();
                match k.as_str() {
                    "categoria" | "categoría" => e.categoria = Categoria::desde_texto(&v),
                    "creador" | "autor" => e.creador = v,
                    "fuente" | "url" => e.fuente = v,
                    "licencia" | "license" => e.licencia = v,
                    "uso" | "tipo" => e.uso = Uso::desde_texto(&v),
                    "clase" | "subcategoria" | "subcategoría" => e.clase = Some(v.to_uppercase()).filter(|c| !c.is_empty() && c != "AUTO"),
                    _ => {}
                }
            }
        }
        r
    }

    /// Suma las entradas de `otro`; si un nombre está en ambos, `otro` pisa los campos que define.
    pub fn unir(&mut self, otro: Registro) {
        for (k, e) in otro.entradas {
            let base = self.entradas.remove(&k);
            self.entradas.insert(k, fusionar(base, &e));
        }
    }

    pub fn desde_archivo(ruta: &Path) -> Self {
        std::fs::read_to_string(ruta).map(|t| Self::desde_texto(&t)).unwrap_or_default()
    }

    pub fn entrada(&self, archivo: &str) -> Option<&Entrada> {
        self.entradas.get(&archivo.to_lowercase())
    }

    /// Entrada que vale para `ruta`: la de su carpeta (sección `[carpeta:Nombre]`, si el nombre de
    /// alguna carpeta del camino coincide) completada y pisada por la del archivo.
    pub fn entrada_de(&self, ruta: &Path) -> Option<Entrada> {
        let archivo = ruta.file_name()?.to_string_lossy().to_lowercase();
        let mut resultado: Option<Entrada> = None;
        let carpetas: Vec<String> = ruta.parent().map(|p| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect()).unwrap_or_default();
        // De la carpeta más externa a la más interna: la interna pisa a la externa.
        for c in carpetas {
            if let Some(e) = self.entradas.get(&format!("{PREFIJO_CARPETA}{c}")) {
                resultado = Some(fusionar(resultado, e));
            }
        }
        if let Some(e) = self.entradas.get(&archivo) {
            resultado = Some(fusionar(resultado, e));
        }
        resultado
    }
}

/// `sobre` pisa a `base` en los campos que tiene definidos.
fn fusionar(base: Option<Entrada>, sobre: &Entrada) -> Entrada {
    let mut e = base.unwrap_or_default();
    if sobre.categoria.is_some() {
        e.categoria = sobre.categoria;
    }
    if sobre.uso.is_some() {
        e.uso = sobre.uso;
    }
    if sobre.clase.is_some() {
        e.clase = sobre.clase.clone();
    }
    for (dst, src) in [(&mut e.creador, &sobre.creador), (&mut e.fuente, &sobre.fuente), (&mut e.licencia, &sobre.licencia)] {
        if !src.is_empty() {
            *dst = src.clone();
        }
    }
    e
}

/// Qué se concluyó de un preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Diagnostico {
    Acepta(Categoria),
    Afuera(Afuera),
    /// Mezcla palabras aceptadas y no aceptadas.
    Ambiguo,
    /// Sin pistas: hay que asignarlo en el registro.
    Pendiente,
    /// Banco de percusión (128).
    Percusion,
}

/// Diagnóstico de cada preset de `banco`. `forzada` es la categoría que el registro le asignó a la
/// biblioteca (si hay): se respeta, salvo en bancos de percusión (128).
pub fn diagnosticar(nombre_archivo: &str, banco: &Banco, forzada: Option<Categoria>) -> Vec<Diagnostico> {
    let estilo_gm = banco.presets.len() >= 8;
    let sola = banco.presets.len() <= 2;
    let base = nombre_archivo.rsplit_once('.').map_or(nombre_archivo, |(a, _)| a);
    let de_biblioteca = if sola { leer_nombre(&format!("{base} {}", banco.info.nombre)) } else { Lectura::Desconocida };
    banco
        .presets
        .iter()
        .map(|p: &Preset| {
            if p.banco == 128 {
                return Diagnostico::Percusion;
            }
            if let Some(c) = forzada {
                return Diagnostico::Acepta(c);
            }
            let l = match leer_nombre(&p.nombre) {
                // Sin pistas en el preset: en una biblioteca de un solo sonido vale el nombre de la
                // biblioteca; en un banco tipo GM, el número de programa.
                Lectura::Desconocida if sola => de_biblioteca,
                Lectura::Desconocida if estilo_gm => por_programa_gm(p.programa).map_or(Lectura::Desconocida, Lectura::Es),
                otra => otra,
            };
            match l {
                Lectura::Es(c) => Diagnostico::Acepta(c),
                Lectura::Fuera(a) => Diagnostico::Afuera(a),
                Lectura::Ambigua => Diagnostico::Ambiguo,
                Lectura::Desconocida => Diagnostico::Pendiente,
            }
        })
        .collect()
}

/// Presets aceptados, con su categoría.
pub fn presets_validos(nombre_archivo: &str, banco: &Banco, forzada: Option<Categoria>) -> Vec<(usize, Categoria)> {
    diagnosticar(nombre_archivo, banco, forzada)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !banco.presets[*i].zonas.is_empty())
        .filter_map(|(i, d)| if let Diagnostico::Acepta(c) = d { Some((i, c)) } else { None })
        .collect()
}

/// Un sonido que se puede elegir: un preset aceptado de una biblioteca.
#[derive(Clone, Debug)]
pub struct Sonido {
    pub preset: usize,
    pub nombre: String,
    pub categoria: Categoria,
}

/// Lo que se sabe de una biblioteca sin cargar su audio: alcanza para listarla, clasificarla y
/// mostrar su crédito. Se arma con [`inspeccionar`].
#[derive(Clone, Debug)]
pub struct Ficha {
    pub ruta: std::path::PathBuf,
    pub archivo: String,
    pub tam_mb: f32,
    pub sonidos: Vec<Sonido>,
    pub creador: String,
    pub fuente: String,
    pub licencia: String,
    pub uso: Uso,
    /// Clase elegida a mano para toda la biblioteca (si no, se deduce del nombre).
    pub clase_forzada: Option<String>,
}

/// Clases (subcategorías) de cada motor del Nord, para ordenar las listas de bibliotecas.
pub fn clases_de_motor(m: Motor) -> &'static [&'static str] {
    match m {
        Motor::Piano => &["GRAND", "UPRIGHT", "E-PIANO", "CLAV", "OTROS"],
        // El Hammond lo hace mejor el motor propio: las muestras tipo B3 van al final.
        Motor::Organ => &["FARFISA", "VOX", "PIPE", "OTROS", "B3"],
        Motor::SampleSynth => &["CUERDAS", "ORQUESTA", "VOCES", "OTROS"],
    }
}

/// Clase deducida del texto (nombre del archivo y del sonido) y de la categoría.
pub fn clase_automatica(cat: Categoria, texto: &str) -> &'static str {
    let t = texto.to_lowercase();
    let tiene = |ps: &[&str]| ps.iter().any(|p| t.contains(p));
    match cat {
        Categoria::Piano => {
            if tiene(&["rhodes", "wurli", "e.piano", "e-piano", "epiano", "electric", "eléctrico", "dyno", "pianet", "cp80", "cp-70", "fm piano", "tx81", "dx7", "ep200", "suitcase"]) {
                "E-PIANO"
            } else if tiene(&["clav", "harpsichord", "clavecin", "clavecín", "spinet"]) {
                "CLAV"
            } else if tiene(&["upright", "vertical", "honky", "knight", "bar piano", "toy"]) {
                "UPRIGHT"
            } else if tiene(&["grand", "steinway", "kawai", "bosendorfer", "bösendorfer", "concert", "cola", "yamaha c", "salamander", "royal"]) || tiene(&["piano"]) {
                "GRAND"
            } else {
                "OTROS"
            }
        }
        Categoria::Organo => {
            if tiene(&["b3", "hammond", "tonewheel", "drawbar", "leslie", "c3", "m3"]) {
                "B3"
            } else if tiene(&["vox", "vx"]) {
                "VOX"
            } else if tiene(&["farf", "combo"]) {
                "FARFISA"
            } else if tiene(&["pipe", "church", "cathedral", "iglesia", "tubos"]) {
                "PIPE"
            } else {
                "OTROS"
            }
        }
        Categoria::Cuerdas => "CUERDAS",
        Categoria::Orquestal => "ORQUESTA",
        Categoria::Voces => "VOCES",
    }
}

impl Ficha {
    /// Clase de un sonido de esta biblioteca: la elegida a mano (si vale para su motor) o la deducida.
    pub fn clase_de(&self, s: &Sonido) -> String {
        let motor = s.categoria.motor();
        if let Some(c) = self.clase_forzada.as_ref().filter(|c| clases_de_motor(motor).contains(&c.as_str())) {
            return c.clone();
        }
        clase_automatica(s.categoria, &format!("{} {}", self.archivo, s.nombre)).to_string()
    }
}

impl Ficha {
    /// Texto de crédito para mostrar en pantalla.
    pub fn credito(&self, sonido: &str) -> String {
        credito_de(sonido, &self.creador, &self.licencia, self.uso, &self.fuente)
    }

    pub fn categorias(&self) -> Vec<Categoria> {
        let mut c: Vec<Categoria> = Vec::new();
        for s in &self.sonidos {
            if !c.contains(&s.categoria) {
                c.push(s.categoria);
            }
        }
        c
    }

    /// Sonidos de esta biblioteca que pertenecen al `motor` del Nord.
    pub fn sonidos_de(&self, motor: Motor) -> impl Iterator<Item = &Sonido> {
        self.sonidos.iter().filter(move |s| s.categoria.motor() == motor)
    }
}

fn credito_de(sonido: &str, creador: &str, licencia: &str, uso: Uso, fuente: &str) -> String {
    let autor = if creador.is_empty() { tr!("autor sin registrar", "unregistered author") } else { creador };
    let mut t = trf!("«{sonido}» — biblioteca de {autor}", "«{sonido}» — library by {autor}");
    if !licencia.is_empty() {
        t += &format!(" ({licencia})");
    }
    t += &format!(" · {}", uso.nombre());
    t += tr!(". Biblioteca de terceros: no forma parte de NORDICOe.", ". Third-party library: not part of NORDICOe.");
    if !fuente.is_empty() {
        t += &format!(" Fuente: {fuente}");
    }
    t
}

/// Biblioteca con el audio cargado, lista para tocar.
pub struct Cargada {
    pub ficha: Ficha,
    pub banco: Arc<Banco>,
}

impl Cargada {
    pub fn credito(&self, preset: usize) -> String {
        let nombre = self.banco.presets.get(preset).map_or("", |p| p.nombre.as_str());
        self.ficha.credito(nombre)
    }

    pub fn categorias(&self) -> Vec<Categoria> {
        self.ficha.categorias()
    }
}

/// Por qué una biblioteca no se cargó.
#[derive(Debug)]
pub enum Rechazo {
    /// No se pudo leer el archivo.
    Archivo(String),
    /// Todo lo que tiene queda afuera de lo que maneja NORDICOe.
    Afuera(String),
    /// No hay pistas: hay que asignarla en el registro.
    Pendiente(String),
}

impl Rechazo {
    pub fn mensaje(&self) -> &str {
        match self {
            Rechazo::Archivo(m) | Rechazo::Afuera(m) | Rechazo::Pendiente(m) => m,
        }
    }
}

fn evaluar(ruta: &Path, banco: &Banco, registro: &Registro) -> Result<Ficha, Rechazo> {
    // Un .npno figura con el nombre de su SF2 convertido: así le valen los mismos créditos y clasificación.
    let logica = super::npno::ruta_logica(ruta);
    let archivo = logica.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let entrada = registro.entrada_de(&logica);
    let forzada = entrada.as_ref().and_then(|e| e.categoria).or_else(|| super::npno::es_npno(ruta).then_some(Categoria::Piano));
    let diag = diagnosticar(&archivo, banco, forzada);
    let validos = presets_validos(&archivo, banco, forzada);
    if validos.is_empty() {
        let pendiente = diag.iter().any(|d| matches!(d, Diagnostico::Pendiente | Diagnostico::Ambiguo));
        return Err(if pendiente {
            Rechazo::Pendiente(trf!(
                "«{archivo}» quedó pendiente de clasificar: el nombre no dice a qué motor del Nord pertenece (órgano, piano, cuerdas, orquestal o voces). \
                 Indicalo en nordicoe_bibliotecas.ini con «categoria = organo|piano|cuerdas|orquestal|voces».", "«{archivo}» is waiting to be classified: its name does not say which Nord engine it belongs to (organ, piano, strings, orchestral or voices). \
                 Set it in nordicoe_bibliotecas.ini with «categoria = organo|piano|cuerdas|orquestal|voces»."
            ))
        } else {
            Rechazo::Afuera(trf!(
                "«{archivo}» no se carga: es percusión, efectos, un sintetizador u otra cosa que NORDICOe no maneja \
                 (maneja los tres motores del Nord: órgano, piano y sample synth de cuerdas, orquestales y voces).", "«{archivo}» is not loaded: it is percussion, effects, a synthesizer or something else NORDICOe does not handle \
                 (it handles the three Nord engines: organ, piano and sample synth strings, orchestral and voices)."
            ))
        });
    }
    let e = entrada.unwrap_or_default();
    let creador = if e.creador.is_empty() { banco.info.ingeniero.clone() } else { e.creador };
    let uso = e.uso.unwrap_or_else(|| Uso::de_licencia(&e.licencia));
    let tam_mb = std::fs::metadata(ruta).map_or(0.0, |m| m.len() as f32 / 1e6);
    let sonidos = validos
        .into_iter()
        .map(|(i, categoria)| Sonido { preset: i, nombre: banco.presets[i].nombre.clone(), categoria })
        .collect();
    Ok(Ficha { ruta: ruta.to_path_buf(), archivo, tam_mb, sonidos, creador, fuente: e.fuente, licencia: e.licencia, uso, clase_forzada: e.clase })
}

/// SF2, o piano de Nord leído directo.
fn abrir_banco(ruta: &Path, con_audio: bool) -> Result<Banco, String> {
    if super::npno::es_npno(ruta) {
        super::npno::abrir(ruta, con_audio)
    } else if super::nsmp::es_nsmp(ruta) {
        super::nsmp::abrir(ruta, con_audio)
    } else if con_audio {
        Banco::abrir(ruta)
    } else {
        Banco::inspeccionar(ruta)
    }
}

/// Mira una biblioteca **sin cargar el audio** y la somete a las reglas.
pub fn inspeccionar(ruta: &Path, registro: &Registro) -> Result<Ficha, Rechazo> {
    let banco = abrir_banco(ruta, false).map_err(Rechazo::Archivo)?;
    evaluar(ruta, &banco, registro)
}

/// Carga una biblioteca con su audio y la somete a las reglas.
pub fn cargar(ruta: &Path, registro: &Registro) -> Result<Cargada, Rechazo> {
    let banco = abrir_banco(ruta, true).map_err(Rechazo::Archivo)?;
    let ficha = evaluar(ruta, &banco, registro)?;
    Ok(Cargada { ficha, banco: Arc::new(banco) })
}

/// Resultado de recorrer carpetas.
#[derive(Default)]
pub struct Escaneo {
    pub fichas: Vec<Ficha>,
    pub pendientes: usize,
    pub afuera: usize,
    pub con_error: usize,
    /// Archivos que no entraron (archivo, ¿quedó solo pendiente de clasificar?): se pueden rescatar clasificándolos a mano.
    pub rechazadas: Vec<(std::path::PathBuf, bool)>,
}

/// Recorre `entradas` (carpetas, o archivos `.sf2` sueltos) y arma la lista de bibliotecas aceptadas,
/// ordenada por nombre. Hace como máximo `limite` archivos.
pub fn escanear(entradas: &[std::path::PathBuf], registro: &Registro, limite: usize) -> Escaneo {
    fn juntar(p: &Path, salida: &mut Vec<std::path::PathBuf>, limite: usize) {
        if salida.len() >= limite {
            return;
        }
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(p) {
                let mut hijos: Vec<_> = rd.flatten().map(|e| e.path()).collect();
                hijos.sort();
                for h in hijos {
                    juntar(&h, salida, limite);
                }
            }
        } else if super::npno::es_nord(p) || p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sf2")) {
            salida.push(p.to_path_buf());
        }
    }
    let mut archivos = Vec::new();
    for e in entradas {
        juntar(e, &mut archivos, limite);
    }
    let mut out = Escaneo::default();
    for a in archivos {
        match inspeccionar(&a, registro) {
            Ok(f) => out.fichas.push(f),
            Err(Rechazo::Pendiente(_)) => {
                out.pendientes += 1;
                out.rechazadas.push((a.clone(), true));
            }
            Err(Rechazo::Afuera(_)) => {
                out.afuera += 1;
                out.rechazadas.push((a.clone(), false));
            }
            Err(Rechazo::Archivo(_)) => out.con_error += 1,
        }
    }
    // Si algo está como archivo de Nord y como SF2 convertido, queda el de Nord.
    let directos: std::collections::HashSet<String> = out.fichas.iter().filter(|f| super::npno::es_nord(&f.ruta)).map(|f| f.archivo.to_lowercase()).collect();
    out.fichas.retain(|f| super::npno::es_nord(&f.ruta) || !directos.contains(&f.archivo.to_lowercase()));
    out.fichas.sort_by(|a, b| a.archivo.to_lowercase().cmp(&b.archivo.to_lowercase()));
    out
}

#[cfg(test)]
mod pruebas_biblioteca {
    use super::super::sf2::pruebas_sf2::{escribir_temporal, sf2_sintetico};
    use super::*;

    #[test]
    fn los_nombres_se_ubican_segun_los_motores_del_nord() {
        assert_eq!(leer_nombre("Soft Organs"), Lectura::Es(Categoria::Organo));
        assert_eq!(leer_nombre("Hammond B3 Rock"), Lectura::Es(Categoria::Organo));
        assert_eq!(leer_nombre("Saw Organs Vib"), Lectura::Es(Categoria::Organo)); // «saw» es débil
        assert_eq!(leer_nombre("Black Upright Piano"), Lectura::Es(Categoria::Piano));
        assert_eq!(leer_nombre("Suitcase Rhodes"), Lectura::Es(Categoria::Piano));
        assert_eq!(leer_nombre("Warm String Section"), Lectura::Es(Categoria::Cuerdas));
        assert_eq!(leer_nombre("Mellotron Flutes"), Lectura::Es(Categoria::Orquestal));
        assert_eq!(leer_nombre("Chamberlin Choir"), Lectura::Ambigua); // dos categorías: lo decide el registro
        assert_eq!(leer_nombre("Boys Choir"), Lectura::Es(Categoria::Voces));
        assert_eq!(leer_nombre("Vocal Aah"), Lectura::Es(Categoria::Voces));
    }

    #[test]
    fn las_clases_se_deducen_del_nombre() {
        assert_eq!(clase_automatica(Categoria::Piano, "Rhodes Mk I (jRhodes3d) Rhodes Mk I"), "E-PIANO");
        assert_eq!(clase_automatica(Categoria::Piano, "Wurlitzer EP200 (Sullivan)"), "E-PIANO");
        assert_eq!(clase_automatica(Categoria::Piano, "Steinway B acotado (VCSL)"), "GRAND");
        assert_eq!(clase_automatica(Categoria::Piano, "Nord Black Upright"), "UPRIGHT");
        assert_eq!(clase_automatica(Categoria::Piano, "Hohner Clavinet D6"), "CLAV");
        assert_eq!(clase_automatica(Categoria::Piano, "Grand 1 Piano Nord Stage 2"), "GRAND");
        assert_eq!(clase_automatica(Categoria::Organo, "Hammond B3 Rock"), "B3");
        assert_eq!(clase_automatica(Categoria::Organo, "Vox Continental"), "VOX");
        assert_eq!(clase_automatica(Categoria::Cuerdas, "VSCO Violines"), "CUERDAS");
        let r = Registro::desde_texto("[x.sf2]\ncategoria = piano\nclase = e-piano\n");
        assert_eq!(r.entrada("x.sf2").and_then(|e| e.clase.clone()), Some("E-PIANO".to_string()));
    }

    #[test]
    fn lo_que_queda_afuera_se_distingue_de_lo_que_esta_pendiente() {
        assert_eq!(leer_nombre("Marimba Soft"), Lectura::Fuera(Afuera::PercusionAfinada));
        assert_eq!(leer_nombre("Nord Bells 3 Vib"), Lectura::Fuera(Afuera::PercusionAfinada));
        assert_eq!(leer_nombre("Dance Leads 2xSaw"), Lectura::Fuera(Afuera::Sintetizador));
        assert_eq!(leer_nombre("Saw 1"), Lectura::Fuera(Afuera::Sintetizador));
        assert_eq!(leer_nombre("Standard Drum Kit"), Lectura::Fuera(Afuera::NoManejado));
        assert_eq!(leer_nombre("Organs-Bells Synth 1"), Lectura::Ambigua);
        // «Voice» suelto NO se descarta: puede ser un coro o un sinte, hay que mirarlo.
        assert_eq!(leer_nombre("Simple Voice 4"), Lectura::Desconocida);
        assert_eq!(leer_nombre("Vintage Nord 3"), Lectura::Desconocida);
    }

    #[test]
    fn los_programas_gm_siguen_los_tres_motores() {
        assert_eq!(por_programa_gm(0), Some(Categoria::Piano));
        assert_eq!(por_programa_gm(7), Some(Categoria::Piano));
        assert_eq!(por_programa_gm(19), Some(Categoria::Organo));
        assert_eq!(por_programa_gm(48), Some(Categoria::Cuerdas));
        assert_eq!(por_programa_gm(52), Some(Categoria::Voces));
        assert_eq!(por_programa_gm(56), Some(Categoria::Orquestal)); // metales
        assert_eq!(por_programa_gm(73), Some(Categoria::Orquestal)); // flauta
        for p in [8, 12, 13, 21, 24, 46, 47, 54, 55, 80, 112, 118] {
            assert_eq!(por_programa_gm(p), None, "programa {p}");
        }
    }

    #[test]
    fn el_registro_se_lee_y_acepta_las_categorias_nuevas() {
        let r = Registro::desde_texto(
            "# comentario\n[Mi Biblioteca.SF2]\ncategoria = Piano\ncreador = Ana Pérez\nfuente = https://ejemplo.org/x\nlicencia = CC BY 4.0\n\n[Coro.sf2]\ncategoria = coro\n\n[Otra.sf2]\ncategoria = marimba\n",
        );
        let e = r.entrada("mi biblioteca.sf2").unwrap();
        assert_eq!((e.categoria, e.creador.as_str(), e.licencia.as_str()), (Some(Categoria::Piano), "Ana Pérez", "CC BY 4.0"));
        assert_eq!(r.entrada("coro.sf2").unwrap().categoria, Some(Categoria::Voces));
        // La percusión afinada no se acepta ni siquiera desde el registro.
        assert_eq!(r.entrada("otra.sf2").unwrap().categoria, None);
        assert!(r.entrada("no esta.sf2").is_none());
        assert_eq!(Categoria::Voces.motor(), Motor::SampleSynth);
        assert_eq!(Categoria::Piano.motor(), Motor::Piano);
    }

    #[test]
    fn pendiente_y_afuera_dan_mensajes_distintos_y_el_registro_destraba() {
        // El SF2 sintético se llama «Prueba» (preset «Preset»): sin pistas → PENDIENTE, no rechazado.
        let ruta = escribir_temporal("Prueba Sin Pistas.sf2", &sf2_sintetico(&[], false));
        match cargar(&ruta, &Registro::default()) {
            Err(Rechazo::Pendiente(m)) => assert!(m.contains("pendiente de clasificar"), "{m}"),
            otro => panic!("debía quedar pendiente: {:?}", otro.err()),
        }
        // Con nombre de campanas queda AFUERA.
        let ruta2 = escribir_temporal("Nord Bells.sf2", &sf2_sintetico(&[], false));
        assert!(matches!(cargar(&ruta2, &Registro::default()), Err(Rechazo::Afuera(_))));
        // La persona lo declara como voces en el registro: se acepta y se muestra a nombre de su creador.
        let reg = Registro::desde_texto("[Prueba Sin Pistas.sf2]\ncategoria = voces\ncreador = Ana Pérez\nlicencia = CC BY 4.0\n");
        let c = cargar(&ruta, &reg).unwrap();
        assert_eq!(c.categorias(), vec![Categoria::Voces]);
        let t = c.credito(0);
        assert!(t.contains("Ana Pérez") && t.contains("CC BY 4.0") && t.contains("no forma parte de NORDICOe"), "{t}");
        // Un nombre que dice «piano» se acepta solo, y sin registro el autor sale de la cabecera.
        let ruta3 = escribir_temporal("Upright Piano.sf2", &sf2_sintetico(&[], true));
        let c3 = cargar(&ruta3, &Registro::default()).unwrap();
        assert_eq!(c3.categorias(), vec![Categoria::Piano]);
        assert!(c3.credito(0).contains("Autora Ejemplo"));
    }

    #[test]
    fn la_licencia_define_el_grupo_y_ante_la_duda_es_uso_personal() {
        use Uso::*;
        for (txt, esperado) in [
            ("CC0 1.0", DominioPublico),
            ("Public Domain", DominioPublico),
            ("Dominio público", DominioPublico),
            ("CC BY 4.0", DarCredito),
            ("CC-BY-SA 3.0", DarCredito),
            ("Attribution required", DarCredito),
            ("MIT", DarCredito),
            ("CC BY-NC 4.0", UsoPersonal),
            ("CC BY-NC-SA", UsoPersonal),
            ("Non-commercial use only", UsoPersonal),
            ("Free for personal use", UsoPersonal),
            ("", UsoPersonal),
            ("algo raro que no se entiende", UsoPersonal),
        ] {
            assert_eq!(Uso::de_licencia(txt), esperado, "«{txt}»");
        }
        assert!(DominioPublico.redistribuible() && DarCredito.redistribuible() && !UsoPersonal.redistribuible());
        assert!(DarCredito.exige_credito() && !DominioPublico.exige_credito() && !UsoPersonal.exige_credito());
        assert_eq!(Uso::desde_texto("give_credit"), Some(DarCredito));
    }

    #[test]
    fn el_grupo_se_declara_en_el_registro_o_se_deduce_y_aparece_en_el_credito() {
        let ruta = escribir_temporal("Grupos Piano.sf2", &sf2_sintetico(&[], false));
        // Sin nada registrado: uso personal (lo más restrictivo).
        let c = cargar(&ruta, &Registro::default()).unwrap();
        assert_eq!(c.ficha.uso, Uso::UsoPersonal);
        assert!(c.credito(0).contains("USO PERSONAL"));
        // Deducido de la licencia.
        let c = cargar(&ruta, &Registro::desde_texto("[Grupos Piano.sf2]\ncreador = Ana\nlicencia = CC BY 4.0\n")).unwrap();
        assert_eq!(c.ficha.uso, Uso::DarCredito);
        assert!(c.credito(0).contains("DAR CRÉDITO") && c.credito(0).contains("Ana"));
        // Declarado a mano, manda sobre la deducción.
        let c = cargar(&ruta, &Registro::desde_texto("[Grupos Piano.sf2]\nlicencia = CC BY 4.0\nuso = uso_personal\n")).unwrap();
        assert_eq!(c.ficha.uso, Uso::UsoPersonal);
        let c = cargar(&ruta, &Registro::desde_texto("[Grupos Piano.sf2]\nlicencia = CC0\n")).unwrap();
        assert_eq!(c.ficha.uso, Uso::DominioPublico);
    }

    #[test]
    fn inspeccionar_no_carga_el_audio_y_da_la_misma_ficha() {
        let ruta = escribir_temporal("Inspeccion Organ.sf2", &sf2_sintetico(&[], false));
        let ficha = inspeccionar(&ruta, &Registro::default()).unwrap();
        assert_eq!(ficha.categorias(), vec![Categoria::Organo]);
        assert_eq!(ficha.sonidos.len(), 1);
        assert_eq!(ficha.sonidos_de(Motor::Organ).count(), 1);
        assert_eq!(ficha.sonidos_de(Motor::Piano).count(), 0);
        let banco = Banco::inspeccionar(&ruta).unwrap();
        assert!(banco.smpl.is_empty() && banco.n_smpl > 0, "no debe cargar el audio");
        let completo = cargar(&ruta, &Registro::default()).unwrap();
        assert!(!completo.banco.smpl.is_empty());
        assert_eq!(completo.ficha.sonidos.len(), ficha.sonidos.len());
    }

    #[test]
    fn el_registro_por_carpeta_acredita_a_toda_la_coleccion_y_el_archivo_lo_pisa() {
        let r = Registro::desde_texto(
            "[carpeta:Coleccion Lucid]\ncreador = Lucid Samples\nlicencia = Free for personal use\n\n[Pick Organ.sf2]\ncreador = Otra Persona\nlicencia = CC BY 4.0\n",
        );
        let en_carpeta = std::path::Path::new("D:/Descargas/Coleccion Lucid/Organs/Soft Organs.sf2");
        let e = r.entrada_de(en_carpeta).unwrap();
        assert_eq!((e.creador.as_str(), e.licencia.as_str()), ("Lucid Samples", "Free for personal use"));
        // El archivo con sección propia pisa lo que viene de la carpeta, campo por campo.
        let pick = std::path::Path::new("D:/Descargas/Coleccion Lucid/Organs/Pick Organ.sf2");
        let e = r.entrada_de(pick).unwrap();
        assert_eq!((e.creador.as_str(), e.licencia.as_str()), ("Otra Persona", "CC BY 4.0"));
        // Fuera de esa carpeta no hay nada.
        assert!(r.entrada_de(std::path::Path::new("D:/Otra/Soft Organs.sf2")).is_none());
        assert_eq!(Uso::de_licencia(&r.entrada_de(en_carpeta).unwrap().licencia), Uso::UsoPersonal);
    }

    #[test]
    fn escanear_junta_las_aceptadas_y_cuenta_el_resto() {
        let dir = std::env::temp_dir().join("nordicoe_escaneo");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let sf = sf2_sintetico(&[], false);
        std::fs::write(dir.join("Zeta Piano.sf2"), &sf).unwrap();
        std::fs::write(dir.join("sub").join("Alfa Organ.sf2"), &sf).unwrap();
        std::fs::write(dir.join("Nord Bells.sf2"), &sf).unwrap(); // afuera
        std::fs::write(dir.join("Sin Pistas.sf2"), &sf).unwrap(); // pendiente
        std::fs::write(dir.join("Roto.sf2"), b"basura").unwrap(); // error
        std::fs::write(dir.join("nota.txt"), b"no es sf2").unwrap();
        let e = escanear(&[dir.clone()], &Registro::default(), 100);
        let nombres: Vec<&str> = e.fichas.iter().map(|f| f.archivo.as_str()).collect();
        assert_eq!(nombres, vec!["Alfa Organ.sf2", "Zeta Piano.sf2"], "ordenadas por nombre");
        assert_eq!((e.pendientes, e.afuera, e.con_error), (1, 1, 1));
        // Un archivo suelto también vale como entrada, y el límite corta.
        let uno = escanear(&[dir.join("Zeta Piano.sf2")], &Registro::default(), 100);
        assert_eq!(uno.fichas.len(), 1);
        let corto = escanear(&[dir], &Registro::default(), 1);
        assert_eq!(corto.fichas.len() + corto.pendientes + corto.afuera + corto.con_error, 1, "el límite corta el recorrido");
    }

    #[test]
    fn sin_autor_registrado_el_credito_lo_dice() {
        let ruta = escribir_temporal("Soft Organs.sf2", &sf2_sintetico(&[], false));
        let c = cargar(&ruta, &Registro::default()).unwrap();
        assert!(c.credito(0).contains("autor sin registrar"));
    }
}
