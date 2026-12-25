// Bancos USER: la pantalla para guardar y cargar (se abre manteniendo STORE). Es la misma en todas las vistas.
// Se incluye dentro de `mod ui`.

const FOCO_BANCOS: i32 = 8;
const STORE_MANTENER_S: f64 = 0.6;
const ID_STORE: &str = "nordicoe-store-mantenido";

/// Devuelve true con un clic corto de STORE. Mantenido 0,6 s abre los bancos y ese clic no cuenta.
fn store_corto(ctx: &egui::Context, resp: &egui::Response) -> bool {
    let id = egui::Id::new(ID_STORE);
    let ahora = ctx.input(|i| i.time);
    let (mut t0, mut hecho): (f64, bool) = ctx.data(|d| d.get_temp(id)).unwrap_or((-1.0, false));
    if resp.is_pointer_button_down_on() {
        ctx.request_repaint();
        if t0 < 0.0 {
            t0 = ahora;
            hecho = false;
        }
        if !hecho && ahora - t0 >= STORE_MANTENER_S {
            hecho = true;
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new(ID_FOCO), FOCO_BANCOS);
                d.insert_temp(egui::Id::new(ID_USER_GRABANDO), -1_i32);
                d.insert_temp(egui::Id::new(("g-pag", 95)), 0_usize);
                d.remove_temp::<String>(egui::Id::new("banco-msg"));
                d.remove_temp::<i32>(egui::Id::new("banco-confirmar"));
            });
        }
        ctx.data_mut(|d| d.insert_temp(id, (t0, hecho)));
        return false;
    }
    // Con los bancos ya abiertos el botón queda tapado: se espera a que suelten para olvidar el mantenido.
    if ctx.input(|i| i.pointer.primary_down()) {
        return false;
    }
    let corto = resp.clicked() && !hecho;
    ctx.data_mut(|d| d.insert_temp(id, (-1.0_f64, false)));
    corto
}

/// Carteles sobre la pantalla chica: progreso de STORE mantenido y grabación de un USER en curso.
fn lcd_guardado(ui: &egui::Ui, rect: Rect) {
    let ctx = ui.ctx();
    let (t0, hecho): (f64, bool) = ctx.data(|d| d.get_temp(egui::Id::new(ID_STORE))).unwrap_or((-1.0, false));
    let grabando: i32 = ctx.data(|d| d.get_temp(egui::Id::new(ID_USER_GRABANDO))).unwrap_or(-1);
    let avance = if t0 >= 0.0 && !hecho { Some(((ctx.input(|i| i.time) - t0) / STORE_MANTENER_S).clamp(0.0, 1.0) as f32) } else { None };
    if grabando < 0 && avance.is_none_or(|a| a < 0.25) {
        return;
    }
    let caja = Rect::from_min_max(pos2(rect.left() + 3.0, rect.bottom() - 34.0), rect.right_bottom() - vec2(3.0, 3.0));
    let pn = ui.painter();
    pn.rect_filled(caja, 2.0, DISPLAY_INK);
    let (a, b) = match avance {
        Some(_) => ("SEGUÍ APRETANDO", "se abren los bancos USER".to_string()),
        None => {
            let (panel, n) = match grabando {
                0..=2 => ("ORGAN", grabando),
                10..=12 => ("PIANO", grabando - 10),
                _ => ("SAMPLE", grabando - 20),
            };
            ("AHORA TOCÁ STORE", format!("guarda en {panel} USER {}", n as usize + 1 + 3 * pagina_user(ctx)))
        }
    };
    pn.text(pos2(caja.center().x, caja.top() + 9.0), Align2::CENTER_CENTER, a, skin::f_px_b(12.0), DISPLAY_BG);
    pn.text(pos2(caja.center().x, caja.top() + 23.0), Align2::CENTER_CENTER, b, skin::f_px(10.0), DISPLAY_BG);
    if let Some(v) = avance {
        pn.rect_filled(Rect::from_min_size(caja.left_bottom() - vec2(0.0, 3.0), vec2(caja.width() * v, 3.0)), 0.0, DISPLAY_BG);
    }
}

fn texto_barras(v: &[f32; 9]) -> String {
    v.iter().enumerate().map(|(k, x)| if k == 2 || k == 6 { format!(" {}", *x as u8) } else { format!("{}", *x as u8) }).collect()
}

/// Qué hay en un USER de Piano o Sample, en pocas letras: la biblioteca o el sonido propio.
fn resumen_slot(p: &NordicoeParams, k: PanelUser, slot: &SlotPanel) -> String {
    let valor = |id: &str| slot.0.iter().find(|(n, _)| n == id).map(|(_, x)| *x);
    let (usa, sel) = match k {
        PanelUser::Piano => ("piano_sf2", "piano_sel"),
        PanelUser::Sample => ("sample_sf2", "strings_sel"),
    };
    let lib = slot.1.split(SEP_CAPAS).next().unwrap_or("");
    if valor(usa).is_some_and(|x| x > 0.5) && !lib.is_empty() {
        let archivo = lib.split(['|', '\t']).next().unwrap_or(lib);
        return std::path::Path::new(archivo).file_stem().map_or_else(|| lib.to_string(), |s| s.to_string_lossy().to_string());
    }
    let n = valor(sel).unwrap_or(0.0);
    match k {
        PanelUser::Piano => p.piano_sel.normalized_value_to_string(n, false),
        PanelUser::Sample => p.strings_sel.normalized_value_to_string(n, false),
    }
}

/// Botón de un USER: número arriba y contenido abajo.
fn boton_slot(ui: &mut egui::Ui, r: Rect, id: (usize, usize), numero: &str, contenido: &str, lleno: bool, activo: bool, pisar: bool) -> bool {
    let resp = ui.interact(r, egui::Id::new(("banco-slot", id)), Sense::click());
    let pn = ui.painter();
    if activo || pisar {
        pn.rect_filled(r, 7.0, DISPLAY_INK.linear_multiply(0.85));
    } else if resp.hovered() {
        pn.rect_filled(r, 7.0, DISPLAY_INK.linear_multiply(0.18));
    }
    pn.rect_stroke(r, 7.0, Stroke::new(1.5_f32, DISPLAY_INK.linear_multiply(if lleno || resp.hovered() { 0.9 } else { 0.35 })), egui::StrokeKind::Inside);
    let tinta = if activo || pisar { DISPLAY_BG } else if lleno { DISPLAY_INK } else { DISPLAY_INK.linear_multiply(0.45) };
    let pn = pn.with_clip_rect(r.shrink(2.0));
    pn.text(pos2(r.center().x, r.top() + 17.0), Align2::CENTER_CENTER, numero, skin::f_lcd(21.0), tinta);
    pn.text(pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, if pisar { "¿PISAR?" } else { contenido }, skin::f_lcd(16.0), tinta);
    resp.clicked()
}

/// La pantalla de bancos. Pestaña 0 = GUARDAR, 1 = CARGAR.
fn g_bancos(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, pag: usize, area: Rect) {
    let ctx = ui.ctx().clone();
    let guardar = pag == 0;
    let id_msg = egui::Id::new("banco-msg");
    let id_conf = egui::Id::new("banco-confirmar");
    let msg: String = ctx.data(|d| d.get_temp(id_msg)).unwrap_or_default();
    let conf: i32 = ctx.data(|d| d.get_temp(id_conf)).unwrap_or(-1);
    if pag == 2 {
        que_guarda(ui, area);
        return;
    }
    let instruccion = if guardar {
        "GUARDAR: ajustá tu sonido y tocá el USER donde lo querés. Si está ocupado, tocá dos veces."
    } else {
        "CARGAR: tocá un USER para ponerlo en su panel."
    };
    ui.painter().text(area.left_top() + vec2(2.0, 8.0), Align2::LEFT_CENTER, instruccion, skin::f_lcd(21.0), DISPLAY_INK);

    let izq = 112.0;
    let hueco = 18.0;
    let ancho = (area.width() - izq - 2.0 * hueco - 6.0 * 6.0) / 9.0;
    let alto = ((area.height() - 54.0 - 52.0) / 3.0).min(68.0);
    let x_de = |i: usize| area.left() + izq + i as f32 * (ancho + 6.0) + (i / 3) as f32 * (hueco - 6.0) + (i / 3) as f32 * 6.0;
    for b in 0..3usize {
        let cx = (x_de(3 * b) + x_de(3 * b + 2) + ancho) / 2.0;
        ui.painter().text(pos2(cx, area.top() + 34.0), Align2::CENTER_CENTER, format!("BANCO {}", b + 1), skin::f_lcd(19.0), DISPLAY_INK.linear_multiply(0.75));
    }
    let barras = [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1];
    for (fila, panel) in ["ORGAN", "PIANO", "SAMPLE"].into_iter().enumerate() {
        let y = area.top() + 48.0 + fila as f32 * (alto + 6.0);
        ui.painter().text(pos2(area.left() + 2.0, y + alto / 2.0 - 9.0), Align2::LEFT_CENTER, panel, skin::f_lcd(24.0), Color32::WHITE);
        ui.painter().text(pos2(area.left() + 2.0, y + alto / 2.0 + 14.0), Align2::LEFT_CENTER, ["solo barras", "sonido", "sonido"][fila], skin::f_lcd(17.0), DISPLAY_INK.linear_multiply(0.7));
        let kind = match fila {
            1 => Some(PanelUser::Piano),
            2 => Some(PanelUser::Sample),
            _ => None,
        };
        for i in 0..9usize {
            let r = Rect::from_min_size(pos2(x_de(i), y), vec2(ancho, alto));
            let (contenido, lleno, activo) = match kind {
                None => {
                    let v = user_regs().lock().unwrap()[i];
                    (texto_barras(&v), v != ORGAN_PRESETS[9 + i % 3].1 || i < 3, v == barras_actuales(p))
                }
                Some(k) => {
                    let s = slots_panel(k).lock().unwrap()[i].clone();
                    match s {
                        Some(s) => (resumen_slot(p, k, &s), true, panel_coincide(p, k, &s)),
                        None => ("vacío".to_string(), false, false),
                    }
                }
            };
            let codigo = (fila * 9 + i) as i32;
            let corto: String = contenido.chars().take(((ancho / 8.0) as usize).max(6)).collect();
            if !boton_slot(ui, r, (fila, i), &format!("USER {}", i + 1), &corto, lleno, activo && !guardar, guardar && conf == codigo) {
                continue;
            }
            if guardar {
                if lleno && conf != codigo {
                    ctx.data_mut(|d| d.insert_temp(id_conf, codigo));
                    continue;
                }
                match kind {
                    None => user_guardar(i, barras_actuales(p)),
                    Some(k) => panel_guardar(p, k, i),
                }
                ctx.data_mut(|d| {
                    d.remove_temp::<i32>(id_conf);
                    d.insert_temp(id_msg, format!("✓ GUARDADO en {panel} · BANCO {} · USER {}", i / 3 + 1, i + 1));
                    d.insert_temp(egui::Id::new(ID_USER_PAG), (i / 3) as i32);
                });
            } else {
                match kind {
                    None => {
                        let v = user_regs().lock().unwrap()[i];
                        for (param, x) in barras.iter().zip(v) {
                            set_f(setter, param, x);
                        }
                    }
                    Some(k) if lleno => panel_cargar(setter, p, hub, k, i),
                    Some(_) => continue,
                }
                ctx.data_mut(|d| {
                    d.insert_temp(id_msg, format!("✓ CARGADO {panel} USER {}", i + 1));
                    d.insert_temp(egui::Id::new(ID_USER_PAG), (i / 3) as i32);
                });
            }
        }
    }

    // Abajo: el instrumento entero (preset con nombre) y el resultado de la última acción.
    let y = area.bottom() - 42.0;
    if guardar {
        let id = egui::Id::new(ID_NOMBRE_PRESET);
        let mut nombre: String = ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        ui.painter().text(pos2(area.left() + 2.0, y + 19.0), Align2::LEFT_CENTER, "TODO", skin::f_lcd(24.0), Color32::WHITE);
        let campo = Rect::from_min_size(pos2(area.left() + izq, y), vec2(260.0, 38.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(campo), |ui| {
            estilo_lcd(ui);
            ui.add_sized(campo.size(), egui::TextEdit::singleline(&mut nombre).hint_text("nombre…").font(skin::f_lcd(22.0)).margin(egui::Margin::symmetric(8, 6)));
        });
        if g_boton(ui, Rect::from_min_size(pos2(campo.right() + 10.0, y), vec2(190.0, 38.0)), "banco-preset", "GUARDAR PRESET", false) {
            let dir = dir_presets(hub);
            let n = if nombre.trim().is_empty() { format!("Preset {}", listar_presets(&dir).len() + 1) } else { nombre.clone() };
            let texto = if guardar_preset(p, &dir, &n).is_ok() { format!("✓ PRESET «{}» guardado", nombre_limpio(&n)) } else { "No se pudo guardar el preset".to_string() };
            ctx.data_mut(|d| d.insert_temp(id_msg, texto));
        }
        ctx.data_mut(|d| d.insert_temp(id, nombre));
    } else if g_boton(ui, Rect::from_min_size(pos2(area.left() + izq, y), vec2(280.0, 38.0)), "banco-lista", "VER MIS PRESETS", false) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 3_i32));
        fijar_expandido(&ctx, true);
    }
    ui.painter().text(pos2(area.right() - 4.0, y + 19.0), Align2::RIGHT_CENTER, msg, skin::f_lcd(21.0), Color32::WHITE);
    g_ayuda(ui, "Volumen, zona, octava y efectos solo se guardan con TODO · el detalle está en QUÉ GUARDA");
}

/// La explicación de qué entra en cada clase de guardado.
fn que_guarda(ui: &egui::Ui, area: Rect) {
    const FILAS: [(&str, &str, &str); 4] = [
        ("ORGAN USER", "Las 9 barras.", "Percusión, vibrato, rotary, drive, biblioteca, volumen, zona, octava y efectos."),
        ("PIANO USER", "Tipo de piano, biblioteca y capas A/B/C, brillo, decay, resonancia, touch, trémolo y filtro del editor.", "Volumen, encendido, zona, octava, sustain y efectos."),
        ("SAMPLE USER", "Tipo de sonido, biblioteca y capas A/B/C, sinte completo, envolventes y filtro del editor.", "Volumen, encendido, zona, octava, sustain y efectos."),
        ("TODO (preset)", "Todo el instrumento: los tres paneles con volumen, zonas, octavas, split, efectos y bibliotecas.", "Tus bancos USER y el tamaño o la vista de la ventana."),
    ];
    let pn = ui.painter();
    let x = [area.left() + 2.0, area.left() + 170.0, area.left() + 170.0 + (area.width() - 170.0) * 0.56];
    let ancho = [x[2] - x[1] - 18.0, area.right() - x[2]];
    for (k, t) in ["SÍ GUARDA", "NO GUARDA"].into_iter().enumerate() {
        pn.text(pos2(x[k + 1], area.top() + 8.0), Align2::LEFT_CENTER, t, skin::f_lcd(21.0), Color32::WHITE);
    }
    let alto = (area.height() - 58.0) / 4.0;
    for (i, (nombre, si, no)) in FILAS.into_iter().enumerate() {
        let y = area.top() + 24.0 + i as f32 * alto;
        pn.line_segment([pos2(area.left(), y), pos2(area.right(), y)], Stroke::new(1.0_f32, DISPLAY_INK.linear_multiply(0.3)));
        pn.text(pos2(x[0], y + 8.0), Align2::LEFT_TOP, nombre, skin::f_lcd(22.0), Color32::WHITE);
        for (k, texto) in [si, no].into_iter().enumerate() {
            let tinta = if k == 0 { DISPLAY_INK } else { DISPLAY_INK.linear_multiply(0.6) };
            let g = pn.layout(texto.to_string(), skin::f_lcd(18.0), tinta, ancho[k]);
            pn.galley(pos2(x[k + 1], y + 7.0), g, tinta);
        }
    }
    pn.text(pos2(area.left() + 2.0, area.bottom() - 14.0), Align2::LEFT_CENTER, "Cómo: 1) armá el sonido  2) mantené STORE  3) pestaña GUARDAR, tocá el lugar. Para recuperarlo: pestaña CARGAR o el botón USER del panel.", skin::f_lcd(18.0), Color32::WHITE);
}
