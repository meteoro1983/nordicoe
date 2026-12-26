// Bancos USER: la pantalla para guardar y cargar (se abre manteniendo STORE). Es la misma en todas las vistas.
// Se incluye dentro de `mod ui`.

const FOCO_BANCOS: i32 = 8;
const STORE_MANTENER_S: f64 = 0.6;
const ID_STORE: &str = "nordicoe-store-mantenido";

const ID_NOMBRE_USER: &str = "nordicoe-nombre-user";
const LARGO_NOMBRE_USER: usize = 10;

fn archivo_nombres() -> std::path::PathBuf {
    archivo_user().with_file_name("user_nombres.txt")
}

/// Nombres que la persona le puso a sus USER (clave: el mismo código que «grabando»).
fn nombres_user() -> &'static std::sync::Mutex<std::collections::BTreeMap<i32, String>> {
    static N: std::sync::OnceLock<std::sync::Mutex<std::collections::BTreeMap<i32, String>>> = std::sync::OnceLock::new();
    N.get_or_init(|| {
        let t = std::fs::read_to_string(archivo_nombres()).unwrap_or_default();
        std::sync::Mutex::new(t.lines().filter_map(|l| l.split_once('=')).filter_map(|(k, v)| Some((k.parse().ok()?, v.to_string()))).collect())
    })
}

fn nombre_user(codigo: i32) -> Option<String> {
    nombres_user().lock().unwrap().get(&codigo).cloned()
}

fn fijar_nombre_user(codigo: i32, nombre: &str) {
    let mut g = nombres_user().lock().unwrap();
    if nombre.trim().is_empty() {
        g.remove(&codigo);
    } else {
        g.insert(codigo, nombre.trim().to_string());
    }
    let t: String = g.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let ruta = archivo_nombres();
    if let Some(d) = ruta.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(ruta, t);
}

// Qué sonido se eligió en cada módulo (0 órgano, 1 piano, 2 sample), para prender **un solo** LED aunque dos
// guardados sean iguales. Códigos: los de «grabando» para los USER, y 100 + n para las registraciones de las tiras.
const ID_ELEGIDO: &str = "nordicoe-elegido";

fn elegir(ctx: &egui::Context, codigo: i32) {
    let grupo = if codigo >= 100 { 0 } else { codigo / 10 };
    ctx.data_mut(|d| d.insert_temp(egui::Id::new((ID_ELEGIDO, grupo)), codigo));
}

fn elegido(ctx: &egui::Context, grupo: i32) -> i32 {
    ctx.data(|d| d.get_temp(egui::Id::new((ID_ELEGIDO, grupo)))).unwrap_or(-1)
}

/// Registración de las tiras: 0–8 la de arriba, 9–17 la de abajo.
fn clasica(i: usize) -> (&'static str, [f32; 9]) {
    if i < 9 { ORGAN_PRESETS[i] } else { LOWER_PRESETS[i - 9] }
}

/// La única registración del órgano que se marca: la elegida mientras las barras sigan iguales; si no, la primera
/// de las tiras que coincida. Un USER solo se marca si se lo eligió.
fn organo_puesto(ctx: &egui::Context, barras: [f32; 9], usuario: &[[f32; 9]; 9]) -> Option<i32> {
    let e = elegido(ctx, 0);
    let vale = match e {
        0..=8 => usuario[e as usize] == barras,
        100..=117 => clasica(e as usize - 100).1 == barras,
        _ => false,
    };
    if vale {
        return Some(e);
    }
    (0..9 + LOWER_PRESETS.len()).find(|&i| clasica(i).1 == barras).map(|i| 100 + i as i32)
}

/// STORE con un USER titilando: pisa ese USER con lo que suena (y con el nombre escrito, si se escribió).
fn guardar_en_user(ctx: &egui::Context, p: &NordicoeParams, codigo: i32) {
    let i = (codigo % 10) as usize;
    match codigo / 10 {
        0 => user_guardar(i, barras_actuales(p)),
        1 => panel_guardar(p, PanelUser::Piano, i),
        _ => panel_guardar(p, PanelUser::Sample, i),
    }
    elegir(ctx, codigo);
    let escrito = egui::Id::new((ID_NOMBRE_USER, codigo));
    if let Some(n) = ctx.data(|d| d.get_temp::<String>(escrito)) {
        fijar_nombre_user(codigo, &n);
    }
    ctx.data_mut(|d| {
        d.remove_temp::<String>(escrito);
        d.insert_temp(egui::Id::new(ID_USER_GRABANDO), -1_i32);
    });
}

/// La pantalla de guardar y cargar, en la pestaña GUARDAR.
fn abrir_bancos(ctx: &egui::Context) {
    fijar_expandido(ctx, false);
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new(ID_MENU), false);
        d.insert_temp(egui::Id::new(ID_FOCO), FOCO_BANCOS);
        d.insert_temp(egui::Id::new(("g-pag", 95)), 0_usize);
        d.remove_temp::<String>(egui::Id::new("banco-msg"));
        d.remove_temp::<i32>(egui::Id::new("banco-confirmar"));
    });
}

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
        Some(_) => (tr!("SEGUÍ APRETANDO", "KEEP HOLDING"), tr!("se abren los bancos USER", "the USER banks will open").to_string()),
        None => {
            let (panel, n) = match grabando {
                0..=8 => ("ORGAN", grabando),
                10..=18 => ("PIANO", grabando - 10),
                _ => ("SAMPLE", grabando - 20),
            };
            (tr!("AHORA TOCÁ STORE", "NOW PRESS STORE"), trf!("guarda en {panel} USER {}", "saves to {panel} USER {}", n + 1))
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
        PanelUser::Piano => crate::idioma::valor(p.piano_sel.normalized_value_to_string(n, false)),
        PanelUser::Sample => crate::idioma::valor(p.strings_sel.normalized_value_to_string(n, false)),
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
    pn.text(pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, if pisar { tr!("¿PISAR?", "OVERWRITE?") } else { contenido }, skin::f_lcd(16.0), tinta);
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
        tr!("Tocá el casillero donde querés guardar (si está ocupado, dos veces). Abajo, TODO guarda el instrumento.", "Click the slot where you want to save (if it is taken, twice). Below, ALL saves the whole instrument.")
    } else {
        tr!("CARGAR: tocá un USER para ponerlo en su panel.", "LOAD: click a USER to put it on its panel.")
    };
    ui.painter().text(area.left_top() + vec2(2.0, 8.0), Align2::LEFT_CENTER, instruccion, skin::f_lcd(21.0), DISPLAY_INK);

    let izq = 112.0;
    let hueco = 18.0;
    let ancho = (area.width() - izq - 2.0 * hueco - 6.0 * 6.0) / 9.0;
    let alto = ((area.height() - 54.0 - 52.0) / 3.0).min(68.0);
    let x_de = |i: usize| area.left() + izq + i as f32 * (ancho + 6.0) + (i / 3) as f32 * (hueco - 6.0) + (i / 3) as f32 * 6.0;
    for b in 0..3usize {
        let cx = (x_de(3 * b) + x_de(3 * b + 2) + ancho) / 2.0;
        ui.painter().text(pos2(cx, area.top() + 34.0), Align2::CENTER_CENTER, trf!("BANCO {}", "BANK {}", b + 1), skin::f_lcd(19.0), DISPLAY_INK.linear_multiply(0.75));
    }
    let barras = [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1];
    for (fila, panel) in ["ORGAN", "PIANO", "SAMPLE"].into_iter().enumerate() {
        let y = area.top() + 48.0 + fila as f32 * (alto + 6.0);
        ui.painter().text(pos2(area.left() + 2.0, y + alto / 2.0 - 9.0), Align2::LEFT_CENTER, panel, skin::f_lcd(24.0), Color32::WHITE);
        ui.painter().text(pos2(area.left() + 2.0, y + alto / 2.0 + 14.0), Align2::LEFT_CENTER, [tr!("solo barras", "bars only"), tr!("sonido", "sound"), tr!("sonido", "sound")][fila], skin::f_lcd(17.0), DISPLAY_INK.linear_multiply(0.7));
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
                        None => (tr!("vacío", "empty").to_string(), false, false),
                    }
                }
            };
            let contenido = nombre_user((fila * 10 + i) as i32).unwrap_or(contenido);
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
                fijar_nombre_user((fila * 10 + i) as i32, "");
                elegir(&ctx, (fila * 10 + i) as i32);
                ctx.data_mut(|d| {
                    d.remove_temp::<i32>(id_conf);
                    d.insert_temp(id_msg, trf!("✓ GUARDADO en {panel} · BANCO {} · USER {}", "✓ SAVED to {panel} · BANK {} · USER {}", i / 3 + 1, i + 1));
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
                elegir(&ctx, (fila * 10 + i) as i32);
                ctx.data_mut(|d| {
                    d.insert_temp(id_msg, trf!("✓ CARGADO {panel} USER {}", "✓ LOADED {panel} USER {}", i + 1));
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
        ui.painter().text(pos2(area.left() + 2.0, y + 19.0), Align2::LEFT_CENTER, tr!("TODO", "ALL"), skin::f_lcd(24.0), Color32::WHITE);
        let campo = Rect::from_min_size(pos2(area.left() + izq, y), vec2(260.0, 38.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(campo), |ui| {
            estilo_lcd(ui);
            ui.add_sized(campo.size(), egui::TextEdit::singleline(&mut nombre).hint_text("nombre…").font(skin::f_lcd(22.0)).margin(egui::Margin::symmetric(8, 6)));
        });
        if g_boton(ui, Rect::from_min_size(pos2(campo.right() + 10.0, y), vec2(190.0, 38.0)), "banco-preset", tr!("GUARDAR PRESET", "SAVE PRESET"), false) {
            let dir = dir_presets(hub);
            let n = if nombre.trim().is_empty() { format!("Preset {}", listar_presets(&dir).len() + 1) } else { nombre.clone() };
            let texto = if guardar_preset(p, &dir, &n).is_ok() { trf!("✓ PRESET «{}» guardado", "✓ PRESET «{}» saved", nombre_limpio(&n)) } else { tr!("No se pudo guardar el preset", "Could not save the preset").to_string() };
            ctx.data_mut(|d| d.insert_temp(id_msg, texto));
        }
        ctx.data_mut(|d| d.insert_temp(id, nombre));
    } else if g_boton(ui, Rect::from_min_size(pos2(area.left() + izq, y), vec2(280.0, 38.0)), "banco-lista", tr!("VER MIS PRESETS", "SEE MY PRESETS"), false) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 3_i32));
        fijar_expandido(&ctx, true);
    }
    ui.painter().text(pos2(area.right() - 4.0, y + 19.0), Align2::RIGHT_CENTER, msg, skin::f_lcd(21.0), Color32::WHITE);
    g_ayuda(ui, tr!("Volumen, zona, octava y efectos solo se guardan con TODO · el detalle está en QUÉ GUARDA", "Volume, zone, octave and effects are only saved with ALL · details in WHAT IS SAVED"));
}

/// La guía de guardar, el órgano y el pánico, paso a paso.
fn guia_guardar(ui: &mut egui::Ui, ctx: &egui::Context, area: Rect) {
    let lineas: [(&str, &str); 11] = [
        (tr!("GUARDAR UN SONIDO", "SAVING A SOUND"), ""),
        ("1", tr!("Armá el sonido como te guste.", "Set up the sound the way you like it.")),
        ("2", tr!("Tocá STORE, el botón rojo del medio.", "Press STORE, the red button in the middle.")),
        ("3", tr!("Un casillero ORGAN, PIANO o SAMPLE guarda solo ese panel.", "An ORGAN, PIANO or SAMPLE slot saves only that panel.")),
        ("", tr!("TODO (abajo): poné un nombre y GUARDAR PRESET; guarda el instrumento entero.", "ALL (below): type a name and SAVE PRESET; saves the whole instrument.")),
        ("4", tr!("Si el casillero está ocupado, tocalo dos veces.", "If the slot is taken, click it twice.")),
        (tr!("RECUPERARLO", "GETTING IT BACK"), ""),
        ("", tr!("Pestaña CARGAR, los USER 1–9 de la segunda capa de cada panel, o LIVE MODE.", "LOAD tab, USER 1–9 on the second layer of each panel, or LIVE MODE.")),
        (tr!("ÓRGANO", "ORGAN"), ""),
        ("", tr!("ORGAN MODEL: B3 (motor propio), FARF, VOX, PIPE 1 y 2, o SAMPLE (otra librería).", "ORGAN MODEL: B3 (own engine), FARF, VOX, PIPE 1 and 2, or SAMPLE (another library).")),
        (tr!("PÁNICO", "PANIC"), tr!("Tecla trabada: el botón rojo ! arriba a la izquierda.", "Stuck key: the red ! button at the top left.")),
    ];
    let paso = ((area.height() - 46.0) / lineas.len() as f32).min(30.0);
    for (i, (n, texto)) in lineas.into_iter().enumerate() {
        let y = area.top() + i as f32 * paso + paso / 2.0;
        ui.painter().text(pos2(area.left() + 4.0, y), Align2::LEFT_CENTER, n, skin::f_lcd(22.0), Color32::WHITE);
        let x = area.left() + if n.chars().count() > 1 { 190.0 } else { 40.0 };
        ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, texto, skin::f_lcd(20.0), DISPLAY_INK);
    }
    if g_boton(ui, Rect::from_min_size(pos2(area.left(), area.bottom() - 38.0), vec2(300.0, 38.0)), "guia-abrir", tr!("ABRIR GUARDAR AHORA", "OPEN SAVE NOW"), false) {
        abrir_bancos(ctx);
    }
}

/// La explicación de qué entra en cada clase de guardado.
fn que_guarda(ui: &egui::Ui, area: Rect) {
    let filas: [(&str, &str, &str); 4] = [
        ("ORGAN USER", tr!("Las 9 barras.", "The 9 drawbars."), tr!("Percusión, vibrato, rotary, drive, biblioteca, volumen, zona, octava y efectos.", "Percussion, vibrato, rotary, drive, library, volume, zone, octave and effects.")),
        ("PIANO USER", tr!("Tipo de piano, biblioteca y capas A/B/C, brillo, decay, resonancia, touch, trémolo y filtro del editor.", "Piano type, library and A/B/C layers, brightness, decay, resonance, touch, tremolo and editor filter."), tr!("Volumen, encendido, zona, octava, sustain y efectos.", "Volume, on/off, zone, octave, sustain and effects.")),
        ("SAMPLE USER", tr!("Tipo de sonido, biblioteca y capas A/B/C, sinte completo, envolventes y filtro del editor.", "Sound type, library and A/B/C layers, full synth, envelopes and editor filter."), tr!("Volumen, encendido, zona, octava, sustain y efectos.", "Volume, on/off, zone, octave, sustain and effects.")),
        (tr!("TODO (preset)", "ALL (preset)"), tr!("Todo el instrumento: los tres paneles con volumen, zonas, octavas, split, efectos y bibliotecas.", "The whole instrument: all three panels with volume, zones, octaves, split, effects and libraries."), tr!("Tus bancos USER y el tamaño o la vista de la ventana.", "Your USER banks and the window size or view.")),
    ];
    let pn = ui.painter();
    let x = [area.left() + 2.0, area.left() + 170.0, area.left() + 170.0 + (area.width() - 170.0) * 0.56];
    let ancho = [x[2] - x[1] - 18.0, area.right() - x[2]];
    for (k, t) in [tr!("SÍ GUARDA", "SAVES"), tr!("NO GUARDA", "DOES NOT SAVE")].into_iter().enumerate() {
        pn.text(pos2(x[k + 1], area.top() + 8.0), Align2::LEFT_CENTER, t, skin::f_lcd(21.0), Color32::WHITE);
    }
    let alto = (area.height() - 58.0) / 4.0;
    for (i, (nombre, si, no)) in filas.into_iter().enumerate() {
        let y = area.top() + 24.0 + i as f32 * alto;
        pn.line_segment([pos2(area.left(), y), pos2(area.right(), y)], Stroke::new(1.0_f32, DISPLAY_INK.linear_multiply(0.3)));
        pn.text(pos2(x[0], y + 8.0), Align2::LEFT_TOP, nombre, skin::f_lcd(22.0), Color32::WHITE);
        for (k, texto) in [si, no].into_iter().enumerate() {
            let tinta = if k == 0 { DISPLAY_INK } else { DISPLAY_INK.linear_multiply(0.6) };
            let g = pn.layout(texto.to_string(), skin::f_lcd(18.0), tinta, ancho[k]);
            pn.galley(pos2(x[k + 1], y + 7.0), g, tinta);
        }
    }
    pn.text(pos2(area.left() + 2.0, area.bottom() - 14.0), Align2::LEFT_CENTER, tr!("Cómo: 1) armá el sonido  2) tocá STORE  3) tocá el casillero. Para recuperarlo: pestaña CARGAR o el botón USER del panel.", "How: 1) set up the sound  2) press STORE  3) click the slot. To get it back: LOAD tab or the panel's USER button."), skin::f_lcd(18.0), Color32::WHITE);
}

#[cfg(test)]
mod pruebas_elegido {
    use super::*;

    #[test]
    fn con_registraciones_iguales_se_marca_solo_la_elegida() {
        let ctx = egui::Context::default();
        let jazz = ORGAN_PRESETS[1].1;
        let usuario = [jazz; 9];
        assert_eq!(organo_puesto(&ctx, jazz, &usuario), Some(101), "sin elegir: solo JAZZ, ningún USER");
        elegir(&ctx, 107);
        assert_eq!(organo_puesto(&ctx, jazz, &usuario), Some(107), "JIMMY es igual a JAZZ");
        elegir(&ctx, 4);
        assert_eq!(organo_puesto(&ctx, jazz, &usuario), Some(4), "USER 5 y ningún otro");
        assert_eq!(organo_puesto(&ctx, [1.0; 9], &usuario), None, "movidas las barras no queda marcada");
    }
}
