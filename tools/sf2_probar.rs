//! Inspecciona un SF2 y renderiza un acorde/escala a WAV para escucharlo.
//!
//!   rustc --edition 2021 -O tools/sf2_probar.rs -o sf2_probar.exe
//!   sf2_probar.exe <archivo.sf2> [salida.wav] [preset]

#[path = "../src/engine/mod.rs"]
#[allow(dead_code)]
mod engine;

use engine::sampler::Sampler;
use engine::sf2::Banco;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

const SR: u32 = 48_000;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("uso: sf2_probar <archivo.sf2> [salida.wav] [preset]");
        return;
    }
    let t0 = Instant::now();
    let banco = match Banco::abrir(std::path::Path::new(&args[1])) {
        Ok(b) => b,
        Err(e) => {
            println!("ERROR: {e}");
            return;
        }
    };
    println!("cargado en {:.2} s", t0.elapsed().as_secs_f32());
    println!("nombre: {:?} | autor: {:?} | copyright: {:?} | herramienta: {:?}", banco.info.nombre, banco.info.ingeniero, banco.info.copyright, banco.info.herramienta);
    println!("muestras: {} ({:.1} MB en memoria) | presets: {} | zonas: {}", banco.muestras.len(), banco.smpl.len() as f32 * 2.0 / 1e6, banco.presets.len(), banco.zonas_totales());
    for (i, p) in banco.presets.iter().take(8).enumerate() {
        let (mut lo, mut hi) = (127u8, 0u8);
        for z in &p.zonas {
            lo = lo.min(z.tecla.0);
            hi = hi.max(z.tecla.1);
        }
        println!("  [{i}] banco {} prog {} «{}» · {} zonas · teclas {lo}-{hi}", p.banco, p.programa, p.nombre, p.zonas.len());
    }
    let Some(salida) = args.get(2) else { return };
    let preset: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut s = Sampler::new();
    s.set_sample_rate(SR as f32);
    s.set_banco(Some(Arc::new(banco)), preset);
    // Escala de do 3 a do 5 con velocidades distintas, y un acorde al final con pedal.
    let notas = [48u8, 52, 55, 60, 64, 67, 72];
    let total = (SR as f32 * 14.0) as usize;
    let (mut l, mut r) = (vec![0.0f32; total], vec![0.0f32; total]);
    let mut hecho = 0;
    let mut siguiente = 0usize;
    while hecho < total {
        let t = hecho as f32 / SR as f32;
        while siguiente < 16 && t >= siguiente as f32 * 0.5 {
            if siguiente < 7 {
                s.note_on(notas[siguiente], 0.4 + 0.1 * siguiente as f32);
            } else if siguiente == 8 {
                s.sustain(true);
                for n in [48u8, 55, 60, 64, 67] {
                    s.note_on(n, 0.7);
                }
            } else if siguiente == 15 {
                for n in [48u8, 55, 60, 64, 67] {
                    s.note_off(n);
                }
            }
            siguiente += 1;
        }
        if t >= 9.0 {
            s.sustain(false);
        }
        let m = 512.min(total - hecho);
        s.render(&mut l[hecho..hecho + m], &mut r[hecho..hecho + m]);
        hecho += m;
    }
    let pico = l.iter().chain(r.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
    println!("pico {:.3} · voces al final {}", pico, s.voces_activas());
    let g = if pico > 0.0 { 0.7 / pico } else { 1.0 };
    let mut f = std::fs::File::create(salida).unwrap();
    let datos = (total * 4) as u32;
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + datos).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    for x in [16u32, 0x0002_0001, SR, SR * 4] {
        f.write_all(&x.to_le_bytes()).unwrap();
    }
    f.write_all(&0x0010_0004u32.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&datos.to_le_bytes()).unwrap();
    for i in 0..total {
        for v in [l[i], r[i]] {
            f.write_all(&(((v * g).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).unwrap();
        }
    }
    println!("escrito {salida}");
}
