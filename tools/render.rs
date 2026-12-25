//! Renderiza demos del motor a WAV (16 bits, 48 kHz, estéreo) para escuchar sin DAW.
//!
//!   rustc --edition 2021 -O tools/render.rs -o render.exe && render.exe <carpeta de salida>

#[path = "../src/engine/mod.rs"]
#[allow(dead_code)]
mod engine;

use engine::{Engine, PianoSel, Settings};
use std::io::Write;

const SR: u32 = 48_000;

enum Ev {
    On(u8, f32),
    Off(u8),
    Pedal(bool),
    Settings(fn(&mut Settings)),
}

fn render(name: &str, dir: &str, secs: f32, base: Settings, events: &[(f32, Ev)]) {
    let mut e = Engine::new();
    e.set_sample_rate(SR as f32);
    let mut s = base;
    let total = (secs * SR as f32) as usize;
    let (mut l, mut r) = (vec![0.0f32; total], vec![0.0f32; total]);
    let mut done = 0;
    let mut next = 0;
    let mut sorted: Vec<&(f32, Ev)> = events.iter().collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    e.render(&s, &mut [0.0; 1], &mut [0.0; 1]);
    while done < total {
        while next < sorted.len() && (sorted[next].0 * SR as f32) as usize <= done {
            match &sorted[next].1 {
                Ev::On(n, v) => e.note_on(*n, *v),
                Ev::Off(n) => e.note_off(*n),
                Ev::Pedal(d) => e.sustain(*d),
                Ev::Settings(f) => f(&mut s),
            }
            next += 1;
        }
        let until = sorted.get(next).map_or(total, |ev| ((ev.0 * SR as f32) as usize).min(total));
        let n = (until - done).clamp(1, 256);
        e.render(&s, &mut l[done..done + n], &mut r[done..done + n]);
        done += n;
    }

    let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
    let rms = ((l.iter().chain(&r).map(|v| v * v).sum::<f32>()) / (2 * total) as f32).sqrt();
    println!("{name:<28} pico {:>6.1} dBFS   rms {:>6.1} dBFS", 20.0 * peak.max(1e-9).log10(), 20.0 * rms.max(1e-9).log10());

    let mut data = Vec::with_capacity(total * 4);
    for i in 0..total {
        for v in [l[i], r[i]] {
            data.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
    }
    let mut f = std::fs::File::create(format!("{dir}/{name}.wav")).expect("crear wav");
    let mut hdr = Vec::new();
    hdr.extend_from_slice(b"RIFF");
    hdr.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    hdr.extend_from_slice(b"WAVEfmt ");
    hdr.extend_from_slice(&16u32.to_le_bytes());
    hdr.extend_from_slice(&1u16.to_le_bytes());
    hdr.extend_from_slice(&2u16.to_le_bytes());
    hdr.extend_from_slice(&SR.to_le_bytes());
    hdr.extend_from_slice(&(SR * 4).to_le_bytes());
    hdr.extend_from_slice(&4u16.to_le_bytes());
    hdr.extend_from_slice(&16u16.to_le_bytes());
    hdr.extend_from_slice(b"data");
    hdr.extend_from_slice(&(data.len() as u32).to_le_bytes());
    f.write_all(&hdr).unwrap();
    f.write_all(&data).unwrap();
}

/// Progresión de acordes: (inicio, duración, notas).
fn chords(prog: &[(f32, f32, &[u8])], vel: f32) -> Vec<(f32, Ev)> {
    let mut ev = Vec::new();
    for (t, d, notes) in prog {
        for (k, n) in notes.iter().enumerate() {
            ev.push((*t + 0.012 * k as f32, Ev::On(*n, vel - 0.04 * (k % 3) as f32)));
            ev.push((*t + d, Ev::Off(*n)));
        }
    }
    ev
}

fn main() {
    let dir = std::env::args().nth(1).expect("carpeta de salida");
    std::fs::create_dir_all(&dir).unwrap();

    // Acordes de Do mayor 7 / La menor 7 / Re menor 7 / Sol 7
    let prog: &[(f32, f32, &[u8])] = &[
        (0.0, 1.9, &[48, 60, 64, 67, 71]),
        (2.0, 1.9, &[45, 57, 60, 64, 67]),
        (4.0, 1.9, &[50, 62, 65, 69, 72]),
        (6.0, 2.9, &[43, 59, 62, 65, 67]),
    ];

    // Órgano: 888000000 con percusión, chorus C3, ampli apenas caliente y Leslie lento → rápido.
    let mut organ = Settings::parts(true, false, false);
    organ.organ.drawbars = [0.0, 0.0, 1.0, 1.0, 0.0, 0.5, 0.0, 0.0, 0.0];
    organ.organ.perc_on = true;
    organ.organ.vibrato = 6;
    organ.fx.drive = 0.35;
    organ.fx.rotary = 2;
    organ.fx.reverb_mix = 0.1;
    let mut ev = chords(prog, 0.8);
    ev.push((5.0, Ev::Settings(|s| s.fx.rotary = 3)));
    render("organo_leslie_lento_a_rapido", &dir, 9.5, organ, &ev);

    // Órgano de jazz: 88 8000 000 sin Leslie, para oír el generador y el click.
    let mut jazz = organ;
    jazz.organ.drawbars = [1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    jazz.organ.perc_on = false;
    jazz.organ.vibrato = 0;
    jazz.organ.click = 0.6;
    jazz.fx.rotary = 0;
    jazz.fx.drive = 0.15;
    render("organo_888_limpio", &dir, 9.5, jazz, &chords(prog, 0.8));

    // Piano: acordes con pedal y una melodía arriba.
    let piano = Settings { piano_sel: PianoSel::Grand, ..Settings::parts(false, true, false) };
    let mut ev = vec![(0.0, Ev::Pedal(true))];
    ev.extend(chords(prog, 0.65));
    for (i, n) in [76u8, 74, 72, 71, 72, 74, 76, 79].iter().enumerate() {
        ev.push((0.5 + i as f32 * 0.5, Ev::On(*n, 0.8)));
        ev.push((0.5 + i as f32 * 0.5 + 0.45, Ev::Off(*n)));
    }
    ev.push((2.0, Ev::Pedal(false)));
    ev.push((2.05, Ev::Pedal(true)));
    ev.push((4.0, Ev::Pedal(false)));
    ev.push((4.05, Ev::Pedal(true)));
    ev.push((6.0, Ev::Pedal(false)));
    ev.push((6.05, Ev::Pedal(true)));
    ev.push((9.0, Ev::Pedal(false)));
    render("piano_acorde_y_melodia", &dir, 12.0, piano, &ev);

    // Piano de registro bajo y escala (para oír graves, inarmonicidad y golpe de martillo).
    let mut ev = Vec::new();
    for (i, n) in (28u8..=100).step_by(3).enumerate() {
        ev.push((i as f32 * 0.28, Ev::On(n, 0.7)));
        ev.push((i as f32 * 0.28 + 0.26, Ev::Off(n)));
    }
    render("piano_escala_completa", &dir, 8.5, piano, &ev);

    // Rhodes con autopan.
    let mut rhodes = Settings { piano_sel: PianoSel::EPiano, ..Settings::parts(false, true, false) };
    rhodes.epiano.tremolo_depth = 0.45;
    rhodes.epiano.tremolo_rate = 4.5;
    rhodes.fx.drive = 0.25;
    rhodes.fx.reverb_mix = 0.14;
    render("epiano_rhodes", &dir, 9.0, rhodes, &chords(prog, 0.75));

    // Wurlitzer.
    let mut wurly = rhodes;
    wurly.epiano.kind = 1;
    wurly.epiano.tremolo_depth = 0.25;
    wurly.fx.drive = 0.4;
    render("epiano_wurlitzer", &dir, 9.0, wurly, &chords(prog, 0.8));

    // Cuerdas: colchón con ataque lento.
    let mut strings = Settings::parts(false, false, true);
    strings.fx.reverb_mix = 0.2;
    strings.fx.reverb_size = 0.7;
    strings.fx.drive = 0.1;
    let pads: &[(f32, f32, &[u8])] = &[(0.0, 2.2, &[48, 60, 64, 67, 71]), (2.0, 2.2, &[45, 57, 60, 64, 67]), (4.0, 2.2, &[50, 62, 65, 69, 72]), (6.0, 3.0, &[43, 59, 62, 65, 67])];
    render("cuerdas_ensemble", &dir, 10.0, strings, &chords(pads, 0.7));

    // Las otras tres variantes de cuerdas.
    for (name, kind) in [("cuerdas_synth", 1u8), ("cuerdas_choir", 2), ("cuerdas_orchestra", 3)] {
        let mut s = strings;
        s.strings = engine::strings::Settings { level: s.strings.level, ..engine::strings::Settings::con_tipo(kind) };
        render(name, &dir, 10.0, s, &chords(pads, 0.7));
    }

    // Clav y piano vertical.
    let mut clav = Settings { piano_sel: PianoSel::Clav, ..Settings::parts(false, true, false) };
    clav.fx.drive = 0.2;
    clav.fx.reverb_mix = 0.06;
    let mut ev = Vec::new();
    for (i, (n, d)) in [(45u8, 0.2f32), (45, 0.2), (57, 0.2), (45, 0.2), (60, 0.4), (57, 0.2), (48, 0.2), (52, 0.2), (45, 0.5)].iter().enumerate() {
        let t = 0.3 * i as f32;
        ev.push((t, Ev::On(*n, 0.75 + 0.05 * (i % 2) as f32)));
        ev.push((t + d, Ev::Off(*n)));
        ev.push((t, Ev::On(n + 12, 0.6)));
        ev.push((t + d, Ev::Off(n + 12)));
    }
    render("clav_riff", &dir, 4.5, clav, &ev);
    let upright = Settings { piano_sel: PianoSel::Upright, ..Settings::parts(false, true, false) };
    render("piano_vertical", &dir, 9.0, upright, &chords(prog, 0.7));

    // Capas, como en el Nord: piano de cola + cuerdas, y órgano + cuerdas con delay.
    let mut layered = Settings { piano_sel: PianoSel::Grand, ..Settings::parts(false, true, true) };
    layered.fx.reverb_mix = 0.22;
    layered.fx.reverb_size = 0.7;
    layered.strings.level = 0.8;
    render("capas_piano_y_cuerdas", &dir, 10.0, layered, &chords(pads, 0.7));
    let mut org_str = Settings::parts(true, false, true);
    org_str.organ.drawbars = [0.0, 0.0, 1.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0];
    org_str.organ.vibrato = 4;
    org_str.fx.rotary = 2;
    org_str.fx.delay_mix = 0.2;
    org_str.fx.delay_time = 0.375;
    render("capas_organo_y_cuerdas_con_delay", &dir, 10.0, org_str, &chords(pads, 0.7));
}
