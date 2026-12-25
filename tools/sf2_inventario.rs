//! Inventario de SF2: qué aceptaría NORDICOe (órgano / piano / cuerdas) y qué rechazaría.
//!
//!   rustc --edition 2021 -O tools/sf2_inventario.rs -o sf2_inventario.exe
//!   sf2_inventario.exe <carpeta> [registro.ini]

#[path = "../src/engine/mod.rs"]
#[allow(dead_code)]
mod engine;

use engine::biblioteca::{cargar, Categoria, Registro, Rechazo};
use std::path::{Path, PathBuf};

fn buscar(dir: &Path, salida: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            buscar(&p, salida);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sf2")) {
            salida.push(p);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let carpeta = args.get(1).expect("uso: sf2_inventario <carpeta> [registro.ini]");
    let registro = args.get(2).map(|r| Registro::desde_archivo(Path::new(r))).unwrap_or_default();
    let mut archivos = Vec::new();
    buscar(Path::new(carpeta), &mut archivos);
    archivos.sort();
    let (mut ok, mut no, mut pend, mut roto) = (0, 0, 0, 0);
    let mut por_cat = [0usize; 5];
    for a in &archivos {
        let rel = a.strip_prefix(carpeta).unwrap_or(a).display().to_string();
        match cargar(a, &registro) {
            Ok(c) => {
                ok += 1;
                for k in c.categorias() {
                    por_cat[match k {
                        Categoria::Organo => 0,
                        Categoria::Piano => 1,
                        Categoria::Cuerdas => 2,
                        Categoria::Orquestal => 3,
                        Categoria::Voces => 4,
                    }] += 1;
                }
                let cats: Vec<&str> = c.categorias().iter().map(|k| k.nombre()).collect();
                println!("ACEPTA   {:<8} {rel}", cats.join("+"));
            }
            Err(Rechazo::Afuera(_)) => {
                no += 1;
                println!("AFUERA   {:<8} {rel}", "");
            }
            Err(Rechazo::Pendiente(_)) => {
                pend += 1;
                println!("PENDIENTE {:<7} {rel}", "");
            }
            Err(Rechazo::Archivo(e)) => {
                roto += 1;
                println!("ERROR    {:<8} {rel}  ({e})", "");
            }
        }
    }
    println!(
        "\n{} archivos: {ok} aceptados (órgano {}, piano {}, cuerdas {}, orquestal {}, voces {}) · {pend} pendientes de clasificar · {no} afuera · {roto} con error",
        archivos.len(),
        por_cat[0],
        por_cat[1],
        por_cat[2],
        por_cat[3],
        por_cat[4]
    );
}
