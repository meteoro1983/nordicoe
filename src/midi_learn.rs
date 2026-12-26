//! MIDI learn: enlaza un mando de tu controlador (CC) con una perilla, barra o fader de NORDICOe.
//!
//! * **Aprender**: con MIDI LEARN encendido (MENU → AJUSTES), se toca un control en pantalla y se mueve el mando.
//! * **Sonar**: el hilo de audio guarda el valor del CC y `NordicoeParams::vf` lo usa en lugar del valor del parámetro,
//!   así el mando anda **aunque la ventana esté cerrada**. Con la ventana abierta, la interfaz pasa además ese valor al
//!   parámetro real (se mueve la perilla, queda en la sesión del DAW y el control vuelve a responder al mouse).
//! * Solo se enlazan controles de valor continuo (perillas, barras, faders). Cualquier canal MIDI vale (omni).
//! * Los enlaces se guardan en `%APPDATA%\NORDICOe\midi_learn.txt` (`cc = id del parámetro`).

use nih_plug::prelude::ParamPtr;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

const MAX: usize = 256;

pub struct Aprendiz {
    /// MIDI LEARN encendido.
    pub modo: AtomicBool,
    ids: OnceLock<Vec<(String, ParamPtr)>>,
    por_ptr: OnceLock<HashMap<ParamPtr, usize>>,
    /// Para cada CC: índice del parámetro enlazado (−1 = ninguno).
    cc_destino: Vec<AtomicI16>,
    valor: Vec<AtomicU32>,
    activo: Vec<AtomicBool>,
    /// Control que espera un mando (índice).
    espera: Mutex<Option<usize>>,
    /// Último CC recibido: (contador << 8) | cc.
    ultimo: AtomicU32,
    visto: AtomicU32,
    /// Texto de estado para mostrar.
    pub mensaje: Mutex<String>,
    ruta: std::path::PathBuf,
}

impl Aprendiz {
    pub fn nuevo() -> Self {
        Self::con_ruta(Self::archivo())
    }

    pub fn con_ruta(ruta: std::path::PathBuf) -> Self {
        Aprendiz {
            ruta,
            modo: AtomicBool::new(false),
            ids: OnceLock::new(),
            por_ptr: OnceLock::new(),
            cc_destino: (0..128).map(|_| AtomicI16::new(-1)).collect(),
            valor: (0..MAX).map(|_| AtomicU32::new(0)).collect(),
            activo: (0..MAX).map(|_| AtomicBool::new(false)).collect(),
            espera: Mutex::new(None),
            ultimo: AtomicU32::new(0),
            visto: AtomicU32::new(0),
            mensaje: Mutex::new(String::new()),
        }
    }

    fn archivo() -> std::path::PathBuf {
        std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, std::path::PathBuf::from).join("NORDICOe").join("midi_learn.txt")
    }

    /// Se llama una vez, con la lista de parámetros del plugin (`param_map`). Solo se enlazan los continuos (índice < MAX).
    pub fn registrar(&self, mapa: Vec<(String, ParamPtr, String)>) {
        let ids: Vec<(String, ParamPtr)> = mapa.into_iter().map(|(id, p, _)| (id, p)).collect();
        let por_ptr: HashMap<ParamPtr, usize> = ids.iter().enumerate().filter(|(i, _)| *i < MAX).map(|(i, (_, p))| (*p, i)).collect();
        let _ = self.ids.set(ids);
        let _ = self.por_ptr.set(por_ptr);
        if let Ok(t) = std::fs::read_to_string(&self.ruta) {
            for l in t.lines().map(str::trim) {
                if let Some((cc, id)) = l.split_once('=') {
                    if let (Ok(cc), Some(i)) = (cc.trim().parse::<usize>(), self.ids.get().and_then(|v| v.iter().position(|(n, _)| n == id.trim()))) {
                        if cc < 128 && i < MAX {
                            self.cc_destino[cc].store(i as i16, Ordering::Relaxed);
                        }
                    }
                }
            }
        }
    }

    fn guardar(&self) {
        let Some(ids) = self.ids.get() else { return };
        let t: String = (0..128).filter_map(|cc| {
            let d = self.cc_destino[cc].load(Ordering::Relaxed);
            (d >= 0).then(|| format!("{cc}={}\n", ids[d as usize].0))
        }).collect();
        if let Some(d) = self.ruta.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&self.ruta, t);
    }

    // ── hilo de audio (sin bloqueos ni reservas de memoria) ──

    pub fn recibir(&self, cc: u8, valor: f32) {
        let cc = (cc & 0x7F) as usize;
        let n = (self.ultimo.load(Ordering::Relaxed) >> 8).wrapping_add(1);
        self.ultimo.store((n << 8) | cc as u32, Ordering::Relaxed);
        let d = self.cc_destino[cc].load(Ordering::Relaxed);
        if d >= 0 {
            self.valor[d as usize].store(valor.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
            self.activo[d as usize].store(true, Ordering::Release);
        }
    }

    /// Valor normalizado que manda el mando enlazado a ese parámetro, si todavía no pasó al parámetro real.
    pub fn sobre(&self, ptr: ParamPtr) -> Option<f32> {
        let i = *self.por_ptr.get()?.get(&ptr)?;
        self.activo[i].load(Ordering::Acquire).then(|| f32::from_bits(self.valor[i].load(Ordering::Relaxed)))
    }

    // ── interfaz ──

    pub fn encendido(&self) -> bool {
        self.modo.load(Ordering::Relaxed)
    }

    pub fn alternar(&self) {
        let v = !self.encendido();
        self.modo.store(v, Ordering::Relaxed);
        *self.espera.lock().unwrap() = None;
        *self.mensaje.lock().unwrap() = if v { tr!("Tocá una perilla, barra o fader en pantalla y después mové el mando del controlador.", "Click a knob, drawbar or fader on screen, then move the control on your controller.").into() } else { String::new() };
    }

    /// En modo aprender, el control tocado queda esperando un mando. Devuelve `true` si se tomó el clic.
    pub fn interceptar(&self, ptr: ParamPtr) -> bool {
        if !self.encendido() {
            return false;
        }
        if let Some(i) = self.por_ptr.get().and_then(|m| m.get(&ptr)).copied() {
            *self.espera.lock().unwrap() = Some(i);
            self.visto.store(self.ultimo.load(Ordering::Relaxed), Ordering::Relaxed);
            let nombre = unsafe { ptr.name().to_string() };
            *self.mensaje.lock().unwrap() = trf!("Esperando un mando para «{nombre}»: movelo ahora.", "Waiting for a control for «{nombre}»: move it now.");
        }
        true
    }

    /// 0 = esperando mando, 1 = ya tiene mando, `None` = nada.
    pub fn estado_de(&self, ptr: ParamPtr) -> Option<u8> {
        let i = *self.por_ptr.get()?.get(&ptr)?;
        if self.encendido() && *self.espera.lock().unwrap() == Some(i) {
            return Some(0);
        }
        (0..128).any(|cc| self.cc_destino[cc].load(Ordering::Relaxed) == i as i16).then_some(1)
    }

    /// Una vez por cuadro: cierra el aprendizaje cuando llega un CC nuevo y devuelve los valores que hay que pasar a los parámetros reales.
    pub fn cuadro(&self) -> Vec<(ParamPtr, f32)> {
        if self.encendido() {
            let esperando = *self.espera.lock().unwrap();
            if let Some(i) = esperando {
                let u = self.ultimo.load(Ordering::Relaxed);
                if u != self.visto.load(Ordering::Relaxed) {
                    let cc = (u & 0x7F) as usize;
                    for k in 0..128 {
                        if self.cc_destino[k].load(Ordering::Relaxed) == i as i16 {
                            self.cc_destino[k].store(-1, Ordering::Relaxed);
                        }
                    }
                    self.cc_destino[cc].store(i as i16, Ordering::Relaxed);
                    self.guardar();
                    *self.espera.lock().unwrap() = None;
                    let nombre = self.ids.get().map(|v| unsafe { v[i].1.name().to_string() }).unwrap_or_default();
                    *self.mensaje.lock().unwrap() = trf!("Listo: el mando CC {cc} controla «{nombre}».", "Done: control CC {cc} drives «{nombre}».");
                }
            }
        }
        let mut salida = Vec::new();
        if let Some(ids) = self.ids.get() {
            for i in 0..ids.len().min(MAX) {
                if self.activo[i].swap(false, Ordering::AcqRel) {
                    salida.push((ids[i].1, f32::from_bits(self.valor[i].load(Ordering::Relaxed))));
                }
            }
        }
        salida
    }

    pub fn borrar_todo(&self) {
        for c in &self.cc_destino {
            c.store(-1, Ordering::Relaxed);
        }
        self.guardar();
        *self.mensaje.lock().unwrap() = tr!("Se borraron todos los enlaces.", "All links were cleared.").into();
    }

    /// Lista legible de enlaces: «CC 21 → nombre».
    pub fn lista(&self) -> Vec<String> {
        let Some(ids) = self.ids.get() else { return Vec::new() };
        (0..128).filter_map(|cc| {
            let d = self.cc_destino[cc].load(Ordering::Relaxed);
            (d >= 0).then(|| format!("CC {cc} → {}", unsafe { ids[d as usize].1.name() }))
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NordicoeParams;
    use nih_plug::prelude::*;

    #[test]
    fn un_mando_aprendido_mueve_la_perilla_y_pasa_al_parametro() {
        let ruta = std::env::temp_dir().join("nordicoe_midi_learn_prueba.txt");
        let _ = std::fs::remove_file(&ruta);
        let p = NordicoeParams::default();
        let a = Aprendiz::con_ruta(ruta.clone());
        a.registrar(p.param_map());
        let ptr = p.pn_bright.as_ptr();
        // Sin modo aprender no se toma el clic ni hay efecto.
        assert!(!a.interceptar(ptr));
        a.alternar();
        assert!(a.interceptar(ptr));
        assert_eq!(a.estado_de(ptr), Some(0));
        a.recibir(21, 0.75); // el mando se mueve: queda enlazado
        assert!(a.cuadro().is_empty());
        assert_eq!(a.estado_de(ptr), Some(1));
        a.recibir(21, 0.25);
        assert_eq!(a.sobre(ptr), Some(0.25));
        let v = a.cuadro();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].1, 0.25);
        assert_eq!(a.sobre(ptr), None); // ya pasó al parámetro real
        a.recibir(22, 0.5); // otro CC sin enlace: nada
        assert!(a.cuadro().is_empty());
        // Se guarda y se recupera en otra instancia.
        let b = Aprendiz::con_ruta(ruta.clone());
        b.registrar(p.param_map());
        b.recibir(21, 1.0);
        assert_eq!(b.sobre(ptr), Some(1.0));
        assert_eq!(b.lista().len(), 1);
        let _ = std::fs::remove_file(ruta);
    }
}
