//! F12: guarda en el Escritorio una foto de la ventana tal como se ve, para marcar correcciones encima.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

type H = *mut c_void;
#[repr(C)]
#[derive(Default)]
struct Rect { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)]
struct Punto { x: i32, y: i32 }
#[repr(C)]
struct Cabecera { tam: u32, ancho: i32, alto: i32, planos: u16, bits: u16, compresion: u32, imagen: u32, ppx: i32, ppy: i32, usados: u32, importantes: u32 }

#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(tecla: i32) -> i16;
    fn GetForegroundWindow() -> H;
    fn GetWindowThreadProcessId(v: H, pid: *mut u32) -> u32;
    fn GetClientRect(v: H, r: *mut Rect) -> i32;
    fn ClientToScreen(v: H, p: *mut Punto) -> i32;
    fn GetDC(v: H) -> H;
    fn ReleaseDC(v: H, dc: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: H) -> H;
    fn CreateCompatibleBitmap(dc: H, ancho: i32, alto: i32) -> H;
    fn SelectObject(dc: H, o: H) -> H;
    fn BitBlt(dst: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, op: u32) -> i32;
    fn GetDIBits(dc: H, bmp: H, desde: u32, lineas: u32, bits: *mut u8, info: *mut Cabecera, uso: u32) -> i32;
    fn DeleteObject(o: H) -> i32;
    fn DeleteDC(dc: H) -> i32;
}

const VK_F12: i32 = 0x7B;
const SRCCOPY: u32 = 0x00CC_0020;

/// Llamar una vez por cuadro. Devuelve el nombre del archivo cuando se acaba de sacar una captura.
pub fn revisar_f12() -> Option<String> {
    static APRETADA: AtomicBool = AtomicBool::new(false);
    // Se lee el teclado directo: la ventana del plugin no siempre recibe las teclas de función.
    let abajo = unsafe { GetAsyncKeyState(VK_F12) } < 0;
    if APRETADA.swap(abajo, Ordering::Relaxed) || !abajo {
        return None;
    }
    let (ancho, alto, rgb) = unsafe { foto()? };
    let carpeta = std::path::PathBuf::from(std::env::var_os("USERPROFILE")?).join("Desktop");
    let ruta = (1..1000).map(|n| carpeta.join(format!("NORDICOe_captura_{n}.png"))).find(|r| !r.exists())?;
    let nombre = ruta.file_name()?.to_string_lossy().into_owned();
    std::thread::spawn(move || {
        let Ok(archivo) = std::fs::File::create(&ruta) else { return };
        let mut png = png::Encoder::new(std::io::BufWriter::new(archivo), ancho, alto);
        png.set_color(png::ColorType::Rgb);
        png.set_depth(png::BitDepth::Eight);
        if let Ok(mut salida) = png.write_header() {
            let _ = salida.write_image_data(&rgb);
        }
    });
    Some(nombre)
}

/// Lo que muestra en pantalla la ventana activa, si es de este proceso.
unsafe fn foto() -> Option<(u32, u32, Vec<u8>)> {
    let v = GetForegroundWindow();
    let mut pid = 0;
    GetWindowThreadProcessId(v, &mut pid);
    if v.is_null() || pid != std::process::id() {
        return None;
    }
    let mut r = Rect::default();
    let mut o = Punto { x: 0, y: 0 };
    if GetClientRect(v, &mut r) == 0 || ClientToScreen(v, &mut o) == 0 || r.r <= 0 || r.b <= 0 {
        return None;
    }
    let (w, h) = (r.r, r.b);
    let pantalla = GetDC(std::ptr::null_mut());
    let dc = CreateCompatibleDC(pantalla);
    let bmp = CreateCompatibleBitmap(pantalla, w, h);
    let antes = SelectObject(dc, bmp);
    let copiado = BitBlt(dc, 0, 0, w, h, pantalla, o.x, o.y, SRCCOPY) != 0;
    SelectObject(dc, antes);
    let mut bgra = vec![0u8; w as usize * h as usize * 4];
    // alto negativo: filas de arriba hacia abajo
    let mut info = Cabecera { tam: 40, ancho: w, alto: -h, planos: 1, bits: 32, compresion: 0, imagen: 0, ppx: 0, ppy: 0, usados: 0, importantes: 0 };
    let leido = GetDIBits(dc, bmp, 0, h as u32, bgra.as_mut_ptr(), &mut info, 0) != 0;
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(std::ptr::null_mut(), pantalla);
    (copiado && leido).then(|| (w as u32, h as u32, bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect()))
}
