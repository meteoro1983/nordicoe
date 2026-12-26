// Split (zonas LO / UP) y perillas SELECT que pasan sonidos sin abrir la lista. Se incluye dentro de `mod ui`.

/// Pone un canal en LO o UP. Elegir UP con el split apagado no haría nada, así que lo enciende en C4.
fn elegir_zona(setter: &ParamSetter, p: &NordicoeParams, zona: &EnumParam<ZonaChoice>, z: ZonaChoice) {
    set_enum(setter, zona, z);
    if z == ZonaChoice::Up && p.kb_split.value() == SplitChoice::Off {
        set_enum(setter, &p.kb_split, SplitChoice::C4);
    }
}

/// Botón KBD SPLIT: con la opción desactivada no parte nada, abre el MENU donde se activa.
fn pulsar_split(ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, v: SplitChoice) {
    if opcion_split::habilitado() {
        poner_split(setter, p, v);
    } else {
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new(ID_MENU), true);
            d.insert_temp(egui::Id::new(("g-pag", 99)), 7_usize);
        });
    }
}

/// MENU > SPLIT: activar o desactivar el split del teclado.
fn g_menu_split(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, a: &mut Cur) {
    let si = opcion_split::habilitado();
    g_seccion(ui, a, tr!("SPLIT DEL TECLADO", "KEYBOARD SPLIT"));
    if g_texto(ui, a, "SPLIT", if si { tr!("ACTIVADO", "ENABLED") } else { tr!("DESACTIVADO", "DISABLED") }, tr!("Desactivado para grabar en un DAW; activado para tocar en vivo con el teclado partido.", "Disabled to record in a DAW; enabled to play live with a split keyboard.")) {
        opcion_split::fijar(!si);
        if si {
            set_enum(setter, &p.kb_split, SplitChoice::Off);
        }
    }
    let texto = if si {
        tr!("EN VIVO: cada panel va a LO o UP con ZONE SELECT y KBD SPLIT elige dónde se parte el teclado.", "LIVE: each panel goes to LO or UP with ZONE SELECT and KBD SPLIT chooses where the keyboard splits.")
    } else {
        tr!("PARA GRABAR: ZONE SELECT es solo ON / OFF y cada sonido usa todo el teclado.", "FOR RECORDING: ZONE SELECT is just ON / OFF and each sound uses the whole keyboard.")
    };
    let g = ui.painter().layout(texto.to_string(), skin::f_lcd(20.0), DISPLAY_INK, a.w - 12.0);
    ui.painter().galley(pos2(a.x + 6.0, a.y + 10.0), g, DISPLAY_INK);
}

/// Elige el punto de KBD SPLIT. Al encenderlo, si hay dos canales o más y ninguno está arriba, manda uno a UP
/// (primero el SAMPLE, si no el PIANO): así la mitad derecha no queda muda.
fn poner_split(setter: &ParamSetter, p: &NordicoeParams, v: SplitChoice) {
    let encendia = p.kb_split.value() == SplitChoice::Off && v != SplitChoice::Off;
    set_enum(setter, &p.kb_split, v);
    if !encendia {
        return;
    }
    let canales = [(&p.organ_on, &p.organ_zone), (&p.piano_on, &p.piano_zone), (&p.sample_on, &p.sample_zone)];
    let prendidos = canales.iter().filter(|(on, _)| on.value()).count();
    let hay_arriba = canales.iter().any(|(on, z)| on.value() && z.value() == ZonaChoice::Up);
    if prendidos >= 2 && !hay_arriba {
        if let Some((_, z)) = canales.iter().rev().find(|(on, _)| on.value()) {
            set_enum(setter, z, ZonaChoice::Up);
        }
    }
}

/// ZONE SELECT del panel FOTO: LO → UP → apagado → LO.
fn ciclar_zona(setter: &ParamSetter, p: &NordicoeParams, on: &BoolParam, zona: &EnumParam<ZonaChoice>) {
    if !opcion_split::habilitado() {
        set_bool(setter, on, !on.value());
    } else if !on.value() {
        set_bool(setter, on, true);
        set_enum(setter, zona, ZonaChoice::Lo);
    } else if zona.value() == ZonaChoice::Lo {
        elegir_zona(setter, p, zona, ZonaChoice::Up);
    } else {
        set_bool(setter, on, false);
    }
}

/// Marca sobre el teclado dónde parte el split y qué suena de cada lado.
fn marca_split(ui: &egui::Ui, p: &NordicoeParams, kb: Rect) {
    if !opcion_split::habilitado() {
        return;
    }
    let nota: u8 = match p.kb_split.value() {
        SplitChoice::Off => return,
        SplitChoice::C3 => 48,
        SplitChoice::F3 => 53,
        SplitChoice::C4 => 60,
        SplitChoice::F4 => 65,
        SplitChoice::C5 => 72,
        SplitChoice::F5 => 77,
    };
    let blancas = (FIRST_KEY..nota).filter(|n| !is_black(*n)).count();
    let x = kb.left() + teclado73::BLANCAS[blancas] * kb.width();
    let lado = |z: ZonaChoice| {
        let v: Vec<&str> = [("ORGAN", &p.organ_on, &p.organ_zone), ("PIANO", &p.piano_on, &p.piano_zone), ("SAMPLE", &p.sample_on, &p.sample_zone)]
            .into_iter()
            .filter(|(_, on, zona)| on.value() && zona.value() == z)
            .map(|(n, _, _)| n)
            .collect();
        if v.is_empty() { "(nada)".to_string() } else { v.join(" + ") }
    };
    let amarillo = Color32::from_rgb(255, 214, 90);
    let pn = ui.painter();
    pn.line_segment([pos2(x, kb.top()), pos2(x, kb.top() + kb.height() * 0.3)], Stroke::new(3.0_f32, amarillo));
    for (texto, dir) in [(format!("LO: {}", lado(ZonaChoice::Lo)), -1.0_f32), (format!("UP: {}", lado(ZonaChoice::Up)), 1.0)] {
        let g = pn.layout_no_wrap(texto, skin::f_cond(14.0), TINTA_OSCURA);
        let ancho = g.size().x + 14.0;
        let r = Rect::from_min_size(pos2(if dir < 0.0 { x - ancho - 3.0 } else { x + 3.0 }, kb.top() + 8.0), vec2(ancho, 18.0));
        pn.rect_filled(r, 3.0, amarillo);
        pn.galley(r.center() - g.size() / 2.0, g, TINTA_OSCURA);
    }
}

/// Sonido elegido con una perilla SELECT: se muestra al instante y se carga recién al dejar de girar.
#[derive(Clone)]
struct SonidoPedido {
    indice: usize,
    total: usize,
    banco: String,
    nombre: String,
    ruta: std::path::PathBuf,
    preset: usize,
    t: f64,
    cargado: bool,
}

const ESPERA_CARGA_S: f64 = 0.25;

fn id_pedido(motor: engine::MotorSel) -> egui::Id {
    egui::Id::new(("sonido-pedido", motor as u8))
}

fn pedido_de(ctx: &egui::Context, motor: engine::MotorSel) -> Option<SonidoPedido> {
    ctx.data(|d| d.get_temp::<SonidoPedido>(id_pedido(motor)))
}

/// Elige otro sonido de biblioteca: `sonido` avanza de a uno; `banco` salta de clase (GRAND, UPRIGHT…).
fn pasar_sonido(ctx: &egui::Context, hub: &Arc<hub::Hub>, motor: engine::MotorSel, sonido: i32, banco: i32) {
    let ops = hub.opciones(motor);
    let n = ops.len();
    if n == 0 {
        return;
    }
    let clases: Vec<String> = ops.iter().map(|(f, pr, _)| hub.clase_de_sonido(motor, f, *pr)).collect();
    let est = hub.estado_capa(motor, 0);
    let actual = pedido_de(ctx, motor).map(|x| x.indice).filter(|i| *i < n).or_else(|| ops.iter().position(|(f, pr, _)| est.ficha.as_ref().is_some_and(|e| e.ruta == f.ruta) && est.preset == *pr));
    let nuevo = match actual {
        None => 0,
        Some(a) if sonido != 0 => (a as i32 + sonido).rem_euclid(n as i32) as usize,
        Some(a) => {
            let paso = |k: usize| if banco > 0 { (a + k) % n } else { (a + n - k) % n };
            match (1..n).map(paso).find(|&j| clases[j] != clases[a]) {
                Some(mut j) => {
                    while j > 0 && clases[j - 1] == clases[j] {
                        j -= 1;
                    }
                    j
                }
                None => a,
            }
        }
    };
    let (ficha, preset, nombre) = &ops[nuevo];
    let pedido = SonidoPedido { indice: nuevo, total: n, banco: clases[nuevo].clone(), nombre: nombre.clone(), ruta: ficha.ruta.clone(), preset: *preset, t: ctx.input(|i| i.time), cargado: false };
    ctx.data_mut(|d| d.insert_temp(id_pedido(motor), pedido));
}

/// Una vez por cuadro: carga lo que ya se dejó de girar y olvida el pedido cuando terminó.
fn cargar_pedidos(ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
    let ahora = ctx.input(|i| i.time);
    for motor in [engine::MotorSel::Organ, engine::MotorSel::Piano, engine::MotorSel::Sample] {
        let Some(mut x) = pedido_de(ctx, motor) else { continue };
        let girando = ctx.input(|i| i.pointer.primary_down());
        if !x.cargado && !girando && ahora - x.t >= ESPERA_CARGA_S {
            cargar_capa(p, hub, motor, 0, &x.ruta, x.preset);
            match motor {
                engine::MotorSel::Organ => set_bool(setter, &p.organ_sf2, true),
                engine::MotorSel::Piano => set_bool(setter, &p.piano_sf2, true),
                engine::MotorSel::Sample => set_bool(setter, &p.sample_sf2, true),
            }
            x.cargado = true;
            x.t = ahora;
            ctx.data_mut(|d| d.insert_temp(id_pedido(motor), x));
        } else if x.cargado && ahora - x.t > 1.5 && !hub.estado(motor).cargando {
            ctx.data_mut(|d| d.remove::<SonidoPedido>(id_pedido(motor)));
        }
    }
}

/// El sonido que se está eligiendo ahora con una perilla (el último tocado).
fn pedido_vivo(ctx: &egui::Context) -> Option<(engine::MotorSel, SonidoPedido)> {
    [engine::MotorSel::Organ, engine::MotorSel::Piano, engine::MotorSel::Sample]
        .into_iter()
        .filter_map(|m| pedido_de(ctx, m).map(|x| (m, x)))
        .max_by(|a, b| a.1.t.total_cmp(&b.1.t))
}

/// La pantalla mientras se gira: banco y número arriba, y los sonidos vecinos con el elegido resaltado.
fn lcd_girando(ui: &egui::Ui, hub: &Arc<hub::Hub>, rect: Rect, motor: engine::MotorSel, x: &SonidoPedido) {
    let pn = ui.painter().with_clip_rect(rect.shrink(1.0));
    let k = rect.height() / 99.0;
    let nombre = match motor {
        engine::MotorSel::Organ => "ORGAN",
        engine::MotorSel::Piano => "PIANO",
        engine::MotorSel::Sample => "SAMPLE",
    };
    pn.text(pos2(rect.left() + 6.0 * k, rect.top() + 3.0 * k), Align2::LEFT_TOP, format!("{nombre} · {}", x.banco), skin::f_px_b(11.0 * k), DISPLAY_INK);
    pn.text(pos2(rect.right() - 6.0 * k, rect.top() + 3.0 * k), Align2::RIGHT_TOP, format!("{}/{}", x.indice + 1, x.total), skin::f_px(10.0 * k), DISPLAY_INK);
    let ops = hub.opciones(motor);
    let n = ops.len() as i32;
    let visibles = 5.min(n);
    let desde = (x.indice as i32 - visibles / 2).clamp(0, (n - visibles).max(0));
    for f in 0..visibles {
        let j = (desde + f) as usize;
        let fila = Rect::from_min_size(pos2(rect.left() + 3.0 * k, rect.top() + (19.0 + 15.5 * f as f32) * k), vec2(rect.width() - 6.0 * k, 15.0 * k));
        let elegido = j == x.indice;
        if elegido {
            pn.rect_filled(fila, 1.0, DISPLAY_INK);
        }
        let texto = ops[j].2.rsplit("__").next().unwrap_or_default().to_string();
        let tinta = if elegido { DISPLAY_BG } else { DISPLAY_INK.linear_multiply(0.75) };
        pn.with_clip_rect(fila).text(pos2(fila.left() + 3.0 * k, fila.center().y), Align2::LEFT_CENTER, texto, skin::f_px_b(11.0 * k), tinta);
    }
}

/// Lo que la mano hizo sobre una perilla SELECT: pasos de sonido (arrastre o rueda) o de banco (clic / clic derecho).
fn gesto_select(ui: &egui::Ui, r: &egui::Response) -> (i32, i32) {
    const PASO: f32 = 14.0;
    let id = r.id.with("acumulado");
    let mut acumulado: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
    if r.dragged() {
        acumulado -= r.drag_delta().y;
    } else if r.hovered() {
        acumulado += ui.input(|i| i.raw_scroll_delta.y).clamp(-PASO, PASO);
    }
    let sonido = (acumulado / PASO).trunc() as i32;
    ui.ctx().data_mut(|d| d.insert_temp(id, acumulado - sonido as f32 * PASO));
    let banco = if r.clicked() { 1 } else if r.secondary_clicked() { -1 } else { 0 };
    (sonido, banco)
}
