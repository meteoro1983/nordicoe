// Segunda capa de cada panel de la vista FOTO (clic en su título) y GUÍA en la pantalla grande
// (doble clic en la pantalla chica). Las piezas (perillas y botones) son copias del mismo render.

const ID_CAPA: &str = "foto-capa";
const CARA: Color32 = Color32::from_rgb(29, 29, 31);
/// Paneles (órgano, piano, sample, efectos) en coordenadas del render, y el centro de su título.
const PANELES: [(f32, f32); 4] = [(190.0, 1028.0), (2305.0, 2518.0), (1436.0, 1651.0), (1661.0, 2295.0)];
const TITULOS: [(f32, f32); 4] = [(640.0, 200.0), (2410.0, 130.0), (1543.0, 200.0), (1978.0, 220.0)];

/// Segundas capas abiertas, un bit por panel.
fn capas_abiertas(ctx: &egui::Context) -> u8 {
    ctx.data(|d| d.get_temp::<u8>(egui::Id::new(ID_CAPA))).unwrap_or(0)
}

fn alternar_capa(ctx: &egui::Context, c: usize) {
    let v = capas_abiertas(ctx) ^ (1 << c);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_CAPA), v));
}

/// Alto de un botón del render por cada unidad de ancho: el contorno entero mide 77 × 38.
const ALTO_BOTON: f32 = 38.0 / 77.0;

/// Dónde está en el render cada botón, con su contorno completo.
fn recorte_boton(tipo: Tecla) -> Rect {
    let centro = match tipo {
        Tecla::Negra => pos2(1488.5, 546.4),
        Tecla::Gris => pos2(1488.6, 293.2),
        Tecla::Crema => pos2(352.4, 190.8),
    };
    Rect::from_center_size(centro, vec2(77.0, 38.0))
}

/// Botón del render entero, escalado parejo (sin estirarlo) y recortado por su contorno redondeado.
fn boton_entero(ui: &mut egui::Ui, id: &str, x: f32, y: f32, ancho: f32, tipo: Tecla, ayuda: &str) -> egui::Response {
    let sk = skin::obtener(ui.ctx());
    let o = recorte_boton(tipo);
    let (tex, desde) = if o.center().x < 1288.0 { (sk.foto_izq.tex.id(), 0.0) } else { (sk.foto_der.tex.id(), 1288.0) };
    let uv = Rect::from_min_max(pos2((o.left() - desde) / 1288.0, o.top() / 639.0), pos2((o.right() - desde) / 1288.0, o.bottom() / 639.0));
    let r = Rect::from_min_max(fp(x, y), fp(x + ancho, y + ancho * ALTO_BOTON));
    let radio = r.width() * 3.5 / 77.0;
    ui.painter().add(egui::epaint::RectShape::filled(r, radio, Color32::WHITE).with_texture(tex, uv));
    let resp = ui.interact(r, egui::Id::new(("capa-entero", id)), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r.shrink(2.0), radio, Color32::from_black_alpha(80));
    }
    resp.ayuda(ayuda)
}

/// La cara de un botón negro del render, girada para que quede de pie.
fn tecla_vertical(ui: &egui::Ui, r: Rect, apretada: bool) {
    let sk = skin::obtener(ui.ctx());
    let uv = |px: f32, py: f32| pos2((px - 1288.0) / 1288.0, py / 639.0);
    let o = recorte_boton(Tecla::Negra);
    let (x0, x1, y0, y1) = (o.left(), o.right(), o.top(), o.bottom());
    let mut m = egui::Mesh::with_texture(sk.foto_der.tex.id());
    // abanico de esquinas redondeadas: `u` va de izquierda a derecha y `v` de arriba abajo del botón ya girado
    let radio = r.width() * 3.5 / 38.0;
    let mut vertice = |q: egui::Pos2| {
        let (u, v) = ((q.x - r.left()) / r.width(), (q.y - r.top()) / r.height());
        m.vertices.push(egui::epaint::Vertex { pos: q, uv: uv(x0 + v * (x1 - x0), y1 - u * (y1 - y0)), color: Color32::WHITE });
    };
    vertice(r.center());
    let i = r.shrink(radio);
    for (c, desde) in [(i.right_bottom(), 0.0_f32), (i.left_bottom(), 90.0), (i.left_top(), 180.0), (i.right_top(), 270.0)] {
        for k in 0..=4 {
            let a = (desde + 22.5 * k as f32).to_radians();
            vertice(c + vec2(a.cos(), a.sin()) * radio);
        }
    }
    for k in 0..20 {
        m.indices.extend_from_slice(&[0, 1 + k, 1 + (k + 1) % 20]);
    }
    ui.painter().add(egui::Shape::mesh(m));
    if apretada {
        ui.painter().rect_filled(r.shrink(2.0), 4.0, Color32::from_black_alpha(80));
    }
}

/// Un USER (0–8) de un panel: clic carga; mantener apretado lo deja titilando y STORE lo pisa.
/// Mientras titila, en la serigrafía del costado (`texto_x`, a la izquierda del botón) se puede escribir el nombre.
fn boton_user(ui: &mut egui::Ui, codigo: i32, r: Rect, texto_x: f32, ayuda: &str) -> bool {
    let ctx = ui.ctx().clone();
    let id_grab = egui::Id::new(ID_USER_GRABANDO);
    let grabando: i32 = ctx.data(|d| d.get_temp(id_grab)).unwrap_or(-1);
    let grabar = grabando == codigo;
    let ahora = ui.input(|i| i.time);
    let n = codigo % 10 + 1;
    let tipo = if codigo < 10 { Tecla::Crema } else { Tecla::Negra };
    let resp = boton_entero(ui, &format!("user{codigo}"), r.left(), r.top(), r.width(), tipo, ayuda);
    let escrito = egui::Id::new((ID_NOMBRE_USER, codigo));
    if grabar {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
        let mut nombre = ctx.data(|d| d.get_temp::<String>(escrito)).unwrap_or_else(|| nombre_user(codigo).unwrap_or_default());
        let campo = Rect::from_min_max(fp(texto_x - 2.0, r.center().y - 10.0), fp(r.left() - 3.0, r.center().y + 10.0));
        ui.painter().rect_filled(campo, 3.0, Color32::from_rgb(10, 12, 20));
        let te = egui::TextEdit::singleline(&mut nombre)
            .id(egui::Id::new(("capa-nombre-user", codigo)))
            .hint_text(format!("USER {n}"))
            .char_limit(LARGO_NOMBRE_USER)
            .font(skin::f_titulo(14.0 * foto_k()))
            .text_color(DISPLAY_INK)
            .frame(false)
            .margin(egui::Margin::same(1));
        let t = ui.put(campo, te);
        // el cursor queda en la caja apenas empieza a titilar
        let enfocado = egui::Id::new("capa-nombre-enfocado");
        if ctx.data(|d| d.get_temp::<i32>(enfocado)) != Some(codigo) && !ui.input(|i| i.pointer.primary_down()) {
            t.request_focus();
            ctx.data_mut(|d| d.insert_temp(enfocado, codigo));
        }
        ctx.data_mut(|d| d.insert_temp(escrito, nombre));
    } else {
        let texto = nombre_user(codigo).unwrap_or_else(|| format!("USER {n}"));
        ui.painter().text(fp(texto_x, r.center().y), Align2::LEFT_CENTER, texto, skin::f_titulo(14.0 * foto_k()), Color32::from_rgb(232, 232, 228));
    }
    let hid = egui::Id::new(("capa-hold", codigo));
    let ini: Option<f64> = ctx.data(|d| d.get_temp(hid));
    let mut cargar = false;
    if resp.is_pointer_button_down_on() {
        ctx.request_repaint();
        match ini {
            None => ctx.data_mut(|d| d.insert_temp(hid, ahora)),
            Some(t0) if ahora - t0 >= USER_RETENCION_S && !grabar => ctx.data_mut(|d| {
                d.insert_temp(id_grab, codigo);
                d.remove_temp::<String>(escrito);
                d.remove_temp::<i32>(egui::Id::new("capa-nombre-enfocado"));
                // marca: este apretón es el que puso a grabar
                d.insert_temp(egui::Id::new("capa-recien"), codigo);
            }),
            _ => {}
        }
    } else if let Some(t0) = ini {
        ctx.data_mut(|d| d.remove::<f64>(hid));
        let recien = egui::Id::new("capa-recien");
        if ctx.data(|d| d.get_temp::<i32>(recien)) == Some(codigo) {
            ctx.data_mut(|d| d.remove_temp::<i32>(recien));
        } else if grabar {
            // otro clic en el mismo botón: cancela
            ctx.data_mut(|d| d.insert_temp(id_grab, -1_i32));
        } else {
            cargar = ahora - t0 < USER_RETENCION_S;
        }
    }
    cargar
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
    let _ = resp.ayuda(format!("{}: {}", param.name(), param));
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

/// Botón negro entero (sin estirar) con su serigrafía arriba y, si corresponde, su LED.
#[allow(clippy::too_many_arguments)]
fn negro_con_nombre(ui: &mut egui::Ui, id: &str, cx: f32, y: f32, nombre: &str, luz: Option<bool>, ayuda: &str) -> bool {
    if let Some(on) = luz {
        led_foto(ui, cx - 34.0, y - 12.0, on, 0);
    }
    letra(ui, cx + if luz.is_some() { 6.0 } else { 0.0 }, y - 12.0, nombre, 14.0);
    boton_entero(ui, id, cx - 36.0, y, 72.0, Tecla::Negra, ayuda).clicked()
}

/// Segunda capa de Piano: el mismo armado que Sample, con seis perillas y EDIT.
fn capa_piano(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, cx: f32) {
    let ctx = ui.ctx().clone();
    let perillas: [(&FloatParam, &str); 6] = [(&p.pn_sustain, "DECAY"), (&p.pn_string_res, "STR RES"), (&p.pn_bright, "BRIGHT"), (&p.pn_touch, "TOUCH"), (&p.ep_trem_depth, "TREM"), (&p.ep_trem_rate, "RATE")];
    for (i, (param, n)) in perillas.into_iter().enumerate() {
        perilla(ui, setter, param, cx + 70.0 * ((i % 3) as f32 - 1.0), 174.0 + 112.0 * (i / 3) as f32, 19.0, n);
    }
    if negro_con_nombre(ui, "editar-piano", cx, 403.0, "EDIT", None, tr!("Editor de sonido en la pantalla grande.", "Sound editor on the big screen.")) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 5_i32));
    }
    columna_user(ui, setter, p, hub, PanelUser::Piano, cx, 450.0);
}

/// Segunda capa de Sample: perillas, cuatro botones, los USER apilados de a tres y dos teclas para la página.
fn capa_sample(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, cx: f32) {
    let ctx = ui.ctx().clone();
    let perillas = [(&p.st_ensemble, "ENSEMBLE"), (&p.st_bright, "BRIGHT"), (&p.sy_reso, "RESO"), (&p.sy_cutoff, "CUTOFF")];
    for (i, (param, n)) in perillas.into_iter().enumerate() {
        perilla(ui, setter, param, cx + if i % 2 == 0 { -50.0 } else { 50.0 }, 158.0 + 98.0 * (i / 2) as f32, 19.0, n);
    }

    let v = p.ss_dyn.value();
    let dynamics = if v == 0 { "DYN OFF".to_string() } else { format!("DYN {v}") };
    if negro_con_nombre(ui, "dyn", cx - 45.0, 346.0, &dynamics, Some(v > 0), tr!("Respuesta a la fuerza de la biblioteca (OFF, 1, 2, 3).", "Response of the library to playing strength (OFF, 1, 2, 3).")) {
        set_int(setter, &p.ss_dyn, (v + 1) % 4);
    }
    if negro_con_nombre(ui, "fvel", cx + 45.0, 346.0, "FILTER", Some(p.ss_fvel.value()), tr!("La fuerza también abre el brillo de la biblioteca.", "Playing strength also opens the library's brightness.")) {
        set_bool(setter, &p.ss_fvel, !p.ss_fvel.value());
    }
    if negro_con_nombre(ui, "skip", cx - 45.0, 403.0, "SIN ATAQ", Some(p.ss_skip.value()), tr!("SIN ATAQUE: arranca el sample pasado el ataque (solo Nord Samples).", "NO ATTACK: starts the sample past its attack (Nord Samples only).")) {
        set_bool(setter, &p.ss_skip, !p.ss_skip.value());
    }
    if negro_con_nombre(ui, "editar", cx + 45.0, 403.0, "EDIT", None, tr!("Editor de sonido en la pantalla grande.", "Sound editor on the big screen.")) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 4_i32));
    }

    columna_user(ui, setter, p, hub, PanelUser::Sample, cx, 450.0);
}

/// Tres USER apilados (serigrafía y LED al costado) y abajo la página: 1–3, 4–6 o 7–9.
fn columna_user(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, k: PanelUser, cx: f32, y0: f32) {
    let ctx = ui.ctx().clone();
    let g: i32 = ctx.data(|d| d.get_temp(egui::Id::new(ID_USER_GRABANDO))).unwrap_or(-1);
    let titila = (ui.input(|i| i.time) * 3.0) as i64 % 2 == 0;
    let pag = pagina_user(&ctx);
    let slots = slots_panel(k).lock().unwrap().clone();
    for fila in 0..3usize {
        let i = pag * 3 + fila;
        let codigo = k.base() + i as i32;
        let y = y0 + 36.0 * fila as f32;
        let r = Rect::from_min_size(pos2(cx + 12.0, y), vec2(72.0, 72.0 * ALTO_BOTON));
        let coincide = slots[i].as_ref().is_some_and(|s| panel_coincide(p, k, s));
        let medio = y + 36.0 * ALTO_BOTON;
        if g == codigo {
            led_foto(ui, cx - 80.0, medio, titila, 0);
        } else {
            led_foto(ui, cx - 80.0, medio, coincide && elegido(&ctx, k.base() / 10) == codigo, 3);
        }
        let ayuda = if slots[i].is_some() { tr!("Clic: carga tu sonido. Mantené apretado y después STORE para pisarlo.", "Click: loads your sound. Hold it down and then STORE to overwrite it.") } else { tr!("Vacío. Mantené apretado y después STORE para guardar lo que suena.", "Empty. Hold it down and then STORE to save what is playing.") };
        if boton_user(ui, codigo, r, cx - 66.0, ayuda) && slots[i].is_some() {
            elegir(&ctx, codigo);
            panel_cargar(setter, p, hub, k, i);
        }
    }

    let y = y0 + 114.0;
    for (dx, paso) in [(-11.5_f32, 2_usize), (11.5, 1)] {
        let x = cx + 48.0 + dx;
        let r = Rect::from_min_max(fp(x - 11.5, y), fp(x + 11.5, y + 23.0 / ALTO_BOTON));
        let ayuda = if paso == 1 { tr!("Página siguiente de USER (1–3, 4–6, 7–9).", "Next USER page (1–3, 4–6, 7–9).") } else { tr!("Página anterior de USER (1–3, 4–6, 7–9).", "Previous USER page (1–3, 4–6, 7–9).") };
        let resp = ui.interact(r, egui::Id::new(("pag-user", k.base(), paso)), Sense::click()).ayuda(ayuda);
        tecla_vertical(ui, r, resp.is_pointer_button_down_on());
        let d = if paso == 1 { 1.0 } else { -1.0 };
        let (fx, fy) = (x + 19.0 * d, y + 23.3);
        let tri = vec![fp(fx + 4.5 * d, fy), fp(fx - 3.5 * d, fy - 5.0), fp(fx - 3.5 * d, fy + 5.0)];
        ui.painter().add(egui::Shape::convex_polygon(tri, Color32::WHITE, Stroke::NONE));
        if resp.clicked() {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_USER_PAG), ((pag + paso) % 3) as i32));
        }
    }
    letra(ui, cx - 45.0, y + 23.0, &format!("PAGE {}/3", pag + 1), 14.0);
}

/// Las segundas capas. Van después de `vista_foto`: cada una tapa solo su panel y el resto sigue en uso.
fn capas_foto(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>) {
    let ctx = ui.ctx().clone();
    let abiertas = capas_abiertas(&ctx);
    // el título abre la capa de su panel; la cabecera la cierra
    for (i, (x, w)) in TITULOS.into_iter().enumerate() {
        if abiertas & (1 << i) == 0 && zona_foto(ui, &format!("titulo{i}"), x, 111.0, w, 24.0, tr!("Clic: segunda capa de este panel", "Click: second layer of this panel")).clicked() {
            alternar_capa(&ctx, i);
        }
    }
    for c in 0..4 {
        if abiertas & (1 << c) != 0 {
            capa_panel(ui, setter, p, hub, c);
        }
    }
    let _ = keys;
}

fn capa_panel(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, c: usize) {
    let ctx = ui.ctx().clone();
    let (x0, x1) = PANELES[c];
    // cara del panel con su cabecera
    let cara = Rect::from_min_max(fp(x0, 99.0), fp(x1, 613.0));
    ui.painter().rect_filled(cara, 6.0, CARA);
    ui.interact(cara, egui::Id::new(("capa-cara", c)), Sense::click_and_drag());
    let cabeza = Rect::from_min_max(fp(x0, 99.0), fp(x1, 124.0));
    ui.painter().rect_filled(cabeza, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, Color32::from_rgb(226, 226, 222));
    let nombre = ["ORGAN · 2", "PIANO · 2", "SAMPLE · 2", "MIXER · 2"][c];
    ui.painter().text(cabeza.center(), Align2::CENTER_CENTER, nombre, skin::f_marca(19.0 * foto_k()), TINTA_OSCURA);
    if ui.interact(cabeza, egui::Id::new(("capa-volver", c)), Sense::click()).ayuda(tr!("Clic en el título para volver", "Click the title to go back")).clicked() {
        alternar_capa(&ctx, c);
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
            let bars = [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1];
            let actual = barras_actuales(p);
            let usuario = *user_regs().lock().unwrap();
            let titila = (ui.input(|i| i.time) * 3.0) as i64 % 2 == 0;
            let grabando: i32 = ctx.data(|d| d.get_temp(egui::Id::new(ID_USER_GRABANDO))).unwrap_or(-1);
            let partido = opcion_split::habilitado() && p.kb_split.value() != SplitChoice::Off;
            let abajo = p.organ_lower.value();
            let puesto = organo_puesto(&ctx, actual, &usuario);
            // Dos tiras de clásicas, pegadas: con split la de arriba es UPPER y la de abajo LOWER.
            for (i, (nombre, val)) in ORGAN_PRESETS.iter().take(9).enumerate() {
                let x = 214.0 + 88.0 * i as f32;
                let nombre = nombre.to_uppercase();
                led_foto(ui, x + 44.0, 270.0, puesto == Some(100 + i as i32), 0);
                letra(ui, x + 44.0, 290.0, &nombre, 14.0);
                let arriba = if i % 2 == 0 { Tecla::Crema } else { Tecla::Negra };
                let ayuda = match (i, partido) {
                    (0, _) => tr!("CANCEL: cierra todas las barras (las deja en 0).", "CANCEL: closes all drawbars (sets them to 0).").to_string(),
                    (_, true) => trf!("{nombre} (UPPER): clic para cargarla en las barras, para la mano derecha.", "{nombre} (UPPER): click to load it on the drawbars, for the right hand."),
                    (_, false) => trf!("{nombre}: clic para cargar esta registración en las barras.", "{nombre}: click to load this registration on the drawbars."),
                };
                if boton_entero(ui, &format!("reg{i}"), x, 300.0, 88.0, arriba, &ayuda).clicked() {
                    for (param, v) in bars.iter().zip(*val) {
                        set_f(setter, param, v);
                    }
                    aplicar_extras(setter, p, i);
                    elegir(&ctx, 100 + i as i32);
                }
            }
            for (i, (nombre, val)) in LOWER_PRESETS.iter().enumerate() {
                let x = 214.0 + 88.0 * i as f32;
                let tipo = if i % 2 == 0 { Tecla::Gris } else { Tecla::Crema };
                let ayuda = if partido {
                    trf!("{nombre} (LOWER): clic para que suene en la mano izquierda; otro clic la saca.", "{nombre} (LOWER): click to play it on the left hand; click again to remove it.")
                } else {
                    trf!("{nombre}: clic para cargarla en las barras. Con KBD SPLIT, esta tira elige la mano izquierda.", "{nombre}: click to load it on the drawbars. With KBD SPLIT, this strip chooses the left hand.")
                };
                if boton_entero(ui, &format!("lower{i}"), x, 345.0, 88.0, tipo, &ayuda).clicked() {
                    if partido {
                        set_int(setter, &p.organ_lower, if abajo == i as i32 + 1 { 0 } else { i as i32 + 1 });
                    } else {
                        for (param, v) in bars.iter().zip(*val) {
                            set_f(setter, param, v);
                        }
                        elegir(&ctx, 109 + i as i32);
                    }
                }
                letra(ui, x + 44.0, 401.0, nombre, 14.0);
                led_foto(ui, x + 44.0, 419.0, if partido { abajo == i as i32 + 1 } else { puesto == Some(109 + i as i32) }, 0);
            }
            // USER 1–9: tres columnas de tres (bancos 1, 2 y 3), con la serigrafía al costado
            for (i, val) in usuario.iter().enumerate() {
                let x = 316.0 + 216.0 * (i / 3) as f32;
                let y = 437.0 + 39.0 * (i % 3) as f32;
                let codigo = i as i32;
                let r = Rect::from_min_size(pos2(x + 85.0, y), vec2(72.0, 72.0 * ALTO_BOTON));
                let cargar = boton_user(ui, codigo, r, x + 18.0, tr!("Clic: carga tu registración. Mantené apretado y después STORE para pisarla.", "Click: loads your registration. Hold it down and then STORE to overwrite it."));
                if grabando == codigo {
                    led_foto(ui, x + 6.0, r.center().y, titila, 0);
                } else {
                    led_foto(ui, x + 6.0, r.center().y, puesto == Some(codigo), 3);
                }
                if cargar {
                    elegir(&ctx, codigo);
                    for (param, v) in bars.iter().zip(*val) {
                        set_f(setter, param, v);
                    }
                }
            }
            letra(ui, 954.0, 462.0, "RACK FX", 14.0);
            if boton_entero(ui, "rackfx", 918.0, 476.0, 72.0, Tecla::Negra, tr!("Rack de efectos del órgano para bibliotecas (LIBRARY)", "Organ effects rack for libraries (LIBRARY)")).clicked() {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 6_i32));
            }
        }
        2 => capa_sample(ui, setter, p, hub, cx),
        1 => capa_piano(ui, setter, p, hub, cx),
        _ => mixer_foto(ui, setter, p, hub),
    }
}

/// Nuestro mixer: capas A/B/C de Piano y Sample, niveles generales y ajustes finos de efectos.
fn mixer_foto(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
    use engine::MotorSel::{Piano, Sample};
    let ctx = ui.ctx().clone();
    let arrastre = egui::DragAndDrop::payload::<SonidoArrastrado>(&ctx);
    for (fila, m) in [(0, Piano), (1, Sample)] {
        let y = 190.0 + 148.0 * fila as f32;
        letra(ui, 1838.0, y - 48.0, if fila == 0 { tr!("PIANO · CAPAS", "PIANO · LAYERS") } else { tr!("SAMPLE · CAPAS", "SAMPLE · LAYERS") }, 17.0);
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
                tr!("VACÍA", "EMPTY").to_string()
            };
            perilla(ui, setter, nivel_de_capa(p, m, capa), x, y, 27.0, ["A", "B", "C"][capa]);
            led_foto(ui, x - 38.0, y - 36.0, sel == capa, 0);
            let zona = Rect::from_center_size(fp(x, y + 71.0), vec2(104.0, 20.0) * foto_k());
            ui.painter().rect_filled(zona, 3.0, Color32::from_rgb(10, 12, 20));
            ui.painter().with_clip_rect(zona).text(zona.center(), Align2::CENTER_CENTER, nombre, skin::f_px(8.0), DISPLAY_INK);
            let r = ui.interact(zona, egui::Id::new(("capa-nombre", fila, capa)), Sense::click()).ayuda(tr!("Clic: elige esta capa y muestra su lista en la pantalla chica. Clic derecho en B o C: la vacía. También podés arrastrar un sonido de la lista hasta la perilla.", "Click: selects this layer and shows its list on the small screen. Right click on B or C: empties it. You can also drag a sound from the list onto the knob."));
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
    letra(ui, 2150.0, 142.0, tr!("NIVELES", "LEVELS"), 17.0);
    for (param, x, y, n) in [(&p.organ_level, 2095.0, 200.0, "ORGAN"), (&p.gain, 2205.0, 200.0, "MASTER"), (&p.auto_gain, 2150.0, 338.0, "AUTO GAIN")] {
        perilla(ui, setter, param, x, y, 27.0, n);
    }
    letra(ui, 1978.0, 447.0, tr!("AJUSTE FINO DE EFECTOS", "EFFECTS FINE TUNING"), 17.0);
    for (i, (param, n)) in [(&p.delay_time, "DLY TIME"), (&p.delay_feedback, "FEEDBACK"), (&p.rev_size, "REV SIZE"), (&p.drv_tone, "AMP TONE"), (&p.drv_level, "AMP LEVEL")].into_iter().enumerate() {
        perilla(ui, setter, param, 1730.0 + 124.0 * i as f32, 510.0, 27.0, n);
    }
}

// ───────────────────────── GUÍA (pantalla grande) ─────────────────────────

/// (nombre, x, y, ancho, alto en el render, explicación)
type Ficha = (&'static str, f32, f32, f32, f32, &'static str);

fn guia() -> [(&'static str, Rect, Vec<Ficha>); 5] {
    [
    ("ORGAN", Rect { min: pos2(190.0, 99.0), max: pos2(1028.0, 613.0) }, vec![
        ("DRAWBARS", 660.0, 420.0, 730.0, 330.0, tr!("Arrastrá cada tirador hacia abajo para sumar ese armónico (0 a 8). Se ven los números hasta donde está abierto.", "Drag each drawbar down to add that harmonic (0 to 8). Numbers show how far it is pulled.")),
        ("LEVEL · ON", 297.0, 180.0, 210.0, 120.0, tr!("LEVEL es el volumen del órgano. ON/OFF lo enciende y los LED LO / UP eligen la zona del teclado.", "LEVEL is the organ volume. ON/OFF turns it on and the LO / UP LEDs choose the keyboard zone.")),
        ("OCTAVE", 238.0, 350.0, 80.0, 160.0, tr!("OCTAVE UP / DOWN corre el órgano de a una octava. SUSTPED hace que el pedal sostenga.", "OCTAVE UP / DOWN moves the organ one octave. SUSTPED makes the pedal sustain.")),
        ("PRESET", 238.0, 565.0, 100.0, 95.0, tr!("Las flechas recorren las registraciones. DRAWBARS PRESET elige USER 1–9 y STORE lo guarda.", "The arrows go through the registrations. DRAWBARS PRESET chooses USER 1–9 and STORE saves it.")),
        ("VIBRATO", 620.0, 195.0, 220.0, 100.0, tr!("La palanca recorre V1 a C3, o tocá cada flecha. El botón crema enciende.", "The lever goes from V1 to C3, or click each arrow. The cream button turns it on.")),
        ("PERCUSSION", 890.0, 190.0, 250.0, 100.0, tr!("SOFT, FAST y THIRD dan el carácter del golpe. El botón crema enciende.", "SOFT, FAST and THIRD set the character of the attack. The cream button turns it on.")),
        (tr!("SEGUNDA CAPA", "SECOND LAYER"), 640.0, 111.0, 200.0, 26.0, tr!("Clic en el título ORGAN: DRIVE, TONE, CLICK, LEAK, ajustes del Leslie, dos tiras de registraciones (con split: UPPER y LOWER) y USER 1–9.", "Click the ORGAN title: DRIVE, TONE, CLICK, LEAK, Leslie settings, two strips of registrations (with split: UPPER and LOWER) and USER 1–9.")),
    ]),
    ("PIANO", Rect { min: pos2(2305.0, 99.0), max: pos2(2518.0, 613.0) }, vec![
        ("LEVEL · ON", 2410.0, 180.0, 200.0, 110.0, tr!("LEVEL es el volumen. ZONE SELECT recorre LO, UP y apagado.", "LEVEL is the volume. ZONE SELECT goes through LO, UP and off.")),
        ("OCTAVE", 2358.0, 350.0, 80.0, 160.0, tr!("Octava y pedal de sustain. El rótulo PIANO INFO abre el editor del sonido.", "Octave and sustain pedal. The PIANO INFO label opens the sound editor.")),
        (tr!("BRILLO", "BRIGHTNESS"), 2462.0, 322.0, 90.0, 70.0, tr!("BRT, MID y SOFT cambian el brillo.", "BRT, MID and SOFT change the brightness.")),
        (tr!("TIPO", "TYPE"), 2466.0, 380.0, 80.0, 40.0, tr!("Recorre E. Piano, Clav, Vertical y Grand. Clic derecho: Rhodes / Wurlitzer.", "Goes through E. Piano, Clav, Upright and Grand. Right click: Rhodes / Wurlitzer.")),
        ("SOFT REL · RES", 2470.0, 428.0, 90.0, 45.0, tr!("Release largo y resonancia de cuerdas.", "Long release and string resonance.")),
        ("KBD TOUCH", 2358.0, 515.0, 90.0, 90.0, tr!("Tres niveles de respuesta a la fuerza.", "Three levels of touch response.")),
        ("PIANO SELECT", 2466.0, 550.0, 90.0, 110.0, tr!("Girar la perilla pasa de sonido y el clic pasa de banco. LIST abre la lista; clic derecho en LIST vuelve al piano propio.", "Turning the knob changes sound and clicking changes bank. LIST opens the list; right click on LIST returns to the built-in piano.")),
        (tr!("SEGUNDA CAPA", "SECOND LAYER"), 2410.0, 111.0, 130.0, 26.0, tr!("Clic en el título PIANO: DECAY, STR RES, TREM, RATE y USER 1–9 (mantener y STORE guarda).", "Click the PIANO title: DECAY, STR RES, TREM, RATE and USER 1–9 (hold and STORE saves).")),
    ]),
    ("SAMPLE", Rect { min: pos2(1436.0, 99.0), max: pos2(1651.0, 613.0) }, vec![
        ("LEVEL · ON", 1543.0, 180.0, 200.0, 110.0, tr!("Volumen, encendido y zona LO / UP del sample / synth.", "Volume, on/off and LO / UP zone of the sample / synth.")),
        ("OCTAVE", 1488.0, 350.0, 80.0, 160.0, tr!("Octava y pedal de sustain. SAMP INFO abre el editor.", "Octave and sustain pedal. SAMP INFO opens the editor.")),
        ("ATTACK", 1596.0, 300.0, 100.0, 100.0, tr!("Cuánto tarda en aparecer el sonido.", "How long the sound takes to appear.")),
        ("RELEASE", 1596.0, 422.0, 100.0, 100.0, tr!("Cuánto queda sonando al soltar.", "How long it keeps sounding after release.")),
        ("SAMPLE SELECT", 1595.0, 550.0, 90.0, 110.0, tr!("Girar la perilla pasa de sonido y el clic pasa de banco. LIST abre la lista; clic derecho en LIST vuelve al sonido propio.", "Turning the knob changes sound and clicking changes bank. LIST opens the list; right click on LIST returns to the built-in sound.")),
        ("FILTER", 1488.0, 560.0, 90.0, 70.0, tr!("Abre el editor de sonido.", "Opens the sound editor.")),
        (tr!("SEGUNDA CAPA", "SECOND LAYER"), 1543.0, 111.0, 200.0, 26.0, tr!("Clic en el título: ENSEMBLE, BRIGHT, RESO, CUTOFF, DYN y USER 1–9 (mantener y STORE guarda).", "Click the title: ENSEMBLE, BRIGHT, RESO, CUTOFF, DYN and USER 1–9 (hold and STORE saves).")),
    ]),
    ("EFFECTS", Rect { min: pos2(1661.0, 99.0), max: pos2(2295.0, 613.0) }, vec![
        ("EQUALIZER", 1915.0, 185.0, 500.0, 110.0, tr!("BASS y TREBLE ecualizan. FREQ es el tono del ampli y GAIN el auto gain.", "BASS and TREBLE equalize. FREQ is the amp tone and GAIN the auto gain.")),
        ("EFFECT 1", 1722.0, 430.0, 120.0, 350.0, tr!("Autopan, trémolo, wah o ring. O / P / S eligen sobre qué suena.", "Autopan, tremolo, wah or ring. O / P / S choose what it acts on.")),
        ("EFFECT 2", 1850.0, 430.0, 120.0, 350.0, tr!("Flanger, faser, coro o vibe. DEEP lo hace más profundo.", "Flanger, phaser, chorus or vibe. DEEP makes it deeper.")),
        ("SPKR / COMP", 1978.0, 430.0, 120.0, 350.0, tr!("Ampli TWIN, JC o SMALL, Leslie (ROTARY) y compresor (COMP).", "TWIN, JC or SMALL amp, Leslie (ROTARY) and compressor (COMP).")),
        ("DELAY", 2107.0, 430.0, 122.0, 350.0, tr!("Eco: mezcla, FEEDBACK de 3 niveles, TAP para el tempo y PING PONG.", "Echo: mix, 3-level FEEDBACK, TAP for the tempo and PING PONG.")),
        ("REVERB", 2236.0, 430.0, 120.0, 350.0, tr!("HALL, STAGE o ROOM, BRIGHT y PANIC.", "HALL, STAGE or ROOM, BRIGHT and PANIC.")),
        ("MIXER", 1978.0, 111.0, 220.0, 26.0, tr!("Clic en el título EFFECTS: nuestro mixer con capas A/B/C de piano y sample.", "Click the EFFECTS title: our mixer with A/B/C layers for piano and sample.")),
    ]),
    ("PROGRAM", Rect { min: pos2(1095.0, 99.0), max: pos2(1431.0, 613.0) }, vec![
        ("STORE", 1146.0, 170.0, 90.0, 90.0, tr!("Guarda lo que suena como preset. Otra vez STORE para confirmar.", "Saves what is playing as a preset. STORE again to confirm.")),
        ("KBD SPLIT", 1252.0, 170.0, 90.0, 90.0, tr!("Parte el teclado en LO y UP.", "Splits the keyboard into LO and UP.")),
        ("LIST/VALUE", 1356.0, 165.0, 90.0, 90.0, tr!("Recorre la lista del módulo encendido (el último que tocaste): girar pasa de sonido, clic salta de banco. Clic derecho: VELOCITY, la sensibilidad a la fuerza de las teclas.", "Goes through the list of the module that is on (the last one you touched): turning changes sound, click jumps bank. Right click: VELOCITY, how sensitive the keys are to strength.")),
        (tr!("PANTALLA", "SCREEN"), 1253.0, 310.0, 290.0, 150.0, tr!("Muestra el programa y los sonidos. Doble clic abre las librerías y bancos; AJUSTES y GUÍA están al costado.", "Shows the program and the sounds. Double click opens libraries and banks; SETTINGS and GUIDE are on the side.")),
        (tr!("PROGRAMAS", "PROGRAMS"), 1253.0, 455.0, 320.0, 70.0, tr!("Programas de fábrica de a cuatro; PAGE cambia de grupo. Clic derecho: ajustes, editor, INIT, presets.", "Factory programs four at a time; PAGE changes group. Right click: settings, editor, INIT, presets.")),
        ("LOAD", 1135.0, 564.0, 80.0, 45.0, tr!("LIVE MODE abre tus presets.", "LIVE MODE opens your presets.")),
        ("PAGE · SHIFT", 1320.0, 566.0, 200.0, 80.0, tr!("Clic derecho en PAGE cambia la página de USER. SHIFT abre los ajustes.", "Right click on PAGE changes the USER page. SHIFT opens the settings.")),
    ]),
    ]
}

/// La guía: dibujo del panel, lista de controles y la caja de texto que explica el señalado.
fn guia_foto(ui: &mut egui::Ui, ctx: &egui::Context, p: &NordicoeParams, pag: usize, area: Rect) {
    let (_, origen, fichas) = guia().into_iter().nth(pag.min(4)).unwrap();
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
