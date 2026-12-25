//! Toca cada nota por separado con el sampler (un SF2, un preset, una velocidad) y escribe un WAV mono por nota:
//! sirve para medir afinación, estabilidad del lazo y nivel. Cada nota se sostiene 12 s y se suelta; el WAV dura 15 s.
//!
//!   rustc --edition 2021 -O tools/probar_notas.rs -o probar_notas.exe
//!   probar_notas.exe <archivo.sf2> <preset> <velocidad 0..1> <carpeta de salida> <nota> [nota …]

#[path = "../src/engine/mod.rs"]
#[allow(dead_code)]
mod engine;

use engine::sampler::Sampler;
use engine::sf2::Banco;
use std::io::Write;
use std::sync::Arc;

const SR: u32 = 48_000;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 6 {
        eprintln!("uso: probar_notas <sf2> <preset> <vel> <carpeta> <nota>...");
        return;
    }
    let banco = Arc::new(Banco::abrir(std::path::Path::new(&a[1])).expect("no abre el SF2"));
    let preset: usize = a[2].parse().unwrap();
    let vel: f32 = a[3].parse().unwrap();
    std::fs::create_dir_all(&a[4]).unwrap();
    println!("preset {preset}: «{}»", banco.presets[preset].nombre);
    for nota in a[5..].iter().map(|n| n.parse::<u8>().unwrap()) {
        let mut s = Sampler::new();
        s.set_sample_rate(SR as f32);
        s.set_banco(Some(banco.clone()), preset);
        s.note_on(nota, vel);
        let total = SR as usize * 15;
        let (mut l, mut r) = (vec![0.0f32; total], vec![0.0f32; total]);
        let mut hecho = 0;
        while hecho < total {
            if hecho >= SR as usize * 12 && hecho < SR as usize * 12 + 512 {
                s.note_off(nota);
            }
            let m = 512.min(total - hecho);
            s.render(&mut l[hecho..hecho + m], &mut r[hecho..hecho + m]);
            hecho += m;
        }
        let ruta = format!("{}/n{}.wav", a[4], nota);
        let mut f = std::fs::File::create(&ruta).unwrap();
        let datos = (total * 2) as u32;
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + datos).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        for x in [16u32, 0x0001_0001, SR, SR * 2] {
            f.write_all(&x.to_le_bytes()).unwrap();
        }
        f.write_all(&0x0010_0002u32.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&datos.to_le_bytes()).unwrap();
        for i in 0..total {
            let v = ((l[i] + r[i]) * 0.5).clamp(-1.0, 1.0);
            f.write_all(&((v * 32767.0) as i16).to_le_bytes()).unwrap();
        }
    }
}
