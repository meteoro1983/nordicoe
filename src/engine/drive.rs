//! Módulo DRIVE híbrido (válvula / MOSFET), cuarta columna de EFFECTS.
//!
//! Especificación: `modulo-drive.md`. Tres perillas (DRIVE, TONE, LEVEL) y un interruptor de carácter:
//! * **Tube / Cream:** doble triodo con polarización asimétrica: `tanh(v) - tanh(b)`, `v = x + b`. Domina el 2.º armónico.
//! * **MOSFET / Edge:** recorte partido por signo, `x/(1+x/K+)` arriba y `x/(1-x/K-)` abajo, con umbrales distintos. Armónicos impares y medios punzantes.
//! * Las dos curvas pasan por **ADAA de primer orden** (antiderivada): sin sobremuestreo y sin aliasing a la frecuencia nativa.
//! * TONE = filtro *tilt* de un polo alrededor de 1 kHz (izquierda cálido, derecha brillante), suavizado para que no haga clics.
//!
//! Sin asignaciones en el hilo de audio: todo el estado vive en la estructura.

use super::onepole_coef;

/// Pivote del tilt.
const PIVOTE_HZ: f32 = 1000.0;
/// Inclinación máxima del tilt en cada extremo (± dB en agudos y graves, en sentido contrario).
const TILT_DB: f32 = 9.0;
/// Polo del bloqueador de continua.
const R_DC: f32 = 0.995;
/// Por debajo de esta diferencia entre muestras se usa el desarrollo de Taylor (valor en el punto medio) en vez de dividir.
const DELTA_MIN: f32 = 1e-3;
/// Umbrales del recorte MOSFET: el semiciclo positivo es más duro que el negativo (o al revés, da igual: es la asimetría).
const K_POS: f32 = 1.0;
const K_NEG: f32 = 0.55;
/// Polarización de la etapa valvular, desde poco hasta mucho drive.
const BIAS_MIN: f32 = 0.18;
const BIAS_MAX: f32 = 0.55;

#[derive(Clone, Copy)]
pub struct DriveSettings {
    pub on: bool,
    /// 0..1, escala logarítmica.
    pub drive: f32,
    /// 0..1, 0,5 = plano.
    pub tone: f32,
    /// 0..1, 0,5 = ganancia unidad (±12 dB).
    pub level: f32,
    /// false = Tube / Cream, true = MOSFET / Edge.
    pub mosfet: bool,
}

impl Default for DriveSettings {
    fn default() -> Self {
        Self { on: false, drive: 0.4, tone: 0.5, level: 0.5, mosfet: false }
    }
}

/// ln(cosh x), la antiderivada de tanh, estable para |x| grande.
#[inline]
fn ln_cosh(x: f32) -> f32 {
    let a = x.abs();
    a + (-2.0 * a).exp().ln_1p() - std::f32::consts::LN_2
}

/// Función de recorte MOSFET.
#[inline]
fn mosfet(x: f32) -> f32 {
    if x >= 0.0 {
        x / (1.0 + x / K_POS)
    } else {
        x / (1.0 - x / K_NEG)
    }
}

/// Antiderivada de `mosfet` (continua en 0: las dos ramas valen 0).
#[inline]
fn mosfet_f1(x: f32) -> f32 {
    if x >= 0.0 {
        K_POS * x - K_POS * K_POS * (x / K_POS).ln_1p()
    } else {
        -K_NEG * x - K_NEG * K_NEG * (-x / K_NEG).ln_1p()
    }
}

#[derive(Clone, Copy, Default)]
struct Canal {
    primed: bool,
    /// Muestra anterior de cada waveshaper, ya con ganancia (y polarización en el tubo): lo que pide el ADAA.
    u1_tubo: f32,
    u1_mos: f32,
    dc_in_x: f32,
    dc_in_y: f32,
    dc_out_x: f32,
    dc_out_y: f32,
    lp: f32,
}

pub struct Drive {
    sr: f32,
    ch: [Canal; 2],
    drive_s: f32,
    tone_s: f32,
    level_s: f32,
    mos_s: f32,
    /// Estado anterior, para limpiar al apagar y volver a encender.
    activo: bool,
}

impl Drive {
    pub fn new(sr: f32) -> Self {
        Self { sr, ch: [Canal::default(); 2], drive_s: 0.4, tone_s: 0.5, level_s: 0.5, mos_s: 0.0, activo: false }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.ch = [Canal::default(); 2];
        self.activo = false;
    }

    pub fn process(&mut self, s: &DriveSettings, l: &mut [f32], r: &mut [f32]) {
        if !s.on {
            self.activo = false;
            return;
        }
        if !self.activo {
            // Al encender: estado limpio y parámetros sin rampa desde lo que había.
            self.ch = [Canal::default(); 2];
            self.drive_s = s.drive;
            self.tone_s = s.tone;
            self.level_s = s.level;
            self.mos_s = if s.mosfet { 1.0 } else { 0.0 };
            self.activo = true;
        }
        let smooth = onepole_coef(15.0, self.sr);
        // El cambio de carácter se cruza en ~20 ms para que el interruptor no haga un golpe.
        let cruce = onepole_coef(40.0, self.sr);
        let lp_a = onepole_coef(PIVOTE_HZ, self.sr);
        let mos_obj = if s.mosfet { 1.0 } else { 0.0 };
        let n = l.len().min(r.len());
        for i in 0..n {
            self.drive_s += smooth * (s.drive.clamp(0.0, 1.0) - self.drive_s);
            self.tone_s += smooth * (s.tone.clamp(0.0, 1.0) - self.tone_s);
            self.level_s += smooth * (s.level.clamp(0.0, 1.0) - self.level_s);
            self.mos_s += cruce * (mos_obj - self.mos_s);
            let d = self.drive_s;

            // DRIVE logarítmico: tubo 0..36 dB, MOSFET 6..48 dB (el pedal de alta ganancia entra más fuerte).
            let g_tubo = 10f32.powf(d * 36.0 / 20.0);
            let g_mos = 10f32.powf((6.0 + d * 42.0) / 20.0);
            let bias = BIAS_MIN + (BIAS_MAX - BIAS_MIN) * d;
            // Compensación automática: la ganancia se descuenta a la raíz, y LEVEL hace el resto.
            let comp_tubo = 1.0 / g_tubo.sqrt();
            let comp_mos = 0.9 / g_mos.sqrt();
            // Tilt: t=-1 cálido, +1 brillante.
            let t = (self.tone_s - 0.5) * 2.0;
            let g_lo = 10f32.powf(-t * TILT_DB / 20.0);
            let g_hi = 10f32.powf(t * TILT_DB / 20.0);
            let nivel = 10f32.powf((self.level_s - 0.5) * 24.0 / 20.0);

            let m = self.mos_s;
            for (k, buf) in [&mut *l, &mut *r].into_iter().enumerate() {
                let c = &mut self.ch[k];
                // Bloqueador de continua de entrada.
                let x = buf[i];
                let xin = x - c.dc_in_x + R_DC * c.dc_in_y;
                c.dc_in_x = x;
                c.dc_in_y = xin;

                let u_t = g_tubo * xin + bias;
                let u_m = g_mos * xin;
                if !c.primed {
                    // Sin esto, el primer salto desde cero al sesgo suena como un golpe.
                    c.u1_tubo = u_t;
                    c.u1_mos = u_m;
                    c.primed = true;
                }
                // Solo se calcula la etapa que pesa; la otra deja su histórico al día para el cruce.
                let y_tubo = if m < 0.999 { etapa_tubo(c.u1_tubo, u_t, bias) * comp_tubo } else { 0.0 };
                let y_mos = if m > 0.001 { etapa_mos(c.u1_mos, u_m) * comp_mos } else { 0.0 };
                c.u1_tubo = u_t;
                c.u1_mos = u_m;
                let y = y_tubo * (1.0 - m) + y_mos * m;

                // Bloqueador de continua de salida (la polarización y la asimetría generan continua).
                let yd = y - c.dc_out_x + R_DC * c.dc_out_y;
                c.dc_out_x = y;
                c.dc_out_y = yd;

                // Tilt de un polo: se divide en graves y agudos complementarios y se pesan al revés.
                c.lp += lp_a * (yd - c.lp);
                let out = (c.lp * g_lo + (yd - c.lp) * g_hi) * nivel;
                buf[i] = if out.is_finite() { out } else { 0.0 };
            }
        }
    }
}

/// Triodo asimétrico con ADAA de primer orden.
#[inline]
fn etapa_tubo(u1: f32, u: f32, bias: f32) -> f32 {
    let du = u - u1;
    let y = if du.abs() < DELTA_MIN { (0.5 * (u + u1)).tanh() } else { (ln_cosh(u) - ln_cosh(u1)) / du };
    y - bias.tanh()
}

/// Recorte MOSFET con ADAA de primer orden.
#[inline]
fn etapa_mos(u1: f32, u: f32) -> f32 {
    let du = u - u1;
    if du.abs() < DELTA_MIN {
        mosfet(0.5 * (u + u1))
    } else {
        (mosfet_f1(u) - mosfet_f1(u1)) / du
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 44_100.0;

    fn sine(freq: f32, amp: f32, secs: f32) -> Vec<f32> {
        (0..(secs * SR) as usize).map(|n| amp * (TAU * freq * n as f32 / SR).sin()).collect()
    }

    fn run(s: &DriveSettings, x: &[f32]) -> Vec<f32> {
        let mut d = Drive::new(SR);
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            d.process(s, cl, cr);
        }
        l
    }

    fn cfg(mosfet: bool, drive: f32) -> DriveSettings {
        DriveSettings { on: true, drive, tone: 0.5, level: 0.5, mosfet }
    }

    #[test]
    fn apagado_no_toca_la_senal() {
        let x = sine(440.0, 0.3, 0.5);
        let y = run(&DriveSettings { on: false, ..cfg(false, 1.0) }, &x);
        assert_eq!(x, y);
    }

    #[test]
    fn el_triodo_pone_segundo_armonico_y_el_mosfet_impares() {
        let x = sine(440.0, 0.4, 1.0);
        let t = run(&cfg(false, 0.7), &x);
        let t = &t[4410..];
        let (f, h2, h3) = (tone_level(t, 440.0, SR), tone_level(t, 880.0, SR), tone_level(t, 1320.0, SR));
        assert!(h2 > 0.02 * f, "el triodo debe traer 2.º armónico ({h2} vs {f})");
        assert!(all_finite(t));
        let m = run(&cfg(true, 0.7), &x);
        let m = &m[4410..];
        let (fm, h3m) = (tone_level(m, 440.0, SR), tone_level(m, 1320.0, SR));
        assert!(h3m > 0.02 * fm, "el MOSFET debe traer 3.º armónico ({h3m} vs {fm})");
        assert!(all_finite(m));
        let _ = h3;
    }

    #[test]
    fn mas_drive_da_mas_distorsion() {
        let x = sine(440.0, 0.3, 1.0);
        let thd = |d: f32, mos: bool| {
            let y = run(&cfg(mos, d), &x);
            let y = &y[4410..];
            let f = tone_level(y, 440.0, SR);
            (2..8).map(|k| tone_level(y, 440.0 * k as f32, SR).powi(2)).sum::<f32>().sqrt() / f
        };
        for mos in [false, true] {
            assert!(thd(0.9, mos) > 2.0 * thd(0.1, mos), "mos={mos}: {} vs {}", thd(0.9, mos), thd(0.1, mos));
        }
    }

    #[test]
    fn adaa_no_deja_aliasing_apreciable() {
        // 8,3 kHz muy saturado: sus armónicos plegados caerían en frecuencias que no son múltiplos de 8,3 kHz.
        let x = sine(8300.0, 0.5, 1.0);
        for mos in [false, true] {
            let y = run(&cfg(mos, 1.0), &x);
            let y = &y[4410..];
            let f = tone_level(y, 8300.0, SR);
            // 3.er armónico = 24,9 kHz → se pliega a 44,1-24,9 = 19,2 kHz.
            let alias = tone_level(y, 19_200.0, SR);
            assert!(alias < 0.2 * f, "mos={mos}: alias {alias} contra fundamental {f}");
        }
    }

    #[test]
    fn tone_inclina_el_espectro() {
        let grave = sine(150.0, 0.05, 0.5);
        let agudo = sine(6000.0, 0.05, 0.5);
        let rel = |tone: f32| {
            let s = DriveSettings { tone, ..cfg(false, 0.0) };
            let (g, a) = (run(&s, &grave), run(&s, &agudo));
            tone_level(&a[4410..], 6000.0, SR) / tone_level(&g[4410..], 150.0, SR)
        };
        assert!(rel(1.0) > 2.0 * rel(0.0), "tone a la derecha debe ser más brillante");
    }

    #[test]
    fn level_sube_y_baja_el_volumen() {
        let x = sine(440.0, 0.2, 0.5);
        let rms_of = |lv: f32| rms(&run(&DriveSettings { level: lv, ..cfg(false, 0.3) }, &x)[4410..]);
        assert!(rms_of(1.0) > 3.0 * rms_of(0.0));
    }

    #[test]
    fn sin_continua_ni_nan_con_entradas_extremas() {
        let mut x = sine(100.0, 1.0, 0.5);
        x[1000] = 8.0;
        x[1001] = -8.0;
        for mos in [false, true] {
            let y = run(&cfg(mos, 1.0), &x);
            assert!(all_finite(&y));
            let media: f32 = y[8000..].iter().sum::<f32>() / y[8000..].len() as f32;
            assert!(media.abs() < 0.02, "mos={mos}: continua {media}");
        }
    }
}
