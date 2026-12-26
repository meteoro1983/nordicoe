// Vistas adaptables: COMPLETO (con teclado), RACK (solo el panel) y MINI (panel al 50 % + pestaña lateral al 100 %),
// con tamaño libre. Los controles de vista van en la esquina de la ventana. Se incluye dentro de `mod ui`.

const ESC_MIN: f32 = 0.35;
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
        Rect::from_min_size(pos2(x0 + (corrido(a) - 60.0) * foto_k(), y0), vec2((b - a) * foto_k(), (613.0 - 99.0) * foto_k()))
    } else {
        Rect::from_min_size(pos2(x0 + MODULOS[i].1, y0), vec2(MODULOS[i].2, ALTO_PANEL))
    }
}

/// MINI abre reducido: fracción del ancho del monitor que ocupa (se achica y agranda aparte de COMPLETO).
const ESC_MINI: f32 = 0.75;
static ESCALA_MINI: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

fn escala_mini() -> f32 {
    let v = ESCALA_MINI.load(Ordering::Relaxed);
    if v != u32::MAX {
        return f32::from_bits(v);
    }
    let e = texto_vista().lines().find_map(|l| l.strip_prefix("mini_escala=")).and_then(|x| x.trim().parse::<f32>().ok()).unwrap_or(ESC_MINI).clamp(ESC_MIN, 1.0);
    ESCALA_MINI.store(e.to_bits(), Ordering::Relaxed);
    e
}

/// COMPLETO: cada tornillo de la chapa es de un módulo. Clic en el tornillo lo marca; clic en el módulo marcado lo agranda.
static MARCADO: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
static LUPA: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
/// Dónde está en el render el tornillo de cada módulo (mismo orden que `MODULOS`).
const TORNILLOS: [f32; 6] = [63.5, 1016.0, 1263.0, 2512.0, 1978.0, 1481.0];

/// Lupa con un «+» sobre el módulo resaltado: avisa que un clic lo agranda.
fn lupita(p: &egui::Painter, c: egui::Pos2, r: f32) {
    let amarillo = Color32::from_rgb(255, 214, 90);
    p.circle_filled(c, r, Color32::from_black_alpha(200));
    p.circle_stroke(c, r, Stroke::new(r * 0.07, amarillo));
    let lente = c - vec2(r, r) * 0.12;
    let trazo = Stroke::new(r * 0.13, amarillo);
    p.circle_stroke(lente, r * 0.38, trazo);
    p.line_segment([lente + vec2(r, r) * 0.28, c + vec2(r, r) * 0.48], Stroke::new(r * 0.2, amarillo));
    p.line_segment([lente - vec2(r * 0.2, 0.0), lente + vec2(r * 0.2, 0.0)], trazo);
    p.line_segment([lente - vec2(0.0, r * 0.2), lente + vec2(0.0, r * 0.2)], trazo);
}

fn lupa_abierta() -> Option<usize> {
    let v = LUPA.load(Ordering::Relaxed);
    (0..6).contains(&v).then_some(v as usize)
}

#[allow(clippy::too_many_arguments)]
fn tornillos_y_lupa(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>, ventana: Rect, desp: egui::Vec2, esc: f32, x0: f32, y0: f32) {
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if let Some(m) = lupa_abierta() {
        let frente = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("lupa-capa"));
        ctx.set_transform_layer(frente, egui::emath::TSTransform::new(desp, esc));
        let mut cerrar = escape && modo_grande(ctx).is_none();
        ui.scope_builder(egui::UiBuilder::new().layer_id(frente).max_rect(ventana), |ui| {
            ui.set_clip_rect(ventana);
            ui.painter().rect_filled(ventana, 0.0, Color32::from_black_alpha(185));
            let fuera = ui.interact(ventana, egui::Id::new("lupa-fuera"), Sense::click_and_drag());
            // El módulo se dibuja entero a su tamaño grande (no se estira una imagen): la letra queda nítida.
            FOTO_AUMENTO.with(|a| a.set(PANEL_K));
            let chico = lugar_modulo(m, 0.0, 0.0);
            let factor = ((ventana.height() - 36.0) / chico.height()).min((ventana.width() - 120.0) / chico.width());
            FOTO_AUMENTO.with(|a| a.set(PANEL_K * factor));
            let lugar = lugar_modulo(m, 0.0, 0.0);
            let r = Rect::from_center_size(ventana.center(), lugar.size());
            let fondo = r.expand(10.0);
            sombra_suave(ui.painter(), fondo, 6.0, 18.0, 160);
            rect_chapa(ui.painter(), fondo, 6.0);
            ui.interact(fondo, egui::Id::new("lupa-fondo"), Sense::click_and_drag());
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                ui.set_clip_rect(r);
                vista_foto(ui, ctx, setter, p, keys, hub, r.left() - lugar.left(), r.top());
                capas_foto(ui, setter, p, keys, hub);
            });
            FOTO_AUMENTO.with(|a| a.set(1.0));
            let x = Rect::from_min_size(pos2(fondo.right() + 6.0, fondo.top()), vec2(30.0, 28.0) / esc.max(0.1));
            cerrar |= boton_vista(ui, x, "X", false, tr!("Volver al teclado (Esc o clic afuera)", "Back to the keyboard (Esc or click outside)"));
            cerrar |= fuera.clicked() && modo_grande(ctx).is_none();
            // Las listas de biblioteca van a la pantalla grande, igual que desde la pestaña de MINI.
            let id = egui::Id::new("lupa-foco-antes");
            let foco = foco_crudo(ctx);
            let antes = ctx.data(|d| d.get_temp::<i32>(id)).unwrap_or(foco);
            if foco != antes && (0..=3).contains(&foco) {
                fijar_expandido(ctx, true);
            }
            ctx.data_mut(|d| d.insert_temp(id, foco));
            pantalla_grande(ui, ctx, setter, p, hub, ventana);
        });
        if cerrar {
            LUPA.store(-1, Ordering::Relaxed);
        }
        return;
    }
    ctx.data_mut(|d| d.remove_temp::<i32>(egui::Id::new("lupa-foco-antes")));
    if !es_foto() || modo_grande(ctx).is_some() {
        MARCADO.store(-1, Ordering::Relaxed);
        return;
    }
    FOTO_AUMENTO.with(|a| a.set(PANEL_K));
    FOTO_ORIGEN.with(|o| o.set((x0 - 60.0 * foto_k(), y0 - 99.0 * foto_k())));
    let mut marcado = MARCADO.load(Ordering::Relaxed);
    let mut usado = false;
    for (i, x) in TORNILLOS.into_iter().enumerate() {
        let r = Rect::from_center_size(fp(x, 80.0), vec2(52.0, 40.0) * foto_k());
        let resp = ui.interact(r, egui::Id::new(("tornillo", i)), Sense::click());
        if resp.hovered() || marcado == i as i32 {
            ui.painter().circle_stroke(fp(x, 80.0), 17.0 * foto_k(), Stroke::new(3.0_f32, Color32::from_rgb(255, 214, 90)));
        }
        if resp.ayuda(trf!("{}: clic para marcar el módulo", "{}: click to mark the module", MODULOS[i].0)).clicked() {
            marcado = if marcado == i as i32 { -1 } else { i as i32 };
            usado = true;
        }
    }
    if let Ok(i) = usize::try_from(marcado) {
        let r = lugar_modulo(i, x0, y0);
        ui.painter().rect_stroke(r.shrink(2.0), 8.0, Stroke::new(5.0_f32, Color32::from_rgb(255, 214, 90)), egui::StrokeKind::Inside);
        lupita(ui.painter(), r.center(), 70.0 * foto_k());
        let resp = ui.interact(r, egui::Id::new(("lupa-zona", i)), Sense::click_and_drag());
        if resp.ayuda(trf!("{}: clic para agrandarlo", "{}: click to enlarge it", MODULOS[i].0)).clicked() {
            LUPA.store(i as i32, Ordering::Relaxed);
            marcado = -1;
            usado = true;
        }
    }
    // Un clic en cualquier otro lado, o Esc, saca la marca.
    if !usado && (escape || ui.input(|i| i.pointer.primary_clicked())) {
        marcado = -1;
    }
    MARCADO.store(marcado, Ordering::Relaxed);
    FOTO_AUMENTO.with(|a| a.set(1.0));
}

/// Módulo abierto en la pestaña de MINI (-1 = ninguno) y si la pantalla ampliada está abierta.
static MINI_ABIERTO: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
static PANTALLA_ABIERTA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn mini_abierto() -> Option<usize> {
    let v = MINI_ABIERTO.load(Ordering::Relaxed);
    (0..6).contains(&v).then_some(v as usize)
}

/// Ancho (ya corrido) y alto del mueble en el render, sin los conectores que asoman arriba.
const RENDER_ANCHO: f32 = 2576.0 - CORRIDO;
const RENDER_ALTO: f32 = 608.0;
const RENDER_ARRIBA: f32 = 31.0;
const RENDER_TAPA: f32 = 37.5;
/// En RACK, lugar para los conectores que asoman sobre el borde de atrás.
const RACK_AIRE: f32 = 22.0;
/// Y abajo, para que se vea entero el canto redondeado y su sombra.
const RACK_PIE: f32 = 12.0;

fn diseno_compacto() -> (f32, f32) {
    let (mut w, mut h) = if es_mini() {
        // Todo el instrumento, teclado incluido, al 50 %; la pestaña se suma a la derecha.
        let c = diseno_completo();
        // El tamaño no cambia al abrir un módulo: la pestaña se despliega dentro de la ventana.
        (c.0 * 0.5, FRANJA + c.1 * 0.5)
    } else {
        // El ancho y el alto del mueble del render «panel real», de costado a costado.
        (RENDER_ANCHO * FOTO_K_BASE, FRANJA + RACK_AIRE + RENDER_ALTO * FOTO_K_BASE + RACK_PIE)
    };
    // La pantalla ampliada (bancos, editores, listas) necesita lugar: la ventana crece mientras está abierta.
    if PANTALLA_ABIERTA.load(Ordering::Relaxed) {
        w = w.max(1320.0);
        h = h.max(if es_mini() { 640.0 } else { 580.0 });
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
        let k = foto_k();
        ui.painter().rect_filled(ventana, 0.0, FONDO);
        let cuerpo = Rect::from_min_size(pos2(0.0, FRANJA + RACK_AIRE), vec2(RENDER_ANCHO, RENDER_ALTO) * k);
        // La chapa queda un poco metida entre los costados (arriba y abajo asoma la madera), con sombra propia.
        let chapa = Rect::from_min_max(cuerpo.min + vec2(6.0, 5.0 * k), cuerpo.max - vec2(6.0, 9.0 * k));
        for (i, a) in [(9.0_f32, 30u8), (5.0, 45), (2.0, 70)] {
            ui.painter().rect_filled(chapa.expand(i * 0.6).translate(vec2(0.0, i * 0.7)), 9.0 + i, Color32::from_black_alpha(a));
        }
        rect_chapa(ui.painter(), chapa, 9.0);
        // Canto doblado: filo de luz arriba y curva en sombra abajo.
        let dentro = |y0: f32, y1: f32| Rect::from_min_max(pos2(chapa.left() + 4.0, y0), pos2(chapa.right() - 4.0, y1));
        grad_v(ui.painter(), dentro(chapa.top() + 1.0, chapa.top() + 8.0), Color32::from_white_alpha(60), Color32::TRANSPARENT);
        grad_v(ui.painter(), dentro(chapa.bottom() - 14.0, chapa.bottom() - 4.0), Color32::TRANSPARENT, Color32::from_black_alpha(110));
        grad_v(ui.painter(), dentro(chapa.bottom() - 4.0, chapa.bottom() - 2.5), Color32::from_white_alpha(26), Color32::from_white_alpha(10));
        grad_v(ui.painter(), dentro(chapa.bottom() - 2.5, chapa.bottom()), Color32::from_black_alpha(120), Color32::from_black_alpha(180));
        vista_foto(ui, ctx, setter, p, keys, hub, 60.0 * k, cuerpo.top() + (99.0 - RENDER_ARRIBA) * k);
        capas_foto(ui, setter, p, keys, hub);
        // Los costados de madera del render, en las dos puntas.
        let sk = skin::obtener(ctx);
        let tapa = vec2(RENDER_TAPA * k, cuerpo.height());
        // La sombra que cada costado deja sobre la chapa.
        let (s0, s1) = (chapa.top() + 2.0, chapa.bottom() - 2.0);
        let oscuro = Color32::from_black_alpha(130);
        grad_h(ui.painter(), Rect::from_min_max(pos2(cuerpo.left() + tapa.x - 2.0, s0), pos2(cuerpo.left() + tapa.x + 7.0, s1)), oscuro, Color32::TRANSPARENT);
        grad_h(ui.painter(), Rect::from_min_max(pos2(cuerpo.right() - tapa.x - 7.0, s0), pos2(cuerpo.right() - tapa.x + 2.0, s1)), Color32::TRANSPARENT, oscuro);
        skin::imagen(ui.painter(), &sk.rack_izq, Rect::from_min_size(cuerpo.min, tapa), Color32::WHITE);
        skin::imagen(ui.painter(), &sk.rack_der, Rect::from_min_size(pos2(cuerpo.right() - tapa.x, cuerpo.top()), tapa), Color32::WHITE);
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
            if resp.hovered() && !sel {
                lupita(ui.painter(), r.center(), 52.0);
            }
            if resp.ayuda(trf!("{nombre}: clic para manejarlo al 100 % en la pestaña (otro clic la cierra)", "{nombre}: click to play it at 100 % in the tab (another click closes it)")).clicked() {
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
        ui.painter().text(pos2(320.0 / esc.max(0.1), 12.0 / esc.max(0.1)), Align2::LEFT_CENTER, tr!("clic en un módulo para manejarlo", "click a module to use it"), skin::f_cond(13.0 / esc.max(0.1)), SERIGRAFIA);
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
    ui.painter().text(r.center(), Align2::CENTER_CENTER, texto, skin::f_cond(r.height() * 0.66), if activo { TINTA_OSCURA } else { Color32::from_gray(220) });
    resp.ayuda(ayuda).clicked()
}

/// La escala que de verdad tiene la ventana: la elegida, recortada a lo que entra en el monitor.
fn ventana_real() -> f32 {
    match pantalla::tamano() {
        Some((pw, _)) if es_mini() => ventana().0 as f32 / pw,
        _ => ventana().0 as f32 / diseno().0,
    }
}

/// Controles de vista en las esquinas de la ventana: modo y tamaño arriba a la derecha; agarre de tamaño abajo a la derecha.
fn controles_vista(ui: &mut egui::Ui, ventana: Rect, esc: f32) {
    let (rack, mini) = (es_rack(), es_mini());
    // Medidas en píxeles de pantalla: los botones no se achican junto con la ventana.
    let px = 1.0 / esc.max(0.1);
    let y = ventana.top() + 2.0 * px;
    let mut x = ventana.right() - 6.0 * px;
    let mut caja = |w: f32| {
        x -= w * px;
        let r = Rect::from_min_size(pos2(x, y), vec2(w, 17.0) * px);
        x -= 4.0 * px;
        r
    };
    let mas = caja(22.0);
    let pct = caja(40.0);
    let menos = caja(22.0);
    let rm = caja(42.0);
    let rr = caja(42.0);
    let rc = caja(70.0);
    let escala = if mini { escala_mini() } else { escala_elegida() };
    if boton_vista(ui, mas, "+", false, tr!("Agrandar un 10 %", "Enlarge 10 %")) {
        fijar_escala(escala + 0.1);
    }
    if boton_vista(ui, menos, "−", false, tr!("Achicar un 10 %", "Shrink 10 %")) {
        fijar_escala(escala.min(ventana_real()) - 0.1);
    }
    if boton_vista(ui, pct, &format!("{:.0}%", ventana_real() * 100.0), false, tr!("Tamaño real en pantalla (nunca pasa el de tu monitor). Clic: volver al tamaño de fábrica. También podés arrastrar la esquina de abajo a la derecha.", "Actual size on screen (never more than your monitor). Click: back to factory size. You can also drag the bottom right corner.")) {
        fijar_escala(if mini { ESC_MINI } else { 1.0 });
    }
    if boton_vista(ui, rc, tr!("COMPLETO", "FULL"), !rack && !mini, tr!("Panel y teclado de 73 teclas", "Panel and 73-key keyboard")) {
        fijar_modo(false, false);
    }
    if boton_vista(ui, rr, "RACK", rack && !mini, tr!("Solo el panel, para tenerlo abierto en el DAW", "Just the panel, to keep it open in the DAW")) {
        fijar_modo(true, false);
    }
    if boton_vista(ui, rm, "MINI", mini, tr!("El instrumento entero reducido: clic en un módulo y se maneja en una pestaña lateral", "The whole instrument reduced: click a module to use it in a side tab")) {
        MINI_ABIERTO.store(-1, Ordering::Relaxed);
        fijar_modo(false, true);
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
        ui.painter().text(g.left_top() - vec2(4.0, 0.0), Align2::RIGHT_BOTTOM, trf!("soltar: {:.0} %", "release: {:.0} %", nueva * 100.0), skin::f_cond(16.0), Color32::from_rgb(255, 214, 90));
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
