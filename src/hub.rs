//! Bibliotecas SF2 del plugin: escaneo de carpetas, carga en segundo plano y entrega al audio.
//!
//! Nada de esto corre en el hilo de audio. El escaneo y la carga (que pueden tardar segundos y
//! ocupar cientos de MB) los hace un hilo aparte; el audio solo **recoge** el banco ya cargado de un
//! buzón con `try_lock` (si no puede, lo intenta en el bloque siguiente) y **devuelve** el banco
//! viejo para que se libere fuera del audio.
//!
//! Configuración (carpeta `%APPDATA%\NORDICOe\`):
//! * `Bibliotecas\`: carpeta que siempre se escanea (copiá ahí tus SF2).
//! * `carpetas.txt`: una carpeta o archivo `.sf2` por línea para escanear además (`#` comenta).
//! * `nordicoe_bibliotecas.ini`: registro de creador, fuente, licencia, grupo de uso y categoría
//!   (ver `engine::biblioteca`).

use crate::engine::biblioteca::{self, Escaneo, Ficha, Registro};
use crate::engine::sf2::Banco;
use crate::engine::MotorSel;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Sonidos para listar: (biblioteca, preset, etiqueta). Compartido: armarlo en cada cuadro trababa las listas.
pub type Opciones = Arc<Vec<(Arc<Ficha>, usize, String)>>;

/// Máximo de archivos que se miran al escanear.
const LIMITE_ARCHIVOS: usize = 4000;

/// Lo que el hilo de carga le deja al audio.
/// Ranuras de biblioteca: las tres de los motores [órgano, piano, sample] y las capas extra B y C de Piano (3, 4), de Sample (5, 6) y de Organ (7, 8).
pub const RANURAS: usize = 9;

/// Ranura de la capa `capa` (0 = A, la del motor; 1 y 2 = B y C) de un motor. El Organ no tiene capas extra.
pub fn ranura(m: MotorSel, capa: usize) -> usize {
    match (m, capa) {
        (MotorSel::Piano, 1 | 2) => 2 + capa,
        (MotorSel::Sample, 1 | 2) => 4 + capa,
        (MotorSel::Organ, 1 | 2) => 6 + capa,
        _ => i(m),
    }
}

pub enum Entrega {
    /// Biblioteca nueva, ya cargada, con el sonido elegido.
    Banco(Arc<Banco>, usize),
    /// Otro sonido de la biblioteca que ya está cargada.
    Preset(usize),
    /// Sacar la biblioteca.
    Quitar,
}

/// Lo que la interfaz muestra de cada motor.
#[derive(Clone, Default)]
pub struct EstadoMotor {
    pub ficha: Option<Ficha>,
    pub preset: usize,
    pub nombre: String,
    pub credito: String,
    pub aviso: String,
    pub cargando: bool,
}

pub struct Hub {
    dir: PathBuf,
    escaneo: Mutex<Arc<Escaneo>>,
    /// Turno de carga de bibliotecas.
    turno: Mutex<()>,
    escaneando: AtomicBool,
    registro: Mutex<Registro>,
    buzon: [Mutex<Option<Entrega>>; RANURAS],
    estado: [Mutex<EstadoMotor>; RANURAS],
    basura: Mutex<Vec<Arc<Banco>>>,
    /// Número de pedido de cada motor: una carga lenta que llega tarde (porque se eligió otra cosa) se descarta.
    pedido: [AtomicU64; RANURAS],
    /// Listas ya armadas, por (motor, clase); valen mientras el escaneo sea el mismo.
    listas: Mutex<std::collections::HashMap<(u8, String), (Arc<Escaneo>, Opciones)>>,
}

/// Nombre de un sonido sin carpeta, versión ni separadores: «Grand__White Grand XL  6.3.npno» = «White Grand XL 6.3.sf2».
pub fn clave_sonido(ruta: &Path) -> String {
    let t = ruta.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut t = t.rsplit("__").next().unwrap_or_default();
    if let Some((antes, despues)) = t.rsplit_once('.') {
        if !despues.is_empty() && despues.chars().all(|c| c.is_ascii_digit()) {
            t = antes.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches([' ', '_']);
        }
    }
    t.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
}

fn i(m: MotorSel) -> usize {
    match m {
        MotorSel::Organ => 0,
        MotorSel::Piano => 1,
        MotorSel::Sample => 2,
    }
}

fn motor_nord(m: MotorSel) -> biblioteca::Motor {
    match m {
        MotorSel::Organ => biblioteca::Motor::Organ,
        MotorSel::Piano => biblioteca::Motor::Piano,
        MotorSel::Sample => biblioteca::Motor::SampleSynth,
    }
}

/// `%APPDATA%\NORDICOe` (o la carpeta temporal si no hay).
fn carpeta_de_config() -> PathBuf {
    std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("NORDICOe")
}

/// Carpeta donde está el `.clap` cargado (solo Windows).
#[cfg(windows)]
fn carpeta_del_plugin() -> Option<PathBuf> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExW(flags: u32, nombre: *const core::ffi::c_void, modulo: *mut *mut core::ffi::c_void) -> i32;
        fn GetModuleFileNameW(modulo: *mut core::ffi::c_void, ruta: *mut u16, tam: u32) -> u32;
    }
    let mut m: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut buf = [0u16; 1024];
    // SAFETY: flags 4|2 = dirección dentro del módulo, sin contar referencia; el búfer tiene el tamaño indicado.
    unsafe {
        if GetModuleHandleExW(4 | 2, carpeta_del_plugin as *const core::ffi::c_void, &mut m) == 0 {
            return None;
        }
        let n = GetModuleFileNameW(m, buf.as_mut_ptr(), buf.len() as u32) as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(Path::to_path_buf)
    }
}

#[cfg(not(windows))]
fn carpeta_del_plugin() -> Option<PathBuf> {
    None
}

impl Hub {
    pub fn nuevo() -> Arc<Hub> {
        let dir = carpeta_de_config();
        let _ = std::fs::create_dir_all(dir.join("Bibliotecas"));
        Arc::new(Hub {
            listas: Default::default(),
            dir,
            escaneo: Mutex::new(Arc::new(Escaneo::default())),
            turno: Mutex::new(()),
            escaneando: AtomicBool::new(false),
            registro: Mutex::new(Registro::default()),
            buzon: Default::default(),
            estado: Default::default(),
            basura: Mutex::new(Vec::new()),
            pedido: Default::default(),
        })
    }

    pub fn dir_config(&self) -> &Path {
        &self.dir
    }

    /// Bibliotecas que viajan con el plugin: carpeta `NORDICOe_Fijas` junto al `.clap`. El VST3 está dentro de
    /// `NORDICOe.vst3/Contents/x86_64-win/`, así que también se mira junto al paquete y en la carpeta CLAP del
    /// usuario, para no tener dos copias. Si no está en ningún lado, `Fijas` dentro de la configuración.
    pub fn dir_fijas(&self) -> PathBuf {
        let propia = carpeta_del_plugin();
        let junto_al_vst3 = propia.as_deref().and_then(|d| d.ancestors().nth(3)).map(Path::to_path_buf);
        let clap = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs").join("Common").join("CLAP"));
        [propia, junto_al_vst3, clap]
            .into_iter()
            .flatten()
            .map(|d| d.join("NORDICOe_Fijas"))
            .find(|d| d.is_dir())
            .unwrap_or_else(|| self.dir.join("Fijas"))
    }

    fn carpetas(&self) -> Vec<PathBuf> {
        let mut c = vec![self.dir_fijas(), self.dir.join("Bibliotecas")];
        if let Ok(t) = std::fs::read_to_string(self.dir.join("carpetas.txt")) {
            for l in t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
                c.push(PathBuf::from(l.trim_matches('"')));
            }
        }
        c
    }

    fn leer_registro(&self) -> Registro {
        // Primero el registro de las fijas; el del usuario puede pisarlo.
        let mut r = Registro::desde_archivo(&self.dir_fijas().join("nordicoe_fijas.ini"));
        r.unir(Registro::desde_archivo(&self.dir.join("nordicoe_bibliotecas.ini")));
        // Lo que se clasificó a mano desde el LCD (categoría y clase) pisa a todo lo anterior.
        r.unir(Registro::desde_archivo(&self.dir.join("clasificacion.ini")));
        *self.registro.lock().unwrap() = r.clone();
        r
    }

    /// Vuelve a leer el registro y recorre las carpetas, en un hilo aparte.
    pub fn escanear(self: &Arc<Self>) {
        if self.escaneando.swap(true, Ordering::AcqRel) {
            return;
        }
        let hub = self.clone();
        let hilo = std::thread::Builder::new().name("nordicoe-escaneo".into()).spawn(move || {
            let registro = hub.leer_registro();
            let e = biblioteca::escanear(&hub.carpetas(), &registro, LIMITE_ARCHIVOS);
            *hub.escaneo.lock().unwrap() = Arc::new(e);
            hub.escaneando.store(false, Ordering::Release);
        });
        if hilo.is_err() {
            self.escaneando.store(false, Ordering::Release);
        }
    }

    pub fn escaneando(&self) -> bool {
        self.escaneando.load(Ordering::Acquire)
    }

    /// Lista de bibliotecas aceptadas (una copia barata: se puede pedir en cada cuadro).
    pub fn escaneo(&self) -> Arc<Escaneo> {
        self.escaneo.lock().unwrap().clone()
    }

    pub fn estado(&self, m: MotorSel) -> EstadoMotor {
        self.estado_en(i(m))
    }

    /// Estado de la capa extra `capa` (1 = B, 2 = C) de Piano o Sample (0 = la A, igual que `estado`).
    pub fn estado_capa(&self, m: MotorSel, capa: usize) -> EstadoMotor {
        self.estado_en(ranura(m, capa))
    }

    fn estado_en(&self, r: usize) -> EstadoMotor {
        self.estado[r].lock().unwrap().clone()
    }

    /// Elige el sonido `preset` de la biblioteca `ruta` para el motor `m`. Si esa biblioteca ya está
    /// cargada en ese motor solo cambia de sonido; si no, la carga en un hilo aparte.
    pub fn elegir(self: &Arc<Self>, m: MotorSel, ruta: &Path, preset: usize) {
        self.elegir_en(i(m), m, ruta, preset);
    }

    /// Igual que `elegir`, para la capa extra `capa` (1 = B, 2 = C) de Piano o Sample.
    pub fn elegir_capa(self: &Arc<Self>, m: MotorSel, capa: usize, ruta: &Path, preset: usize) {
        self.elegir_en(ranura(m, capa), m, ruta, preset);
    }

    fn elegir_en(self: &Arc<Self>, r: usize, _m: MotorSel, ruta: &Path, preset: usize) {
        let n = self.pedido[r].fetch_add(1, Ordering::AcqRel) + 1;
        {
            let mut e = self.estado[r].lock().unwrap();
            if let Some(f) = e.ficha.clone().filter(|f| f.ruta == ruta && !e.cargando) {
                if let Some(s) = f.sonidos.iter().find(|s| s.preset == preset) {
                    e.preset = preset;
                    e.nombre = s.nombre.clone();
                    e.credito = f.credito(&s.nombre);
                    drop(e);
                    *self.buzon[r].lock().unwrap() = Some(Entrega::Preset(preset));
                    return;
                }
            }
            e.cargando = true;
            e.aviso.clear();
        }
        let hub = self.clone();
        let ruta = ruta.to_path_buf();
        let hilo = std::thread::Builder::new().name("nordicoe-carga".into()).spawn(move || {
            // Una sola carga por vez: cada archivo puede pesar cientos de MB. Los pedidos que quedaron viejos
            // mientras esperaban turno ni se abren.
            let _turno = hub.turno.lock().unwrap_or_else(|e| e.into_inner());
            if hub.pedido[r].load(Ordering::Acquire) != n {
                return;
            }
            let registro = hub.registro.lock().unwrap().clone();
            let ruta = crate::engine::npno::resolver(&ruta, &hub.carpetas());
            let resultado = biblioteca::cargar(&ruta, &registro);
            if hub.pedido[r].load(Ordering::Acquire) != n {
                return; // mientras tanto se eligió otra cosa
            }
            let mut e = hub.estado[r].lock().unwrap();
            e.cargando = false;
            match resultado {
                Ok(c) => {
                    let preset = c.ficha.sonidos.iter().find(|s| s.preset == preset).map_or_else(|| c.ficha.sonidos.first().map(|s| s.preset).unwrap_or(0), |s| s.preset);
                    let nombre = c.banco.presets.get(preset).map_or_else(String::new, |p| p.nombre.clone());
                    e.credito = c.ficha.credito(&nombre);
                    e.nombre = nombre;
                    e.preset = preset;
                    e.ficha = Some(c.ficha.clone());
                    drop(e);
                    *hub.buzon[r].lock().unwrap() = Some(Entrega::Banco(c.banco, preset));
                }
                Err(r) => {
                    e.aviso = r.mensaje().to_string();
                }
            }
        });
        if hilo.is_err() {
            let mut e = self.estado[r].lock().unwrap();
            e.cargando = false;
            e.aviso = tr!("no se pudo iniciar la carga", "could not start loading").into();
        }
    }

    /// Saca la biblioteca de un motor (vuelve a sonar la síntesis).
    pub fn quitar(&self, m: MotorSel) {
        self.quitar_en(i(m));
    }

    /// Saca la biblioteca de una capa extra.
    pub fn quitar_capa(&self, m: MotorSel, capa: usize) {
        self.quitar_en(ranura(m, capa));
    }

    fn quitar_en(&self, r: usize) {
        self.pedido[r].fetch_add(1, Ordering::AcqRel);
        *self.estado[r].lock().unwrap() = EstadoMotor::default();
        *self.buzon[r].lock().unwrap() = Some(Entrega::Quitar);
    }

    /// Lo que guarda la sesión del DAW para recordar la elección: «ruta|sonido».
    pub fn texto_de(ruta: &Path, preset: usize) -> String {
        format!("{}|{}", ruta.display(), preset)
    }

    /// Vuelve a elegir lo que guardó la sesión.
    pub fn restaurar(self: &Arc<Self>, m: MotorSel, texto: &str) {
        self.restaurar_capa(m, 0, texto);
    }

    pub fn restaurar_capa(self: &Arc<Self>, m: MotorSel, capa: usize, texto: &str) {
        if let Some((ruta, preset)) = texto.rsplit_once('|') {
            if let (false, Ok(p)) = (ruta.is_empty(), preset.parse::<usize>()) {
                self.leer_registro();
                self.elegir_capa(m, capa, &self.ubicar(Path::new(ruta)), p);
            }
        }
    }

    /// Si el archivo guardado ya no está (un SF2 borrado, otra PC), busca la biblioteca del mismo sonido.
    pub fn ubicar(&self, ruta: &Path) -> PathBuf {
        if ruta.is_file() {
            return ruta.to_path_buf();
        }
        let clave = clave_sonido(ruta);
        self.escaneo().fichas.iter().find(|f| clave_sonido(&f.ruta) == clave).map_or_else(|| ruta.to_path_buf(), |f| f.ruta.clone())
    }

    // ---- lado del audio

    /// Recoge, sin bloquear, lo que haya para el motor `m`.
    pub fn recoger(&self, m: MotorSel) -> Option<Entrega> {
        self.recoger_capa(m, 0)
    }

    pub fn recoger_capa(&self, m: MotorSel, capa: usize) -> Option<Entrega> {
        self.buzon[ranura(m, capa)].try_lock().ok().and_then(|mut b| b.take())
    }

    /// Entrega bancos viejos para que los libere otro hilo. Lo que no se pueda entregar ahora queda en `pendientes`.
    pub fn descartar(&self, pendientes: &mut Vec<Arc<Banco>>) {
        if pendientes.is_empty() {
            return;
        }
        if let Ok(mut b) = self.basura.try_lock() {
            b.append(pendientes);
        }
    }

    /// Libera los bancos descartados (lo llama la interfaz, nunca el audio).
    pub fn limpiar_basura(&self) {
        if let Ok(mut b) = self.basura.try_lock() {
            b.clear();
        }
    }

    /// Sonidos de `m` que se pueden elegir, con su archivo.
    pub fn opciones(&self, m: MotorSel) -> Opciones {
        self.opciones_clase(m, None)
    }

    /// Clase (GRAND, E-PIANO…) del sonido que está cargado en el motor, si hay una biblioteca elegida.
    pub fn clase_activa(&self, m: MotorSel) -> Option<String> {
        let est = self.estado(m);
        let f = est.ficha?;
        let s = f.sonidos_de(motor_nord(m)).into_iter().find(|s| s.preset == est.preset)?;
        Some(f.clase_de(s))
    }

    /// Clases (subcategorías) del motor, p. ej. GRAND · UPRIGHT · E-PIANO · CLAV para el piano.
    pub fn clases(&self, m: MotorSel) -> &'static [&'static str] {
        biblioteca::clases_de_motor(motor_nord(m))
    }

    /// Todo lo que se clasificó a mano: archivo (en minúsculas) → (categoría, clase). Una lectura por cuadro alcanza.
    pub fn clasificaciones_usuario(&self) -> std::collections::HashMap<String, (Option<String>, Option<String>)> {
        let t = std::fs::read_to_string(self.dir.join("clasificacion.ini")).unwrap_or_default();
        let mut m = std::collections::HashMap::new();
        let mut actual: Option<String> = None;
        for l in t.lines().map(str::trim) {
            if l.starts_with('[') && l.ends_with(']') {
                let n = l[1..l.len() - 1].trim().to_lowercase();
                m.entry(n.clone()).or_insert((None, None));
                actual = Some(n);
            } else if let (Some(a), Some((k, v))) = (actual.as_ref(), l.split_once('=')) {
                let e: &mut (Option<String>, Option<String>) = m.get_mut(a).unwrap();
                match k.trim().to_lowercase().as_str() {
                    "categoria" => e.0 = Some(v.trim().to_lowercase()),
                    "clase" => e.1 = Some(v.trim().to_uppercase()),
                    _ => {}
                }
            }
        }
        m
    }

    /// Clasifica a mano una biblioteca (`None` = automático) y vuelve a escanear. Se guarda en `clasificacion.ini`.
    pub fn clasificar(self: &Arc<Self>, archivo: &str, categoria: Option<&str>, clase: Option<&str>) {
        let ruta = self.dir.join("clasificacion.ini");
        let t = std::fs::read_to_string(&ruta).unwrap_or_default();
        // Se reescribe el archivo sin la sección de este archivo y se agrega la nueva (si tiene algo).
        let mut salida = String::new();
        let mut saltando = false;
        for l in t.lines() {
            let lt = l.trim();
            if lt.starts_with('[') && lt.ends_with(']') {
                saltando = lt[1..lt.len() - 1].trim().eq_ignore_ascii_case(archivo);
            }
            if !saltando {
                salida.push_str(l);
                salida.push('\n');
            }
        }
        if categoria.is_some() || clase.is_some() {
            salida.push_str(&format!("[{archivo}]\n"));
            if let Some(c) = categoria {
                salida.push_str(&format!("categoria = {c}\n"));
            }
            if let Some(c) = clase {
                salida.push_str(&format!("clase = {c}\n"));
            }
        }
        if salida.trim().is_empty() {
            salida = "# Clasificación hecha a mano desde el LCD (MENU → SORT). Se puede borrar para volver a lo automático.\n".to_string();
        } else if !salida.starts_with('#') {
            salida = format!("# Clasificación hecha a mano desde el LCD (MENU → SORT). Se puede borrar para volver a lo automático.\n{salida}");
        }
        let _ = std::fs::write(ruta, salida);
        self.escanear();
    }

    /// Como `opciones`, pero solo los sonidos de una clase (`None` = todas).
    pub fn opciones_clase(&self, m: MotorSel, clase: Option<&str>) -> Opciones {
        let esc = self.escaneo();
        let llave = (i(m) as u8, clase.unwrap_or_default().to_string());
        if let Some((_, lista)) = self.listas.lock().unwrap().get(&llave).filter(|(e, _)| Arc::ptr_eq(e, &esc)) {
            return lista.clone();
        }
        let orden = biblioteca::clases_de_motor(motor_nord(m));
        let mut v: Vec<(usize, Arc<Ficha>, usize, String)> = Vec::new();
        for f in esc.fichas.iter() {
            let comun = Arc::new(f.clone());
            for s in f.sonidos_de(motor_nord(m)) {
                let c = f.clase_de(s);
                if clase.is_some_and(|k| c != k) {
                    continue;
                }
                let etiqueta = if f.sonidos.len() == 1 {
                    f.archivo.trim_end_matches(".sf2").trim_end_matches(".SF2").to_string()
                } else {
                    format!("{} · {}", f.archivo.trim_end_matches(".sf2"), s.nombre)
                };
                let rango = orden.iter().position(|k| *k == c).unwrap_or(orden.len());
                v.push((rango, comun.clone(), s.preset, etiqueta));
            }
        }
        // Agrupados por clase en el orden de las categorías del motor (GRAND, UPRIGHT, E-PIANO…); dentro de cada una, como vienen.
        v.sort_by_key(|(r, ..)| *r);
        let lista: Opciones = Arc::new(v.into_iter().map(|(_, f, p, e)| (f, p, e)).collect());
        self.listas.lock().unwrap().insert(llave, (esc.clone(), lista.clone()));
        lista
    }

    /// Clase (GRAND, E-PIANO, CUERDAS…) del sonido `preset` de una biblioteca, según las categorías del motor.
    pub fn clase_de_sonido(&self, m: MotorSel, ficha: &Ficha, preset: usize) -> String {
        ficha.sonidos_de(motor_nord(m)).find(|s| s.preset == preset).map(|s| ficha.clase_de(s)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_texto_de_la_sesion_se_puede_volver_a_leer() {
        let t = Hub::texto_de(Path::new("D:/Mis bibliotecas/Soft Organs.sf2"), 3);
        assert_eq!(t.rsplit_once('|').map(|(a, b)| (a.to_string(), b.to_string())), Some(("D:/Mis bibliotecas/Soft Organs.sf2".to_string(), "3".to_string())));
    }

    #[test]
    fn elegir_carga_en_segundo_plano_entrega_al_audio_y_se_puede_quitar() {
        use crate::engine::sf2::Banco;
        let hub = Hub::nuevo();
        let ruta = std::env::temp_dir().join("Hub Prueba Piano.sf2");
        // SF2 mínimo válido: se arma con el motor de pruebas del módulo `engine`.
        std::fs::write(&ruta, crate::engine::sf2::pruebas_sf2::sf2_sintetico(&[], true)).unwrap();
        hub.elegir(MotorSel::Piano, &ruta, 0);
        // Espera a que el hilo termine (no más de unos segundos).
        let mut recogido = None;
        for _ in 0..200 {
            if let Some(e) = hub.recoger(MotorSel::Piano) {
                recogido = Some(e);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let Some(Entrega::Banco(banco, preset)) = recogido else { panic!("no llegó el banco") };
        assert_eq!(preset, 0);
        assert!(!banco.smpl.is_empty());
        let est = hub.estado(MotorSel::Piano);
        assert!(!est.cargando && est.credito.contains("Autora Ejemplo") && est.credito.contains("no forma parte de NORDICOe"), "{}", est.credito);
        // Segunda elección en la misma biblioteca: solo cambia de sonido, no recarga.
        hub.elegir(MotorSel::Piano, &ruta, 0);
        assert!(matches!(hub.recoger(MotorSel::Piano), Some(Entrega::Preset(0))));
        // Quitar.
        hub.quitar(MotorSel::Piano);
        assert!(matches!(hub.recoger(MotorSel::Piano), Some(Entrega::Quitar)));
        assert!(hub.estado(MotorSel::Piano).ficha.is_none());
        // Un archivo que no sirve deja un aviso y no entrega nada.
        let roto = std::env::temp_dir().join("Hub Roto Piano.sf2");
        std::fs::write(&roto, b"no es un sf2").unwrap();
        hub.elegir(MotorSel::Organ, &roto, 0);
        for _ in 0..200 {
            if !hub.estado(MotorSel::Organ).aviso.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(!hub.estado(MotorSel::Organ).aviso.is_empty());
        assert!(hub.recoger(MotorSel::Organ).is_none());
        // El banco viejo se descarta fuera del audio.
        let mut pendientes = vec![banco];
        hub.descartar(&mut pendientes);
        assert!(pendientes.is_empty());
        hub.limpiar_basura();
        let _: Option<Banco> = None;
    }
}

#[cfg(test)]
mod pruebas_ubicar {
    use super::*;

    /// El SF2 que guardaba un preset y el original de Nord son el mismo sonido.
    #[test]
    fn el_sf2_borrado_se_casa_con_el_original() {
        for (viejo, nuevo) in [("sf2/fabrica/Astoria Grand Lrg 6.1.sf2", "npno/Piano__Grand__Astoria Grand Lrg  6.1.npno"), ("x/3-Flutes Legato_SO 4.1.sf2", "nsmp4/Samp Lib__Wind__3-Flutes Legato_SO 4.1.nsmp4")] {
            assert_eq!(clave_sonido(Path::new(viejo)), clave_sonido(Path::new(nuevo)));
        }
        assert_ne!(clave_sonido(Path::new("Bright Piano 1 4.12.sf2")), clave_sonido(Path::new("Bright Piano 2 4.14.sf2")));
    }
}

#[cfg(test)]
mod pruebas_modelos {
    use super::*;

    /// Contra las bibliotecas reales de esta PC: cada botón de ORGAN MODEL tiene que encontrar su sonido.
    #[test]
    #[ignore = "usa las bibliotecas instaladas"]
    fn los_modelos_de_organo_estan() {
        let hub = Hub::nuevo();
        hub.escanear();
        std::thread::sleep(std::time::Duration::from_millis(200));
        while hub.escaneando() {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let ops = hub.opciones(MotorSel::Organ);
        for archivo in ["Farfisa Compact.sf2", "Vox Continental.sf2", "Principal 8_ST 4.1.sf2", "Cathedral Organ_SR 4.1.sf2"] {
            let ruta = hub.ubicar(Path::new(archivo));
            let sonidos: Vec<&str> = ops.iter().filter(|(f, ..)| f.ruta == ruta).flat_map(|(f, p, _)| f.sonidos.iter().filter(move |s| s.preset == *p).map(|s| s.nombre.as_str())).collect();
            println!("{archivo} -> {} {sonidos:?}", ruta.display());
            assert!(!sonidos.is_empty(), "falta {archivo}");
        }
    }
}
