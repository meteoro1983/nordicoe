use super::sf2::Banco;
use std::path::Path;

pub fn es_nsmp(_: &Path) -> bool {
    false
}

pub fn abrir(_: &Path, _: bool) -> Result<Banco, String> {
    Err("formato no disponible en esta versión".into())
}
