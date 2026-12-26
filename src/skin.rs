//! Aspecto de la interfaz: sprites recortados de los renders de Matías (con su transparencia) y las
//! fuentes del panel.
//!
//! Los PNG están en `assets/gui/` (generados por los scripts de `tools/gui_assets/`) y las fuentes en
//! `assets/fonts/` (ver ahí `licencias`: varias son de uso personal, hay que revisarlas antes de
//! distribuir el plugin). Todo va embebido en el plugin; las texturas se suben una sola vez al abrir
//! el editor.

use nih_plug_egui::egui::{self, pos2, vec2, Color32, ColorImage, Context, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, TextureHandle, TextureOptions, TextureWrapMode, Vec2};
use std::sync::Arc;

pub struct Sprite {
    pub tex: TextureHandle,
}

impl Sprite {
    pub fn size(&self) -> Vec2 {
        self.tex.size_vec2()
    }
}

/// El canto de arriba se funde sobre la chapa: `from_rgba_unmultiplied` premultiplica en luz lineal y
/// aviva los semitransparentes (quedaba una banda), así que se premultiplica en gamma.
fn ajustar(nombre: &str, mut img: ColorImage) -> ColorImage {
    if nombre == "labio_sup" || nombre.ends_with("_render") || nombre.starts_with("sombra_") || nombre.starts_with("costado_") || nombre == "chapa_render" || nombre == "presentacion" || nombre == "taquito" || nombre == "aro_master" || nombre.starts_with("led_") {
        for c in &mut img.pixels {
            let [r, g, b, a] = c.to_srgba_unmultiplied();
            let m = |v: u8| ((v as u16 * a as u16 + 127) / 255) as u8;
            *c = Color32::from_rgba_premultiplied(m(r), m(g), m(b), a);
        }
    }
    img
}

macro_rules! sprites {
    ($($campo:ident),* $(,)?) => {
        /// Todos los sprites de la interfaz.
        pub struct Skin {
            $(pub $campo: Sprite,)*
        }

        fn cargar_sprites(ctx: &Context) -> Skin {
            Skin {
                $($campo: Sprite {
                    tex: ctx.load_texture(
                        stringify!($campo),
                        ajustar(stringify!($campo), decodificar(include_bytes!(concat!("../assets/gui/", stringify!($campo), ".png")))),
                        TextureOptions::LINEAR,
                    ),
                },)*
            }
        }
    };
}

sprites!(
    knob,
    btn_gris,
    btn_negro,
    btn_negro_chico,
    led_rojo,
    led_amarillo,
    led_verde,
    led_azul,
    led_apagado,
    cap_blanca,
    cap_negra,
    cap_marron,
    pill_gris,
    pill_negro,
    pill_rojo,
    knob_48,
    knob_80,
    knob_160,
    knob_320,
    pill_negro_74,
    pill_negro_148,
    pill_negro_296,
    pill_gris_74,
    pill_gris_148,
    pill_gris_296,
    pill_rojo_74,
    pill_rojo_148,
    pill_rojo_296,
    pill_crema_74,
    pill_crema_148,
    pill_crema_296,
    pill_blanco_74,
    pill_blanco_148,
    pill_blanco_296,
    riel,
    teclado,
    teclado73,
    led_rojo_12,
    led_rojo_24,
    led_rojo_30,
    led_rojo_60,
    led_amarillo_12,
    led_amarillo_24,
    led_amarillo_30,
    led_amarillo_60,
    led_verde_12,
    led_verde_24,
    led_verde_30,
    led_verde_60,
    led_azul_12,
    led_azul_24,
    led_azul_30,
    led_azul_60,
    led_apagado_12,
    led_apagado_24,
    led_apagado_30,
    led_apagado_60,
    riel_x1,
    riel_x2,
    riel_x4,
    capa_marron_x1,
    capa_marron_x2,
    capa_marron_x4,
    capa_blanca_x1,
    capa_blanca_x2,
    capa_blanca_x4,
    capa_negra_x1,
    capa_negra_x2,
    capa_negra_x4,
    cap_marron_x1,
    cap_marron_x2,
    cap_marron_x4,
    cap_blanca_x1,
    cap_blanca_x2,
    cap_blanca_x4,
    cap_negra_x1,
    cap_negra_x2,
    cap_negra_x4,
    logo_220,
    logo_440,
    logo_880,
    extremo_izq,
    extremo_der,
    tapa_izq,
    tapa_der,
    labio_sup,
    toma_grande,
    toma_chica,
    tornillo,
    pill_sombra,
    pill_vert,
    aro_master,
    ficha,
    soporte,
    foto_izq,
    foto_der,
    foto_tira_blanca,
    foto_tira_negra,
    foto_tira_marron,
    foto_taco,
    foto_fichas,
    rack_izq,
    rack_der,
    sombra_tecla,
    sombra_cuello,
    chapa_render,
    electric,
    presentacion,
    acerca,
    costado_izq,
    costado_der,
    taquito,
);

impl Skin {
    /// LED (0 rojo, 1 amarillo, 2 verde, 3 azul, 4 apagado) en la resolución más cercana (por arriba) al tamaño real en pantalla.
    pub fn led_para(&self, color: u8, px: f32) -> &Sprite {
        let nivel = if px <= 12.0 { 0 } else if px <= 24.0 { 1 } else if px <= 30.0 { 2 } else { 3 };
        match (color, nivel) {
            (0, 0) => &self.led_rojo_12,
            (0, 1) => &self.led_rojo_24,
            (0, 2) => &self.led_rojo_30,
            (0, _) => &self.led_rojo_60,
            (1, 0) => &self.led_verde_12, // donde el panel pedía amarillo, va verde
            (1, 1) => &self.led_verde_24, // donde el panel pedía amarillo, va verde
            (1, 2) => &self.led_verde_30, // donde el panel pedía amarillo, va verde
            (1, _) => &self.led_verde_60, // donde el panel pedía amarillo, va verde
            (2, 0) => &self.led_verde_12,
            (2, 1) => &self.led_verde_24,
            (2, 2) => &self.led_verde_30,
            (2, _) => &self.led_verde_60,
            (3, 0) => &self.led_azul_12,
            (3, 1) => &self.led_azul_24,
            (3, 2) => &self.led_azul_30,
            (3, _) => &self.led_azul_60,
            (_, 0) => &self.led_apagado_12,
            (_, 1) => &self.led_apagado_24,
            (_, 2) => &self.led_apagado_30,
            _ => &self.led_apagado_60,
        }
    }

    /// Riel de las barras de órgano en la resolución más cercana (por arriba) al ancho real en pantalla.
    pub fn riel_para(&self, px: f32) -> &Sprite {
        if px <= 72.0 {
            &self.riel_x1
        } else if px <= 144.0 {
            &self.riel_x2
        } else {
            &self.riel_x4
        }
    }

    /// Capa de las barras de órgano (0 marrón, 1 blanca, 2 negra) en la resolución más cercana (por arriba) al ancho real en pantalla.
    pub fn cap_para(&self, color: u8, px: f32) -> &Sprite {
        let nivel = if px <= 66.0 { 0 } else if px <= 132.0 { 1 } else { 2 };
        match (color, nivel) {
            (0, 0) => &self.cap_marron_x1,
            (0, 1) => &self.cap_marron_x2,
            (0, _) => &self.cap_marron_x4,
            (1, 0) => &self.cap_blanca_x1,
            (1, 1) => &self.cap_blanca_x2,
            (1, _) => &self.cap_blanca_x4,
            (_, 0) => &self.cap_negra_x1,
            (_, 1) => &self.cap_negra_x2,
            _ => &self.cap_negra_x4,
        }
    }

    /// Capa del órgano estilo Nord (0 marrón, 1 blanca, 2 negra), según su ancho real en pantalla.
    pub fn capa_para(&self, color: u8, px: f32) -> &Sprite {
        let n = if px <= 41.0 { 0 } else if px <= 82.0 { 1 } else { 2 };
        [
            [&self.capa_marron_x1, &self.capa_marron_x2, &self.capa_marron_x4],
            [&self.capa_blanca_x1, &self.capa_blanca_x2, &self.capa_blanca_x4],
            [&self.capa_negra_x1, &self.capa_negra_x2, &self.capa_negra_x4],
        ][color.min(2) as usize][n]
    }

    /// Logo NORDICOe en la resolución más cercana (por arriba) al ancho real en pantalla.
    pub fn logo_para(&self, px: f32) -> &Sprite {
        if px <= 220.0 {
            &self.logo_220
        } else if px <= 440.0 {
            &self.logo_440
        } else {
            &self.logo_880
        }
    }

    /// Perilla en la resolución más cercana (por arriba) al tamaño real en pantalla: nunca se achica más de ~2×.
    pub fn knob_para(&self, px: f32) -> &Sprite {
        if px <= 48.0 {
            &self.knob_48
        } else if px <= 80.0 {
            &self.knob_80
        } else if px <= 160.0 {
            &self.knob_160
        } else {
            &self.knob_320
        }
    }

    /// Botón de pastilla (0 negro, 1 gris, 2 rojo, 3 crema, 4 blanco) en la resolución más cercana al ancho real en pantalla.
    pub fn pill_para(&self, estilo: u8, px: f32) -> &Sprite {
        let nivel = if px <= 74.0 { 0 } else if px <= 148.0 { 1 } else { 2 };
        match (estilo, nivel) {
            (0, 0) => &self.pill_negro_74,
            (0, 1) => &self.pill_negro_148,
            (0, _) => &self.pill_negro_296,
            (1, 0) => &self.pill_gris_74,
            (1, 1) => &self.pill_gris_148,
            (1, _) => &self.pill_gris_296,
            (2, 0) => &self.pill_rojo_74,
            (2, 1) => &self.pill_rojo_148,
            (2, _) => &self.pill_rojo_296,
            (3, 0) => &self.pill_crema_74,
            (3, 1) => &self.pill_crema_148,
            (3, _) => &self.pill_crema_296,
            (_, 0) => &self.pill_blanco_74,
            (_, 1) => &self.pill_blanco_148,
            _ => &self.pill_blanco_296,
        }
    }
}

/// Fuentes con nombre propio (las normales se reemplazan: `Proportional` pasa a ser DIN).
pub fn f_titulo(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("din_bold".into()))
}

pub fn f_cond(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("din_cond".into()))
}

pub fn f_display(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("display".into()))
}

pub fn f_marca(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("marca".into()))
}

pub fn f_digitos(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("digitos".into()))
}

/// Tipografías que se pueden probar en el LCD grande (editor y menú). Todas libres (OFL), salvo la DIN del propio instrumento.
/// (clave de la familia, nombre que se muestra, tamaño relativo: unas son más anchas que otras y hay que compensar)
pub const FUENTES_LCD: [(&str, &str, f32); 11] = [
    ("pixel", "PIXEL", 0.87),
    ("din_cond", "DIN CONDENSED", 1.0),
    ("lcd_rajdhani", "RAJDHANI", 1.08),
    ("lcd_barlow", "BARLOW COND.", 1.05),
    ("lcd_sharetech", "SHARE TECH MONO", 0.95),
    ("lcd_chakra", "CHAKRA PETCH", 0.95),
    ("lcd_plex", "IBM PLEX COND.", 1.0),
    ("lcd_michroma", "MICHROMA", 0.78),
    ("lcd_tomorrow", "TOMORROW", 0.95),
    ("lcd_titillium", "TITILLIUM", 1.0),
    ("lcd_audiowide", "AUDIOWIDE", 0.85),
];

static FUENTE_LCD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);

fn archivo_fuente_lcd() -> Option<std::path::PathBuf> {
    std::env::var("APPDATA").ok().map(|d| std::path::Path::new(&d).join("NORDICOe").join("lcd_fuente2.txt"))
}

/// Índice de la tipografía elegida para el LCD grande (se recuerda entre sesiones; `NORDICOE_FUENTE=n` lo fuerza).
pub fn fuente_lcd() -> usize {
    use std::sync::atomic::Ordering;
    let v = FUENTE_LCD.load(Ordering::Relaxed);
    if v != u8::MAX {
        return v as usize;
    }
    let n = std::env::var("NORDICOE_FUENTE")
        .ok()
        .and_then(|t| t.trim().parse::<usize>().ok())
        .or_else(|| archivo_fuente_lcd().and_then(|r| std::fs::read_to_string(r).ok()).and_then(|t| t.trim().parse::<usize>().ok()))
        .unwrap_or(0)
        .min(FUENTES_LCD.len() - 1);
    FUENTE_LCD.store(n as u8, Ordering::Relaxed);
    n
}

pub fn fijar_fuente_lcd(n: usize) {
    let n = n % FUENTES_LCD.len();
    FUENTE_LCD.store(n as u8, std::sync::atomic::Ordering::Relaxed);
    if let Some(r) = archivo_fuente_lcd() {
        let _ = std::fs::create_dir_all(r.parent().unwrap_or(std::path::Path::new(".")));
        let _ = std::fs::write(r, n.to_string());
    }
}

/// Letra de puntos de las pantallas; `tam` 10 = un píxel de la letra por píxel de la vista.
pub fn f_px(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("pixel".into()))
}

pub fn f_px_b(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("pixel_bold".into()))
}

/// Fuente del LCD grande, con el tamaño compensado según la tipografía elegida.
pub fn f_lcd(tam: f32) -> FontId {
    let (familia, _, k) = FUENTES_LCD[fuente_lcd()];
    FontId::new(tam * k, FontFamily::Name(familia.into()))
}

/// PNG → imagen de egui (acepta RGB y RGBA de 8 bits).
pub(crate) fn decodificar(bytes: &[u8]) -> ColorImage {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut lector = dec.read_info().expect("PNG ilegible");
    let mut buf = vec![0u8; lector.output_buffer_size().expect("tamaño del PNG")];
    let info = lector.next_frame(&mut buf).expect("PNG corrupto");
    let (w, h) = (info.width as usize, info.height as usize);
    match info.color_type {
        png::ColorType::Rgba => ColorImage::from_rgba_unmultiplied([w, h], &buf[..w * h * 4]),
        png::ColorType::Rgb => ColorImage::from_rgb([w, h], &buf[..w * h * 3]),
        otro => panic!("tipo de PNG no soportado: {otro:?}"),
    }
}

fn instalar_fuentes(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let fuentes: [(&str, &'static [u8]); 19] = [
        ("pixel", include_bytes!("../assets/fonts/lcd/ShareTechMono-Regular.ttf")),
        ("pixel_bold", include_bytes!("../assets/fonts/lcd/ShareTechMono-Regular.ttf")),
        ("din_medium", include_bytes!("../assets/fonts/lcd/TitilliumWeb-SemiBold.ttf")),
        ("din_bold", include_bytes!("../assets/fonts/lcd/TitilliumWeb-SemiBold.ttf")),
        ("din_cond", include_bytes!("../assets/fonts/lcd/BarlowCondensed-Medium.ttf")),
        ("din1451", include_bytes!("../assets/fonts/DIN1451-36breit.ttf")),
        ("eurostile", include_bytes!("../assets/fonts/lcd/Michroma-Regular.ttf")),
        ("subway", include_bytes!("../assets/fonts/lcd/ShareTechMono-Regular.ttf")),
        ("digit", include_bytes!("../assets/fonts/lcd/ShareTechMono-Regular.ttf")),
        ("helvcond", include_bytes!("../assets/fonts/lcd/BarlowCondensed-Medium.ttf")),
        ("lcd_rajdhani", include_bytes!("../assets/fonts/lcd/Rajdhani-Medium.ttf")),
        ("lcd_barlow", include_bytes!("../assets/fonts/lcd/BarlowCondensed-Medium.ttf")),
        ("lcd_sharetech", include_bytes!("../assets/fonts/lcd/ShareTechMono-Regular.ttf")),
        ("lcd_chakra", include_bytes!("../assets/fonts/lcd/ChakraPetch-Medium.ttf")),
        ("lcd_plex", include_bytes!("../assets/fonts/lcd/IBMPlexSansCondensed-Medium.ttf")),
        ("lcd_michroma", include_bytes!("../assets/fonts/lcd/Michroma-Regular.ttf")),
        ("lcd_tomorrow", include_bytes!("../assets/fonts/lcd/Tomorrow-Medium.ttf")),
        ("lcd_titillium", include_bytes!("../assets/fonts/lcd/TitilliumWeb-SemiBold.ttf")),
        ("lcd_audiowide", include_bytes!("../assets/fonts/lcd/Audiowide-Regular.ttf")),
    ];
    for (nombre, datos) in fuentes {
        f.font_data.insert(nombre.to_owned(), Arc::new(FontData::from_static(datos)));
    }
    // La familia normal pasa a DIN; las de egui quedan detrás para los símbolos que DIN no tiene.
    let base: Vec<String> = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let con_respaldo = |primera: &str| {
        let mut v = vec![primera.to_owned()];
        v.extend(base.iter().cloned());
        v
    };
    f.families.insert(FontFamily::Proportional, con_respaldo("din_medium"));
    for (familia, fuente) in [("din_bold", "helvcond"), ("din_cond", "helvcond"), ("pixel", "pixel"), ("pixel_bold", "pixel_bold"), ("display", "subway"), ("marca", "eurostile"), ("digitos", "digit"), ("din_ancha", "din1451"), ("lcd_rajdhani", "lcd_rajdhani"), ("lcd_barlow", "lcd_barlow"), ("lcd_sharetech", "lcd_sharetech"),
        ("lcd_chakra", "lcd_chakra"), ("lcd_plex", "lcd_plex"), ("lcd_michroma", "lcd_michroma"), ("lcd_tomorrow", "lcd_tomorrow"), ("lcd_titillium", "lcd_titillium"), ("lcd_audiowide", "lcd_audiowide")] {
        f.families.insert(FontFamily::Name(familia.into()), con_respaldo(fuente));
    }
    ctx.set_fonts(f);
}

fn id_skin() -> egui::Id {
    egui::Id::new("nordicoe-skin")
}

/// Sube las texturas y las fuentes. Se llama una vez al abrir el editor.
pub fn instalar(ctx: &Context) {
    instalar_fuentes(ctx);
    let skin = Arc::new(cargar_sprites(ctx));
    ctx.data_mut(|d| d.insert_temp(id_skin(), skin));
}

pub fn obtener(ctx: &Context) -> Arc<Skin> {
    if let Some(s) = ctx.data(|d| d.get_temp::<Arc<Skin>>(id_skin())) {
        return s;
    }
    instalar(ctx);
    ctx.data(|d| d.get_temp::<Arc<Skin>>(id_skin())).expect("skin recién instalada")
}

const UV_TODO: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Dibuja un sprite estirado a `rect`.
pub fn imagen(p: &egui::Painter, s: &Sprite, rect: Rect, tinte: Color32) {
    p.image(s.tex.id(), rect, UV_TODO, tinte);
}

/// Dibuja solo la franja horizontal `u0..u1` (0..1) del sprite, estirada a `rect` (para usar la tapa sin su hendidura).
pub fn imagen_parte(p: &egui::Painter, s: &Sprite, rect: Rect, u0: f32, u1: f32, v0: f32, v1: f32, tinte: Color32) {
    p.image(s.tex.id(), rect, Rect::from_min_max(pos2(u0, v0), pos2(u1, v1)), tinte);
}

/// Dibuja un sprite estirado a `rect` con **9 zonas**: las esquinas y los bordes conservan su grosor
/// (`borde_dst` px en pantalla, tomados de `borde_src` px del sprite) y solo se estira el centro.
/// Así un botón con marco grueso se puede achicar sin que el marco se coma el texto.
pub fn imagen_9(p: &egui::Painter, s: &Sprite, rect: Rect, borde_src: f32, borde_dst: f32, tinte: Color32) {
    let t = s.size();
    let b = borde_dst.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let (bu, bv) = (borde_src / t.x, borde_src / t.y);
    let xs = [rect.left(), rect.left() + b, rect.right() - b, rect.right()];
    let ys = [rect.top(), rect.top() + b, rect.bottom() - b, rect.bottom()];
    let us = [0.0, bu, 1.0 - bu, 1.0];
    let vs = [0.0, bv, 1.0 - bv, 1.0];
    let mut m = egui::Mesh::with_texture(s.tex.id());
    for j in 0..3 {
        for i in 0..3 {
            let destino = Rect::from_min_max(pos2(xs[i], ys[j]), pos2(xs[i + 1], ys[j + 1]));
            let uv = Rect::from_min_max(pos2(us[i], vs[j]), pos2(us[i + 1], vs[j + 1]));
            m.add_rect_with_uv(destino, uv, tinte);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Dibuja un sprite de tamaño `tam` centrado en `c`, girado `ang` radianes en sentido horario.
pub fn imagen_girada(p: &egui::Painter, s: &Sprite, c: Pos2, tam: Vec2, ang: f32, tinte: Color32) {
    let (sen, cos) = ang.sin_cos();
    let medio = tam / 2.0;
    let esquinas = [vec2(-medio.x, -medio.y), vec2(medio.x, -medio.y), vec2(medio.x, medio.y), vec2(-medio.x, medio.y)];
    let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let mut m = egui::Mesh::with_texture(s.tex.id());
    for (e, uv) in esquinas.iter().zip(uvs) {
        let r = vec2(e.x * cos - e.y * sen, e.x * sen + e.y * cos);
        m.vertices.push(egui::epaint::Vertex { pos: c + r, uv, color: tinte });
    }
    m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    p.add(egui::Shape::mesh(m));
}

/// Cubre `rect` repitiendo una textura (la chapa roja del chasis).
pub fn teselar(p: &egui::Painter, tex: &TextureHandle, rect: Rect, tinte: Color32) {
    let t = tex.size_vec2();
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(rect.width() / t.x, rect.height() / t.y));
    p.image(tex.id(), rect, uv, tinte);
}

/// La textura de chapa que se repite (se sube aparte porque necesita `Repeat`).
pub fn chapa(ctx: &Context) -> TextureHandle {
    let id = egui::Id::new("nordicoe-chapa");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let img = decodificar(include_bytes!("../assets/gui/chapa_cuerpo.png"));
    let t = ctx.load_texture("chapa_roja", img, TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::LINEAR });
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// El logo achicado al ancho exacto en píxeles de pantalla (promedio por área): a 1:1 sale tan nítido como el resto.
pub fn logo_exacto(ctx: &Context, ancho: usize) -> TextureHandle {
    let ancho = ancho.clamp(16, 880);
    let id = egui::Id::new(("logo-exacto", ancho));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let origen = decodificar(include_bytes!("../assets/gui/logo_880.png"));
    let [ow, oh] = origen.size;
    let alto = (ancho * oh + ow / 2) / ow;
    let (paso_x, paso_y) = (ow as f32 / ancho as f32, oh as f32 / alto as f32);
    let mut pixels = Vec::with_capacity(ancho * alto);
    for y in 0..alto {
        let (y0, y1) = (y as f32 * paso_y, (y + 1) as f32 * paso_y);
        for x in 0..ancho {
            let (x0, x1) = (x as f32 * paso_x, (x + 1) as f32 * paso_x);
            let (mut suma, mut area) = ([0.0f32; 4], 0.0f32);
            for sy in y0 as usize..(y1.ceil() as usize).min(oh) {
                let fy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
                for sx in x0 as usize..(x1.ceil() as usize).min(ow) {
                    let f = fy * (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                    for (s, v) in suma.iter_mut().zip(origen.pixels[sy * ow + sx].to_array()) {
                        *s += f32::from(v) * f;
                    }
                    area += f;
                }
            }
            let [r, g, b, a] = suma.map(|v| (v / area.max(1e-6)).round() as u8);
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    let t = ctx.load_texture("logo_exacto", ColorImage { size: [ancho, alto], pixels }, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}
