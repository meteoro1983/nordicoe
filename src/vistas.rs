// Vistas adaptables: COMPLETO (con teclado), RACK (solo el panel) y MINI (panel al 50 % + pestaña lateral al 100 %),
// con tamaño libre. Los controles de vista van en la esquina de la ventana. Se incluye dentro de `mod ui`.

const ESC_MIN: f32 = 0.6;
const ESC_MAX: f32 = 1.5;
/// Ancho de los seis módulos en fila.
const ANCHO_MODULOS: f32 = 1531.0 + FX_EXTRA;
/// Franja de arriba de la ventana para los controles de vista.
const FRANJA: f32 = 24.0;

/// (nombre, x dentro de la fila, ancho)
const MODULOS: [(&str, f32, f32); 6] = [
    ("MASTER", 0.0, 108.0),
    ("ORGAN", 112.0, 530.0),
    ("PROGRAM", 648.0, 235.0),
    ("PIANO", 889.0, 150.0),
    ("EFFECTS", 1045.0, 330.0 + FX_EXTRA),
    ("SAMPLE", 1381.0 + FX_EXTRA, 150.0),
];
const MOD_PROGRAM: usize = 2;

/// Los mismos módulos en el panel FOTO (desde, hasta), en coordenadas del render (que tiene otro orden).
const MODULOS_FOTO: [(f32, f32); 6] = [(60.0, 186.0), (190.0, 1028.0), (1095.0, 1431.0), (2305.0, 2518.0), (1661.0, 2295.0), (1436.0, 1651.0)];

/// Dónde queda el módulo `i` cuando los paneles arrancan en (x0, y0), según el skin elegido.
fn lugar_modulo(i: usize, x0: f32, y0: f32) -> Rect {
    if es_foto() {
        let (a, b) = MODULOS_FOTO[i];
        Rect::from_min_size(pos2(x0 + (a - 60.0) * FOTO_K, y0), vec2((b - a) * FOTO_K, (613.0 - 99.0) * FOTO_K))
    } else {
        Rect::from_min_size(pos2(x0 + MODULOS[i].1, y0), vec2(MODULOS[i].2, ALTO_PANEL))
    }
}

/// Módulo abierto en la pestaña de MINI (-1 = ninguno) y si la pantalla ampliada está abierta.
static MINI_ABIERTO: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
static PANTALLA_ABIERTA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn mini_abierto() -> Option<usize> {
    let v = MINI_ABIERTO.load(Ordering::Relaxed);
    (0..6).contains(&v).then_some(v as usize)
}

fn diseno_compacto() -> (f32, f32) {
    let (mut w, mut h) = if es_mini() {
        // Todo el instrumento, teclado incluido, al 50 %; la pestaña se suma a la derecha.
        let c = diseno_completo();
        // El tamaño no cambia al abrir un módulo: la pestaña se despliega dentro de la ventana.
        (c.0 * 0.5, FRANJA + c.1 * 0.5)
    } else {
        (ANCHO_MODULOS + 24.0, FRANJA + ALTO_PANEL + 12.0)
    };
    // La pantalla ampliada (bancos, editores, listas) necesita lugar: la ventana crece mientras está abierta.
    if PANTALLA_ABIERTA.load(Ordering::Relaxed) {
        w = w.max(1320.0);
        h = h.max(580.0);
    }
    (w, h)
}

fn dibujar_modulo(ui: &mut egui::Ui, i: usize, r: Rect, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>) {
    let fast = keys.fast.load(Ordering::Relaxed);
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| match i {
        0 => columna_izq(ui, setter, p, hub, fast),
        1 => seccion_organ(ui, setter, p),
        2 => seccion_program(ui, setter, p, hub, ctx),
        3 => seccion_piano(ui, setter, p, hub),
        4 => seccion_effects(ui, setter, p, hub, keys),
        _ => seccion_strings(ui, setter, p, hub),
    });
}

/// RACK y MINI. `base` es la transformación de la ventana (desplazamiento y escala).
#[allow(clippy::too_many_arguments)]
fn vista_compacta(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>, ventana: Rect, desp: egui::Vec2, esc: f32) {
    if !es_mini() {
        rect_chapa(ui.painter(), ventana, 0.0);
        let (x0, y0) = (12.0, FRANJA);
        if es_foto() {
            vista_foto(ui, ctx, setter, p, keys, hub, x0, y0);
            capas_foto(ui, setter, p, keys, hub);
        } else {
            for (i, (_, x, w)) in MODULOS.into_iter().enumerate() {
                dibujar_modulo(ui, i, Rect::from_min_size(pos2(x0 + x, y0), vec2(w, ALTO_PANEL)), ctx, setter, p, keys, hub);
            }
        }
        pantalla_grande(ui, ctx, setter, p, hub, ventana);
        return;
    }

    // ── MINI: el instrumento entero al 50 %, en su propia capa ──
    let abierto = mini_abierto();
    let capa = egui::LayerId::new(egui::Order::Middle, egui::Id::new("mini-capa"));
    ctx.set_transform_layer(capa, egui::emath::TSTransform::new(desp + vec2(0.0, FRANJA) * esc, esc * 0.5));
    let mut elegido = None;
    let c = diseno_completo();
    let entero = Rect::from_min_size(pos2(0.0, 0.0), vec2(c.0, c.1));
    ui.scope_builder(egui::UiBuilder::new().layer_id(capa).max_rect(entero), |ui| {
        ui.set_clip_rect(entero);
        let (_, x0, y0) = instrumento(ui, ctx, setter, p, keys, hub, entero, Some(abierto));
        // Encima de los módulos, una zona de clic para cada uno: en chico no se toca nada, se elige.
        for (i, (nombre, _, _)) in MODULOS.into_iter().enumerate() {
            let r = lugar_modulo(i, x0, y0);
            let resp = ui.interact(r, egui::Id::new(("mini-zona", i)), Sense::click());
            let sel = abierto == Some(i);
            if sel || resp.hovered() {
                ui.painter().rect_stroke(r.shrink(2.0), 8.0, Stroke::new(5.0_f32, Color32::from_rgb(255, 214, 90)), egui::StrokeKind::Inside);
            }
            if resp.on_hover_text(format!("{nombre}: clic para manejarlo al 100 % en la pestaña (otro clic la cierra)")).clicked() {
                elegido = Some(if sel { -1 } else { i as i32 });
            }
        }
    });

    // Si desde la pestaña se pide una lista de biblioteca, va directo a la pantalla grande: la chica no se lee en MINI.
    let id_foco_antes = egui::Id::new("mini-foco-antes");
    let foco = foco_crudo(ctx);
    let antes = ctx.data(|d| d.get_temp::<i32>(id_foco_antes)).unwrap_or(foco);
    if abierto.is_some_and(|m| m != MOD_PROGRAM) && foco != antes && (0..=3).contains(&foco) {
        fijar_expandido(ctx, true);
    }
    ctx.data_mut(|d| d.insert_temp(id_foco_antes, foco));
    if abierto.is_none() {
        ui.painter().text(pos2(12.0, FRANJA / 2.0), Align2::LEFT_CENTER, "NORDICOe  ·  clic en un módulo para manejarlo", skin::f_cond(11.0), SERIGRAFIA);
    }

    // La pestaña y la pantalla ampliada van por delante de la capa chica, al 100 %.
    let frente = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("frente-capa"));
    ctx.set_transform_layer(frente, egui::emath::TSTransform::new(desp, esc));
    ui.scope_builder(egui::UiBuilder::new().layer_id(frente).max_rect(ventana), |ui| {
        ui.set_clip_rect(ventana);
        if let Some(m) = abierto {
            // Se despliega del lado contrario al módulo tocado, así este queda marcado a la vista.
            let nombre = MODULOS[m].0;
            let lugar = lugar_modulo(m, 0.0, 0.0);
            let ancho = lugar.width() + 20.0;
            let a_la_derecha = lugar.center().x < ANCHO_MODULOS / 2.0;
            let izq = if a_la_derecha { ventana.right() - ancho } else { ventana.left() };
            let fondo = Rect::from_min_max(pos2(izq, FRANJA), pos2(izq + ancho, ventana.bottom()));
            sombra_suave(ui.painter(), fondo, 4.0, 14.0, 150);
            rect_chapa(ui.painter(), fondo, 4.0);
            ui.interact(fondo, egui::Id::new("mini-pestana"), Sense::click_and_drag());
            let arriba = FRANJA + (fondo.height() - lugar.height()) / 2.0;
            let r = Rect::from_min_size(pos2(izq + 10.0, arriba), lugar.size());
            if es_foto() {
                // La foto se dibuja entera, corrida para que el módulo caiga en la pestaña, y se recorta ahí.
                ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                    ui.set_clip_rect(r);
                    vista_foto(ui, ctx, setter, p, keys, hub, r.left() - lugar.left(), arriba);
                    capas_foto(ui, setter, p, keys, hub);
                });
            } else {
                dibujar_modulo(ui, m, r, ctx, setter, p, keys, hub);
            }
            let cerrar = Rect::from_min_size(pos2(if a_la_derecha { izq - 26.0 } else { fondo.right() + 2.0 }, FRANJA), vec2(24.0, 22.0));
            if boton_vista(ui, cerrar, "X", false, &format!("Cerrar {nombre}")) {
                elegido = Some(-1);
            }
        }
        pantalla_grande(ui, ctx, setter, p, hub, ventana);
    });
    if let Some(e) = elegido {
        MINI_ABIERTO.store(e, Ordering::Relaxed);
    }
}

fn boton_vista(ui: &mut egui::Ui, r: Rect, texto: &str, activo: bool, ayuda: &str) -> bool {
    let resp = ui.interact(r, egui::Id::new(("vista-boton", texto)), Sense::click());
    let fondo = if activo { Color32::from_rgb(232, 228, 220) } else if resp.hovered() { Color32::from_rgb(70, 70, 74) } else { Color32::from_rgb(28, 28, 30) };
    ui.painter().rect_filled(r, 3.0, fondo);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, texto, skin::f_cond(11.0), if activo { TINTA_OSCURA } else { Color32::from_gray(220) });
    resp.on_hover_text(ayuda).clicked()
}

/// La escala que de verdad tiene la ventana: la elegida, recortada a lo que entra en el monitor.
fn ventana_real() -> f32 {
    ventana().0 as f32 / diseno().0
}

/// Controles de vista en las esquinas de la ventana: modo y tamaño arriba a la derecha; agarre de tamaño abajo a la derecha.
fn controles_vista(ui: &mut egui::Ui, ventana: Rect, esc: f32) {
    let (rack, mini, foto) = (es_rack(), es_mini(), es_foto());
    let y = ventana.top() + 4.0;
    let mut x = ventana.right() - 6.0;
    let mut caja = |w: f32| {
        x -= w;
        let r = Rect::from_min_size(pos2(x, y), vec2(w, 16.0));
        x -= 3.0;
        r
    };
    let mas = caja(18.0);
    let pct = caja(40.0);
    let menos = caja(18.0);
    let rf = caja(40.0);
    let rm = caja(40.0);
    let rr = caja(40.0);
    let rc = caja(62.0);
    let escala = escala_elegida();
    if boton_vista(ui, mas, "+", false, "Agrandar un 10 %") {
        fijar_escala(escala + 0.1);
    }
    if boton_vista(ui, menos, "−", false, "Achicar un 10 %") {
        fijar_escala(escala - 0.1);
    }
    if boton_vista(ui, pct, &format!("{:.0}%", ventana_real() * 100.0), false, "Tamaño real en pantalla (nunca pasa el de tu monitor). Clic: volver al 100 %. También podés arrastrar la esquina de abajo a la derecha.") {
        fijar_escala(1.0);
    }
    if cfg!(feature = "vista_foto") && boton_vista(ui, rf, "FOTO", foto, "Panel fotorrealista (vistas completa y rack)") {
        fijar_modo(rack, mini, !foto);
    }
    if boton_vista(ui, rc, "COMPLETO", !rack && !mini, "Panel y teclado de 73 teclas") {
        fijar_modo(false, false, foto);
    }
    if boton_vista(ui, rr, "RACK", rack && !mini, "Solo el panel, para tenerlo abierto en el DAW") {
        fijar_modo(true, false, foto);
    }
    if boton_vista(ui, rm, "MINI", mini, "El instrumento entero al 50 %: clic en un módulo y se maneja al 100 % en una pestaña lateral") {
        MINI_ABIERTO.store(-1, Ordering::Relaxed);
        fijar_modo(false, true, foto);
    }

    // Agarre de la esquina: se arrastra y al soltar la ventana toma ese tamaño.
    let g = Rect::from_min_max(ventana.right_bottom() - vec2(18.0, 18.0), ventana.right_bottom());
    let r = ui.interact(g, egui::Id::new("vista-agarre"), Sense::drag());
    for k in 1..4 {
        let d = k as f32 * 4.5;
        ui.painter().line_segment([pos2(g.right() - d, g.bottom() - 2.0), pos2(g.right() - 2.0, g.bottom() - d)], Stroke::new(1.5_f32, Color32::from_white_alpha(150)));
    }
    let id = egui::Id::new("vista-arrastre");
    if r.hovered() || r.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
    }
    if r.dragged() {
        let d: egui::Vec2 = ui.ctx().data(|m| m.get_temp::<egui::Vec2>(id)).unwrap_or_default() + r.drag_delta() * esc;
        ui.ctx().data_mut(|m| m.insert_temp(id, d));
        let nueva = (escala + d.x / ventana.width()).clamp(ESC_MIN, ESC_MAX);
        ui.painter().text(g.left_top() - vec2(4.0, 0.0), Align2::RIGHT_BOTTOM, format!("soltar: {:.0} %", nueva * 100.0), skin::f_cond(16.0), Color32::from_rgb(255, 214, 90));
    }
    if r.drag_stopped() {
        let d: egui::Vec2 = ui.ctx().data(|m| m.get_temp(id)).unwrap_or_default();
        ui.ctx().data_mut(|m| m.remove::<egui::Vec2>(id));
        fijar_escala(escala + d.x / ventana.width());
    }
}

/// Si la vista pide otro tamaño de ventana que el último aplicado, se lo pide al host.
fn ajustar_ventana(ui: &egui::Ui, setter: &ParamSetter, p: &NordicoeParams) {
    let id = egui::Id::new("vista-aplicada");
    let actual = ui.ctx().data(|d| d.get_temp::<(u32, u32)>(id)).unwrap_or_else(|| p.editor_state.size());
    let nuevo = ventana();
    if nuevo != actual {
        aplicar_vista(ui, setter, p);
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, nuevo));
}
