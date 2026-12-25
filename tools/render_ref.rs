//! Renderiza la grilla de referencia del piano de NORDICOe (do 2–6 × tres fuerzas, sin efectos) a WAV
//! float de 32 bits, 48 kHz, estéreo, para compararla por audio con Pianoteq (`renders\referencias`).
//!
//!   rustc --edition 2021 -O tools/render_ref.rs -o render_ref.exe && render_ref.exe <carpeta> [grand|upright|clav|rhodes|wurly]

#[path = "../src/engine/mod.rs"]
#[allow(dead_code)]
mod engine;

use engine::{Engine, PianoSel, Settings};
use std::io::Write;

const SR: u32 = 48_000;

fn escribir(ruta: &str, l: &[f32], r: &[f32]) {
    let mut data = Vec::with_capacity(l.len() * 8);
    for i in 0..l.len() {
        data.extend_from_slice(&l[i].to_le_bytes());
        data.extend_from_slice(&r[i].to_le_bytes());
    }
    let mut hdr = Vec::new();
    hdr.extend_from_slice(b"RIFF");
    hdr.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    hdr.extend_from_slice(b"WAVEfmt ");
    hdr.extend_from_slice(&16u32.to_le_bytes());
    hdr.extend_from_slice(&3u16.to_le_bytes());
    hdr.extend_from_slice(&2u16.to_le_bytes());
    hdr.extend_from_slice(&SR.to_le_bytes());
    hdr.extend_from_slice(&(SR * 8).to_le_bytes());
    hdr.extend_from_slice(&8u16.to_le_bytes());
    hdr.extend_from_slice(&32u16.to_le_bytes());
    hdr.extend_from_slice(b"data");
    hdr.extend_from_slice(&(data.len() as u32).to_le_bytes());
    let mut f = std::fs::File::create(ruta).expect("crear wav");
    f.write_all(&hdr).unwrap();
    f.write_all(&data).unwrap();
}

fn main() {
    let dir = std::env::args().nth(1).expect("carpeta de salida");
    let tipo = std::env::args().nth(2).unwrap_or_else(|| "grand".into());
    std::fs::create_dir_all(&dir).unwrap();
    let (sel, kind_ep) = match tipo.as_str() {
        "upright" => (PianoSel::Upright, 0u8),
        "clav" => (PianoSel::Clav, 0),
        "rhodes" => (PianoSel::EPiano, 0),
        "wurly" => (PianoSel::EPiano, 1),
        _ => (PianoSel::Grand, 0),
    };
    for nota in [36u8, 48, 60, 72, 84] {
        for vel in [35u32, 80, 120] {
            let mut s = Settings { piano_sel: sel, ..Settings::parts(false, true, false) };
            s.epiano.kind = kind_ep;
            s.fx.reverb_mix = 0.0;
            s.fx.rotary = 0;
            s.fx.drive = 0.0;
            s.fx.tone = 1.0;
            s.fx.delay_mix = 0.0;
            let mut e = Engine::new();
            e.set_sample_rate(SR as f32);
            e.configure(&s);
            let total = 9 * SR as usize;
            let (mut l, mut r) = (vec![0.0f32; total], vec![0.0f32; total]);
            let (t_on, t_off) = ((0.3 * SR as f32) as usize, (5.3 * SR as f32) as usize);
            let mut hecho = 0;
            while hecho < total {
                if hecho == t_on {
                    e.note_on(nota, vel as f32 / 127.0);
                }
                if hecho == t_off {
                    e.note_off(nota);
                }
                let tope = [t_on, t_off, total].into_iter().filter(|t| *t > hecho).min().unwrap();
                let n = (tope - hecho).min(256);
                e.render(&s, &mut l[hecho..hecho + n], &mut r[hecho..hecho + n]);
                hecho += n;
            }
            escribir(&format!("{dir}/nordicoe_{tipo}_n{nota}_v{vel}.wav"), &l, &r);
        }
    }
    println!("listo: {dir}");
}
