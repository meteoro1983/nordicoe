//! Lector de SoundFont 2 (SF2), escrito desde la especificación pública de SoundFont 2.04.
//!
//! Lee la cabecera INFO (nombre, autor, copyright), las muestras de 16 bits (`smpl`) y el árbol
//! preset → instrumento → muestra (`pdta`), y lo aplana en **zonas**: cada zona es un rango de
//! teclas y velocidades con una muestra y los generadores ya resueltos (afinación, bucle,
//! envolvente de volumen, filtro, panorama, atenuación). Los generadores del preset se suman a los
//! del instrumento y los rangos se intersectan, como dice la especificación.
//!
//! No se interpretan (todavía): moduladores, LFO de vibrato/modulación, envolvente de modulación,
//! ni las muestras de 24 bits (`sm24`): se usan los 16 bits altos.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Datos de cabecera del archivo. Los SF2 suelen traer vacíos el autor y el copyright.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub nombre: String,
    pub ingeniero: String,
    pub copyright: String,
    pub comentario: String,
    pub herramienta: String,
}

#[derive(Clone, Debug)]
pub struct Muestra {
    pub nombre: String,
    pub inicio: u32,
    pub fin: u32,
    pub ini_loop: u32,
    pub fin_loop: u32,
    pub tasa: u32,
    pub tono_orig: u8,
    pub correccion: i8,
    pub tipo: u16,
}

/// Envolvente de volumen en segundos y sostenido como atenuación en dB (≥ 0).
#[derive(Clone, Copy, Debug)]
pub struct Env {
    pub retardo: f32,
    pub ataque: f32,
    pub mantener: f32,
    pub decaer: f32,
    pub sostener_db: f32,
    pub soltar: f32,
}

#[derive(Clone, Debug)]
pub struct Zona {
    pub tecla: (u8, u8),
    pub vel: (u8, u8),
    pub muestra: usize,
    /// Primer y último cuadro leídos y bucle, ya con los desplazamientos de los generadores.
    pub inicio: i64,
    pub fin: i64,
    pub ini_loop: i64,
    pub fin_loop: i64,
    /// Arranque alternativo, pasado el ataque (solo Nord Samples; igual a `inicio` si no hay).
    pub ini_alt: i64,
    /// Tecla en la que la muestra suena a su altura original.
    pub tono_raiz: i32,
    /// Afinación fija en centésimas (gruesa + fina + corrección de la muestra).
    pub afin_cents: f32,
    /// Centésimas por tecla (100 = temperado).
    pub escala: f32,
    /// 0 sin bucle, 1 bucle continuo, 3 bucle hasta soltar y sigue.
    pub modo_loop: u8,
    pub atenuacion_db: f32,
    /// −1 izquierda … 1 derecha.
    pub pan: f32,
    /// Corte del pasabajos en Hz (≥ 20000 = sin filtro) y resonancia en dB.
    pub filtro_hz: f32,
    pub filtro_q_db: f32,
    pub env: Env,
    pub clase_excl: u16,
    /// Sonido de soltar la tecla (preset `~rel`): no suena al apretar.
    pub al_soltar: bool,
}

#[derive(Clone, Debug)]
pub struct Preset {
    pub nombre: String,
    pub banco: u16,
    pub programa: u16,
    pub zonas: Vec<Zona>,
}

pub struct Banco {
    pub info: Info,
    /// Muestras de 16 bits. Vacío si el banco se abrió solo para inspeccionarlo (`inspeccionar`).
    pub smpl: Vec<i16>,
    /// Cantidad de muestras del archivo (también cuando no se cargaron).
    pub n_smpl: usize,
    pub muestras: Vec<Muestra>,
    pub presets: Vec<Preset>,
    /// Piano de Nord (.npno): se le corrige la respuesta a la velocidad.
    pub curva_piano: bool,
}

// ---------------------------------------------------------------- generadores (SF2.04 §8.1.2)
const G_INI: u16 = 0;
const G_FIN: u16 = 1;
const G_INI_LOOP: u16 = 2;
const G_FIN_LOOP: u16 = 3;
const G_INI_GRUESO: u16 = 4;
const G_FILTRO_FC: u16 = 8;
const G_FILTRO_Q: u16 = 9;
const G_FIN_GRUESO: u16 = 12;
const G_PAN: u16 = 17;
const G_RETARDO: u16 = 33;
const G_ATAQUE: u16 = 34;
const G_MANTENER: u16 = 35;
const G_DECAER: u16 = 36;
const G_SOSTENER: u16 = 37;
const G_SOLTAR: u16 = 38;
const G_INSTRUMENTO: u16 = 41;
const G_TECLAS: u16 = 43;
const G_VELOCIDADES: u16 = 44;
const G_INI_LOOP_GRUESO: u16 = 45;
const G_ATENUACION: u16 = 48;
const G_FIN_LOOP_GRUESO: u16 = 50;
const G_AFIN_GRUESA: u16 = 51;
const G_AFIN_FINA: u16 = 52;
const G_MUESTRA: u16 = 53;
const G_MODO_LOOP: u16 = 54;
const G_ESCALA: u16 = 56;
const G_CLASE_EXCL: u16 = 57;
const G_TONO_RAIZ: u16 = 58;

/// Nombre del preset que guarda los sonidos de soltar la tecla.
pub const PRESET_SOLTAR: &str = "~rel";

/// Generadores de una zona: valor por operador (`None` = no está).
type Gens = [Option<i16>; 64];

fn aplicar(destino: &mut Gens, lista: &[(u16, i16)]) {
    for &(op, v) in lista {
        if (op as usize) < 64 {
            destino[op as usize] = Some(v);
        }
    }
}

fn rango(v: i16) -> (u8, u8) {
    ((v as u16 & 0xFF) as u8, ((v as u16) >> 8) as u8)
}

/// Segundos a partir de centésimas de octava de tiempo (timecents); ≤ −12000 se toma como 0.
fn segundos(tc: i32) -> f32 {
    if tc <= -12000 {
        0.0
    } else {
        2f32.powf(tc as f32 / 1200.0)
    }
}

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn texto(b: &[u8]) -> String {
    let fin = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..fin]).trim().to_string()
}

/// Tablas crudas de `pdta`.
struct Pdta {
    phdr: Vec<(String, u16, u16, usize)>, // nombre, programa, banco, primera bolsa
    pbag: Vec<usize>,                     // primer generador
    pgen: Vec<(u16, i16)>,
    inst: Vec<usize>, // primera bolsa
    ibag: Vec<usize>,
    igen: Vec<(u16, i16)>,
}

fn lista_gens(b: &[u8]) -> Vec<(u16, i16)> {
    b.chunks_exact(4).map(|c| (u16le(c, 0), i16::from_le_bytes([c[2], c[3]]))).collect()
}

impl Banco {
    /// Abre el SoundFont completo, con el audio en memoria.
    pub fn abrir(ruta: &Path) -> Result<Banco, String> {
        Self::abrir_con(ruta, true)
    }

    /// Lee cabecera, presets y zonas **sin cargar el audio**: sirve para listar y clasificar muchas
    /// bibliotecas rápido. El banco que devuelve no se puede reproducir.
    pub fn inspeccionar(ruta: &Path) -> Result<Banco, String> {
        Self::abrir_con(ruta, false)
    }

    fn abrir_con(ruta: &Path, con_audio: bool) -> Result<Banco, String> {
        let mut f = File::open(ruta).map_err(|e| trf!("no pude abrir el archivo: {e}", "could not open the file: {e}"))?;
        let mut cab = [0u8; 12];
        f.read_exact(&mut cab).map_err(|e| trf!("archivo muy corto: {e}", "file too short: {e}"))?;
        if &cab[0..4] != b"RIFF" || &cab[8..12] != b"sfbk" {
            return Err(tr!("no es un SoundFont 2 (falta RIFF/sfbk)", "not a SoundFont 2 (RIFF/sfbk missing)").into());
        }
        let total = u32le(&cab, 4) as u64 + 8;
        let (mut info, mut smpl, mut pdta) = (Info::default(), Vec::new(), None);
        let mut n_smpl = 0usize;
        let mut shdr: Vec<u8> = Vec::new();
        let mut pos = 12u64;
        while pos + 8 <= total {
            f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
            let mut h = [0u8; 12];
            if f.read(&mut h[..8]).map_err(|e| e.to_string())? < 8 {
                break;
            }
            let (id, sz) = (&h[0..4].to_vec(), u32le(&h, 4) as u64);
            if id == b"LIST" {
                f.read_exact(&mut h[8..12]).map_err(|e| e.to_string())?;
                let tipo = h[8..12].to_vec();
                let fin = pos + 8 + sz;
                let mut p = pos + 12;
                while p + 8 <= fin {
                    f.seek(SeekFrom::Start(p)).map_err(|e| e.to_string())?;
                    let mut s = [0u8; 8];
                    f.read_exact(&mut s).map_err(|e| e.to_string())?;
                    let (sid, ssz) = (s[0..4].to_vec(), u32le(&s, 4) as usize);
                    match (tipo.as_slice(), sid.as_slice()) {
                        (b"INFO", b"INAM" | b"IENG" | b"ICOP" | b"ICMT" | b"ISFT") => {
                            let mut d = vec![0u8; ssz];
                            f.read_exact(&mut d).map_err(|e| e.to_string())?;
                            let t = texto(&d);
                            match sid.as_slice() {
                                b"INAM" => info.nombre = t,
                                b"IENG" => info.ingeniero = t,
                                b"ICOP" => info.copyright = t,
                                b"ICMT" => info.comentario = t,
                                _ => info.herramienta = t,
                            }
                        }
                        (b"sdta", b"smpl") => {
                            n_smpl = ssz / 2;
                            if con_audio {
                                let mut d = vec![0u8; ssz];
                                f.read_exact(&mut d).map_err(|e| e.to_string())?;
                                smpl = d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
                            }
                        }
                        (b"pdta", _) => {
                            let mut d = vec![0u8; ssz];
                            f.read_exact(&mut d).map_err(|e| e.to_string())?;
                            let t = pdta.get_or_insert_with(|| Pdta { phdr: vec![], pbag: vec![], pgen: vec![], inst: vec![], ibag: vec![], igen: vec![] });
                            match sid.as_slice() {
                                b"phdr" => {
                                    t.phdr = d.chunks_exact(38).map(|c| (texto(&c[..20]), u16le(c, 20), u16le(c, 22), u16le(c, 24) as usize)).collect()
                                }
                                b"pbag" => t.pbag = d.chunks_exact(4).map(|c| u16le(c, 0) as usize).collect(),
                                b"pgen" => t.pgen = lista_gens(&d),
                                b"inst" => t.inst = d.chunks_exact(22).map(|c| u16le(c, 20) as usize).collect(),
                                b"ibag" => t.ibag = d.chunks_exact(4).map(|c| u16le(c, 0) as usize).collect(),
                                b"igen" => t.igen = lista_gens(&d),
                                b"shdr" => shdr = d,
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                    p += 8 + ssz as u64 + (ssz as u64 & 1);
                }
                pos = fin + (sz & 1);
            } else {
                pos += 8 + sz + (sz & 1);
            }
        }
        let t = pdta.ok_or(tr!("el SoundFont no tiene la sección pdta", "the SoundFont has no pdta section"))?;
        if n_smpl == 0 || t.phdr.len() < 2 || shdr.len() < 46 * 2 {
            return Err(tr!("el SoundFont está vacío o incompleto (¿se terminó de descargar?)", "the SoundFont is empty or incomplete (did it finish downloading?)").into());
        }
        let mut muestras: Vec<Muestra> = shdr
            .chunks_exact(46)
            .map(|c| Muestra {
                nombre: texto(&c[..20]),
                inicio: u32le(c, 20),
                fin: u32le(c, 24),
                ini_loop: u32le(c, 28),
                fin_loop: u32le(c, 32),
                tasa: u32le(c, 36),
                tono_orig: c[40],
                correccion: c[41] as i8,
                tipo: u16le(c, 44),
            })
            .collect();
        muestras.pop(); // registro terminal "EOS"
        let presets = construir_presets(&t, &muestras, n_smpl);
        Ok(Banco { info, smpl, n_smpl, muestras, presets, curva_piano: false })
    }

    /// Cantidad total de zonas de todos los presets.
    pub fn zonas_totales(&self) -> usize {
        self.presets.iter().map(|p| p.zonas.len()).sum()
    }
}

fn construir_presets(t: &Pdta, muestras: &[Muestra], n_smpl: usize) -> Vec<Preset> {
    let mut out = Vec::new();
    for pi in 0..t.phdr.len().saturating_sub(1) {
        let (nombre, programa, banco, b0) = (t.phdr[pi].0.clone(), t.phdr[pi].1, t.phdr[pi].2, t.phdr[pi].3);
        let b1 = t.phdr[pi + 1].3;
        let mut zonas = Vec::new();
        let mut global_p: Gens = [None; 64];
        for (k, bz) in (b0..b1).enumerate() {
            if bz + 1 >= t.pbag.len() {
                break;
            }
            let lista = &t.pgen[t.pbag[bz].min(t.pgen.len())..t.pbag[bz + 1].min(t.pgen.len())];
            let mut pg = global_p;
            aplicar(&mut pg, lista);
            match lista.iter().rev().find(|(op, _)| *op == G_INSTRUMENTO) {
                None => {
                    if k == 0 {
                        aplicar(&mut global_p, lista);
                    }
                }
                Some(&(_, ii)) => zonas_de_instrumento(t, muestras, n_smpl, ii as usize, &pg, &mut zonas),
            }
        }
        // Convención de NORDICOe: un preset `~rel` trae los sonidos de soltar del preset anterior.
        if nombre == PRESET_SOLTAR {
            if let Some(anterior) = out.last_mut() {
                let anterior: &mut Preset = anterior;
                anterior.zonas.extend(zonas.into_iter().map(|mut z| {
                    z.al_soltar = true;
                    z
                }));
                continue;
            }
        }
        out.push(Preset { nombre, banco, programa, zonas });
    }
    out
}

fn zonas_de_instrumento(t: &Pdta, muestras: &[Muestra], n_smpl: usize, ii: usize, pg: &Gens, zonas: &mut Vec<Zona>) {
    if ii + 1 >= t.inst.len() {
        return;
    }
    let mut global_i: Gens = [None; 64];
    for (k, bz) in (t.inst[ii]..t.inst[ii + 1]).enumerate() {
        if bz + 1 >= t.ibag.len() {
            break;
        }
        let lista = &t.igen[t.ibag[bz].min(t.igen.len())..t.ibag[bz + 1].min(t.igen.len())];
        let tiene_muestra = lista.iter().any(|(op, _)| *op == G_MUESTRA);
        if !tiene_muestra {
            if k == 0 {
                aplicar(&mut global_i, lista);
            }
            continue;
        }
        let mut ig = global_i;
        aplicar(&mut ig, lista);
        if let Some(z) = zona_resuelta(&ig, pg, muestras, n_smpl) {
            zonas.push(z);
        }
    }
}

fn zona_resuelta(ig: &Gens, pg: &Gens, muestras: &[Muestra], n_smpl: usize) -> Option<Zona> {
    let ms = muestras.get(ig[G_MUESTRA as usize]? as usize)?;
    // Muestras de ROM o enlaces no soportados (tipo ≥ 0x8000) no se usan.
    if ms.tipo >= 0x8000 || ms.fin as usize > n_smpl || ms.fin <= ms.inicio {
        return None;
    }
    let v = |op: u16, defecto: i32| -> i32 { ig[op as usize].map_or(defecto, i32::from) + pg[op as usize].map_or(0, i32::from) };
    // Rangos: se intersectan el del instrumento y el del preset.
    let inter = |op: u16| -> (u8, u8) {
        let a = ig[op as usize].map_or((0, 127), rango);
        let b = pg[op as usize].map_or((0, 127), rango);
        (a.0.max(b.0), a.1.min(b.1))
    };
    let (tecla, vel) = (inter(G_TECLAS), inter(G_VELOCIDADES));
    if tecla.0 > tecla.1 || vel.0 > vel.1 {
        return None;
    }
    let inicio = ms.inicio as i64 + v(G_INI, 0) as i64 + 32768 * v(G_INI_GRUESO, 0) as i64;
    let fin = ms.fin as i64 + v(G_FIN, 0) as i64 + 32768 * v(G_FIN_GRUESO, 0) as i64;
    let ini_loop = ms.ini_loop as i64 + v(G_INI_LOOP, 0) as i64 + 32768 * v(G_INI_LOOP_GRUESO, 0) as i64;
    let fin_loop = ms.fin_loop as i64 + v(G_FIN_LOOP, 0) as i64 + 32768 * v(G_FIN_LOOP_GRUESO, 0) as i64;
    let raiz = ig[G_TONO_RAIZ as usize].filter(|&r| (0..=127).contains(&r)).map_or(if ms.tono_orig <= 127 { ms.tono_orig as i32 } else { 60 }, i32::from);
    let modo = (ig[G_MODO_LOOP as usize].unwrap_or(0) & 3) as u8;
    let fc_cents = v(G_FILTRO_FC, 13500);
    let tc = |op: u16, def: i32| segundos(v(op, def));
    Some(Zona {
        tecla,
        vel,
        muestra: ig[G_MUESTRA as usize]? as usize,
        inicio: inicio.clamp(0, n_smpl as i64),
        fin: fin.clamp(0, n_smpl as i64),
        ini_loop,
        fin_loop,
        tono_raiz: raiz,
        afin_cents: (100 * v(G_AFIN_GRUESA, 0) + v(G_AFIN_FINA, 0) + ms.correccion as i32) as f32,
        escala: v(G_ESCALA, 100) as f32,
        modo_loop: if modo == 2 { 0 } else { modo },
        atenuacion_db: (v(G_ATENUACION, 0).max(0) as f32 * 0.1).min(144.0),
        pan: (v(G_PAN, 0) as f32 / 500.0).clamp(-1.0, 1.0),
        filtro_hz: 8.176 * 2f32.powf(fc_cents.clamp(1500, 13500) as f32 / 1200.0),
        filtro_q_db: (v(G_FILTRO_Q, 0).max(0) as f32 * 0.1).min(96.0),
        env: Env {
            retardo: tc(G_RETARDO, -12000),
            ataque: tc(G_ATAQUE, -12000),
            mantener: tc(G_MANTENER, -12000),
            decaer: tc(G_DECAER, -12000),
            sostener_db: (v(G_SOSTENER, 0).clamp(0, 1440) as f32) * 0.1,
            soltar: tc(G_SOLTAR, -12000),
        },
        clase_excl: ig[G_CLASE_EXCL as usize].unwrap_or(0).max(0) as u16,
        al_soltar: false,
        ini_alt: inicio,
    })
}

impl Banco {
    /// Zonas del preset `p` que suenan con la tecla y la velocidad dadas (velocidad 1..127).
    pub fn zonas_para(&self, p: usize, tecla: u8, vel: u8, salida: &mut Vec<usize>) {
        self.buscar_zonas(p, tecla, vel, false, salida);
    }

    /// Igual que `zonas_para`, para los sonidos de soltar la tecla.
    pub fn zonas_de_soltar(&self, p: usize, tecla: u8, vel: u8, salida: &mut Vec<usize>) {
        self.buscar_zonas(p, tecla, vel, true, salida);
    }

    fn buscar_zonas(&self, p: usize, tecla: u8, vel: u8, al_soltar: bool, salida: &mut Vec<usize>) {
        salida.clear();
        if let Some(pr) = self.presets.get(p) {
            for (i, z) in pr.zonas.iter().enumerate() {
                if z.al_soltar == al_soltar && tecla >= z.tecla.0 && tecla <= z.tecla.1 && vel >= z.vel.0 && vel <= z.vel.1 {
                    salida.push(i);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod pruebas_sf2 {
    use super::*;

    fn chunk(id: &[u8; 4], datos: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend((datos.len() as u32).to_le_bytes());
        v.extend(datos);
        if datos.len() & 1 == 1 {
            v.push(0);
        }
        v
    }
    fn lista(tipo: &[u8; 4], partes: &[Vec<u8>]) -> Vec<u8> {
        let mut cuerpo = tipo.to_vec();
        for p in partes {
            cuerpo.extend(p);
        }
        chunk(b"LIST", &cuerpo)
    }
    fn nombre(n: &str, largo: usize) -> Vec<u8> {
        let mut b = n.as_bytes().to_vec();
        b.resize(largo, 0);
        b
    }
    fn gen(op: u16, v: i16) -> Vec<u8> {
        let mut b = op.to_le_bytes().to_vec();
        b.extend(v.to_le_bytes());
        b
    }

    /// SF2 mínimo en memoria: un preset, un instrumento, una zona con un seno en bucle.
    /// `extra` son generadores del instrumento (además de rango de teclas, bucle y muestra).
    pub fn sf2_sintetico(extra: &[(u16, i16)], con_autor: bool) -> Vec<u8> {
        let n = 2000usize;
        let seno: Vec<u8> = (0..n + 46).flat_map(|i| (((i as f32 * 2.0 * std::f32::consts::PI * 8.0 / 100.0).sin() * 16000.0) as i16).to_le_bytes()).collect();
        let mut info = vec![chunk(b"INAM", &nombre("Prueba", 8))];
        if con_autor {
            info.push(chunk(b"IENG", &nombre("Autora Ejemplo", 16)));
        }
        let mut shdr = nombre("seno", 20);
        for x in [0u32, n as u32, 100, 1900, 44100] {
            shdr.extend(x.to_le_bytes());
        }
        shdr.extend([69u8, 0]);
        shdr.extend(0u16.to_le_bytes());
        shdr.extend(1u16.to_le_bytes());
        shdr.extend(nombre("EOS", 46));
        let mut phdr = nombre("Preset", 20);
        phdr.extend([0u8, 0, 0, 0, 0, 0]); // programa, banco, bolsa 0
        phdr.extend([0u8; 12]);
        let mut phdr_f = nombre("EOP", 20);
        phdr_f.extend([0u8, 0, 0, 0, 1, 0]);
        phdr_f.extend([0u8; 12]);
        phdr.extend(phdr_f);
        let pbag = [0u16, 0, 1, 0].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let pgen: Vec<u8> = [gen(G_INSTRUMENTO, 0), gen(0, 0)].concat();
        let mut inst = nombre("Inst", 20);
        inst.extend(0u16.to_le_bytes());
        inst.extend(nombre("EOI", 20));
        inst.extend(1u16.to_le_bytes());
        let ibag = [0u16, 0, 3 + extra.len() as u16, 0].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let mut igen = vec![gen(G_TECLAS, (127 << 8) | 0), gen(G_MODO_LOOP, 1)];
        for &(o, v) in extra {
            igen.push(gen(o, v));
        }
        igen.push(gen(G_MUESTRA, 0));
        igen.push(gen(0, 0));
        let sf = lista(
            b"sfbk",
            &[
                lista(b"INFO", &info),
                lista(b"sdta", &[chunk(b"smpl", &seno)]),
                lista(
                    b"pdta",
                    &[
                        chunk(b"phdr", &phdr),
                        chunk(b"pbag", &pbag),
                        chunk(b"pmod", &[0u8; 10]),
                        chunk(b"pgen", &pgen),
                        chunk(b"inst", &inst),
                        chunk(b"ibag", &ibag),
                        chunk(b"imod", &[0u8; 10]),
                        chunk(b"igen", &igen.concat()),
                        chunk(b"shdr", &shdr),
                    ],
                ),
            ],
        );
        // `lista` agrega "LIST": el contenedor externo tiene que ser RIFF.
        let mut rif = b"RIFF".to_vec();
        rif.extend(&sf[4..]);
        rif
    }

    pub fn escribir_temporal(nombre_archivo: &str, datos: &[u8]) -> std::path::PathBuf {
        let ruta = std::env::temp_dir().join(nombre_archivo);
        std::fs::write(&ruta, datos).unwrap();
        ruta
    }

    #[test]
    fn lee_cabecera_muestras_y_zonas() {
        let ruta = escribir_temporal("nordicoe_prueba_a.sf2", &sf2_sintetico(&[(G_ATENUACION, 60), (G_PAN, 250)], true));
        let b = Banco::abrir(&ruta).unwrap();
        assert_eq!(b.info.nombre, "Prueba");
        assert_eq!(b.info.ingeniero, "Autora Ejemplo");
        assert_eq!(b.muestras.len(), 1);
        assert_eq!(b.presets.len(), 1);
        let z = &b.presets[0].zonas[0];
        assert_eq!((z.tecla, z.vel), ((0, 127), (0, 127)));
        assert_eq!(z.tono_raiz, 69);
        assert_eq!(z.modo_loop, 1);
        assert!((z.atenuacion_db - 6.0).abs() < 1e-4);
        assert!((z.pan - 0.5).abs() < 1e-4);
        assert_eq!((z.inicio, z.fin, z.ini_loop, z.fin_loop), (0, 2000, 100, 1900));
    }

    #[test]
    fn rechaza_lo_que_no_es_sf2() {
        let ruta = escribir_temporal("nordicoe_prueba_b.sf2", b"esto no es un soundfont");
        assert!(Banco::abrir(&ruta).is_err());
    }
}
