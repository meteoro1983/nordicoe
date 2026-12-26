// Ajustes → AUDIO · MIDI, solo en modo standalone. El cargador publica lo que hay en variables de entorno del
// proceso y lee de ellas lo elegido. Se incluye dentro de `mod ui`.

fn en_standalone() -> bool {
    std::env::var_os("NORDICOE_STANDALONE").is_some()
}

fn g_audio_midi(ui: &mut egui::Ui, area: Rect) {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let lista = |k: &str| var(k).lines().map(str::to_string).collect::<Vec<_>>();
    let (entradas, salidas) = (lista("NORDICOE_MIDI_LISTA"), lista("NORDICOE_AUDIO_LISTA"));
    let (drivers, frecuencias) = (lista("NORDICOE_DRIVER_LISTA"), lista("NORDICOE_RATE_LISTA"));
    let (midi, audio, driver) = (var("NORDICOE_MIDI_ACTUAL"), var("NORDICOE_AUDIO_ACTUAL"), var("NORDICOE_DRIVER_ACTUAL"));
    let (buffer, frecuencia, aviso) = (var("NORDICOE_BUFFER_ACTUAL"), var("NORDICOE_RATE_ACTUAL"), var("NORDICOE_AUDIO_AVISO"));
    let col = (area.width() - 32.0) / 2.0;
    let (izq, der) = (area.left(), area.left() + col + 32.0);
    let pin = ui.painter().clone();
    let titulo = |x: f32, y: f32, t: &str| {
        pin.text(pos2(x, y), Align2::LEFT_TOP, t, skin::f_lcd(20.0), DISPLAY_INK);
    };
    let celda = |x: f32, y: f32, i: usize, n: usize| {
        let ancho = (col - 8.0 * (n as f32 - 1.0)) / n as f32;
        Rect::from_min_size(pos2(x + i as f32 * (ancho + 8.0), y), vec2(ancho, 34.0))
    };
    let pedir = |k: &str, v: &str| std::env::set_var(k, v);

    let mut y = area.top();
    titulo(izq, y, tr!("TIPO DE DRIVER", "DRIVER TYPE"));
    y += 26.0;
    for (i, n) in drivers.iter().enumerate() {
        if g_boton(ui, celda(izq, y, i, drivers.len()), &format!("drv{i}"), n, *n == driver) && *n != driver {
            pedir("NORDICOE_DRIVER_PEDIDO", n);
        }
    }
    y += 50.0;
    titulo(izq, y, tr!("SALIDA DE AUDIO", "AUDIO OUTPUT"));
    y += 26.0;
    let paso = ((area.bottom() - y - 24.0) / salidas.len().max(1) as f32).min(40.0);
    for (i, n) in salidas.iter().enumerate() {
        let r = Rect::from_min_size(pos2(izq, y + i as f32 * paso), vec2(col, paso - 6.0));
        if g_boton(ui, r, &format!("sal{i}"), n, *n == audio) {
            pedir("NORDICOE_AUDIO_PEDIDO", n);
        }
    }
    if salidas.is_empty() {
        titulo(izq, y, tr!("No se pudo abrir ninguna salida.", "No output could be opened."));
    }

    let mut y = area.top();
    titulo(der, y, tr!("FRECUENCIA (Hz)", "SAMPLE RATE (Hz)"));
    y += 26.0;
    let n = frecuencias.len() + 1;
    if g_boton(ui, celda(der, y, 0, n), "hz-auto", "AUTO", frecuencia.is_empty()) {
        pedir("NORDICOE_RATE_PEDIDO", "*");
    }
    for (i, f) in frecuencias.iter().enumerate() {
        if g_boton(ui, celda(der, y, i + 1, n), &format!("hz{i}"), f, *f == frecuencia) {
            pedir("NORDICOE_RATE_PEDIDO", f);
        }
    }
    y += 50.0;
    titulo(der, y, tr!("BUFFER (menos = menos demora)", "BUFFER (less = less latency)"));
    y += 26.0;
    for (i, b) in ["AUTO", "64", "128", "256", "512", "1024"].into_iter().enumerate() {
        let activo = if i == 0 { buffer.is_empty() } else { b == buffer };
        if g_boton(ui, celda(der, y, i, 6), &format!("buf{i}"), b, activo) {
            pedir("NORDICOE_BUFFER_PEDIDO", if i == 0 { "*" } else { b });
        }
    }
    y += 50.0;
    titulo(der, y, tr!("CONTROLADOR MIDI", "MIDI CONTROLLER"));
    y += 26.0;
    let paso = ((area.bottom() - y - 24.0) / (entradas.len() + 1) as f32).min(40.0);
    let fila = |i: usize| Rect::from_min_size(pos2(der, y + i as f32 * paso), vec2(col, paso - 6.0));
    if g_boton(ui, fila(0), "midi-todos", tr!("TODOS LOS ENCHUFADOS", "ALL PLUGGED IN"), midi.is_empty()) {
        pedir("NORDICOE_MIDI_PEDIDO", "*");
    }
    for (i, n) in entradas.iter().enumerate() {
        if g_boton(ui, fila(i + 1), &format!("midi{i}"), n, *n == midi) {
            pedir("NORDICOE_MIDI_PEDIDO", n);
        }
    }
    if !aviso.is_empty() {
        pin.text(pos2(izq, area.bottom()), Align2::LEFT_BOTTOM, aviso, skin::f_lcd(17.0), DISPLAY_INK);
    }
}

#[cfg(test)]
mod pruebas_standalone {
    use super::*;

    /// Un clic en la página, con la capa escalada como en el programa, tiene que dejar el pedido.
    #[test]
    fn los_botones_de_audio_responden() {
        std::env::set_var("NORDICOE_DRIVER_LISTA", "WASAPI\nASIO");
        std::env::set_var("NORDICOE_DRIVER_ACTUAL", "WASAPI");
        std::env::remove_var("NORDICOE_DRIVER_PEDIDO");
        let ctx = egui::Context::default();
        let s = 0.8_f32;
        let area = Rect::from_min_size(pos2(100.0, 100.0), vec2(992.0, 360.0));
        // Segunda celda de la primera fila (ASIO), en píxeles de ventana.
        let punto = pos2((100.0 + 360.0) * s, (100.0 + 43.0) * s);
        let boton = |pressed| egui::Event::PointerButton { pos: punto, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let cuadros = [vec![], vec![egui::Event::PointerMoved(punto)], vec![], vec![boton(true)], vec![boton(false)], vec![]];
        for (n, events) in cuadros.into_iter().enumerate() {
            let entrada = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 600.0))),
                time: Some(n as f64 * 0.05),
                events,
                ..Default::default()
            };
            let _ = ctx.run(entrada, |ctx| {
                let _ = skin::obtener(ctx);
                // Las letras quedan disponibles recién en el cuadro siguiente al que las carga.
                if n > 0 {
                    let capa = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("prueba"));
                    ctx.set_transform_layer(capa, egui::emath::TSTransform::new(egui::Vec2::ZERO, s));
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.scope_builder(egui::UiBuilder::new().layer_id(capa).max_rect(area.expand(50.0)), |ui| {
                            ui.set_clip_rect(area.expand(50.0));
                            g_audio_midi(ui, area);
                        });
                    });
                }
            });
        }
        assert_eq!(std::env::var("NORDICOE_DRIVER_PEDIDO").as_deref(), Ok("ASIO"));
    }
}
