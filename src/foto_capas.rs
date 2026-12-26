// Segunda capa de cada panel de la vista FOTO (clic en su título) y GUÍA en la pantalla grande
// (doble clic en la pantalla chica). Las piezas (perillas y botones) son copias del mismo render.

const ID_CAPA: &str = "foto-capa";
const CARA: Color32 = Color32::from_rgb(29, 29, 31);
/// Paneles (órgano, piano, sample, efectos) en coordenadas del render, y el centro de su título.
const PANELES: [(f32, f32); 4] = [(190.0, 1028.0), (2305.0, 2518.0), (1436.0, 1651.0), (1661.0, 2295.0)];
const TITULOS: [(f32, f32); 4] = [(640.0, 200.0), (2410.0, 130.0), (1543.0, 200.0), (1978.0, 220.0)];

fn capa_abierta(ctx: &egui::Context) -> Option<usize> {
    ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_CAPA))).and_then(|v| usize::try_from(v).ok())
}

fn fijar_capa(ctx: &egui::Context, c: Option<usize>) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_CAPA), c.map_or(-1, |c| c as i32)));
}

/// Copia el trozo `origen` del render en `destino` (el render está partido en dos texturas).
fn pieza(p: &egui::Painter, sk: &skin::Skin, origen: Rect, destino: Rect) {
    for (s, a, b) in [(&sk.foto_izq, 0.0_f32, 1288.0_f32), (&sk.foto_der, 1288.0, 2576.0)] {
        let (x0, x1) = (origen.left().max(a), origen.right().min(b));
        if x1 <= x0 {
            continue;
        }
        let ex = |x: f32| destino.left() + (x - origen.left()) / origen.width() * destino.width();
        let uv = Rect::from_min_max(pos2((x0 - a) / 1288.0, origen.top() / 639.0), pos2((x1 - a) / 1288.0, origen.bottom() / 639.0));
        p.image(s.tex.id(), Rect::from_min_max(pos2(ex(x0), destino.top()), pos2(ex(x1), destino.bottom())), uv, Color32::WHITE);
    }
}

fn letra(ui: &egui::Ui, x: f32, y: f32, texto: &str, tam: f32) {
    ui.painter().text(fp(x, y), Align2::CENTER_CENTER, texto, skin::f_titulo(tam * foto_k()), Color32::from_rgb(232, 232, 228));
}

/// Perilla del render puesta en otro lugar, con su escala 0–10 y su nombre.
fn perilla(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, x: f32, y: f32, radio: f32, nombre: &str) {
    for k in 0..=10 {
        let a = (-135.0 + 27.0 * k as f32).to_radians();
        letra(ui, x + a.sin() * (radio + 11.0), y - a.cos() * (radio + 11.0), &k.to_string(), 13.0);
    }
    ui.painter().circle_filled(fp(x, y + 3.0), (radio + 2.0) * foto_k(), Color32::from_black_alpha(120));
    let c = fp(x, y);
    let r = radio * foto_k();
    let resp = ui.interact(Rect::from_center_size(c, vec2(r, r) * 2.4), egui::Id::new(("capa-knob", param.name(), x as i32, y as i32)), Sense::click_and_drag());
    if !learn_toma(param, &resp) {
        if resp.drag_started() {
            setter.begin_set_parameter(param);
        }
        if resp.dragged() {
            let n = (param.unmodulated_normalized_value() - resp.drag_delta().y / 160.0).clamp(0.0, 1.0);
            setter.set_parameter_normalized(param, n);
        }
        if resp.drag_stopped() {
            setter.end_set_parameter(param);
        }
        if resp.double_clicked() {
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, param.default_normalized_value());
            setter.end_set_parameter(param);
        }
    }
    learn_anillo(ui, param, c, r + 4.0);
    let _ = resp.on_hover_text(format!("{}: {}", param.name(), param));
    // tapa de la perilla ATTACK del render (marca arriba), girada al valor
    let (sen, cos) = (-135.0 + 270.0 * param.unmodulated_normalized_value()).to_radians().sin_cos();
    let sk = skin::obtener(ui.ctx());
    let uv = |px: f32, py: f32| pos2((px - 1288.0) / 1288.0, py / 639.0);
    let mut m = egui::Mesh::with_texture(sk.foto_der.tex.id());
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: uv(1596.0, 300.0), color: Color32::WHITE });
    const LADOS: u32 = 40;
    for i in 0..LADOS {
        let a = i as f32 / LADOS as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        let g = vec2(d.x * cos - d.y * sen, d.x * sen + d.y * cos);
        m.vertices.push(egui::epaint::Vertex { pos: c + g * r, uv: uv(1596.0 + d.x * 27.0, 300.0 + d.y * 27.0), color: Color32::WHITE });
        m.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % LADOS]);
    }
    ui.painter().add(egui::Shape::mesh(m));
    letra(ui, x, y + radio + 27.0, nombre, 17.0);
}

#[derive(Clone, Copy)]
enum Tecla {
    Negra,
    Gris,
    Crema,
}

/// Botón del render copiado, con su LED y su nombre debajo.
#[allow(clippy::too_many_arguments)]
fn tecla(ui: &mut egui::Ui, id: &str, x: f32, y: f32, ancho: f32, tipo: Tecla, nombre: &str, luz: Option<bool>, ayuda: &str) -> egui::Response {
    let sk = skin::obtener(ui.ctx());
    let centro = match tipo {
        Tecla::Negra => pos2(1488.0, 546.0),
        Tecla::Gris => pos2(1488.0, 293.0),
        Tecla::Crema => pos2(352.0, 189.0),
    };
    pieza(ui.painter(), &sk, Rect::from_center_size(centro, vec2(72.0, 38.0)), Rect::from_min_max(fp(x - ancho / 2.0, y - 19.0), fp(x + ancho / 2.0, y + 19.0)));
    if let Some(on) = luz {
        led_foto(ui, x - ancho / 2.0 + 8.0, y - 30.0, on, 0);
    }
    letra(ui, x + if luz.is_some() { 8.0 } else { 0.0 }, y - 30.0, nombre, 15.0);
    let r = Rect::from_min_max(fp(x - ancho / 2.0, y - 19.0), fp(x + ancho / 2.0, y + 19.0));
    let resp = ui.interact(r, egui::Id::new(("capa-tecla", id)), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r.shrink(2.0), 4.0, Color32::from_black_alpha(80));
    }
    resp.on_hover_text(ayuda)
}

/// Los tres botones USER de un panel con sus tres páginas: clic carga, mantener apretado graba (y STORE).
fn usuarios_foto(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, k: PanelUser, cx: f32) {
    let ctx = ui.ctx().clone();
    let id_grab = egui::Id::new(ID_USER_GRABANDO);
    let g: i32 = ctx.data(|d| d.get_temp(id_grab)).unwrap_or(-1);
    let base = k.base();
    let grabando = if (base..base + 3).contains(&g) { g - base } else { -1 };
    let ahora = ui.input(|i| i.time);
    let titila = (ahora * 3.0) as i64 % 2 == 0;
    if grabando >= 0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
    let slots = slots_panel(k).lock().unwrap().clone();
    let pag = pagina_user(&ctx);
    for i in 0..3usize {
        let lleno = slots[pag * 3 + i].is_some();
        let coincide = slots[pag * 3 + i].as_ref().is_some_and(|s| panel_coincide(p, k, s));
        let luz = if grabando == i as i32 { titila } else { coincide };
        let ayuda = if lleno { "Clic: carga tu sonido guardado. Mantené apretado para grabar encima y apretá STORE." } else { "Vacío. Mantené apretado para grabar lo que suena y apretá STORE." };
        let r = tecla(ui, &format!("user{base}-{i}"), cx + 70.0 * (i as f32 - 1.0), 478.0, 56.0, Tecla::Crema, &format!("U{}", pag * 3 + i + 1), Some(luz), ayuda);
        let hid = egui::Id::new(("capa-hold", base + i as i32));
        let ini: Option<f64> = ctx.data(|d| d.get_temp(hid));
        if r.is_pointer_button_down_on() {
            ctx.request_repaint();
            match ini {
                None => ctx.data_mut(|d| d.insert_temp(hid, ahora)),
                Some(t0) if ahora - t0 >= USER_RETENCION_S => ctx.data_mut(|d| d.insert_temp(id_grab, base + i as i32)),
                _ => {}
            }
        } else if let Some(t0) = ini {
            ctx.data_mut(|d| d.remove::<f64>(hid));
            if ahora - t0 < USER_RETENCION_S && lleno {
                panel_cargar(setter, p, hub, k, pag * 3 + i);
            }
        }
    }
    if tecla(ui, &format!("pag{base}"), cx, 535.0, 70.0, Tecla::Negra, &format!("PAGE {}/3", pag + 1), None, "Cambia de página de sonidos USER").clicked() {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_USER_PAG), ((pag + 1) % 3) as i32));
    }
}

/// Las segundas capas. Va después de `vista_foto`: lo de abajo queda oscuro y sin responder.
fn capas_foto(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>) {
    let ctx = ui.ctx().clone();
    let abierta = capa_abierta(&ctx);
    // los títulos abren (y cierran) la capa de su panel
    for (i, (x, w)) in TITULOS.into_iter().enumerate() {
        if abierta.is_none() && zona_foto(ui, &format!("titulo{i}"), x, 111.0, w, 24.0, "Clic: segunda capa de este panel").clicked() {
            fijar_capa(&ctx, Some(i));
        }
    }
    let Some(c) = abierta else { return };
    let (x0, x1) = PANELES[c];
    // oscurecer y bloquear el resto; en EFFECTS la pantalla chica queda viva para elegir sonidos de las capas
    let lcd = Rect::from_min_max(pos2(1113.0, 232.0), pos2(1394.0, 375.0));
    let mut huecos = vec![Rect::from_min_max(pos2(x0, 99.0), pos2(x1, 613.0))];
    if c == 3 {
        huecos.push(lcd);
    }
    huecos.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let mut oscuros = vec![];
    let mut x = 40.0;
    for h in &huecos {
        oscuros.push(Rect::from_min_max(pos2(x, 95.0), pos2(h.left(), 618.0)));
        oscuros.push(Rect::from_min_max(pos2(h.left(), 95.0), pos2(h.right(), h.top())));
        oscuros.push(Rect::from_min_max(pos2(h.left(), h.bottom()), pos2(h.right(), 618.0)));
        x = h.right();
    }
    oscuros.push(Rect::from_min_max(pos2(x, 95.0), pos2(2536.0, 618.0)));
    for (i, r) in oscuros.into_iter().enumerate() {
        if r.width() < 1.0 || r.height() < 1.0 {
            continue;
        }
        let v = Rect::from_min_max(fp(r.left(), r.top()), fp(r.right(), r.bottom()));
        ui.painter().rect_filled(v, 0.0, Color32::from_black_alpha(185));
        if ui.interact(v, egui::Id::new(("capa-fondo", i)), Sense::click_and_drag()).clicked() {
            fijar_capa(&ctx, None);
        }
    }
    // cara del panel con su cabecera
    let cara = Rect::from_min_max(fp(x0, 99.0), fp(x1, 613.0));
    ui.painter().rect_filled(cara, 6.0, CARA);
    ui.interact(cara, egui::Id::new("capa-cara"), Sense::click_and_drag());
    let cabeza = Rect::from_min_max(fp(x0, 99.0), fp(x1, 124.0));
    ui.painter().rect_filled(cabeza, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, Color32::from_rgb(226, 226, 222));
    let nombre = ["ORGAN · 2", "PIANO · 2", "SAMPLE · 2", "MIXER · 2"][c];
    ui.painter().text(cabeza.center(), Align2::CENTER_CENTER, nombre, skin::f_marca(19.0 * foto_k()), TINTA_OSCURA);
    if ui.interact(cabeza, egui::Id::new("capa-volver"), Sense::click()).on_hover_text("Clic en el título para volver").clicked() {
        fijar_capa(&ctx, None);
    }
    let cx = (x0 + x1) / 2.0;
    match c {
        0 => {
            for (x, t) in [(400.0, "AMPLI · TONEWHEEL"), (800.0, "LESLIE")] {
                letra(ui, x, 143.0, t, 18.0);
            }
            for (param, x, y, n) in [(&p.fx_drive, 260.0, 200.0, "DRIVE"), (&p.fx_tone, 355.0, 200.0, "TONE"), (&p.click, 450.0, 200.0, "CLICK"), (&p.leakage, 545.0, 200.0, "LEAK"),
                (&p.leslie_dry, 690.0, 200.0, "DRY LEAK"), (&p.leslie_horn_eq, 785.0, 200.0, "HORN EQ"), (&p.leslie_spread, 880.0, 200.0, "SPREAD"), (&p.leslie_doppler, 975.0, 200.0, "DOPPLER")]
            {
                perilla(ui, setter, param, x, y, 27.0, n);
            }
            letra(ui, 610.0, 292.0, "REGISTRACIONES  ·  USER: clic carga, mantener apretado graba, STORE confirma", 17.0);
            let bars = [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1];
            let actual = barras_actuales(p);
            let usuario = *user_regs().lock().unwrap();
            let id_grab = egui::Id::new(ID_USER_GRABANDO);
            let grabando: i32 = ctx.data(|d| d.get_temp(id_grab)).unwrap_or(-1);
            let ahora = ui.input(|i| i.time);
            for (i, (nombre, base)) in ORGAN_PRESETS.iter().enumerate() {
                let (col, fila) = if i < 9 { (i % 5, i / 5) } else { (i - 9, 2) };
                let (x, y) = (270.0 + 170.0 * col as f32, 350.0 + 80.0 * fila as f32);
                let slot = i.checked_sub(9);
                let val = slot.map_or(*base, |k| usuario[pagina_user(&ctx) * 3 + k]);
                let grabar = slot.is_some_and(|k| grabando == k as i32);
                let luz = if grabar { (ahora * 3.0) as i64 % 2 == 0 } else { actual == val };
                let r = tecla(ui, &format!("reg{i}"), x, y, 110.0, if slot.is_some() { Tecla::Crema } else { Tecla::Gris }, &nombre.to_uppercase(), Some(luz), "Carga esta registración de drawbars");
                let hid = egui::Id::new(("capa-reg", i));
                let ini: Option<f64> = ctx.data(|d| d.get_temp(hid));
                if r.is_pointer_button_down_on() {
                    ctx.request_repaint();
                    match ini {
                        None => ctx.data_mut(|d| d.insert_temp(hid, ahora)),
                        Some(t0) if ahora - t0 >= USER_RETENCION_S => {
                            if let Some(k) = slot {
                                ctx.data_mut(|d| d.insert_temp(id_grab, k as i32));
                            }
                        }
                        _ => {}
                    }
                } else if let Some(t0) = ini {
                    ctx.data_mut(|d| d.remove::<f64>(hid));
                    if ahora - t0 < USER_RETENCION_S {
                        for (param, v) in bars.iter().zip(val) {
                            set_f(setter, param, v);
                        }
                        aplicar_extras(setter, p, i);
                    }
                }
            }
            if tecla(ui, "rackfx", 900.0, 510.0, 110.0, Tecla::Negra, "RACK FX", None, "Rack de efectos del órgano para bibliotecas (LIBRARY)").clicked() {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 6_i32));
            }
        }
        1 | 2 => {
            let piano = c == 1;
            let perillas: Vec<(&FloatParam, &str)> = if piano {
                vec![(&p.pn_sustain, "DECAY"), (&p.pn_string_res, "STR RES"), (&p.pn_bright, "BRIGHT"), (&p.pn_touch, "TOUCH"), (&p.ep_trem_depth, "TREM"), (&p.ep_trem_rate, "RATE")]
            } else {
                vec![(&p.st_ensemble, "ENSEMBLE"), (&p.st_bright, "BRIGHT"), (&p.sy_reso, "RESO"), (&p.sy_cutoff, "CUTOFF")]
            };
            for (i, (param, n)) in perillas.into_iter().enumerate() {
                perilla(ui, setter, param, cx + if i % 2 == 0 { -50.0 } else { 50.0 }, 170.0 + 92.0 * (i / 2) as f32, 22.0, n);
            }
            if !piano {
                let v = p.ss_dyn.value();
                let dynamics = if v == 0 { "DYN OFF".to_string() } else { format!("DYN {v}") };
                if tecla(ui, "dyn", cx - 50.0, 400.0, 70.0, Tecla::Gris, &dynamics, Some(v > 0), "Respuesta a la fuerza de la biblioteca").clicked() {
                    set_int(setter, &p.ss_dyn, (v + 1) % 4);
                }
                if tecla(ui, "fvel", cx + 50.0, 400.0, 70.0, Tecla::Gris, "FILTER", Some(p.ss_fvel.value()), "La fuerza también abre el brillo de la biblioteca").clicked() {
                    set_bool(setter, &p.ss_fvel, !p.ss_fvel.value());
                }
            }
            if !piano && tecla(ui, "skip", cx, 535.0, 90.0, Tecla::Gris, "SIN ATAQUE", Some(p.ss_skip.value()), "Arranca el sample pasado el ataque (solo Nord Samples)").clicked() {
                set_bool(setter, &p.ss_skip, !p.ss_skip.value());
            }
            usuarios_foto(ui, setter, p, hub, if piano { PanelUser::Piano } else { PanelUser::Sample }, cx);
            if tecla(ui, "editar", cx, 590.0, 70.0, Tecla::Negra, "EDIT", None, "Editor de sonido en la pantalla grande").clicked() {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), if piano { 5_i32 } else { 4 }));
            }
        }
        _ => mixer_foto(ui, setter, p, hub),
    }
    let _ = keys;
}

/// Nuestro mixer: capas A/B/C de Piano y Sample, niveles generales y ajustes finos de efectos.
fn mixer_foto(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
    use engine::MotorSel::{Piano, Sample};
    let ctx = ui.ctx().clone();
    let arrastre = egui::DragAndDrop::payload::<SonidoArrastrado>(&ctx);
    for (fila, m) in [(0, Piano), (1, Sample)] {
        let y = 190.0 + 148.0 * fila as f32;
        letra(ui, 1838.0, y - 48.0, if fila == 0 { "PIANO · CAPAS" } else { "SAMPLE · CAPAS" }, 17.0);
        let sel = capa_activa(&ctx, m);
        for capa in 0..3usize {
            let x = 1730.0 + 108.0 * capa as f32;
            let est = hub.estado_capa(m, capa);
            let nombre = if est.cargando {
                "CARGANDO…".to_string()
            } else if est.ficha.is_some() && !est.nombre.is_empty() {
                est.nombre.chars().take(13).collect::<String>().to_uppercase()
            } else if capa == 0 {
                nombre_motor(p, m).to_string()
            } else {
                "VACÍA".to_string()
            };
            perilla(ui, setter, nivel_de_capa(p, m, capa), x, y, 27.0, ["A", "B", "C"][capa]);
            led_foto(ui, x - 38.0, y - 36.0, sel == capa, 0);
            let zona = Rect::from_center_size(fp(x, y + 71.0), vec2(104.0, 20.0) * foto_k());
            ui.painter().rect_filled(zona, 3.0, Color32::from_rgb(10, 12, 20));
            ui.painter().with_clip_rect(zona).text(zona.center(), Align2::CENTER_CENTER, nombre, skin::f_px(8.0), DISPLAY_INK);
            let r = ui.interact(zona, egui::Id::new(("capa-nombre", fila, capa)), Sense::click()).on_hover_text("Clic: elige esta capa y muestra su lista en la pantalla chica. Clic derecho en B o C: la vacía. También podés arrastrar un sonido de la lista hasta la perilla.");
            if r.clicked() {
                fijar_capa_sel(&ctx, capa);
                fijar_foco(&ctx, Some(m));
                fijar_expandido(&ctx, false);
            }
            if r.secondary_clicked() && capa > 0 && est.ficha.is_some() {
                hub.quitar_capa(m, capa);
                if let Ok(mut g) = guardado_capa(p, m, capa).lock() {
                    g.clear();
                }
            }
            if let Some(a) = &arrastre {
                let destino = Rect::from_center_size(fp(x, y), vec2(104.0, 110.0) * foto_k());
                if a.motor == m && ui.rect_contains_pointer(destino) {
                    ui.painter().rect_stroke(destino, 6.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 196, 64)), egui::StrokeKind::Inside);
                    if ui.input(|i| i.pointer.any_released()) {
                        soltar_sonido_en_capa(setter, p, hub, a, capa);
                        fijar_capa_sel(&ctx, capa);
                    }
                }
            }
        }
    }
    // Si se cargó un sonido en la capa A desde la lista, esa capa pasa a tocar la biblioteca.
    if let Some(mi) = ctx.data(|d| d.get_temp::<i32>(egui::Id::new(ID_PIDIO_LIB))) {
        ctx.data_mut(|d| d.remove::<i32>(egui::Id::new(ID_PIDIO_LIB)));
        match mi {
            0 => set_bool(setter, &p.organ_sf2, true),
            1 => set_bool(setter, &p.piano_sf2, true),
            2 => set_bool(setter, &p.sample_sf2, true),
            _ => {}
        }
    }
    letra(ui, 2150.0, 142.0, "NIVELES", 17.0);
    for (param, x, y, n) in [(&p.organ_level, 2095.0, 200.0, "ORGAN"), (&p.gain, 2205.0, 200.0, "MASTER"), (&p.auto_gain, 2150.0, 338.0, "AUTO GAIN")] {
        perilla(ui, setter, param, x, y, 27.0, n);
    }
    letra(ui, 1978.0, 447.0, "AJUSTE FINO DE EFECTOS", 17.0);
    for (i, (param, n)) in [(&p.delay_time, "DLY TIME"), (&p.delay_feedback, "FEEDBACK"), (&p.rev_size, "REV SIZE"), (&p.drv_tone, "AMP TONE"), (&p.drv_level, "AMP LEVEL")].into_iter().enumerate() {
        perilla(ui, setter, param, 1730.0 + 124.0 * i as f32, 510.0, 27.0, n);
    }
}

// ───────────────────────── GUÍA (pantalla grande) ─────────────────────────

/// (nombre, x, y, ancho, alto en el render, explicación)
type Ficha = (&'static str, f32, f32, f32, f32, &'static str);

const GUIA: [(&str, Rect, &[Ficha]); 5] = [
    ("ORGAN", Rect { min: pos2(190.0, 99.0), max: pos2(1028.0, 613.0) }, &[
        ("DRAWBARS", 660.0, 420.0, 730.0, 330.0, "Arrastrá cada tirador hacia abajo para sumar ese armónico (0 a 8). Se ven los números hasta donde está abierto."),
        ("LEVEL · ON", 297.0, 180.0, 210.0, 120.0, "LEVEL es el volumen del órgano. ON/OFF lo enciende y los LED LO / UP eligen la zona del teclado."),
        ("OCTAVE", 238.0, 350.0, 80.0, 160.0, "OCTAVE UP / DOWN corre el órgano de a una octava. SUSTPED hace que el pedal sostenga."),
        ("PRESET", 238.0, 565.0, 100.0, 95.0, "PRESET recorre las registraciones (clic derecho vuelve). COPY TO PRESET elige USER 1–3 y STORE la guarda."),
        ("VIBRATO", 620.0, 195.0, 220.0, 100.0, "La palanca recorre V1 a C3, o tocá cada flecha. El botón crema enciende."),
        ("PERCUSSION", 890.0, 190.0, 250.0, 100.0, "SOFT, FAST y THIRD dan el carácter del golpe. El botón crema enciende."),
        ("SEGUNDA CAPA", 640.0, 111.0, 200.0, 26.0, "Clic en el título ORGAN: DRIVE, TONE, CLICK, LEAK, ajustes del Leslie y todas las registraciones."),
    ]),
    ("PIANO", Rect { min: pos2(2305.0, 99.0), max: pos2(2518.0, 613.0) }, &[
        ("LEVEL · ON", 2410.0, 180.0, 200.0, 110.0, "LEVEL es el volumen. ZONE SELECT recorre LO, UP y apagado."),
        ("OCTAVE", 2358.0, 350.0, 80.0, 160.0, "Octava y pedal de sustain. El rótulo PIANO INFO abre el editor del sonido."),
        ("BRILLO", 2462.0, 322.0, 90.0, 70.0, "BRT, MID y SOFT cambian el brillo."),
        ("TIPO", 2466.0, 380.0, 80.0, 40.0, "Recorre E. Piano, Clav, Vertical y Grand. Clic derecho: Rhodes / Wurlitzer."),
        ("SOFT REL · RES", 2470.0, 428.0, 90.0, 45.0, "Release largo y resonancia de cuerdas."),
        ("KBD TOUCH", 2358.0, 515.0, 90.0, 90.0, "Tres niveles de respuesta a la fuerza."),
        ("PIANO SELECT", 2466.0, 550.0, 90.0, 110.0, "Girar la perilla pasa de sonido y el clic pasa de banco. LIST abre la lista; clic derecho en LIST vuelve al piano propio."),
        ("SEGUNDA CAPA", 2410.0, 111.0, 130.0, 26.0, "Clic en el título PIANO: DECAY, STR RES, TREM, RATE y los nueve sonidos USER."),
    ]),
    ("SAMPLE", Rect { min: pos2(1436.0, 99.0), max: pos2(1651.0, 613.0) }, &[
        ("LEVEL · ON", 1543.0, 180.0, 200.0, 110.0, "Volumen, encendido y zona LO / UP del sample / synth."),
        ("OCTAVE", 1488.0, 350.0, 80.0, 160.0, "Octava y pedal de sustain. SAMP INFO abre el editor."),
        ("ATTACK", 1596.0, 300.0, 100.0, 100.0, "Cuánto tarda en aparecer el sonido."),
        ("RELEASE", 1596.0, 422.0, 100.0, 100.0, "Cuánto queda sonando al soltar."),
        ("SAMPLE SELECT", 1595.0, 550.0, 90.0, 110.0, "Girar la perilla pasa de sonido y el clic pasa de banco. LIST abre la lista; clic derecho en LIST vuelve al sonido propio."),
        ("FILTER", 1488.0, 560.0, 90.0, 70.0, "Abre el editor de sonido."),
        ("SEGUNDA CAPA", 1543.0, 111.0, 200.0, 26.0, "Clic en el título: ENSEMBLE, BRIGHT, RESO, CUTOFF, DYN y los sonidos USER."),
    ]),
    ("EFFECTS", Rect { min: pos2(1661.0, 99.0), max: pos2(2295.0, 613.0) }, &[
        ("EQUALIZER", 1915.0, 185.0, 500.0, 110.0, "BASS y TREBLE ecualizan. FREQ es el tono del ampli y GAIN el auto gain."),
        ("EFFECT 1", 1722.0, 430.0, 120.0, 350.0, "Autopan, trémolo, wah o ring. O / P / S eligen sobre qué suena."),
        ("EFFECT 2", 1850.0, 430.0, 120.0, 350.0, "Flanger, faser, coro o vibe. DEEP lo hace más profundo."),
        ("SPKR / COMP", 1978.0, 430.0, 120.0, 350.0, "Ampli TWIN, JC o SMALL, Leslie (ROTARY) y compresor (COMP)."),
        ("DELAY", 2107.0, 430.0, 122.0, 350.0, "Eco: mezcla, FEEDBACK de 3 niveles, TAP para el tempo y PING PONG."),
        ("REVERB", 2236.0, 430.0, 120.0, 350.0, "HALL, STAGE o ROOM, BRIGHT y PANIC."),
        ("MIXER", 1978.0, 111.0, 220.0, 26.0, "Clic en el título EFFECTS: nuestro mixer con capas A/B/C de piano y sample."),
    ]),
    ("PROGRAM", Rect { min: pos2(1095.0, 99.0), max: pos2(1431.0, 613.0) }, &[
        ("STORE", 1146.0, 170.0, 90.0, 90.0, "Guarda lo que suena como preset. Otra vez STORE para confirmar."),
        ("KBD SPLIT", 1252.0, 170.0, 90.0, 90.0, "Parte el teclado en LO y UP."),
        ("LIST/VALUE", 1356.0, 165.0, 90.0, 90.0, "Recorre la lista del módulo encendido (el último que tocaste): girar pasa de sonido, clic salta de banco. Clic derecho: VELOCITY, la sensibilidad a la fuerza de las teclas."),
        ("PANTALLA", 1253.0, 310.0, 290.0, 150.0, "Muestra el programa y los sonidos. Doble clic abre las librerías y bancos; AJUSTES y GUÍA están al costado."),
        ("PROGRAMAS", 1253.0, 455.0, 320.0, 70.0, "Cuatro programas. Clic derecho: SYSTEM ajustes, SOUND editor, PROG INIT, ORGANIZE presets."),
        ("LOAD", 1135.0, 564.0, 80.0, 45.0, "LIVE MODE abre tus presets."),
        ("PAGE · SHIFT", 1320.0, 566.0, 200.0, 80.0, "PAGE cambia la página de USER. SHIFT abre los ajustes."),
    ]),
];

/// La guía: dibujo del panel, lista de controles y la caja de texto que explica el señalado.
fn guia_foto(ui: &mut egui::Ui, ctx: &egui::Context, p: &NordicoeParams, pag: usize, area: Rect) {
    let (_, origen, fichas) = GUIA[pag.min(GUIA.len() - 1)];
    let sk = skin::obtener(ctx);
    let esc = (area.height() / origen.height()).min(area.width() * 0.56 / origen.width());
    let dibujo = Rect::from_min_size(area.min, origen.size() * esc);
    pieza(ui.painter(), &sk, origen, dibujo);
    let en_dibujo = |x: f32, y: f32| dibujo.min + vec2(x - origen.left(), y - origen.top()) * esc;
    if pag == 0 {
        for (k, v) in barras_actuales(p).into_iter().enumerate() {
            let sp = match k {
                0 | 1 => &sk.foto_tira_marron,
                4 | 6 | 7 => &sk.foto_tira_negra,
                _ => &sk.foto_tira_blanca,
            };
            let x = 331.0 + 81.75 * k as f32;
            skin::imagen(ui.painter(), sp, Rect::from_min_max(en_dibujo(x - 26.0, 279.0 + 22.0 * v), en_dibujo(x + 26.0, 381.0 + 22.0 * v)), Color32::WHITE);
        }
    }
    let id = egui::Id::new(("guia-sel", pag));
    let mut sel: usize = ctx.data(|d| d.get_temp(id)).unwrap_or(0).min(fichas.len() - 1);
    let x0 = dibujo.right() + 18.0;
    let ancho = area.right() - x0;
    for (i, f) in fichas.iter().enumerate() {
        let zona = Rect::from_min_max(en_dibujo(f.1 - f.3 / 2.0, f.2 - f.4 / 2.0), en_dibujo(f.1 + f.3 / 2.0, f.2 + f.4 / 2.0));
        let sobre = ui.interact(zona, egui::Id::new(("guia-zona", pag, i)), Sense::click());
        let col = (ancho - 10.0) / 2.0;
        let r = Rect::from_min_size(pos2(x0 + (i % 2) as f32 * (col + 10.0), area.top() + (i / 2) as f32 * 36.0), vec2(col, 30.0));
        let clic = g_boton(ui, r, &format!("guia{pag}-{i}"), f.0, i == sel);
        if clic || sobre.clicked() || sobre.hovered() || ui.rect_contains_pointer(r) {
            sel = i;
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, sel));
    let f = fichas[sel];
    let marca = Rect::from_min_max(en_dibujo(f.1 - f.3 / 2.0, f.2 - f.4 / 2.0), en_dibujo(f.1 + f.3 / 2.0, f.2 + f.4 / 2.0));
    // Lo que se explica queda iluminado y el resto del panel, en sombra.
    let sombra = Color32::from_black_alpha(150);
    let m = marca.intersect(dibujo);
    for r in [
        Rect::from_min_max(dibujo.min, pos2(dibujo.right(), m.top())),
        Rect::from_min_max(pos2(dibujo.left(), m.bottom()), dibujo.max),
        Rect::from_min_max(pos2(dibujo.left(), m.top()), pos2(m.left(), m.bottom())),
        Rect::from_min_max(pos2(m.right(), m.top()), pos2(dibujo.right(), m.bottom())),
    ] {
        ui.painter().rect_filled(r, 0.0, sombra);
    }
    let ambar = Color32::from_rgb(255, 196, 64);
    ui.painter().rect_stroke(marca, 5.0, Stroke::new(3.0_f32, ambar), egui::StrokeKind::Outside);
    // Flecha desde la explicación hasta la zona marcada.
    let desde = pos2(x0 - 2.0, area.top() + fichas.len().div_ceil(2) as f32 * 36.0 + 28.0);
    let hasta = pos2((marca.right() + 6.0).min(x0 - 12.0), marca.center().y);
    let dir = (hasta - desde).normalized();
    ui.painter().line_segment([desde, hasta - dir * 10.0], Stroke::new(3.0_f32, ambar));
    ui.painter().add(egui::Shape::convex_polygon(vec![hasta, hasta - dir * 14.0 + dir.rot90() * 7.0, hasta - dir * 14.0 - dir.rot90() * 7.0], ambar, Stroke::NONE));
    // caja de texto tutorial
    let caja = Rect::from_min_max(pos2(x0, area.top() + fichas.len().div_ceil(2) as f32 * 36.0 + 8.0), area.max);
    ui.painter().rect_stroke(caja, 8.0, Stroke::new(1.5_f32, DISPLAY_INK.linear_multiply(0.6)), egui::StrokeKind::Inside);
    let chapa = Rect::from_min_size(caja.min + vec2(10.0, 8.0), vec2(caja.width() - 20.0, 24.0));
    ui.painter().rect_filled(chapa, 4.0, DISPLAY_INK);
    ui.painter().text(chapa.center(), Align2::CENTER_CENTER, f.0, skin::f_lcd(20.0), DISPLAY_BG);
    let texto = ui.painter().layout(f.5.to_string(), skin::f_lcd(19.0), DISPLAY_INK, caja.width() - 24.0);
    ui.painter().with_clip_rect(caja).galley(caja.min + vec2(12.0, 40.0), texto, DISPLAY_INK);
}
