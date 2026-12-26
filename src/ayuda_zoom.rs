// Ayudas propias (reemplazan a las de egui, que salían deformadas y grises con la ventana escalada), rack en zoom
// sobre la vista completa y los accesos de arriba a la izquierda. Se incluye dentro de `mod ui`.

const ID_AYUDA: &str = "ayuda-cuadro";

trait Ayuda {
    fn ayuda(self, texto: impl Into<String>) -> Self;
}

impl Ayuda for egui::Response {
    fn ayuda(self, texto: impl Into<String>) -> Self {
        if self.hovered() || self.dragged() {
            let texto = texto.into();
            self.ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_AYUDA), texto));
        }
        self
    }
}

/// El cartel va al final del cuadro, encima de todo, con letra de tamaño fijo en pantalla.
fn dibujar_ayuda(ctx: &egui::Context, desp: egui::Vec2, esc: f32, ventana: Rect) {
    let id = egui::Id::new(ID_AYUDA);
    let (id_desde, ahora) = (id.with("desde"), ctx.input(|i| i.time));
    let texto = ctx.data_mut(|d| {
        let t = d.get_temp::<String>(id);
        d.remove_temp::<String>(id);
        t
    });
    let Some(texto) = texto.filter(|t| !t.is_empty()) else {
        ctx.data_mut(|d| d.remove_temp::<(String, f64)>(id_desde));
        return;
    };
    let desde = match ctx.data(|d| d.get_temp::<(String, f64)>(id_desde)) {
        Some((t, desde)) if t == texto => desde,
        _ => {
            ctx.data_mut(|d| d.insert_temp(id_desde, (texto.clone(), ahora)));
            ahora
        }
    };
    let Some(mouse) = ctx.input(|i| i.pointer.latest_pos()) else { return };
    if ahora - desde < 0.35 {
        return;
    }
    let px = 1.0 / esc.max(0.1);
    let capa = egui::LayerId::new(egui::Order::Debug, id);
    ctx.set_transform_layer(capa, egui::emath::TSTransform::new(desp, esc));
    let mut p = ctx.layer_painter(capa);
    // El recorte por defecto es el de la ventana sin escalar: cortaba los carteles de la derecha y de abajo.
    p.set_clip_rect(ventana);
    let letras = p.layout(texto, skin::f_cond(15.0 * px), Color32::from_rgb(250, 248, 242), 340.0 * px);
    let tam = letras.size() + vec2(20.0, 14.0) * px;
    let m = pos2((mouse.x - desp.x) * px, (mouse.y - desp.y) * px);
    let mut q = m + vec2(14.0, 20.0) * px;
    q.x = q.x.min(ventana.right() - tam.x - 4.0 * px).max(ventana.left() + 4.0 * px);
    if q.y + tam.y > ventana.bottom() - 4.0 * px {
        q.y = m.y - tam.y - 10.0 * px;
    }
    let r = Rect::from_min_size(q, tam);
    p.rect_filled(r, 5.0 * px, Color32::from_rgb(18, 18, 21));
    p.rect_stroke(r, 5.0 * px, Stroke::new(1.5 * px, Color32::from_rgb(255, 214, 90)), egui::StrokeKind::Inside);
    p.galley(r.min + vec2(10.0, 7.0) * px, letras, Color32::WHITE);
}

// ── Rack en zoom sobre la vista completa ──

static ZOOM_RACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Franja que queda libre para los botones y borde alrededor del rack ampliado (unidades del diseño).
const ZOOM_FRANJA: f32 = 50.0;
const ZOOM_BORDE: f32 = 14.0;

fn zoom_rack() -> bool {
    ZOOM_RACK.load(Ordering::Relaxed) && !es_rack() && !es_mini()
}

/// Los seis módulos juntos al aumento `a`, con origen en (0, 0).
fn union_modulos(a: f32) -> Rect {
    let antes = FOTO_AUMENTO.with(|c| c.replace(a));
    let mut u = lugar_modulo(0, 0.0, 0.0);
    for i in 1..MODULOS.len() {
        u = u.union(lugar_modulo(i, 0.0, 0.0));
    }
    FOTO_AUMENTO.with(|c| c.set(antes));
    u
}

/// (aumento, tamaño del rack ampliado)
fn zoom_medidas() -> (f32, egui::Vec2) {
    let base = union_modulos(PANEL_K);
    let factor = ((CUERPO_ANCHO + 28.0 - 2.0 * ZOOM_BORDE - 40.0) / base.width()).min(2.0);
    (PANEL_K * factor, union_modulos(PANEL_K * factor).size())
}

/// Lo que se estira el espacio negro de arriba para que el rack no tape las teclas.
fn zoom_extra() -> f32 {
    if !zoom_rack() {
        return 0.0;
    }
    let teclas = 60.0 + CONTROLES_Y + ALTO_PANEL + BAJO_CONTROLES;
    (ZOOM_FRANJA + zoom_medidas().1.y + 2.0 * ZOOM_BORDE + 8.0 - teclas).max(0.0)
}

#[allow(clippy::too_many_arguments)]
fn rack_en_zoom(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>, ventana: Rect, desp: egui::Vec2, esc: f32) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && modo_grande(ctx).is_none() {
        ZOOM_RACK.store(false, Ordering::Relaxed);
    }
    let frente = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("zoom-capa"));
    ctx.set_transform_layer(frente, egui::emath::TSTransform::new(desp, esc));
    // La capa empieza debajo de la franja de arriba: si la cubriera, sus botones no recibirían el mouse.
    let abajo = Rect::from_min_max(pos2(ventana.left(), ZOOM_FRANJA - 4.0), ventana.max);
    ui.scope_builder(egui::UiBuilder::new().layer_id(frente).max_rect(abajo), |ui| {
        ui.set_clip_rect(ventana);
        let (aumento, tam) = zoom_medidas();
        let r = Rect::from_min_size(pos2(ventana.center().x - tam.x / 2.0, ZOOM_FRANJA + ZOOM_BORDE), tam);
        let fondo = r.expand(ZOOM_BORDE);
        sombra_suave(ui.painter(), fondo, 8.0, 26.0, 190);
        rect_chapa(ui.painter(), fondo, 8.0);
        ui.painter().rect_stroke(fondo, 8.0, Stroke::new(5.0_f32, Color32::from_rgb(255, 214, 90)), egui::StrokeKind::Outside);
        ui.interact(fondo, egui::Id::new("zoom-fondo"), Sense::click_and_drag());
        let u = union_modulos(aumento);
        FOTO_AUMENTO.with(|a| a.set(aumento));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(r);
            vista_foto(ui, ctx, setter, p, keys, hub, r.left() - u.left(), r.top() - u.top());
            capas_foto(ui, setter, p, keys, hub);
        });
        FOTO_AUMENTO.with(|a| a.set(1.0));
        // Las listas de biblioteca van a la pantalla grande, que se lee mejor.
        let id = egui::Id::new("zoom-foco-antes");
        let foco = foco_crudo(ctx);
        let antes = ctx.data(|d| d.get_temp::<i32>(id)).unwrap_or(foco);
        if foco != antes && (0..=3).contains(&foco) {
            fijar_expandido(ctx, true);
        }
        ctx.data_mut(|d| d.insert_temp(id, foco));
        pantalla_grande(ui, ctx, setter, p, hub, ventana);
    });
}

/// La lupita de arriba, centrada sobre el tornillo del display.
fn boton_zoom(ui: &mut egui::Ui, ventana: Rect, esc: f32, x0: f32, y0: f32) {
    let px = 1.0 / esc.max(0.1);
    FOTO_AUMENTO.with(|a| a.set(PANEL_K));
    FOTO_ORIGEN.with(|o| o.set((x0 - 60.0 * foto_k(), y0 - 99.0 * foto_k())));
    let x = fp(TORNILLOS[MOD_PROGRAM], 80.0).x;
    FOTO_AUMENTO.with(|a| a.set(1.0));
    let r = Rect::from_center_size(pos2(x, ventana.top() + 13.0 * px), vec2(34.0, 22.0) * px);
    let resp = ui.interact(r, egui::Id::new("zoom-boton"), Sense::click());
    let abierto = zoom_rack();
    let fondo = if abierto { Color32::from_rgb(255, 214, 90) } else if resp.hovered() { Color32::from_rgb(70, 70, 74) } else { Color32::from_rgb(28, 28, 30) };
    ui.painter().rect_filled(r, 4.0 * px, fondo);
    lupita(ui.painter(), r.center(), 10.0 * px);
    if resp.ayuda(if abierto { tr!("Cerrar el zoom (Esc)", "Close zoom (Esc)") } else { tr!("ZOOM: el panel ampliado y funcional, sin tapar las teclas", "ZOOM: the panel enlarged and fully working, without covering the keys") }).clicked() {
        ZOOM_RACK.store(!abierto, Ordering::Relaxed);
        MARCADO.store(-1, Ordering::Relaxed);
        LUPA.store(-1, Ordering::Relaxed);
    }
}

/// Arriba a la izquierda: split, media luna y ajustes.
fn accesos_rapidos(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, ventana: Rect, esc: f32) {
    let px = 1.0 / esc.max(0.1);
    let mut x = ventana.left() + 6.0 * px;
    let y = ventana.top() + 2.0 * px;
    let mut caja = |w: f32| {
        let r = Rect::from_min_size(pos2(x, y), vec2(w, 17.0) * px);
        x += (w + 4.0) * px;
        r
    };
    // PÁNICO, siempre a mano: corta todo lo que haya quedado sonando.
    {
        let r = caja(26.0);
        let resp = ui.interact(r, egui::Id::new("panico-arriba"), Sense::click());
        ui.painter().rect_filled(r, 3.0, if resp.is_pointer_button_down_on() { Color32::from_rgb(255, 214, 90) } else if resp.hovered() { Color32::from_rgb(235, 45, 55) } else { Color32::from_rgb(190, 20, 32) });
        ui.painter().text(r.center(), Align2::CENTER_CENTER, "!", skin::f_cond(r.height() * 0.95), Color32::WHITE);
        if resp.ayuda(tr!("PÁNICO: si una tecla quedó trabada o algo sigue sonando, clic acá.", "PANIC: if a key got stuck or something keeps sounding, click here.")).clicked() {
            for (v, l) in keys.vel.iter().zip(&keys.lit) {
                v.store(0, Ordering::Relaxed);
                l.store(0, Ordering::Relaxed);
            }
            keys.panic.store(true, Ordering::Relaxed);
        }
    }
    let split = opcion_split::habilitado();
    if boton_vista(ui, caja(70.0), if split { "SPLIT ON" } else { "SPLIT OFF" }, split, tr!("Teclado dividido: cada panel va a LO o UP con ZONE SELECT. Apagado, todo el teclado.", "Split keyboard: each panel goes to LO or UP with ZONE SELECT. Off: the whole keyboard.")) {
        opcion_split::fijar(!split);
        if split {
            set_enum(setter, &p.kb_split, SplitChoice::Off);
        }
    }
    #[cfg(feature = "media_luna")]
    {
        let si = ml_visible();
        if boton_vista(ui, caja(112.0), if si { "LESLIE SWITCH ON" } else { "LESLIE SWITCH OFF" }, si, tr!("El interruptor del Leslie bajo las teclas graves", "The Leslie switch under the low keys")) {
            ml_alternar();
        }
    }
    if boton_vista(ui, caja(58.0), tr!("AJUSTES", "SETTINGS"), false, tr!("Abrir o cerrar el menú de ajustes", "Open or close the settings menu")) {
        let id = egui::Id::new(ID_MENU);
        let abierto = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        ui.ctx().data_mut(|d| d.insert_temp(id, !abierto));
    }
}

// ── Pantalla de menús: siempre del mismo tamaño, se achique como se achique el instrumento ──

/// Lo que ocupa la pantalla con su marco, a tamaño original.
const PANTALLA_TAM: egui::Vec2 = vec2(1280.0, 545.0);

/// Escala de la pantalla de menús: 1 (la original) salvo que la ventana no alcance.
fn escala_pantalla(win: egui::Vec2) -> f32 {
    (win.x / PANTALLA_TAM.x).min(win.y / PANTALLA_TAM.y).min(1.0)
}

#[allow(clippy::too_many_arguments)]
fn pantalla_grande(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>, ventana: Rect) {
    if modo_grande(ctx).is_none() {
        return;
    }
    let win = ctx.data(|d| d.get_temp::<egui::Vec2>(egui::Id::new("win-actual"))).unwrap_or(ventana.size());
    let s = escala_pantalla(win);
    let _ = ui;
    capa_pantalla(ctx, s, win, |ui, propia| pantalla_contenido(ui, ctx, setter, p, hub, propia));
}

/// Capa a escala `s` por encima de todo. Tiene que ser un `Area`: en una capa suelta egui no sabe que el mouse
/// está encima y las listas no responden a la rueda.
fn capa_pantalla(ctx: &egui::Context, s: f32, win: egui::Vec2, dibujar: impl FnOnce(&mut egui::Ui, Rect)) {
    let id = egui::Id::new("pantalla-capa");
    let propia = Rect::from_min_size(pos2(0.0, 0.0), win / s);
    ctx.set_transform_layer(egui::LayerId::new(egui::Order::Tooltip, id), egui::emath::TSTransform::new(egui::Vec2::ZERO, s));
    egui::Area::new(id).order(egui::Order::Tooltip).fixed_pos(propia.min).constrain(false).movable(false).fade_in(false).show(ctx, |ui| {
        ui.set_clip_rect(propia);
        ui.expand_to_include_rect(propia);
        dibujar(ui, propia);
    });
}

#[cfg(test)]
mod pruebas_ayuda {
    use super::*;

    /// Con la ventana achicada, el cartel de un botón de la derecha y de abajo no puede quedar recortado.
    #[test]
    fn el_cartel_no_se_corta_con_la_ventana_achicada() {
        let ctx = egui::Context::default();
        let esc = 0.59_f32;
        let pantalla = Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 600.0));
        let ventana = Rect::from_min_size(pos2(0.0, 0.0), pantalla.size() / esc);
        let mouse = pos2(1800.0, 560.0);
        let mut ultima = None;
        for n in 0..12 {
            let entrada = egui::RawInput { screen_rect: Some(pantalla), time: Some(n as f64 * 0.1), events: vec![egui::Event::PointerMoved(mouse)], ..Default::default() };
            ultima = Some(ctx.run(entrada, |ctx| {
                let _ = skin::obtener(ctx);
                if n > 0 {
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_AYUDA), "Un cartel largo de prueba, de varias palabras".to_string()));
                    dibujar_ayuda(ctx, egui::Vec2::ZERO, esc, ventana);
                }
            }));
        }
        let textos: Vec<(Rect, Rect)> = ultima.unwrap().shapes.iter().filter_map(|c| matches!(c.shape, egui::Shape::Text(_)).then(|| (c.clip_rect, c.shape.visual_bounding_rect()))).collect();
        assert!(!textos.is_empty(), "no se dibujó el cartel");
        for (recorte, texto) in textos {
            assert!(recorte.contains_rect(texto), "cartel cortado: {texto:?} fuera de {recorte:?}");
            assert!(pantalla.contains_rect(texto), "cartel fuera de la ventana: {texto:?}");
        }
    }
}

#[cfg(test)]
mod pruebas_rueda {
    use super::*;

    /// La rueda tiene que mover la lista dentro de la pantalla de menús, y varios renglones por muesca.
    #[test]
    fn la_rueda_mueve_la_lista_de_la_pantalla() {
        let ctx = egui::Context::default();
        ctx.options_mut(|o| o.line_scroll_speed = 160.0);
        let pantalla = Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 600.0));
        let mut corrido = 0.0_f32;
        for n in 0..40 {
            let mut events = vec![egui::Event::PointerMoved(pos2(400.0, 300.0))];
            if n == 5 {
                events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -1.0), modifiers: Default::default() });
            }
            let entrada = egui::RawInput { screen_rect: Some(pantalla), time: Some(n as f64 * 0.05), events, ..Default::default() };
            let _ = ctx.run(entrada, |ctx| {
                capa_pantalla(ctx, 1.0, pantalla.size(), |ui, _| {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(100.0, 100.0), vec2(800.0, 400.0))), |ui| {
                        corrido = egui::ScrollArea::vertical().max_height(400.0).show_rows(ui, 38.0, 500, |ui, r| {
                            for i in r {
                                ui.allocate_exact_size(vec2(700.0, 38.0), Sense::hover());
                                let _ = i;
                            }
                        }).state.offset.y;
                    });
                });
            });
        }
        assert!(corrido > 100.0, "la lista se movió {corrido}");
    }
}
