//! Esta versión solo abre SF2: la lectura de otros formatos no forma parte de ella.
use super::sf2::Banco;
use std::path::{Path, PathBuf};

pub fn es_nord(_: &Path) -> bool {
    false
}

pub fn es_npno(_: &Path) -> bool {
    false
}

pub fn ruta_logica(ruta: &Path) -> PathBuf {
    ruta.to_path_buf()
}

/// Lo guardado puede apuntar a una ruta que ya no está: se busca en las carpetas el SF2 del mismo nombre.
pub fn resolver(ruta: &Path, carpetas: &[PathBuf]) -> PathBuf {
    fn buscar(dir: &Path, nombre: &str, hondo: u8) -> Option<PathBuf> {
        for h in std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()) {
            if h.is_dir() && hondo < 3 {
                if let Some(r) = buscar(&h, nombre, hondo + 1) {
                    return Some(r);
                }
            } else if h.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(nombre)) {
                return Some(h);
            }
        }
        None
    }
    if ruta.exists() {
        return ruta.to_path_buf();
    }
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    carpetas.iter().find_map(|c| buscar(c, &nombre, 0)).unwrap_or_else(|| ruta.to_path_buf())
}

pub fn abrir(_: &Path, _: bool) -> Result<Banco, String> {
    Err("formato no disponible en esta versión".into())
}
