//! Demos de punta a punta con bibliotecas SF2 reales, a través del Engine completo (Partes, KB SPLIT,
//! Leslie, efectos), como las usa el plugin.
//!
//!   rustc --edition 2021 -O tools/render_sf2.rs -o render_sf2.exe
//!   render_sf2.exe <carpeta de salida> <piano.sf2> <organo.sf2> [registro.ini]

#[path = "../src/engine/mod.rs"]
#[allow(dead_code)]
mod engine;

use engine::biblioteca::{cargar, Registro};
use engine::{Engine, MotorSel, Parte, Settings, Split};
use std::io::Write;
use std::path::Path;

const SR: u32 = 48_000;

enum Ev {
    On(u8, f32),
    Off(u8),
    Pedal(bool),
    Rotary(u8),
}

fn escribir(ruta: &str, l: &[f32], r: &[f32]) {
    let pico = l.iter().chain(r.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
    let g = if pico > 0.9 { 0.9 / pico } else { 1.0 };
    let total = l.len();
    let mut f = std::fs::File::create(ruta).unwrap();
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
    println!("  {ruta}  pico {:.2} dBFS", 20.0 * (pico * g).max(1e-9).log10());
}

fn render(e: &mut Engine, nombre: &str, dir: &str, secs: f32, mut s: Settings, eventos: &[(f32, Ev)]) {
    e.reset();
    let total = (secs * SR as f32) as usize;
    let (mut l, mut r) = (vec![0.0f32; total], vec![0.0f32; total]);
    let mut orden: Vec<&(f32, Ev)> = eventos.iter().collect();
    orden.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut hecho, mut sig) = (0, 0);
    e.render(&s, &mut [0.0; 1], &mut [0.0; 1]);
    while hecho < total {
        while sig < orden.len() && (orden[sig].0 * SR as f32) as usize <= hecho {
            match &orden[sig].1 {
                Ev::On(n, v) => e.note_on(*n, *v),
                Ev::Off(n) => e.note_off(*n),
                Ev::Pedal(d) => e.sustain(*d),
                Ev::Rotary(m) => s.fx.rotary = *m,
            }
            sig += 1;
        }
        let m = 256.min(total - hecho);
        e.render(&s, &mut l[hecho..hecho + m], &mut r[hecho..hecho + m]);
        hecho += m;
    }
    escribir(&format!("{dir}/{nombre}.wav"), &l, &r);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("uso: render_sf2 <carpeta> <piano.sf2> <organo.sf2> [registro.ini]");
        return;
    }
    let (dir, f_piano, f_organo) = (&a[1], &a[2], &a[3]);
    let registro = a.get(4).map(|r| Registro::desde_archivo(Path::new(r))).unwrap_or_default();
    let piano = cargar(Path::new(f_piano), &registro).unwrap_or_else(|e| panic!("{}", e.mensaje()));
    let organo = cargar(Path::new(f_organo), &registro).unwrap_or_else(|e| panic!("{}", e.mensaje()));
    println!("PIANO : {}", piano.credito(0));
    println!("ÓRGANO: {}", organo.credito(0));

    let mut e = Engine::new();
    e.set_sample_rate(SR as f32);
    let _ = e.set_banco(MotorSel::Piano, Some(piano.banco.clone()), piano.ficha.sonidos[0].preset);
    let _ = e.set_banco(MotorSel::Organ, Some(organo.banco.clone()), organo.ficha.sonidos[0].preset);

    // 1) Piano de la biblioteca: acordes con y sin pedal.
    let mut s = Settings::parts(false, true, false);
    s.piano_sf2 = true;
    s.fx.reverb_mix = 0.18;
    let acordes: &[(f32, &[u8])] = &[(0.0, &[48, 55, 60, 64]), (2.5, &[45, 52, 57, 60]), (5.0, &[41, 48, 57, 60, 65]), (7.5, &[43, 50, 55, 59, 62])];
    let mut ev = vec![(0.0, Ev::Pedal(false))];
    for &(t, notas) in acordes {
        for (k, &n) in notas.iter().enumerate() {
            ev.push((t + 0.03 * k as f32, Ev::On(n, 0.55 + 0.08 * k as f32)));
            ev.push((t + 2.2, Ev::Off(n)));
        }
    }
    println!("demos:");
    render(&mut e, "sf2_piano_a_traves_del_motor", dir, 11.0, s, &ev);

    // 2) Órgano de la biblioteca por el ampli y el Leslie (lento → rápido).
    let mut s = Settings::parts(true, false, false);
    s.organ_sf2 = true;
    s.fx.rotary = 2;
    s.fx.reverb_mix = 0.12;
    let mut ev = vec![(0.0, Ev::Rotary(2)), (5.0, Ev::Rotary(3))];
    for &n in &[48u8, 55, 60, 64, 67] {
        ev.push((0.2, Ev::On(n, 0.8)));
        ev.push((8.5, Ev::Off(n)));
    }
    render(&mut e, "sf2_organo_con_leslie", dir, 10.0, s, &ev);

    // 3) Las dos Partes con KB SPLIT en C4: LOWER = órgano de la biblioteca, UPPER = piano de la biblioteca.
    let mut s = Settings::parts(false, false, false);
    s.motores[0] = Parte::new(true);
    s.motores[1] = Parte { zona: engine::Zona::Up, ..Parte::new(true) };
    s.kb_split = Some(Split::C4);
    s.organ_sf2 = true;
    s.piano_sf2 = true;
    s.fx.rotary = 2;
    s.fx.reverb_mix = 0.15;
    let mut ev = vec![(0.0, Ev::Rotary(2))];
    for (k, &(t, bajo)) in [(0.0f32, 36u8), (2.0, 41), (4.0, 43), (6.0, 36)].iter().enumerate() {
        ev.push((t, Ev::On(bajo, 0.8)));
        ev.push((t + 1.9, Ev::Off(bajo)));
        ev.push((t, Ev::On(bajo + 12, 0.7)));
        ev.push((t + 1.9, Ev::Off(bajo + 12)));
        for (j, &n) in [[64u8, 67, 72], [65, 69, 72], [62, 67, 71], [64, 67, 72]][k].iter().enumerate() {
            ev.push((t + 0.5 + 0.25 * j as f32, Ev::On(n, 0.65)));
            ev.push((t + 1.9, Ev::Off(n)));
        }
    }
    render(&mut e, "sf2_nord_split_organo_y_piano", dir, 8.5, s, &ev);
}
