//! Opción «split del teclado» (MENU > SPLIT). Desactivada, que es lo cómodo para grabar en un DAW, los interruptores de
//! cada panel son ON / OFF para todo el teclado. Vale para todas las instancias: `%APPDATA%\NORDICOe\split.txt`.

use std::sync::atomic::{AtomicU8, Ordering};

/// 0 = todavía no se leyó, 1 = desactivado, 2 = activado.
static ESTADO: AtomicU8 = AtomicU8::new(0);

fn archivo() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("NORDICOe").join("split.txt"))
}

/// Se llama al crear el plugin (lee el archivo ahí); después es una lectura atómica, apta para el audio.
pub fn habilitado() -> bool {
    match ESTADO.load(Ordering::Relaxed) {
        0 => {
            let si = archivo().and_then(|r| std::fs::read_to_string(r).ok()).is_some_and(|t| t.trim() == "1");
            ESTADO.store(if si { 2 } else { 1 }, Ordering::Relaxed);
            si
        }
        v => v == 2,
    }
}

pub fn fijar(si: bool) {
    ESTADO.store(if si { 2 } else { 1 }, Ordering::Relaxed);
    if let Some(r) = archivo() {
        if let Some(d) = r.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(r, if si { "1" } else { "0" });
    }
}
