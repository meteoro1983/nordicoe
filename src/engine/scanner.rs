//! Vibrato/chorus del Hammond: la escalera LC y el escáner, modelados como en el circuito real.
//!
//! Fuente: Werner, Dunkel y Germain, «A Computational Model of the Hammond Organ Vibrato/Chorus Using Wave Digital Filters»,
//! DAFx-16 (versión de los tres últimos B-3), tablas 1 y 2 y figuras 1–3:
//!
//! * **Escalera** (figura 1 del paper): 18 secciones LC (L = 500 mH en serie; C = 4 nF al retorno, y 1 nF la última) con 19
//!   nodos n1…n19 (n1 es la entrada, sin retardo) y una terminación Rt de 15 kΩ. En los nodos n1…n6 cuelga un **divisor**
//!   (R+ en serie con R− hacia el retorno) cuyo punto medio es el tap v1…v6 (atenuado: R−/(R+ + R−) = 0,72 … 0,94); los taps
//!   v7…v19 son los nodos de la línea. Cada sección retarda √(LC) ≈ 44,7 µs y la línea es un pasabajos de ≈ 7 kHz con rizado.
//! * **Vibrato / chorus**: el retorno de la escalera va a masa por un interruptor en paralelo con Rc = 22 kΩ (acá calibrado: ver R_CHORUS). Cerrado =
//!   vibrato puro. Abierto, la corriente que vuelve deja una tensión en Rc que se suma a todos los taps: queda el sonido
//!   directo mezclado con el retardado (el chorus).
//! * **Escáner**: un rotor de ≈ 6,9 Hz recorre 16 pilas de placas conectadas a los 9 terminales t1…t9…t2 («ir y volver»);
//!   dos pilas vecinas se solapan con el rotor y forman un divisor capacitivo que **funde linealmente** los dos taps
//!   (η = Cα / (Cα + Cβ)). V1/V2/V3 (y C1/C2/C3) cambian qué nodo de la escalera va a cada terminal (tabla 2).
//!
//! La escalera no usa filtros de onda digitales (WDF): se integra con la regla trapezoidal (equivalente a la transformada
//! bilineal) a partir de las ecuaciones del circuito, con las variables escaladas por Z0 = √(L/C) para que la matriz esté
//! bien condicionada. Cuesta ≈ 36×36 multiplicaciones por muestra.

const SECCIONES: usize = 18;
const N: usize = 2 * SECCIONES;
/// El circuito real tiene L = 500 mH y C = 4 nF. Este factor alarga el retardo para igualar la profundidad de vibrato y chorus
/// medida en VB3-II y DB-33 (referencias/calibracion, 2026-12-25).
const RETARDO_CALIBRADO: f64 = 1.25;
const L_HENRY: f64 = 0.5 * RETARDO_CALIBRADO;
const C_NORMAL: f64 = 4.0e-9 * RETARDO_CALIBRADO;
const C_ULTIMA: f64 = 1.0e-9 * RETARDO_CALIBRADO;
const R_TERMINACION: f64 = 15_000.0;
/// Rc del chorus en C1, C2 y C3. El circuito real usa 22 kΩ; estos valores mezclan menos señal directa para igualar la
/// profundidad medida en VB3-II y DB-33.
const R_CHORUS: [f64; 3] = [9_000.0, 13_000.0, 17_000.0];
/// Divisores R+ y R− de las secciones 1 a 6 (ohms).
const DIVISORES: [(f64, f64); 6] = [(27e3, 68e3), (56e3, 150e3), (39e3, 150e3), (33e3, 180e3), (18e3, 180e3), (12e3, 180e3)];
/// Velocidad del rotor del escáner (Hz): motor síncrono; el paper da «≈ 6 Hz», el valor habitual del B-3 es 412 rpm.
const ROTOR_HZ: f64 = 6.875;

/// Terminal conectado a cada una de las 16 pilas, en el orden en que las recorre el rotor: t1 … t9 … t2.
const PILAS: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 7, 6, 5, 4, 3, 2, 1];

/// Tabla 2: nodo v (1-19) de la escalera conectado a cada terminal, por profundidad (V1/C1, V2/C2, V3/C3).
const TAPS: [[usize; 9]; 3] = [[1, 2, 3, 4, 5, 6, 7, 8, 9], [1, 2, 3, 5, 7, 9, 11, 12, 13], [1, 2, 4, 7, 10, 13, 16, 18, 19]];

/// Invierte una matriz n×n (fila a fila) por eliminación de Gauss con pivoteo parcial.
fn invertir(a: &[f64], n: usize) -> Vec<f64> {
    let mut m = a.to_vec();
    let mut inv = vec![0.0; n * n];
    for i in 0..n {
        inv[i * n + i] = 1.0;
    }
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n {
            if m[r * n + c].abs() > m[p * n + c].abs() {
                p = r;
            }
        }
        if p != c {
            for k in 0..n {
                m.swap(c * n + k, p * n + k);
                inv.swap(c * n + k, p * n + k);
            }
        }
        let piv = m[c * n + c];
        for k in 0..n {
            m[c * n + k] /= piv;
            inv[c * n + k] /= piv;
        }
        for r in 0..n {
            if r != c {
                let f = m[r * n + c];
                if f != 0.0 {
                    for k in 0..n {
                        m[r * n + k] -= f * m[c * n + k];
                        inv[r * n + k] -= f * inv[c * n + k];
                    }
                }
            }
        }
    }
    inv
}

/// Una escalera discretizada: x[n+1] = Ad·x[n] + Bd·(vin[n] + vin[n+1]).
struct Escalera {
    ad: Vec<f64>,
    bd: Vec<f64>,
    /// Tensión del retorno (la que cae en Rc): v_ret = alfa·j1 + beta·vin; se suma a todos los taps. Con Rc en corto, ambas son 0.
    alfa: f64,
    beta: f64,
}

/// Divisor de la sección `k` (1-6): fracción del nodo que aparece en el tap, R− / (R+ + R−).
fn rho(k: usize) -> f64 {
    DIVISORES[k - 1].1 / (DIVISORES[k - 1].0 + DIVISORES[k - 1].1)
}

impl Escalera {
    /// `rc` = 0 para vibrato (Rc en cortocircuito) o uno de R_CHORUS para chorus.
    fn nueva(rc: f64, sr: f64) -> Self {
        let h = 1.0 / sr;
        let z0 = (L_HENRY / C_NORMAL).sqrt();
        let w0 = 1.0 / (L_HENRY * C_NORMAL).sqrt();
        // Estados escalados: j_k = z0·i_k (volts) en 0..18, u_k (tensión del nodo n(k+1) respecto del retorno) en 18..36.
        let mut a = vec![0.0f64; N * N];
        let mut b = vec![0.0f64; N];
        // Retorno: lo que vuelve por Rc es la corriente del inductor 1 más la del divisor de la entrada (R1+ en serie con R1−).
        let r1s = DIVISORES[0].0 + DIVISORES[0].1;
        let k = rc / r1s;
        let alfa = (rc / z0) / (1.0 + k);
        let beta = k / (1.0 + k);
        // Inductor 1: lo alimenta (vin − v_ret) − e2.
        a[0 * N + 0] = -w0 * alfa;
        a[0 * N + SECCIONES] = -w0;
        b[0] = w0 * (1.0 - beta);
        for k in 1..SECCIONES {
            a[k * N + SECCIONES + k - 1] = w0;
            a[k * N + SECCIONES + k] = -w0;
        }
        for k in 0..SECCIONES {
            let c = if k == SECCIONES - 1 { C_ULTIMA } else { C_NORMAL };
            let fila = SECCIONES + k;
            a[fila * N + k] = 1.0 / (z0 * c);
            if k + 1 < SECCIONES {
                a[fila * N + k + 1] = -1.0 / (z0 * c);
            }
            let mut g = 0.0;
            // El nodo n(k+2) tiene el divisor (en serie, hacia el retorno) si k+2 ≤ 6; el n1 es la fuente ideal.
            if k + 2 <= 6 {
                g += 1.0 / (DIVISORES[k + 1].0 + DIVISORES[k + 1].1);
            }
            if k == SECCIONES - 1 {
                g += 1.0 / R_TERMINACION;
            }
            a[fila * N + fila] = -g / c;
        }
        // Regla trapezoidal.
        let mut m1 = vec![0.0f64; N * N];
        let mut m2 = vec![0.0f64; N * N];
        for i in 0..N {
            for j in 0..N {
                let v = 0.5 * h * a[i * N + j];
                m1[i * N + j] = if i == j { 1.0 } else { 0.0 } - v;
                m2[i * N + j] = if i == j { 1.0 } else { 0.0 } + v;
            }
        }
        let inv = invertir(&m1, N);
        let mut ad = vec![0.0f64; N * N];
        for i in 0..N {
            for k in 0..N {
                let f = inv[i * N + k];
                if f != 0.0 {
                    for j in 0..N {
                        ad[i * N + j] += f * m2[k * N + j];
                    }
                }
            }
        }
        let mut bd = vec![0.0f64; N];
        for i in 0..N {
            for k in 0..N {
                bd[i] += inv[i * N + k] * 0.5 * h * b[k];
            }
        }
        Self { ad, bd, alfa, beta }
    }
}

pub struct Scanner {
    sr: f64,
    /// Vibrato, C1, C2 y C3.
    esc: [Escalera; 4],
    /// Profundidad elegida (0 a 2): decide qué mezcla de chorus se usa.
    prof: usize,
    x: [f64; N],
    vin_prev: f64,
    rotor: f64,
}

impl Scanner {
    pub fn new() -> Self {
        let sr = 44_100.0;
        Self { sr, esc: Self::escaleras(sr), prof: 2, x: [0.0; N], vin_prev: 0.0, rotor: 0.0 }
    }

    /// Reserva y calcula las matrices: llamar fuera del hilo de audio.
    pub fn set_sample_rate(&mut self, sr: f32) {
        let sr = sr as f64;
        if (sr - self.sr).abs() > 0.5 {
            self.sr = sr;
            self.esc = Self::escaleras(sr);
        }
        self.reset();
    }

    fn escaleras(sr: f64) -> [Escalera; 4] {
        [0.0, R_CHORUS[0], R_CHORUS[1], R_CHORUS[2]].map(|rc| Escalera::nueva(rc, sr))
    }

    fn escalera(&self, chorus: bool) -> usize {
        if chorus {
            1 + self.prof
        } else {
            0
        }
    }

    pub fn reset(&mut self) {
        self.x = [0.0; N];
        self.vin_prev = 0.0;
    }

    /// Avanza la escalera una muestra con la entrada `vin` y deja el estado nuevo en `self.x`.
    fn avanzar(&mut self, chorus: bool, vin: f64) {
        let e = &self.esc[self.escalera(chorus)];
        let mut nuevo = [0.0f64; N];
        let s = vin + self.vin_prev;
        for i in 0..N {
            let fila = &e.ad[i * N..(i + 1) * N];
            let mut acc = e.bd[i] * s;
            for j in 0..N {
                acc += fila[j] * self.x[j];
            }
            nuevo[i] = acc;
        }
        self.x = nuevo;
        self.vin_prev = vin;
    }

    /// Tap `v` (1-19) respecto de masa con la entrada actual `vin`: tensión del retorno + (divisor × nodo) en v1…v6, + nodo en v7…v19.
    fn nodo(&self, chorus: bool, v: usize, vin: f64) -> f64 {
        let e = &self.esc[self.escalera(chorus)];
        let ret = e.alfa * self.x[0] + e.beta * vin;
        if v == 1 {
            let r = rho(1);
            return (1.0 - r) * ret + r * vin;
        }
        let nodo = self.x[SECCIONES + v - 2];
        ret + if v <= 6 { rho(v) * nodo } else { nodo }
    }

    /// Procesa una muestra. `modo`: 0 apagado, 1-3 vibrato V1-V3, 4-6 chorus C1-C3.
    pub fn process(&mut self, x: f32, modo: u8) -> f32 {
        if modo == 0 {
            return x;
        }
        let chorus = modo >= 4;
        let prof = ((modo - 1) % 3) as usize;
        self.prof = prof;
        let vin = x as f64;
        self.avanzar(chorus, vin);
        self.rotor += ROTOR_HZ / self.sr;
        if self.rotor >= 1.0 {
            self.rotor -= 1.0;
        }
        // El rotor está entre dos pilas: funde linealmente los taps de sus terminales (η = Cα / (Cα + Cβ)).
        let pos = self.rotor * 16.0;
        let j0 = pos.floor() as usize % 16;
        let eta = pos - pos.floor();
        let ta = TAPS[prof][PILAS[j0]];
        let tb = TAPS[prof][PILAS[(j0 + 1) % 16]];
        let sal = (1.0 - eta) * self.nodo(chorus, ta, vin) + eta * self.nodo(chorus, tb, vin);
        sal as f32
    }
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Pasa una senoide por la escalera con un tap fijo y mide amplitud y fase del nodo `v` respecto de la entrada.
    fn respuesta_de_nodo(chorus: bool, v: usize, f: f64) -> (f64, f64) {
        let mut s = Scanner::new();
        s.set_sample_rate(SR);
        let n = (0.5 * SR as f64) as usize;
        let (mut re_i, mut im_i, mut re_o, mut im_o) = (0.0, 0.0, 0.0, 0.0);
        for k in 0..n {
            let t = k as f64 / SR as f64;
            let vin = (std::f64::consts::TAU * f * t).sin();
            s.avanzar(chorus, vin);
            let o = s.nodo(chorus, v, vin);
            if k > n / 2 {
                let (sn, cs) = ((std::f64::consts::TAU * f * t).sin(), (std::f64::consts::TAU * f * t).cos());
                re_i += vin * cs;
                im_i += vin * sn;
                re_o += o * cs;
                im_o += o * sn;
            }
        }
        let (zi, zo) = ((re_i * re_i + im_i * im_i).sqrt(), (re_o * re_o + im_o * im_o).sqrt());
        // retardo = (fase salida − fase entrada) / (2π f), con la fase medida como atan2(Σ·sen, Σ·cos) (una senoide retrasada adelanta esa medida)
        let fase = im_o.atan2(re_o) - im_i.atan2(re_i);
        let fase = (fase + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        (zo / zi, fase / (std::f64::consts::TAU * f))
    }

    #[test]
    fn cada_seccion_retarda_la_raiz_de_l_por_c() {
        // √(L·C) = 44,7 µs por sección: el nodo v19 está 18 secciones más allá del v1 (≈ 0,80 ms), el v10 nueve (≈ 0,40 ms).
        let seccion = (L_HENRY * C_NORMAL).sqrt();
        let (g10, d10) = respuesta_de_nodo(false, 10, 400.0);
        let (g19, d19) = respuesta_de_nodo(false, 19, 400.0);
        // La línea no está adaptada (Rt = 15 kΩ contra Z0 ≈ 11 kΩ) y tiene rizado: el retardo de fase a una frecuencia dada se aparta
        // de n·√(LC), pero el orden de magnitud y la proporción entre taps tienen que respetarse.
        assert!((d10 - 9.0 * seccion).abs() < 0.5 * 9.0 * seccion, "v10: {d10} s contra {}", 9.0 * seccion);
        assert!((d19 - 18.0 * seccion).abs() < 0.5 * 18.0 * seccion, "v19: {d19} s contra {}", 18.0 * seccion);
        assert!(d19 > 1.5 * d10 && d19 < 2.5 * d10, "v19 debe tardar ≈ el doble que v10 ({d19} contra {d10})");
        // En los graves la línea casi no pierde nivel (las inductancias no tienen resistencia).
        assert!(g10 > 0.8 && g10 < 1.2 && g19 > 0.7 && g19 < 1.3, "ganancias {g10} {g19}");
    }

    #[test]
    fn la_escalera_es_un_pasabajos_de_unos_7_khz() {
        let (g_bajo, _) = respuesta_de_nodo(false, 19, 1000.0);
        let (g_alto, _) = respuesta_de_nodo(false, 19, 12_000.0);
        assert!(g_alto < 0.25 * g_bajo, "a 12 kHz debe haber caído mucho ({g_alto} contra {g_bajo})");
    }

    #[test]
    fn el_chorus_mezcla_sonido_directo_y_retardado() {
        // Con Rc puesta, todos los taps llevan una parte de la entrada: a 200 Hz la fase del tap profundo queda cerca de la entrada.
        let (_, d_vib) = respuesta_de_nodo(false, 19, 200.0);
        let (g_ch, _) = respuesta_de_nodo(true, 19, 200.0);
        assert!(d_vib > 0.0007);
        // El tap más profundo en chorus = parte directa (≈ 0,66) + parte retardada (≈ 0,34): amplitud algo menor que 1 por la interferencia.
        assert!(g_ch > 0.55 && g_ch < 1.1, "{g_ch}");
    }

    fn banda_lateral(modo: u8) -> (f32, f32) {
        let mut s = Scanner::new();
        s.set_sample_rate(SR);
        let n = (3.0 * SR) as usize;
        // Tono grave: la modulación de fase crece con la frecuencia (a 1 kHz el índice pasa de 1 rad y la portadora se reparte).
        let f = 150.0f32;
        let mut y = vec![0.0f32; n];
        for (k, v) in y.iter_mut().enumerate() {
            *v = s.process(0.5 * (std::f32::consts::TAU * f * k as f32 / SR).sin(), modo);
        }
        let seg = &y[(0.5 * SR) as usize..];
        let nivel = |fr: f32| {
            let w = std::f64::consts::TAU * fr as f64 / SR as f64;
            let (mut re, mut im, mut ws) = (0.0f64, 0.0f64, 0.0f64);
            for (i, v) in seg.iter().enumerate() {
                let win = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (seg.len() - 1) as f64).cos();
                re += *v as f64 * win * (w * i as f64).cos();
                im += *v as f64 * win * (w * i as f64).sin();
                ws += win;
            }
            (2.0 * (re * re + im * im).sqrt() / ws) as f32
        };
        (nivel(f), nivel(f + ROTOR_HZ as f32) + nivel(f - ROTOR_HZ as f32))
    }

    #[test]
    fn la_profundidad_crece_de_v1_a_v3_y_el_chorus_conserva_la_portadora() {
        let (p1, l1) = banda_lateral(1);
        let (_p2, l2) = banda_lateral(2);
        let (p3, l3) = banda_lateral(3);
        assert!(l1 < l2 && l2 < l3, "bandas laterales V1 {l1} < V2 {l2} < V3 {l3}");
        assert!(l1 > 0.01, "V1 debe modular: {l1}");
        assert!(p1 > 0.2 && p3 > 0.1, "la portadora no puede desaparecer ({p1} {p3})");
        // El chorus mezcla sonido directo: sus bandas laterales son menores frente a la portadora que las del vibrato puro.
        let (pc3, lc3) = banda_lateral(6);
        assert!(lc3 / pc3 < l3 / p3, "chorus: bandas/portadora {} contra vibrato {}", lc3 / pc3, l3 / p3);
    }

    #[test]
    fn es_estable_y_apagado_no_toca_la_senal() {
        let mut s = Scanner::new();
        s.set_sample_rate(SR);
        assert_eq!(s.process(0.37, 0), 0.37);
        let mut ruido = 1u32;
        let mut mx = 0.0f32;
        for k in 0..(5.0 * SR) as usize {
            ruido = ruido.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (ruido >> 8) as f32 / 8_388_608.0 - 1.0;
            let y = s.process(0.5 * x, 1 + (k / 48_000 % 6) as u8);
            assert!(y.is_finite());
            mx = mx.max(y.abs());
        }
        assert!(mx < 3.0, "pico {mx}");
    }
}
