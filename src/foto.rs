// Vista FOTO (opcional): los paneles y controles del render «panel real» sobre nuestra chapa, maderas y
// teclado; encima solo lo que cambia (perillas, tiradores, LED, pantalla y zonas de clic).
// Se incluye dentro de `mod ui`. Las coordenadas son las del render visto a 2576 × 639.

/// El render (de x 60 a 2518) ocupa el mismo ancho que los seis módulos dibujados.
const FOTO_K_BASE: f32 = (1531.0 + FX_EXTRA) / 2458.0;
/// Cuánto se agranda el panel en el modo completo sobre su tamaño en el Electro real, para que se lea.
const PANEL_K: f32 = 1.14;

fn foto_k() -> f32 {
    FOTO_K_BASE * FOTO_AUMENTO.with(|a| a.get())
}

thread_local! {
    static FOTO_AUMENTO: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
    /// Distingue los controles de la foto chica de MINI (1) de los de la pestaña (0).
    static FOTO_SAL: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// Dónde cae el (0, 0) del render en el diseño; se fija en cada cuadro.
    static FOTO_ORIGEN: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

/// Entre ORGAN y PROGRAM el render trae un hueco de más: de `CORTE` en adelante todo se corre `CORRIDO` a la
/// izquierda, para que los módulos queden separados parejo. Se corta por una franja vacía del panel.
const CORTE: f32 = 1034.0;
const CORRIDO: f32 = 55.0;

fn corrido(x: f32) -> f32 {
    if x >= CORTE + CORRIDO / 2.0 { x - CORRIDO } else { x }
}

fn fp(x: f32, y: f32) -> egui::Pos2 {
    fp_sin_correr(corrido(x), y)
}

fn fp_sin_correr(x: f32, y: f32) -> egui::Pos2 {
    let (ox, oy) = FOTO_ORIGEN.with(|o| o.get());
    pos2(ox + x * foto_k(), oy + y * foto_k())
}

/// Zona de clic centrada en (x, y); oscurece mientras se la aprieta.
fn zona_foto(ui: &mut egui::Ui, id: &str, x: f32, y: f32, w: f32, h: f32, ayuda: &str) -> egui::Response {
    let r = Rect::from_center_size(fp(x, y), vec2(w, h) * foto_k());
    let resp = ui.interact(r, egui::Id::new(("foto", FOTO_SAL.with(|s| s.get()), id)), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r.shrink(3.0), 4.0, Color32::from_black_alpha(70));
    } else if resp.hovered() {
        ui.painter().rect_filled(r.shrink(3.0), 4.0, Color32::from_white_alpha(10));
    }
    if ayuda.is_empty() { resp } else { resp.on_hover_text(ayuda) }
}

fn led_foto(ui: &egui::Ui, x: f32, y: f32, on: bool, color: u8) {
    let sk = skin::obtener(ui.ctx());
    let lado = 26.0 * foto_k();
    let s = sk.led_para(if on { color } else { 4 }, lado * esc_actual(ui));
    skin::imagen(ui.painter(), s, Rect::from_center_size(fp(x, y), vec2(lado, lado)), Color32::WHITE);
}

/// Gira la tapa de la perilla de la propia foto: mismos píxeles, con la marca apuntando al valor.
fn knob_foto(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, x: f32, y: f32, radio: f32, base: f32) {
    let c = fp(x, y);
    let r = radio * foto_k();
    let resp = ui.interact(Rect::from_center_size(c, vec2(r, r) * 2.6), egui::Id::new(("foto-knob", FOTO_SAL.with(|s| s.get()), param.name())), Sense::click_and_drag());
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
    girar_tapa(ui, x, y, radio, (-135.0 + 270.0 * param.unmodulated_normalized_value() - base).to_radians());
}

/// Redibuja girado `ang` el disco de la foto centrado en (x, y).
fn girar_tapa(ui: &egui::Ui, x: f32, y: f32, radio: f32, ang: f32) {
    let c = fp(x, y);
    let r = radio * foto_k();
    let (sen, cos) = ang.sin_cos();
    let sk = skin::obtener(ui.ctx());
    let textura = if x < 1288.0 { &sk.foto_izq } else { &sk.foto_der };
    let origen = if x < 1288.0 { 0.0 } else { 1288.0 };
    let uv = |px: f32, py: f32| pos2((px - origen) / 1288.0, py / 639.0);
    let mut m = egui::Mesh::with_texture(textura.tex.id());
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: uv(x, y), color: Color32::WHITE });
    const LADOS: u32 = 40;
    for i in 0..LADOS {
        let a = i as f32 / LADOS as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        let g = vec2(d.x * cos - d.y * sen, d.x * sen + d.y * cos);
        m.vertices.push(egui::epaint::Vertex { pos: c + g * r, uv: uv(x + d.x * radio, y + d.y * radio), color: Color32::WHITE });
        m.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % LADOS]);
    }
    ui.painter().add(egui::Shape::mesh(m));
}

/// Perilla sin fin: acumula los pasos dados para que la tapa quede girada.
fn girar_select(ui: &egui::Ui, id: egui::Id, paso: i32) -> i32 {
    ui.ctx().data_mut(|d| {
        let n = d.get_temp::<i32>(id).unwrap_or(0) + paso;
        d.insert_temp(id, n);
        n
    })
}

/// Drawbar: el tirador de la foto sobre su ranura; se arrastra hacia abajo para abrirlo.
fn tirador_foto(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, k: usize) {
    const PASO: f32 = 22.0;
    let x = 331.0 + 81.75 * k as f32;
    let v = param.value();
    let zona = Rect::from_min_max(fp(x - 36.0, 276.0), fp(x + 36.0, 584.0));
    let resp = ui.interact(zona, egui::Id::new(("foto-db", FOTO_SAL.with(|s| s.get()), k)), Sense::click_and_drag());
    if !learn_toma(param, &resp) {
        if resp.drag_started() {
            setter.begin_set_parameter(param);
        }
        if resp.dragged() || resp.clicked() {
            if let Some(q) = resp.interact_pointer_pos() {
                // la mano toma el tirador por la mitad
                let nuevo = (((q.y - fp(0.0, 0.0).y) / foto_k() - 51.0 - 279.0) / PASO).clamp(0.0, 8.0).round();
                if resp.clicked() {
                    set_f(setter, param, nuevo);
                } else {
                    setter.set_parameter(param, nuevo);
                }
            }
        }
        if resp.drag_stopped() {
            setter.end_set_parameter(param);
        }
    }
    let sk = skin::obtener(ui.ctx());
    let sp = match k {
        0 | 1 => &sk.foto_tira_marron,
        4 | 6 | 7 => &sk.foto_tira_negra,
        _ => &sk.foto_tira_blanca,
    };
    let arriba = 279.0 + PASO * v;
    let r = Rect::from_min_max(fp(x - 26.0, arriba), fp(x + 26.0, arriba + 102.0));
    ui.painter().rect_filled(r.translate(vec2(2.0, 4.0)), 4.0, Color32::from_black_alpha(90));
    skin::imagen(ui.painter(), sp, r, Color32::WHITE);
}

fn alternar(setter: &ParamSetter, b: &BoolParam) {
    set_bool(setter, b, !b.value());
}

fn octava(setter: &ParamSetter, p: &IntParam, d: i32) {
    set_int(setter, p, (p.value() + d).clamp(-2, 2));
}

fn abrir_lista(ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, m: engine::MotorSel) {
    match m {
        engine::MotorSel::Organ => set_bool(setter, &p.organ_sf2, true),
        engine::MotorSel::Piano => set_bool(setter, &p.piano_sf2, true),
        engine::MotorSel::Sample => set_bool(setter, &p.sample_sf2, true),
    }
    recordar_motor(ctx, m);
    fijar_foco(ctx, Some(m));
    fijar_expandido(ctx, true);
}

/// LED con su número al lado, para los selectores de tres niveles.
fn numero_foto(ui: &egui::Ui, x: f32, y: f32, k: usize, on: bool) {
    led_foto(ui, x, y, on, 0);
    ui.painter().text(fp(x + 11.0, y), Align2::LEFT_CENTER, format!("{}", k + 1), skin::f_cond(16.0 * foto_k()), Color32::WHITE);
}

const ID_ULTIMO_MOTOR: &str = "nordicoe-ultimo-motor";
const ID_VALOR_VELOCITY: &str = "nordicoe-valor-velocity";

fn recordar_motor(ctx: &egui::Context, m: engine::MotorSel) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_ULTIMO_MOTOR), m as u8));
}

/// El módulo que maneja LIST / VALUE: el de la lista abierta; si no, el último tocado que siga encendido; si no, el primero encendido.
fn motor_activo(ctx: &egui::Context, p: &NordicoeParams) -> engine::MotorSel {
    use engine::MotorSel::{Organ, Piano, Sample};
    if let Some(m) = leer_foco(ctx).filter(|_| foco_crudo(ctx) != 3) {
        return m;
    }
    let encendido = |m: engine::MotorSel| canal_de(p, m).1.value();
    let ultimo = ctx.data(|d| d.get_temp::<u8>(egui::Id::new(ID_ULTIMO_MOTOR)));
    if let Some(m) = [Organ, Piano, Sample].into_iter().find(|m| Some(*m as u8) == ultimo && encendido(*m)) {
        return m;
    }
    [Piano, Sample, Organ].into_iter().find(|m| encendido(*m)).unwrap_or(Piano)
}

/// La perilla LIST / VALUE: como en el Nord, recorre la lista y salta de banco del módulo encendido.
/// Con clic derecho pasa a su segundo uso, VELOCITY (y con otro clic derecho vuelve).
fn knob_valor(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, hub: &Arc<hub::Hub>) {
    use engine::MotorSel::{Organ, Piano, Sample};
    let id_modo = egui::Id::new(ID_VALOR_VELOCITY);
    let mut velocity: bool = ctx.data(|d| d.get_temp(id_modo)).unwrap_or(false);
    let zona = Rect::from_center_size(fp(1356.0, 163.0), vec2(72.0, 72.0) * foto_k());
    if ui.rect_contains_pointer(zona) && ui.input(|i| i.pointer.secondary_clicked()) {
        velocity = !velocity;
        ctx.data_mut(|d| d.insert_temp(id_modo, velocity));
    }
    let motor = motor_activo(ctx, p);
    let nombre = match motor { Organ => "ORGAN", Piano => "PIANO", Sample => "SAMPLE" };
    if velocity {
        knob_foto(ui, setter, &p.vel_sens, 1356.0, 163.0, 28.0, 0.0);
    } else {
        let r = ui.interact(zona, egui::Id::new(("foto-valor", FOTO_SAL.with(|s| s.get()))), Sense::click_and_drag());
        let (sonido, banco) = gesto_select(ui, &r);
        let banco = banco.max(0);
        let pasos = girar_select(ui, r.id, sonido + banco);
        girar_tapa(ui, 1356.0, 163.0, 28.0, (pasos as f32 * 24.0).to_radians());
        r.on_hover_text(format!("LIST ({nombre}): girar (arrastrar o rueda) recorre la lista; clic salta al banco siguiente. Clic derecho: VELOCITY."));
        if sonido != 0 || banco != 0 {
            if motor == Sample && !p.sample_sf2.value() && sonido == 0 {
                let tipos = [StringsChoice::Ensemble, StringsChoice::Synth, StringsChoice::Choir, StringsChoice::Orchestra];
                let i = tipos.iter().position(|t| *t == p.strings_sel.value()).unwrap_or(0);
                aplicar_tipo(setter, p, tipos[(i as i32 + banco).rem_euclid(4) as usize]);
            } else {
                pasar_sonido(ctx, hub, motor, sonido, banco);
            }
        }
    }
    let rotulo = if velocity { format!("VELOCITY {:.0}%", p.vel_sens.value() * 100.0) } else { format!("LIST: {nombre}") };
    ui.painter().text(fp(1356.0, 222.0), Align2::CENTER_CENTER, rotulo, skin::f_cond(9.5), Color32::WHITE);
    cartel_sonido(ui, Organ, fp(480.0, 430.0), 300.0 * foto_k());
}

/// Encendido, zona LO/UP, octava y sustain de un canal.
#[allow(clippy::too_many_arguments)]
fn canal_foto(ui: &mut egui::Ui, setter: &ParamSetter, p: &NordicoeParams, m: engine::MotorSel, lo: (f32, f32), boton: (f32, f32), arriba: (f32, f32), abajo: (f32, f32), sust: (f32, f32)) {
    let (_, on, zona, oct, pedal) = canal_de(p, m);
    let id = |n: &str| format!("{n}-{}", m as u8);
    for (dx, z, nombre) in [(0.0, ZonaChoice::Lo, "lo"), (46.0, ZonaChoice::Up, "up")] {
        if zona_foto(ui, &id(nombre), lo.0 + dx + 10.0, lo.1, 44.0, 24.0, "Zona del teclado").clicked() {
            if opcion_split::habilitado() {
                elegir_zona(setter, p, zona, z);
            } else {
                alternar(setter, on);
            }
        }
        led_foto(ui, lo.0 + dx, lo.1, on.value() && (!opcion_split::habilitado() || zona.value() == z), 1);
    }
    let z = zona_foto(ui, &id("on"), boton.0, boton.1, 74.0, 38.0, if opcion_split::habilitado() { "ZONE SELECT: LO → UP → apagado. Clic derecho: ON / OFF. UP enciende el split si estaba apagado." } else { "ON / OFF del canal, en todo el teclado. (El split se activa en MENU > SPLIT.)" });
    if z.clicked() || z.secondary_clicked() {
        recordar_motor(ui.ctx(), m);
    }
    if z.clicked() {
        ciclar_zona(setter, p, on, zona);
    }
    if z.secondary_clicked() {
        alternar(setter, on);
    }
    for (pos, d, nombre) in [(arriba, 1, "octu"), (abajo, -1, "octd")] {
        if zona_foto(ui, &id(nombre), pos.0, pos.1, 70.0, 36.0, &format!("Octava: {:+}", oct.value())).clicked() {
            octava(setter, oct, d);
        }
    }
    if oct.value() != 0 {
        let y = if oct.value() > 0 { arriba.1 } else { abajo.1 };
        ui.painter().text(fp(arriba.0 + 44.0, y), Align2::LEFT_CENTER, format!("{:+}", oct.value()), skin::f_px_b(10.0), Color32::from_rgb(255, 214, 90));
    }
    if zona_foto(ui, &id("sust"), sust.0 + 40.0, sust.1, 100.0, 22.0, "Pedal de sustain en este canal").clicked() {
        alternar(setter, pedal);
    }
    led_foto(ui, sust.0, sust.1, pedal.value(), 0);
}

/// O / P / S y el botón ON de una columna de efectos.
fn fuente_foto(ui: &mut egui::Ui, setter: &ParamSetter, on: &BoolParam, src: &IntParam, xs: [f32; 3], boton: f32) {
    let v = src.value();
    for (i, x) in xs.into_iter().enumerate() {
        let bit = 1 << i;
        if zona_foto(ui, &format!("ops{}-{i}", src.name()), x + 8.0, 540.0, 40.0, 24.0, "O = órgano, P = piano, S = sample").clicked() {
            let nuevo = v ^ bit;
            set_int(setter, src, if nuevo == 0 { v } else { nuevo });
        }
        led_foto(ui, x, 540.0, on.value() && v & bit != 0, 0);
    }
    if zona_foto(ui, &format!("fx-on-{}", on.name()), boton, 575.0, 70.0, 36.0, "ON / OFF").clicked() {
        alternar(setter, on);
    }
}

/// Flechas de EFFECT 1 / 2: enciende la del tipo elegido y deja elegirlo con un clic.
fn selector_foto(ui: &mut egui::Ui, setter: &ParamSetter, kind: &IntParam, izq: f32, filas: [(i32, i32); 3]) {
    for (i, (a, b)) in filas.into_iter().enumerate() {
        let y = 384.0 + 23.3 * i as f32;
        for (lado, k) in [(0, a), (1, b)] {
            let x = izq + 17.0 * lado as f32;
            if zona_foto(ui, &format!("sel{}-{k}", kind.name()), x + if lado == 0 { -22.0 } else { 22.0 }, y, 56.0, 22.0, "").clicked() {
                set_int(setter, kind, k);
            }
            if kind.value() == k {
                let d = if lado == 0 { -1.0 } else { 1.0 };
                let tri = vec![fp(x + 7.0 * d, y), fp(x - 5.0 * d, y - 8.0), fp(x - 5.0 * d, y + 8.0)];
                ui.painter().add(egui::Shape::convex_polygon(tri, Color32::from_rgb(255, 60, 70), Stroke::NONE));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn vista_foto(ui: &mut egui::Ui, ctx: &egui::Context, setter: &ParamSetter, p: &NordicoeParams, keys: &Keys, hub: &Arc<hub::Hub>, x0: f32, y0: f32) {
    use engine::MotorSel::{Organ, Piano, Sample};
    FOTO_ORIGEN.with(|o| o.set((x0 - 60.0 * foto_k(), y0 - 99.0 * foto_k())));
    let sk = skin::obtener(ctx);
    for (s, origen, a, b) in [(&sk.foto_izq, 0.0, 0.0, CORTE), (&sk.foto_izq, 0.0, CORTE + CORRIDO, 1288.0), (&sk.foto_der, 1288.0, 1288.0, 2576.0)] {
        skin::imagen_parte(ui.painter(), s, Rect::from_min_max(fp(a, 0.0), fp_sin_correr(if b <= CORTE { b } else { b - CORRIDO }, 639.0)), (a - origen) / 1288.0, (b - origen) / 1288.0, 0.0, 1.0, Color32::WHITE);
    }

    // Fichas y tacos apoyados sobre el borde trasero de la chapa, ubicados como en el Nord.
    // Apoyados sobre el filo: el labio de la chapa arranca 2 unidades por encima del cuerpo.
    let borde = 99.0 - (if es_rack() { 46.0 } else { CONTROLES_Y + 2.0 }) / foto_k();
    // Una ficha justo encima de cada rótulo: HEADPHONES, LEFT OUT, RIGHT OUT, CONTROL PEDAL y MONITOR IN.
    for x in [117.0, 196.0, 272.0, 351.0, 423.0] {
        skin::imagen(ui.painter(), &sk.ficha, Rect::from_min_max(fp_sin_correr(x - 22.0, borde - 18.0), fp_sin_correr(x + 22.0, borde)), Color32::WHITE);
    }
    // Los tornillos del render que caen en el borde del recorte salen cortados: se tapan con uno entero.
    for x in TORNILLOS {
        skin::imagen(ui.painter(), &sk.tornillo, Rect::from_center_size(fp(x, 80.0), vec2(28.0, 28.0) * foto_k()), Color32::from_gray(105));
    }
    // Los dos tacos de goma (el render trae uno solo), simétricos respecto del centro del mueble.
    const IZQUIERDO: f32 = 680.0; // como en el Nord: después de MONITOR IN, sin tapar ninguna ficha
    // Se miden contra el mueble entero que se está dibujando: en MINI `diseno()` es el de la ventana chica.
    let medio = diseno_completo().0 / 2.0;
    let centro = (medio - fp(0.0, 0.0).x) / foto_k();
    for cx in [IZQUIERDO, 2.0 * centro - IZQUIERDO] {
        skin::imagen(ui.painter(), &sk.foto_taco, Rect::from_min_max(fp_sin_correr(cx - 61.0, borde - 40.5), fp_sin_correr(cx + 61.0, borde)), Color32::WHITE);
    }

    // Tacos chicos del borde: solo uno cerca de cada punta (al lado de los soportes van las fichas y se pisaban).
    let y = fp(0.0, borde).y;
    for d in [-(medio - 14.0 - 69.0), medio - 14.0 - 69.0] {
        skin::imagen(ui.painter(), &sk.taquito, Rect::from_min_max(pos2(medio + d - 12.5, y - 9.5), pos2(medio + d + 12.5, y + 1.0)), Color32::WHITE);
    }

    // Los rótulos de la derecha del borde de atrás, con su conector encima, a las distancias del render que marcó
    // Matías (se miden desde la punta derecha de la chapa).
    if !es_rack() {
        let punta = medio + diseno_completo().0 / 2.0 - 14.0 - 51.0;
        for (texto, desde, ancho) in [("AC IN", 560.0, 34.0), ("POWER ON/OFF", 405.0, 52.0)] {
            let x = punta - desde;
            skin::imagen(ui.painter(), &sk.ficha, Rect::from_min_max(pos2(x - ancho / 2.0, y - 13.0), pos2(x + ancho / 2.0, y + 1.0)), Color32::WHITE);
            ui.painter().text(pos2(x, y + 31.0), Align2::CENTER_CENTER, texto, skin::f_titulo(14.0), Color32::from_rgb(246, 232, 226));
        }
    }

    // ── izquierda: volumen, modelo de órgano y Leslie ──
    knob_foto(ui, setter, &p.gain, 117.0, 187.0, 28.0, 0.0);
    let modelo = zona_foto(ui, "modelo", 119.0, 366.0, 72.0, 36.0, "ORGAN MODEL: B3 propio / biblioteca · clic derecho: RACK FX");
    if modelo.secondary_clicked() {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 6_i32));
    }
    if modelo.clicked() {
        if p.organ_sf2.value() {
            set_bool(setter, &p.organ_sf2, false);
            fijar_foco(ctx, None);
            fijar_expandido(ctx, false);
        } else {
            abrir_lista(ctx, setter, p, Organ);
        }
    }
    let giro = p.rotary.value();
    if zona_foto(ui, "rot-modo", 125.0, 474.0, 72.0, 36.0, "ROTARY: parado → lento → rápido").clicked() {
        set_enum(setter, &p.rotary, match giro { RotaryChoice::Stop => RotaryChoice::Slow, RotaryChoice::Slow => RotaryChoice::Fast, _ => RotaryChoice::Stop });
    }
    if zona_foto(ui, "rot-on", 125.0, 580.0, 72.0, 36.0, "ROTARY ON / OFF").clicked() {
        set_enum(setter, &p.rotary, if giro == RotaryChoice::Off { RotaryChoice::Slow } else { RotaryChoice::Off });
    }
    for (v, y, nombre) in [(RotaryChoice::Stop, 439.0, "rot-stop"), (RotaryChoice::Fast, 520.0, "rot-fast"), (RotaryChoice::Slow, 544.0, "rot-slow")] {
        if zona_foto(ui, nombre, 135.0, y, 92.0, 22.0, "ROTARY: elegir esta velocidad").clicked() {
            set_enum(setter, &p.rotary, v);
        }
    }
    led_foto(ui, 96.0, 439.0, giro == RotaryChoice::Stop, 0);
    led_foto(ui, 96.0, 520.0, giro == RotaryChoice::Fast, 3);
    led_foto(ui, 96.0, 544.0, giro == RotaryChoice::Slow, 1);

    // ── órgano ──
    knob_foto(ui, setter, &p.organ_level, 241.0, 188.0, 28.0, 0.0);
    canal_foto(ui, setter, p, Organ, (319.0, 152.0), (352.0, 189.0), (238.0, 291.0), (238.0, 409.0), (209.0, 327.0));
    led_foto(ui, 209.0, 350.0, false, 0);
    led_foto(ui, 423.0, 153.0, false, 0);
    led_foto(ui, 423.0, 226.0, false, 0);
    let barras = [&p.db16, &p.db5_3, &p.db8, &p.db4, &p.db2_2_3, &p.db2, &p.db1_3_5, &p.db1_1_3, &p.db1];
    for (k, b) in barras.iter().enumerate() {
        tirador_foto(ui, setter, b, k);
    }
    let actual = barras_actuales(p);
    let usuario = *user_regs().lock().unwrap();
    let pag = pagina_user(ctx);
    let registro = |i: usize| if i >= 9 { usuario[pag * 3 + i - 9] } else { ORGAN_PRESETS[i].1 };
    let puesto = (0..ORGAN_PRESETS.len()).find(|&i| registro(i) == actual);
    let id_grab = egui::Id::new(ID_USER_GRABANDO);
    let grabando: i32 = ctx.data(|d| d.get_temp(id_grab)).unwrap_or(-1);
    let titila = (ui.input(|i| i.time) * 3.0) as i64 % 2 == 0;
    let ayuda = format!("PRESET: siguiente registración (puesta: {}). Clic derecho: la anterior.", puesto.map_or("ninguna", |i| ORGAN_PRESETS[i].0));
    let boton = zona_foto(ui, "preset", 238.0, 552.0, 72.0, 36.0, &ayuda);
    if boton.clicked() || boton.secondary_clicked() {
        let n = ORGAN_PRESETS.len();
        let paso = if boton.clicked() { 1 } else { n - 1 };
        let i = puesto.map_or(1, |i| (i + paso) % n);
        for (param, v) in barras.iter().zip(registro(i)) {
            set_f(setter, param, v);
        }
        aplicar_extras(setter, p, i);
    }
    if zona_foto(ui, "copiar", 238.0, 588.0, 90.0, 24.0, "COPY TO PRESET: elige USER 1, 2 o 3 (otro clic pasa al siguiente y después cancela). Acomodá las barras y apretá STORE.").clicked() {
        let n = match grabando { 0 => 1, 1 => 2, 2 => -1, _ => 0 };
        ctx.data_mut(|d| d.insert_temp(id_grab, n));
    }
    if (0..3).contains(&grabando) {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
        ui.painter().text(fp(262.0, 516.0), Align2::LEFT_CENTER, format!("U{}", grabando + 1), skin::f_px_b(9.0), Color32::from_rgb(255, 214, 90));
    }
    led_foto(ui, 209.0, 516.0, if (0..3).contains(&grabando) { titila } else { puesto.is_some() }, 0);

    // vibrato y percusión
    let modos = [(VibMode::V2, 0, 0), (VibMode::C1, 0, 1), (VibMode::V1, 0, 2), (VibMode::C2, 1, 0), (VibMode::V3, 1, 1), (VibMode::C3, 1, 2)];
    if zona_foto(ui, "vib-modo", 555.0, 196.0, 40.0, 74.0, "VIBRATO / CHORUS: V1 → C1 → V2 → C2 → V3 → C3").clicked() {
        let orden = [VibMode::V1, VibMode::C1, VibMode::V2, VibMode::C2, VibMode::V3, VibMode::C3];
        let i = orden.iter().position(|m| *m == p.vib_mode.value()).unwrap_or(0);
        set_enum(setter, &p.vib_mode, orden[(i + 1) % 6]);
    }
    for (modo, lado, fila) in modos {
        if zona_foto(ui, &format!("vib{lado}{fila}"), 603.0 + 39.0 * lado as f32, 172.0 + 23.5 * fila as f32, 36.0, 22.0, "").clicked() {
            set_enum(setter, &p.vib_mode, modo);
        }
        let (x, y) = (614.0 + 17.0 * lado as f32, 172.0 + 23.5 * fila as f32);
        let d = if lado == 0 { -1.0 } else { 1.0 };
        if p.vib_mode.value() == modo {
            let tri = vec![fp(x + 7.0 * d, y), fp(x - 5.0 * d, y - 8.0), fp(x - 5.0 * d, y + 8.0)];
            ui.painter().add(egui::Shape::convex_polygon(tri, Color32::from_rgb(255, 60, 70), Stroke::NONE));
        }
    }
    if zona_foto(ui, "vib-on", 712.0, 209.0, 76.0, 38.0, "Vibrato / chorus ON / OFF").clicked() {
        alternar(setter, &p.vib_on);
    }
    led_foto(ui, 699.0, 174.0, p.vib_on.value(), 0);
    if zona_foto(ui, "perc-fast", 820.0, 209.0, 76.0, 38.0, "Percusión rápida").clicked() {
        alternar(setter, &p.perc_fast);
    }
    if zona_foto(ui, "perc-soft", 815.0, 151.0, 76.0, 22.0, "Percusión suave").clicked() {
        alternar(setter, &p.perc_soft);
    }
    if zona_foto(ui, "perc-3", 896.0, 209.0, 76.0, 38.0, "Percusión: tercera / segunda armónica").clicked() {
        alternar(setter, &p.perc_third);
    }
    if zona_foto(ui, "perc-on", 983.0, 209.0, 76.0, 38.0, "Percusión ON / OFF").clicked() {
        alternar(setter, &p.perc_on);
    }
    led_foto(ui, 790.0, 151.0, p.perc_soft.value(), 0);
    led_foto(ui, 790.0, 174.0, p.perc_fast.value(), 3);
    led_foto(ui, 864.0, 174.0, p.perc_third.value(), 3);
    led_foto(ui, 971.0, 174.0, p.perc_on.value(), 0);

    // ── programa ──
    let id_prog = egui::Id::new("nordicoe-prog-activo");
    let activo = ctx.data(|d| d.get_temp::<i32>(id_prog)).unwrap_or(-1);
    let store = zona_foto(ui, "store", 1146.0, 175.0, 76.0, 38.0, "STORE mantenido: bancos USER. Clic corto: guarda el preset (o el USER que estés grabando)");
    if store_corto(ctx, &store) {
        match grabando {
            0..=2 => {
                user_guardar(grabando as usize + 3 * pagina_user(ctx), barras_actuales(p));
                ctx.data_mut(|d| d.insert_temp(id_grab, -1_i32));
            }
            _ if foco_crudo(ctx) == 3 => {
                let nombre: String = ctx.data(|d| d.get_temp::<String>(egui::Id::new(ID_NOMBRE_PRESET))).unwrap_or_default();
                let dir = dir_presets(hub);
                let n = if nombre.trim().is_empty() { format!("Preset {}", listar_presets(&dir).len() + 1) } else { nombre };
                let _ = guardar_preset(p, &dir, &n);
            }
            _ => {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 3_i32));
                fijar_expandido(ctx, true);
            }
        }
    }
    if zona_foto(ui, "live", 1135.0, 564.0, 76.0, 38.0, "LOAD: tus presets (otra vez cierra)").clicked() {
        let abierta = foco_crudo(ctx) == 3;
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), if abierta { -1_i32 } else { 3_i32 }));
        fijar_expandido(ctx, !abierta);
    }
    led_foto(ui, 1118.0, 140.0, if grabando >= 0 { titila } else { foco_crudo(ctx) == 3 }, 0);
    let partes = [SplitChoice::Off, SplitChoice::C3, SplitChoice::F3, SplitChoice::C4, SplitChoice::F4, SplitChoice::C5, SplitChoice::F5];
    if zona_foto(ui, "split", 1252.0, 175.0, 76.0, 38.0, "KBD SPLIT: OFF → C3 → … → F5").clicked() {
        let i = partes.iter().position(|v| *v == p.kb_split.value()).unwrap_or(0);
        pulsar_split(ctx, setter, p, partes[(i + 1) % partes.len()]);
    }
    led_foto(ui, 1220.0, 140.0, opcion_split::habilitado() && p.kb_split.value() != SplitChoice::Off, 0);
    led_foto(ui, 1217.0, 210.0, false, 0);
    knob_valor(ui, ctx, setter, p, hub);

    // se tapa la pantalla dibujada en el render y va la nuestra, un poco más chica
    ui.painter().rect_filled(Rect::from_min_max(fp(1113.0, 232.0), fp(1394.0, 375.0)), 3.0, Color32::from_rgb(14, 15, 18));
    let pantalla = Rect::from_min_max(fp(1122.0, 236.0), fp(1385.0, 372.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(pantalla), |ui| display(ui, p, hub, setter, pantalla.width(), pantalla.height()));
    // El instrumento puede ir en una capa propia achicada, donde `rect_contains_pointer` no lo reconoce: se lleva
    // el puntero a las coordenadas de la capa y se compara a mano.
    let pos = ui.input(|i| i.pointer.interact_pos());
    let capa = ui.ctx().layer_transform_from_global(ui.layer_id());
    let encima = FOTO_SAL.with(|s| s.get()) != 2 && modo_grande(ctx).is_none() && pos.is_some_and(|q| {
        let q = capa.map_or(q, |t| t * q);
        pantalla.contains(q) && ui.clip_rect().contains(q)
    });
    if capa_abierta(ctx).is_none() && encima && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
        fijar_expandido(ctx, false);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), FOCO_INICIO));
    }

    let secundarios = ["clic derecho: ajustes", "clic derecho: editar el sonido", "clic derecho: INIT", "clic derecho: presets"];
    for k in 0..4 {
        let x = 1135.5 + 81.5 * k as f32;
        let resp = zona_foto(ui, &format!("prog{k}"), x, 464.0, 76.0, 38.0, &format!("PROGRAMA {}: {} · {}", k + 1, PROGRAM_NAMES[k], secundarios[k]));
        if resp.clicked() {
            apply_program(setter, p, k + 1);
            ctx.data_mut(|d| d.insert_temp(id_prog, k as i32 + 1));
        }
        if resp.secondary_clicked() {
            match k {
                0 => ctx.data_mut(|d| d.insert_temp(egui::Id::new("nordicoe-menu"), true)),
                1 => ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 4_i32)),
                2 => {
                    inicializar_todo(setter, p);
                    ctx.data_mut(|d| d.insert_temp(id_prog, -1_i32));
                }
                _ => {
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 3_i32));
                    fijar_expandido(ctx, true);
                }
            }
        }
        led_foto(ui, 1126.0 + 81.6 * k as f32, 428.0, activo == k as i32 + 1, 0);
    }
    for (x, d, nombre) in [(1230.0, -1, "pag-"), (1288.0, 1, "pag+")] {
        if zona_foto(ui, nombre, x, 566.0, 38.0, 72.0, "PAGE: página de sonidos USER").clicked() {
            let nueva = (pagina_user(ctx) as i32 + d).rem_euclid(3);
            ctx.data_mut(|m| m.insert_temp(egui::Id::new(ID_USER_PAG), nueva));
        }
    }
    if zona_foto(ui, "menu", 1380.0, 564.0, 76.0, 38.0, "MENU: ajustes").clicked() {
        let id = egui::Id::new("nordicoe-menu");
        let abierto = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        ctx.data_mut(|d| d.insert_temp(id, !abierto));
    }
    led_foto(ui, 1103.0, 528.0, foco_crudo(ctx) == 3, 0);
    led_foto(ui, 1103.0, 599.0, false, 0);

    // ── sample synth ──
    knob_foto(ui, setter, &p.strings_level, 1487.0, 189.0, 28.0, -35.0);
    canal_foto(ui, setter, p, Sample, (1563.0, 153.0), (1597.0, 191.0), (1488.0, 293.0), (1488.0, 412.0), (1458.0, 329.0));
    led_foto(ui, 1458.0, 353.0, false, 0);
    for k in 0..3 {
        numero_foto(ui, 1457.0 + 30.0 * k as f32, 500.0, k, false);
    }
    // ATTACK y RELEASE actúan sobre lo que está sonando: biblioteca, synth o cuerdas propias
    let (atq, rel) = if p.sample_sf2.value() {
        (&p.ss_att, &p.ss_dr)
    } else if p.strings_sel.value() == StringsChoice::Synth {
        (&p.sy_aatt, &p.sy_arel)
    } else {
        (&p.st_attack, &p.st_release)
    };
    knob_foto(ui, setter, atq, 1596.0, 300.0, 27.0, 0.0);
    knob_foto(ui, setter, rel, 1596.0, 422.0, 27.0, 0.0);
    if zona_foto(ui, "filtro", 1488.0, 546.0, 72.0, 36.0, "Editar el sonido del sample / synth").clicked()
        || zona_foto(ui, "samp-info", 1488.0, 443.0, 90.0, 22.0, "Editar el sonido del sample / synth").clicked()
    {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 4_i32));
    }
    let r = ui.interact(Rect::from_center_size(fp(1595.0, 548.0), vec2(60.0, 60.0) * foto_k()), egui::Id::new(("foto", FOTO_SAL.with(|s| s.get()), "s-select")), Sense::click_and_drag());
    let (sonido, banco) = gesto_select(ui, &r);
    if sonido != 0 || banco != 0 {
        recordar_motor(ctx, Sample);
    }
    let pasos = girar_select(ui, r.id, sonido + banco);
    girar_tapa(ui, 1595.0, 548.0, 27.0, (pasos as f32 * 24.0).to_radians());
    r.on_hover_text("SAMPLE SELECT: girar (arrastrar o rueda) pasa de sonido; clic pasa de banco (clic derecho: el anterior). Sin biblioteca, el clic recorre ENSEMBLE → SYNTH → CHOIR → ORCHESTRA. LIST abre la lista.");
    if !p.sample_sf2.value() && sonido == 0 && banco != 0 {
        let tipos = [StringsChoice::Ensemble, StringsChoice::Synth, StringsChoice::Choir, StringsChoice::Orchestra];
        let i = tipos.iter().position(|t| *t == p.strings_sel.value()).unwrap_or(0);
        aplicar_tipo(setter, p, tipos[(i as i32 + banco).rem_euclid(4) as usize]);
    } else if sonido != 0 || banco != 0 {
        pasar_sonido(ctx, hub, Sample, sonido, banco);
    }
    cartel_sonido(ui, Sample, fp(1543.0, 490.0), 205.0 * foto_k());
    let lista = zona_foto(ui, "s-list", 1594.0, 593.0, 46.0, 22.0, "LIST: biblioteca · clic derecho: sonido propio");
    if lista.clicked() {
        abrir_lista(ctx, setter, p, Sample);
    }
    if lista.secondary_clicked() {
        set_bool(setter, &p.sample_sf2, false);
        fijar_foco(ctx, None);
        fijar_expandido(ctx, false);
    }

    // ── efectos ──
    knob_foto(ui, setter, &p.eq_bass, 1722.0, 185.0, 27.0, 0.0);
    knob_foto(ui, setter, &p.drv_tone, 1853.0, 185.0, 27.0, 0.0);
    knob_foto(ui, setter, &p.auto_gain, 1981.0, 185.0, 27.0, 0.0);
    knob_foto(ui, setter, &p.eq_treble, 2107.0, 185.0, 27.0, 0.0);
    for x in [2185.0, 2226.0, 2269.0] {
        led_foto(ui, x, 152.0, false, 0);
    }

    knob_foto(ui, setter, &p.fx1_rate, 1722.0, 317.0, 27.0, 0.0);
    selector_foto(ui, setter, &p.fx1_kind, 1714.0, [(0, 1), (3, 4), (2, 5)]);
    if zona_foto(ui, "fx1-tipo", 1722.0, 468.0, 72.0, 36.0, "EFFECT 1: siguiente tipo").clicked() {
        set_int(setter, &p.fx1_kind, (p.fx1_kind.value() + 1) % 6);
    }
    if zona_foto(ui, "ctrlped", 1725.0, 505.0, 90.0, 22.0, "CTRLPED").clicked() {
        alternar(setter, &p.fx1_ctrl);
    }
    led_foto(ui, 1690.0, 505.0, p.fx1_ctrl.value(), 0);
    fuente_foto(ui, setter, &p.fx1_on, &p.fx1_src, [1677.0, 1721.0, 1760.0], 1722.0);

    knob_foto(ui, setter, &p.fx2_rate, 1850.0, 317.0, 27.0, 0.0);
    selector_foto(ui, setter, &p.fx2_kind, 1842.0, [(0, 3), (2, 4), (1, 5)]);
    if zona_foto(ui, "fx2-tipo", 1850.0, 468.0, 72.0, 36.0, "EFFECT 2: siguiente tipo").clicked() {
        set_int(setter, &p.fx2_kind, (p.fx2_kind.value() + 1) % 6);
    }
    if zona_foto(ui, "deep", 1845.0, 505.0, 80.0, 22.0, "DEEP").clicked() {
        alternar(setter, &p.fx2_deep);
    }
    led_foto(ui, 1817.0, 505.0, p.fx2_deep.value(), 3);
    fuente_foto(ui, setter, &p.fx2_on, &p.fx2_src, [1805.0, 1849.0, 1888.0], 1851.0);

    knob_foto(ui, setter, &p.drv_drive, 1978.0, 317.0, 27.0, 0.0);
    led_foto(ui, 1930.0, 360.0, p.drv_on.value(), 1);
    for (k, y) in [(0, 387.0), (1, 409.0), (2, 433.0)] {
        if zona_foto(ui, &format!("amp{k}"), 1955.0, y, 56.0, 22.0, "Tipo de ampli").clicked() {
            set_int(setter, &p.amp_kind, k);
        }
        led_foto(ui, 1975.0, y, p.amp_kind.value() == k, 0);
    }
    for (b, y, nombre) in [(&p.amp_rot, 398.0, "rotary-amp"), (&p.amp_comp, 421.0, "comp")] {
        if zona_foto(ui, nombre, 2007.0, y, 46.0, 20.0, "").clicked() {
            alternar(setter, b);
        }
        if b.value() {
            ui.painter().rect_stroke(Rect::from_center_size(fp(2007.0, y), vec2(48.0, 19.0) * foto_k()), 3.0, Stroke::new(1.5_f32, Color32::from_rgb(255, 60, 70)), egui::StrokeKind::Outside);
        }
    }
    if zona_foto(ui, "amp-sig", 1975.0, 468.0, 72.0, 36.0, "Siguiente ampli").clicked() {
        set_int(setter, &p.amp_kind, (p.amp_kind.value() + 1) % 3);
    }
    fuente_foto(ui, setter, &p.drv_on, &p.amp_src, [1933.0, 1977.0, 2016.0], 1979.0);

    knob_foto(ui, setter, &p.delay_mix, 2105.0, 317.0, 27.0, 0.0);
    let niveles = [0.25f32, 0.45, 0.65];
    let fb = p.delay_feedback.value();
    let nivel = niveles.iter().enumerate().min_by(|a, b| (a.1 - fb).abs().total_cmp(&(b.1 - fb).abs())).map(|(i, _)| i).unwrap_or(0);
    if zona_foto(ui, "feedback", 2126.0, 401.0, 70.0, 34.0, &format!("FEEDBACK: nivel {}", nivel + 1)).clicked() {
        set_f(setter, &p.delay_feedback, niveles[(nivel + 1) % 3]);
    }
    for k in 0..3 {
        numero_foto(ui, 2062.0, 384.0 + 20.0 * k as f32, k, nivel == k);
    }
    let ahora = ui.input(|i| i.time);
    led_foto(ui, 2081.0, 445.0, (ahora % p.delay_time.value().max(0.05) as f64) < 0.09, 0);
    if zona_foto(ui, "tap", 2112.0, 482.0, 70.0, 34.0, "TEMPO TAP").clicked() {
        let id = egui::Id::new("nordicoe-tap");
        let mut taps: Vec<f64> = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        if taps.last().is_some_and(|t| ahora - t > 2.0) {
            taps.clear();
        }
        taps.push(ahora);
        if taps.len() > 5 {
            taps.remove(0);
        }
        if taps.len() >= 2 {
            let media = (taps[taps.len() - 1] - taps[0]) / (taps.len() - 1) as f64;
            set_f(setter, &p.delay_time, media.clamp(0.05, 1.0) as f32);
        }
        ctx.data_mut(|d| d.insert_temp(id, taps));
    }
    if zona_foto(ui, "pingpong", 2105.0, 505.0, 90.0, 30.0, "PING PONG").clicked() {
        alternar(setter, &p.delay_pp);
    }
    led_foto(ui, 2062.0, 492.0, p.delay_pp.value(), 3);
    fuente_foto(ui, setter, &p.delay_on, &p.delay_src, [2062.0, 2105.0, 2144.0], 2108.0);

    knob_foto(ui, setter, &p.rev_mix, 2236.0, 317.0, 27.0, 0.0);
    for (k, y) in [(2, 399.0), (1, 423.0), (0, 446.0)] {
        if zona_foto(ui, &format!("rev{k}"), 2230.0, y, 90.0, 22.0, "Tipo de reverb").clicked() {
            set_int(setter, &p.rev_tipo, k);
        }
        led_foto(ui, 2203.0, y, p.rev_tipo.value() == k, 0);
    }
    if zona_foto(ui, "rev-sig", 2236.0, 481.0, 72.0, 36.0, "Siguiente tipo de reverb").clicked() {
        let v = p.rev_tipo.value();
        set_int(setter, &p.rev_tipo, if v == 0 { 2 } else { v - 1 });
    }
    if zona_foto(ui, "bright", 2232.0, 516.0, 90.0, 22.0, "BRIGHT").clicked() {
        alternar(setter, &p.rev_bright);
    }
    led_foto(ui, 2203.0, 516.0, p.rev_bright.value(), 3);
    if zona_foto(ui, "rev-on", 2245.0, 573.0, 76.0, 36.0, "Reverb ON / OFF").clicked() {
        alternar(setter, &p.rev_on);
    }
    led_foto(ui, 2194.0, 583.0, p.rev_on.value(), 0);
    if zona_foto(ui, "panic", 2242.0, 601.0, 80.0, 20.0, "PANIC: corta todas las notas").clicked() {
        keys.panic.store(true, Ordering::Relaxed);
    }

    // ── piano ──
    knob_foto(ui, setter, &p.piano_level, 2357.0, 188.0, 28.0, 0.0);
    canal_foto(ui, setter, p, Piano, (2434.0, 153.0), (2467.0, 190.0), (2358.0, 291.0), (2358.0, 409.0), (2327.0, 326.0));
    led_foto(ui, 2327.0, 349.0, false, 0);
    // BRT / MID / SOFT: el brillo del piano
    let brillo = p.pn_bright.value();
    let puesto_b = if brillo > 0.67 { 0 } else if brillo > 0.33 { 1 } else { 2 };
    for (i, (y, v)) in [(300.0, 0.85), (322.0, 0.5), (345.0, 0.15)].into_iter().enumerate() {
        if zona_foto(ui, &format!("brillo{i}"), 2470.0, y, 90.0, 22.0, "Brillo del piano").clicked() {
            set_f(setter, &p.pn_bright, v);
        }
        led_foto(ui, 2435.0, y, puesto_b == i, 0);
    }
    let tipo = zona_foto(ui, "piano-tipo", 2466.0, 380.0, 72.0, 36.0, &format!("Tipo de piano: {} · clic derecho: Rhodes / Wurlitzer", p.piano_sel));
    if tipo.clicked() {
        let v = match p.piano_sel.value() {
            PianoChoice::EPiano => PianoChoice::Clav,
            PianoChoice::Clav => PianoChoice::Upright,
            PianoChoice::Upright => PianoChoice::Grand,
            PianoChoice::Grand => PianoChoice::EPiano,
        };
        set_enum(setter, &p.piano_sel, v);
    }
    if tipo.secondary_clicked() {
        set_enum(setter, &p.piano_sel, PianoChoice::EPiano);
        set_enum(setter, &p.ep_kind, if p.ep_kind.value() == EpKind::Rhodes { EpKind::Wurlitzer } else { EpKind::Rhodes });
    }
    if zona_foto(ui, "softrel", 2470.0, 417.0, 90.0, 22.0, "Long release").clicked() {
        alternar(setter, &p.pn_long_release);
    }
    led_foto(ui, 2435.0, 417.0, p.pn_long_release.value(), 3);
    if zona_foto(ui, "stringres", 2470.0, 440.0, 90.0, 22.0, "Resonancia de cuerdas ON / OFF").clicked() {
        set_f(setter, &p.pn_string_res, if p.pn_string_res.value() > 0.001 { 0.0 } else { 0.5 });
    }
    led_foto(ui, 2435.0, 440.0, p.pn_string_res.value() > 0.001, 0);
    // KBD TOUCH: tres niveles de toque
    let toque = p.pn_touch.value();
    let nivel_t = if toque < 0.34 { 0 } else if toque < 0.67 { 1 } else { 2 };
    if zona_foto(ui, "touch", 2358.0, 544.0, 72.0, 36.0, &format!("KBD TOUCH: nivel {}", nivel_t + 1)).clicked() {
        set_f(setter, &p.pn_touch, [0.2, 0.5, 0.8][(nivel_t + 1) % 3]);
    }
    for k in 0..3 {
        numero_foto(ui, 2329.0 + 30.0 * k as f32, 497.0, k, nivel_t == k);
    }
    if zona_foto(ui, "piano-info", 2358.0, 438.0, 90.0, 22.0, "Editar el sonido del piano (decay, trémolo, filtro, efectos)").clicked() {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID_FOCO), 5_i32));
    }
    let r = ui.interact(Rect::from_center_size(fp(2467.0, 548.0), vec2(60.0, 60.0) * foto_k()), egui::Id::new(("foto", FOTO_SAL.with(|s| s.get()), "p-select")), Sense::click_and_drag());
    let (sonido, banco) = gesto_select(ui, &r);
    if sonido != 0 || banco != 0 {
        recordar_motor(ctx, Piano);
    }
    let pasos = girar_select(ui, r.id, sonido + banco);
    girar_tapa(ui, 2467.0, 548.0, 27.0, (pasos as f32 * 24.0).to_radians());
    r.on_hover_text("PIANO SELECT: girar (arrastrar o rueda) pasa de sonido; clic pasa de banco (clic derecho: el anterior). LIST abre la lista.");
    if sonido != 0 || banco != 0 {
        pasar_sonido(ctx, hub, Piano, sonido, banco);
    }
    cartel_sonido(ui, Piano, fp(2411.0, 490.0), 200.0 * foto_k());
    let lista = zona_foto(ui, "p-list", 2464.0, 593.0, 46.0, 22.0, "LIST: biblioteca · clic derecho: piano propio");
    if lista.clicked() {
        abrir_lista(ctx, setter, p, Piano);
    }
    if lista.secondary_clicked() {
        set_bool(setter, &p.piano_sf2, false);
        fijar_foco(ctx, None);
        fijar_expandido(ctx, false);
    }

}
