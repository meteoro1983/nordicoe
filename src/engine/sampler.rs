//! Reproductor de SoundFont 2: complemento de las secciones sintetizadas.
//!
//! Voces preasignadas (sin reservas de memoria al tocar): cada nota activa una voz por cada zona
//! que cubre la tecla y la velocidad. La voz lee la muestra con interpolación cúbica (Hermite),
//! respeta el bucle del SF2, aplica la envolvente de volumen (retardo, ataque lineal, mantener,
//! decaimiento y relajación exponenciales: la especificación los define en dB por segundo),
//! un pasabajos de dos polos opcional y el panorama de la zona.
//!
//! Controles del **Sample Synth del Nord Electro 5** (manual, cap. 3), en `Controles`:
//! `DYNAMICS` (apagado + 3 grados de rango dinámico), `FILTER VEL` (pasabajos que sigue a la
//! velocidad), `ATTACK` y un solo `DECAY/RELEASE` que a las 12 en punto es SUSTAIN (más a la
//! izquierda la muestra decae aunque sigas apretando; más a la derecha, más larga la caída al soltar).
//! Con los valores por defecto (`Controles::neutro`) el sampler respeta el SF2 tal cual: velocidad
//! con la curva cuadrática del modulador por defecto de la especificación y la envolvente de la zona.
//! No hay LFO de vibrato ni envolvente de modulación (ver `sf2`).

use super::sf2::{Banco, Zona};
use std::f32::consts::TAU;
use std::sync::Arc;

const VOCES: usize = 64;

/// Controles del panel Sample Synth del Nord (todos 0..1 salvo `dinamica` y `filtro_vel`).
#[derive(Clone, Copy, Debug)]
pub struct Controles {
    /// DYNAMICS: 0 apagado (todas las notas a velocidad plena), 1..3 rango dinámico creciente.
    /// El 3 es la curva del modulador por defecto del SF2 (cuadrática, ≈ −42 dB a velocidad 1).
    pub dinamica: u8,
    /// FILTER VEL: pasabajos que oscurece las notas suaves (≈ 1 kHz) y abre las fuertes (≈ 18 kHz).
    pub filtro_vel: bool,
    /// ATTACK: 0 = el de la muestra; hacia 1 se alarga hasta ~3 s (escala exponencial).
    pub ataque: f32,
    /// DECAY/RELEASE: 0,5 = sustain; menos = decae sosteniendo la tecla (de ~60 s a ~0,3 s);
    /// más = la caída al soltar se alarga (de ~0,1 s a ~6 s).
    pub decay_release: f32,
    /// SIN ATAQUE: cada nota arranca en el punto alternativo de la muestra, si lo trae.
    pub sin_ataque: bool,
}

impl Controles {
    /// Respeta el SF2 tal cual lo definió su autor.
    pub fn neutro() -> Self {
        Self { dinamica: 3, filtro_vel: false, ataque: 0.0, decay_release: 0.5, sin_ataque: false }
    }

    fn ataque_s(&self) -> f32 {
        if self.ataque <= 0.0 { 0.0 } else { 0.003 * 1000f32.powf(self.ataque.clamp(0.0, 1.0)) }
    }

    /// Decaimiento en segundos para 100 dB, `None` = sin decaimiento (sustain).
    fn decaer_s(&self) -> Option<f32> {
        let d = self.decay_release.clamp(0.0, 1.0);
        if d >= 0.5 { None } else { Some(0.3 * 200f32.powf(d / 0.5)) }
    }

    /// Caída al soltar, `None` = la de la zona.
    fn soltar_s(&self) -> Option<f32> {
        let d = self.decay_release.clamp(0.0, 1.0);
        if d <= 0.5 { None } else { Some(0.1 * 60f32.powf((d - 0.5) / 0.5)) }
    }

    /// Ganancia por velocidad (1..127): 40·log10(v) dB escalado por el grado de DYNAMICS.
    fn ganancia_vel(&self, v127: u8) -> f32 {
        let k = [0.0f32, 0.33, 0.66, 1.0][self.dinamica.min(3) as usize];
        let v = (v127.max(1) as f32 / 127.0).min(1.0);
        10f32.powf(k * 40.0 * v.log10() / 20.0)
    }

    fn corte_vel_hz(v127: u8) -> f32 {
        1000.0 * 18f32.powf((v127.max(1) as f32 / 127.0).powf(0.8))
    }
}

/// Corrección en dB (por velocidad 1..127) para los pianos de Nord: sus capas ya vienen grabadas a
/// distinto volumen y, sumada la curva del SF2, las notas suaves se perdían (−49 dB a velocidad 8 contra
/// −33 en Pianoteq 9) y las fuertes se apretaban arriba. Medida el 2026-12-25 contra el preset de fábrica.
fn correccion_piano_db(v127: u8) -> f32 {
    const PUNTOS: [(f32, f32); 9] = [(8.0, 16.2), (16.0, 8.3), (32.0, 2.0), (48.0, -1.2), (64.0, -3.0), (80.0, -3.0), (96.0, -3.0), (112.0, -1.9), (127.0, 0.0)];
    let v = f32::from(v127).clamp(PUNTOS[0].0, 127.0);
    let i = PUNTOS.iter().position(|p| v <= p.0).unwrap_or(8).max(1);
    let ((x0, y0), (x1, y1)) = (PUNTOS[i - 1], PUNTOS[i]);
    y0 + (y1 - y0) * (v - x0) / (x1 - x0)
}

#[derive(Clone, Copy, PartialEq)]
enum Etapa {
    Retardo,
    Ataque,
    Mantener,
    Decaer,
    Sostener,
    Soltar,
}

#[derive(Clone, Copy)]
struct Voz {
    activa: bool,
    nota: u8,
    preset: u16,
    zona: u32,
    pos: f64,
    paso: f64,
    etapa: Etapa,
    t: f32,
    valor: f32,
    ganancia: f32,
    pan_l: f32,
    pan_r: f32,
    soltada: bool,
    retenida: bool,
    edad: u64,
    /// Velocidad con la que se apretó y segundos que lleva sonando (para el sonido de soltar).
    vel: u8,
    vida: f32,
    // envolvente de esta voz (zona + controles del Nord al momento de tocar)
    retardo: f32,
    ataque: f32,
    mantener: f32,
    k_decaer: f32,
    sostener: f32,
    soltar_zona: f32,
    // pasabajos biquad (forma directa II transpuesta)
    f_b: [f32; 3],
    f_a: [f32; 2],
    f_z: [f32; 2],
    f_activo: bool,
}

impl Voz {
    const VACIA: Voz = Voz {
        activa: false,
        nota: 0,
        preset: 0,
        zona: 0,
        pos: 0.0,
        paso: 1.0,
        etapa: Etapa::Retardo,
        t: 0.0,
        valor: 0.0,
        ganancia: 1.0,
        pan_l: 0.7,
        pan_r: 0.7,
        soltada: false,
        retenida: false,
        edad: 0,
        vel: 0,
        vida: 0.0,
        retardo: 0.0,
        ataque: 0.0,
        mantener: 0.0,
        k_decaer: 0.0,
        sostener: 1.0,
        soltar_zona: 0.0,
        f_b: [1.0, 0.0, 0.0],
        f_a: [0.0, 0.0],
        f_z: [0.0, 0.0],
        f_activo: false,
    };
}

pub struct Sampler {
    sr: f32,
    banco: Option<Arc<Banco>>,
    preset: usize,
    voces: Vec<Voz>,
    pedal: bool,
    contador: u64,
    /// Volumen general de la sección (lineal).
    pub volumen: f32,
    /// Panel Sample Synth del Nord.
    pub controles: Controles,
    /// WOW del rack FX del órgano: profundidad de la deriva lenta de afinación, en cents (0 = apagado: nada cambia).
    pub wow_cents: f32,
    wow_fase: [f64; 2],
    candidatas: Vec<usize>,
}

fn pasabajos(fs: f32, fc: f32, q_db: f32) -> ([f32; 3], [f32; 2]) {
    let fc = fc.clamp(20.0, 0.45 * fs);
    // 0 dB de resonancia = Butterworth (Q = 1/√2); la resonancia del SF2 se suma en dB.
    let q = std::f32::consts::FRAC_1_SQRT_2 * 10f32.powf(q_db / 20.0);
    let w = TAU * fc / fs;
    let (c, alfa) = (w.cos(), w.sin() / (2.0 * q));
    let a0 = 1.0 + alfa;
    ([(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0], [-2.0 * c / a0, (1.0 - alfa) / a0])
}

/// Muestra `i` con el bucle aplicado a los índices fuera de rango (para la interpolación).
#[inline]
fn leer(smpl: &[i16], z: &Zona, en_bucle: bool, i: i64) -> f32 {
    let mut i = i;
    if en_bucle && z.fin_loop > z.ini_loop && i >= z.fin_loop {
        i = z.ini_loop + (i - z.fin_loop) % (z.fin_loop - z.ini_loop);
    }
    let i = i.clamp(z.inicio, z.fin.max(z.inicio + 1) - 1).clamp(0, smpl.len() as i64 - 1);
    smpl[i as usize] as f32 * (1.0 / 32768.0)
}

impl Sampler {
    pub fn new() -> Self {
        Self { sr: 44_100.0, banco: None, preset: 0, voces: vec![Voz::VACIA; VOCES], pedal: false, contador: 0, volumen: 0.8, controles: Controles::neutro(), wow_cents: 0.0, wow_fase: [0.0; 2], candidatas: Vec::with_capacity(64) }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.reset();
    }

    pub fn reset(&mut self) {
        for v in self.voces.iter_mut() {
            v.activa = false;
        }
        self.pedal = false;
    }

    /// Cambia el banco (el banco ya viene cargado, de modo que esto no reserva memoria). Corta lo que
    /// sonaba. Devuelve el banco anterior para que lo libere otro hilo: soltar cientos de MB en el
    /// hilo de audio puede cortarlo.
    #[must_use]
    pub fn set_banco(&mut self, banco: Option<Arc<Banco>>, preset: usize) -> Option<Arc<Banco>> {
        self.reset();
        self.preset = preset;
        std::mem::replace(&mut self.banco, banco)
    }

    /// Cambia de sonido dentro del mismo banco. Corta lo que sonaba.
    pub fn set_preset(&mut self, preset: usize) {
        self.reset();
        self.preset = preset;
    }

    pub fn preset(&self) -> usize {
        self.preset
    }

    pub fn tiene_banco(&self) -> bool {
        self.banco.is_some()
    }

    pub fn voces_activas(&self) -> usize {
        self.voces.iter().filter(|v| v.activa).count()
    }

    fn voz_libre(&mut self) -> usize {
        if let Some(i) = self.voces.iter().position(|v| !v.activa) {
            return i;
        }
        // Robo: primero la soltada más vieja; si no hay, la más vieja.
        (0..VOCES)
            .max_by_key(|&i| {
                let v = &self.voces[i];
                (v.soltada || v.etapa == Etapa::Soltar, u64::MAX - v.edad)
            })
            .unwrap_or(0)
    }

    pub fn note_on(&mut self, nota: u8, vel: f32) {
        let Some(banco) = self.banco.clone() else { return };
        let v127 = ((vel.clamp(0.0, 1.0) * 127.0).round() as u8).max(1);
        let mut cand = std::mem::take(&mut self.candidatas);
        banco.zonas_para(self.preset, nota, v127, &mut cand);
        self.contador += 1;
        for &zi in cand.iter() {
            let z = &banco.presets[self.preset].zonas[zi];
            // Clase exclusiva (p. ej. hi-hats): una nota nueva corta las anteriores de la clase.
            if z.clase_excl != 0 {
                for v in self.voces.iter_mut().filter(|v| v.activa) {
                    if banco.presets[v.preset as usize].zonas[v.zona as usize].clase_excl == z.clase_excl {
                        v.activa = false;
                    }
                }
            }
            let m = &banco.muestras[z.muestra];
            let cents = (nota as i32 - z.tono_raiz) as f32 * z.escala + z.afin_cents;
            let paso = (m.tasa as f64 / self.sr as f64) * 2f64.powf(cents as f64 / 1200.0);
            // Velocidad → amplitud (DYNAMICS) y atenuación de la zona.
            let c = self.controles;
            let toque_db = if banco.curva_piano { correccion_piano_db(v127) } else { 0.0 };
            let ganancia = c.ganancia_vel(v127) * 10f32.powf((toque_db - z.atenuacion_db) / 20.0);
            // Entrar a mitad de la onda necesita un fundido corto para que no haga clic.
            let salta = c.sin_ataque && z.ini_alt > z.inicio;
            let ataque = (z.env.ataque + c.ataque_s()).max(if salta { 0.012 } else { 0.0 });
            let arranque = if salta { z.ini_alt } else { z.inicio };
            let k_decaer = match c.decaer_s() {
                Some(t) => 10f32.powf(-5.0 / (t * self.sr)),
                None if z.env.decaer > 0.0 => 10f32.powf(-5.0 / (z.env.decaer * self.sr)),
                None => 0.0,
            };
            let sostener = if c.decaer_s().is_some() { 0.0 } else { 10f32.powf(-z.env.sostener_db / 20.0) };
            // Filtro: el de la zona y, con FILTER VEL, el que sigue a la velocidad (vale el más cerrado).
            let mut fc = if z.filtro_hz < 19_000.0 { z.filtro_hz } else { f32::INFINITY };
            if c.filtro_vel {
                fc = fc.min(Controles::corte_vel_hz(v127));
            }
            let con_filtro = fc.is_finite() && fc < 19_000.0;
            let a = (z.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
            let i = self.voz_libre();
            let (b, aa) = if con_filtro { pasabajos(self.sr, fc, z.filtro_q_db) } else { ([1.0, 0.0, 0.0], [0.0, 0.0]) };
            self.voces[i] = Voz {
                activa: true,
                nota,
                preset: self.preset as u16,
                zona: zi as u32,
                pos: arranque as f64,
                paso,
                etapa: if z.env.retardo > 0.0 { Etapa::Retardo } else { Etapa::Ataque },
                t: 0.0,
                valor: if ataque > 0.0 { 0.0 } else { 1.0 },
                ganancia,
                pan_l: a.cos(),
                pan_r: a.sin(),
                soltada: false,
                retenida: false,
                edad: self.contador,
                vel: v127,
                vida: 0.0,
                retardo: z.env.retardo,
                ataque,
                mantener: z.env.mantener,
                k_decaer,
                sostener,
                soltar_zona: z.env.soltar,
                f_b: b,
                f_a: aa,
                f_z: [0.0; 2],
                f_activo: con_filtro,
            };
        }
        self.candidatas = cand;
    }

    fn soltar_voz(v: &mut Voz) {
        v.etapa = Etapa::Soltar;
        v.soltada = true;
    }

    pub fn note_off(&mut self, nota: u8) {
        let pedal = self.pedal;
        // Velocidad, nivel y antigüedad de la nota que se apaga (la más nueva si hay varias).
        let mut apagada: Option<(u64, u8, f32, f32)> = None;
        for v in self.voces.iter_mut().filter(|v| v.activa && v.nota == nota && !v.soltada) {
            if pedal {
                v.retenida = true;
            } else {
                if apagada.is_none_or(|a| v.edad >= a.0) {
                    apagada = Some((v.edad, v.vel, v.valor, v.vida));
                }
                Self::soltar_voz(v);
            }
        }
        if let Some((_, vel, valor, vida)) = apagada {
            self.tocar_soltar(nota, vel, valor, vida);
        }
    }

    /// Sonido de soltar la tecla, si el banco lo trae. Baja con la nota: su envolvente y, para las
    /// muestras que decaen solas, unos 3 dB por segundo (estimación) hasta -24 dB.
    fn tocar_soltar(&mut self, nota: u8, v127: u8, valor: f32, vida: f32) {
        let Some(banco) = self.banco.clone() else { return };
        let mut cand = std::mem::take(&mut self.candidatas);
        banco.zonas_de_soltar(self.preset, nota, v127, &mut cand);
        self.contador += 1;
        let nivel = valor.clamp(0.0, 1.0) * 10f32.powf(-(3.0 * vida).min(24.0) / 20.0);
        for &zi in cand.iter() {
            let z = &banco.presets[self.preset].zonas[zi];
            let m = &banco.muestras[z.muestra];
            let cents = (nota as i32 - z.tono_raiz) as f32 * z.escala + z.afin_cents;
            let a = (z.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
            let i = self.voz_libre();
            self.voces[i] = Voz {
                activa: true,
                nota,
                preset: self.preset as u16,
                zona: zi as u32,
                pos: z.inicio as f64,
                paso: (m.tasa as f64 / self.sr as f64) * 2f64.powf(cents as f64 / 1200.0),
                etapa: Etapa::Sostener,
                valor: 1.0,
                ganancia: nivel * self.controles.ganancia_vel(v127) * 10f32.powf(-z.atenuacion_db / 20.0),
                pan_l: a.cos(),
                pan_r: a.sin(),
                // Ya está "soltada": otro note_off no la corta ni vuelve a disparar.
                soltada: true,
                edad: self.contador,
                soltar_zona: z.env.soltar,
                ..Voz::VACIA
            };
        }
        self.candidatas = cand;
    }

    pub fn all_notes_off(&mut self) {
        for v in self.voces.iter_mut().filter(|v| v.activa) {
            Self::soltar_voz(v);
        }
    }

    pub fn sustain(&mut self, abajo: bool) {
        self.pedal = abajo;
        if !abajo {
            // Los apagadores bajan recién ahora: un sonido de soltar por cada tecla retenida.
            let mut notas: [Option<(u64, u8, f32, f32)>; 128] = [None; 128];
            for v in self.voces.iter_mut().filter(|v| v.activa && v.retenida) {
                v.retenida = false;
                let n = &mut notas[(v.nota & 127) as usize];
                if n.is_none_or(|a| v.edad >= a.0) {
                    *n = Some((v.edad, v.vel, v.valor, v.vida));
                }
                Self::soltar_voz(v);
            }
            for (nota, n) in notas.iter().enumerate() {
                if let Some((_, vel, valor, vida)) = *n {
                    self.tocar_soltar(nota as u8, vel, valor, vida);
                }
            }
        }
    }

    /// Suma el audio en `left`/`right`.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(banco) = self.banco.clone() else { return };
        let (sr, vol) = (self.sr, self.volumen);
        let n = left.len().min(right.len());
        // Deriva del motor síncrono: dos ondas muy lentas e inconmensurables que se mezclan (suena irregular, sin repetirse a la vista).
        let mult: f64 = if self.wow_cents > 0.0 {
            let tau = std::f64::consts::TAU;
            let [f0, f1] = self.wow_fase;
            let lfo = 0.6 * (tau * f0).sin() + 0.4 * (tau * f1).sin();
            let dt = n as f64 / sr as f64;
            self.wow_fase = [(f0 + 0.11 * dt).fract(), (f1 + 0.29 * dt).fract()];
            2f64.powf(self.wow_cents as f64 * lfo / 1200.0)
        } else {
            1.0
        };
        let pr = &banco.presets[self.preset.min(banco.presets.len() - 1)];
        for v in self.voces.iter_mut().filter(|v| v.activa) {
            let Some(z) = pr.zonas.get(v.zona as usize) else {
                v.activa = false;
                continue;
            };
            let soltar_s = self.controles.soltar_s().unwrap_or(v.soltar_zona.max(0.03));
            let k_soltar = 10f32.powf(-5.0 / (soltar_s * sr));
            let (k_decaer, sostener) = (v.k_decaer, v.sostener);
            let lazo = z.modo_loop == 1 || (z.modo_loop == 3 && !v.soltada);
            v.vida += n as f32 / sr;
            for i in 0..n {
                // ---- envolvente
                match v.etapa {
                    Etapa::Retardo => {
                        v.t += 1.0 / sr;
                        if v.t >= v.retardo {
                            v.etapa = Etapa::Ataque;
                            v.t = 0.0;
                        }
                    }
                    Etapa::Ataque => {
                        if v.ataque > 0.0 {
                            v.valor += 1.0 / (v.ataque * sr);
                        } else {
                            v.valor = 1.0;
                        }
                        if v.valor >= 1.0 {
                            v.valor = 1.0;
                            v.etapa = Etapa::Mantener;
                            v.t = 0.0;
                        }
                    }
                    Etapa::Mantener => {
                        v.t += 1.0 / sr;
                        if v.t >= v.mantener {
                            v.etapa = Etapa::Decaer;
                        }
                    }
                    Etapa::Decaer => {
                        v.valor = if k_decaer > 0.0 { v.valor * k_decaer } else { sostener };
                        if v.valor <= sostener {
                            v.valor = sostener;
                            v.etapa = Etapa::Sostener;
                        }
                    }
                    Etapa::Sostener => {}
                    Etapa::Soltar => {
                        v.valor = if k_soltar > 0.0 { v.valor * k_soltar } else { 0.0 };
                        if v.valor < 1e-5 {
                            v.activa = false;
                            break;
                        }
                    }
                }
                // ---- lectura con interpolación cúbica (Hermite)
                let ent = v.pos.floor();
                let f = (v.pos - ent) as f32;
                let i0 = ent as i64;
                let (ym, y0, y1, y2) = (
                    leer(&banco.smpl, z, lazo, i0 - 1),
                    leer(&banco.smpl, z, lazo, i0),
                    leer(&banco.smpl, z, lazo, i0 + 1),
                    leer(&banco.smpl, z, lazo, i0 + 2),
                );
                let (c1, c2) = (0.5 * (y1 - ym), 0.5 * (y2 - y0));
                let mut x = y0 + f * (c1 + f * ((3.0 * (y1 - y0) - 2.0 * c1 - c2) + f * (-2.0 * (y1 - y0) + c1 + c2)));
                if v.f_activo {
                    let y = v.f_b[0] * x + v.f_z[0];
                    v.f_z[0] = v.f_b[1] * x - v.f_a[0] * y + v.f_z[1];
                    v.f_z[1] = v.f_b[2] * x - v.f_a[1] * y;
                    x = y;
                }
                let s = x * v.valor * v.ganancia * vol;
                left[i] += s * v.pan_l;
                right[i] += s * v.pan_r;
                // ---- avance
                v.pos += v.paso * mult;
                if lazo && z.fin_loop > z.ini_loop && v.pos >= z.fin_loop as f64 {
                    v.pos -= (z.fin_loop - z.ini_loop) as f64;
                } else if v.pos >= z.fin as f64 {
                    v.activa = false;
                    break;
                }
            }
        }
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod pruebas_sampler {
    use super::super::sf2::pruebas_sf2::{escribir_temporal, sf2_sintetico};
    use super::super::testutil::tone_level;
    use super::*;

    fn sampler_con(extra: &[(u16, i16)], nombre: &str) -> Sampler {
        let ruta = escribir_temporal(nombre, &sf2_sintetico(extra, false));
        let mut s = Sampler::new();
        s.set_sample_rate(44_100.0);
        let _ = s.set_banco(Some(Arc::new(Banco::abrir(&ruta).unwrap())), 0);
        s
    }

    fn render(s: &mut Sampler, n: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        s.render(&mut l, &mut r);
        (l, r)
    }

    #[test]
    fn la_nota_raiz_suena_a_su_altura_y_las_otras_se_transponen() {
        let mut s = sampler_con(&[], "nordicoe_prueba_c.sf2");
        // La muestra es un seno de 8 ciclos cada 100 cuadros a 44100 Hz: 3528 Hz, raíz = La 4 (69).
        s.note_on(69, 1.0);
        let (l, _) = render(&mut s, 8000);
        let f_raiz = 44_100.0 * 8.0 / 100.0;
        assert!(tone_level(&l[2000..6000], f_raiz, 44_100.0) > 0.05, "no suena en la raíz");
        s.reset();
        s.note_on(81, 1.0); // una octava arriba
        let (l, _) = render(&mut s, 8000);
        assert!(tone_level(&l[2000..6000], 2.0 * f_raiz, 44_100.0) > 0.05, "no sube una octava");
        assert!(tone_level(&l[2000..6000], f_raiz, 44_100.0) < 0.01);
    }

    #[test]
    fn el_bucle_sostiene_mas_alla_de_la_muestra_y_soltar_la_apaga() {
        let mut s = sampler_con(&[], "nordicoe_prueba_d.sf2");
        s.note_on(69, 1.0);
        // La muestra dura 2000 cuadros (~45 ms): con bucle tiene que seguir sonando mucho después.
        let (l, _) = render(&mut s, 44_100);
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        assert!(rms(&l[40_000..44_000]) > 0.05, "el bucle no sostiene");
        s.note_off(69);
        let (_, _) = render(&mut s, 4_000);
        let (l2, _) = render(&mut s, 4_000);
        assert_eq!(s.voces_activas(), 0, "la voz sigue activa después de soltar");
        assert!(rms(&l2) < 1e-4);
    }

    #[test]
    fn la_velocidad_y_la_atenuacion_escalan_el_volumen() {
        let mut s = sampler_con(&[(48, 60)], "nordicoe_prueba_e.sf2"); // 6 dB de atenuación
        let mut t = sampler_con(&[], "nordicoe_prueba_f.sf2");
        s.note_on(69, 1.0);
        t.note_on(69, 1.0);
        let (a, _) = render(&mut s, 6000);
        let (b, _) = render(&mut t, 6000);
        let pico = |x: &[f32]| x[2000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let rel = 20.0 * (pico(&a) / pico(&b)).log10();
        assert!((rel + 6.0).abs() < 0.5, "atenuación {rel} dB");
        t.reset();
        t.note_on(69, 0.5);
        let (c, _) = render(&mut t, 6000);
        let rel_vel = 20.0 * (pico(&c) / pico(&b)).log10();
        assert!((rel_vel + 12.0).abs() < 1.0, "velocidad media {rel_vel} dB (cuadrática: −12 dB)"); // (0,5)² = −12 dB
    }

    #[test]
    fn el_pedal_retiene_las_notas_soltadas_y_el_filtro_oscurece() {
        let mut s = sampler_con(&[], "nordicoe_prueba_g.sf2");
        s.sustain(true);
        s.note_on(69, 1.0);
        render(&mut s, 2000);
        s.note_off(69);
        render(&mut s, 2000);
        assert_eq!(s.voces_activas(), 1, "el pedal no retiene");
        s.sustain(false);
        render(&mut s, 44_100);
        assert_eq!(s.voces_activas(), 0);
        // Pasabajos en 2 kHz (centésimas: 1200·log2(2000/8.176) ≈ 9 500): el seno de 3,5 kHz cae mucho.
        let mut oscuro = sampler_con(&[(8, 9500)], "nordicoe_prueba_h.sf2");
        let mut claro = sampler_con(&[], "nordicoe_prueba_i.sf2");
        oscuro.note_on(69, 1.0);
        claro.note_on(69, 1.0);
        let (o, _) = render(&mut oscuro, 8000);
        let (c, _) = render(&mut claro, 8000);
        let f = 44_100.0 * 8.0 / 100.0;
        assert!(tone_level(&o[3000..7000], f, 44_100.0) < 0.4 * tone_level(&c[3000..7000], f, 44_100.0));
    }

    fn pico(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn dynamics_apagado_iguala_las_velocidades_y_los_grados_abren_el_rango() {
        let nivel_db = |dinamica: u8, vel: f32| {
            let mut s = sampler_con(&[], "nordicoe_prueba_j.sf2");
            s.controles.dinamica = dinamica;
            s.note_on(69, vel);
            let (l, _) = render(&mut s, 6000);
            20.0 * pico(&l[2000..]).log10()
        };
        // Apagado: suave y fuerte suenan igual.
        assert!((nivel_db(0, 0.2) - nivel_db(0, 1.0)).abs() < 0.1);
        // Cada grado abre más el rango: 1 < 2 < 3 de diferencia entre suave y fuerte.
        let rango = |d: u8| nivel_db(d, 1.0) - nivel_db(d, 0.2);
        assert!(rango(1) > 3.0 && rango(1) < rango(2) && rango(2) < rango(3), "{} {} {}", rango(1), rango(2), rango(3));
        // El grado 3 es la curva cuadrática del SF2: 0,2 de velocidad ≈ −28 dB.
        assert!((rango(3) - 28.0).abs() < 1.5, "{}", rango(3));
    }

    #[test]
    fn filter_vel_oscurece_las_notas_suaves() {
        let agudos = |filtro: bool, vel: f32| {
            let mut s = sampler_con(&[], "nordicoe_prueba_k.sf2");
            s.controles.dinamica = 0; // mismo volumen: lo único que cambia es el filtro
            s.controles.filtro_vel = filtro;
            s.note_on(69, vel);
            let (l, _) = render(&mut s, 8000);
            tone_level(&l[3000..7000], 44_100.0 * 8.0 / 100.0, 44_100.0)
        };
        let (suave, fuerte) = (agudos(true, 0.15), agudos(true, 1.0));
        assert!(suave < 0.35 * fuerte, "suave {suave} fuerte {fuerte}");
        // Sin FILTER VEL no hay diferencia.
        assert!((agudos(false, 0.15) / agudos(false, 1.0) - 1.0).abs() < 0.02);
    }

    #[test]
    fn attack_alarga_la_subida() {
        let sube = |ataque: f32| {
            let mut s = sampler_con(&[], "nordicoe_prueba_l.sf2");
            s.controles.ataque = ataque;
            s.note_on(69, 1.0);
            let (l, _) = render(&mut s, 44_100);
            (pico(&l[0..880]), pico(&l[30_000..]))
        };
        let (rapido_ini, rapido_fin) = sube(0.0);
        let (lento_ini, lento_fin) = sube(0.6); // ≈ 0,19 s
        assert!(rapido_ini > 0.5 * rapido_fin, "el ataque normal ya suena al instante");
        assert!(lento_ini < 0.15 * lento_fin, "con ATTACK alto arranca casi mudo: {lento_ini} vs {lento_fin}");
        assert!(lento_fin > 0.9 * rapido_fin, "y termina en el mismo nivel");
    }

    #[test]
    fn decay_release_a_las_doce_sostiene_a_la_izquierda_decae_y_a_la_derecha_alarga_la_caida() {
        let mut s = sampler_con(&[], "nordicoe_prueba_m.sf2");
        s.controles.decay_release = 0.5;
        s.note_on(69, 1.0);
        let (a, _) = render(&mut s, 44_100);
        let (b, _) = render(&mut s, 44_100);
        assert!(pico(&b) > 0.9 * pico(&a), "a las 12 en punto es SUSTAIN");

        let mut izq = sampler_con(&[], "nordicoe_prueba_n.sf2");
        izq.controles.decay_release = 0.1;
        izq.note_on(69, 1.0);
        let (a, _) = render(&mut izq, 22_050);
        let (b, _) = render(&mut izq, 44_100);
        assert!(pico(&b[22_050..]) < 0.05 * pico(&a[2000..]), "a la izquierda decae aunque siga apretada la tecla");

        let cola = |knob: f32| {
            let mut s = sampler_con(&[], "nordicoe_prueba_o.sf2");
            s.controles.decay_release = knob;
            s.note_on(69, 1.0);
            render(&mut s, 8000);
            s.note_off(69);
            render(&mut s, 44_100);
            s.voces_activas()
        };
        assert_eq!(cola(0.5), 0, "con RELEASE corto la voz ya terminó");
        assert_eq!(cola(0.9), 1, "con RELEASE largo todavía suena un segundo después de soltar");
    }

    #[test]
    fn el_sonido_de_soltar_suena_solo_al_soltar_la_tecla_o_el_pedal() {
        let mut s = sampler_con(&[], "nordicoe_prueba_p.sf2");
        let mut banco = Banco::abrir(&escribir_temporal("nordicoe_prueba_q.sf2", &sf2_sintetico(&[], false))).unwrap();
        let mut rel = banco.presets[0].zonas[0].clone();
        rel.al_soltar = true;
        rel.modo_loop = 0;
        banco.presets[0].zonas.push(rel);
        let _ = s.set_banco(Some(Arc::new(banco)), 0);
        s.note_on(69, 1.0);
        assert_eq!(s.voces_activas(), 1, "al apretar no suena el de soltar");
        s.note_off(69);
        assert_eq!(s.voces_activas(), 2);
        s.note_off(69);
        assert_eq!(s.voces_activas(), 2, "un segundo note_off no lo repite");
        render(&mut s, 44_100);
        assert_eq!(s.voces_activas(), 0);
        s.sustain(true);
        s.note_on(69, 1.0);
        s.note_off(69);
        assert_eq!(s.voces_activas(), 1, "con pedal todavía no");
        s.sustain(false);
        assert_eq!(s.voces_activas(), 2);
    }

    #[test]
    fn sin_banco_no_suena_y_no_falla() {
        let mut s = Sampler::new();
        s.note_on(60, 1.0);
        let (l, r) = render(&mut s, 256);
        assert!(l.iter().chain(r.iter()).all(|v| *v == 0.0));
    }
}
