//! El sonido de los clics, mezclado en el audio al exportar.
//!
//! **Hecho con unas cuantas muestras, aqui mismo.** Un sonido grabado lleva su licencia y
//! sus bytes: estos no llevan ninguna de las dos cosas, salen igual en todas las maquinas y
//! se pueden probar con un `assert`. Son los tres que eligio Munito el 12 de noviembre de
//! 2026 de entre cinco (el de antes, con un pitido agudo encima, «no me gusta»): el «Raton
//! suave» de fabrica, el «Raton grave» y el «Toque». Y ademas, uno propio del usuario, que
//! se copia a la carpeta de la app (`sonidos.rs`) y se lee de ahi.
//!
//! Suena donde suena la imagen: un clic que no cae dentro de la exportacion no suena.
//!
//! La vista previa del editor suena con estas mismas muestras: se las pide a Rust
//! (`sonidos::muestras_de_clic`) en vez de tener otra copia de las formulas en el editor.

use std::path::Path;

use crate::contrato::ClicElegido;

/// La frecuencia de la pista que se crea cuando la grabacion no trae sonido.
pub const FRECUENCIA: u32 = 48_000;
/// Hasta donde llega el clic con el volumen a tope, sobre el maximo de la pista: deja aire
/// para la voz que suene a la vez.
pub const PICO: f32 = 0.6;

/// El clic elegido, de -1 a 1, en mono y a esa frecuencia, con el pico en 1.
///
/// Sin elegir (`None`) es el «Raton suave». Un propio que no se puede leer (se borro la
/// carpeta de la app, o el archivo esta roto) suena como el suave, y se dice en el registro:
/// quedarse sin video por un sonido de clic seria mucho peor.
pub fn sonido(elegido: Option<&ClicElegido>, frecuencia: u32) -> Vec<f32> {
    let frecuencia = frecuencia.max(8_000);
    let sr = f64::from(frecuencia);
    let mut salida = match elegido {
        None | Some(ClicElegido::Suave) => suave(sr),
        Some(ClicElegido::Grave) => grave(sr),
        Some(ClicElegido::Toque) => toque(sr),
        Some(ClicElegido::Propio { ruta }) => match propio(Path::new(ruta), frecuencia) {
            Ok(muestras) => muestras,
            Err(error) => {
                eprintln!("[winshotx] el sonido de clic propio no se puede leer ({error}): suena el suave");
                suave(sr)
            }
        },
    };
    normalizar(&mut salida);
    salida
}

/// Un sonido propio ya guardado por `sonidos::importar_sonido_de_clic`, a esa frecuencia.
/// Alli ya se dejo sin el silencio del principio y con su largo maximo.
pub fn propio(ruta: &Path, frecuencia: u32) -> crate::error::Result<Vec<f32>> {
    let (muestras, de) = crate::encode::wav::leer(&std::fs::read(ruta)?)?;
    if !muestras.iter().any(|m| *m != 0.0) {
        return Err("el sonido esta en silencio".into());
    }
    Ok(crate::encode::wav::a_frecuencia(&muestras, de, frecuencia))
}

fn normalizar(salida: &mut [f32]) {
    let maximo = salida.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if maximo > 0.0 {
        for x in salida {
            *x /= maximo;
        }
    }
}

/// Ruido de siempre el mismo: con la misma semilla, el mismo clic en todas las maquinas.
struct Ruido(u32);

impl Ruido {
    fn nuevo() -> Self {
        Self(0x2545_F491)
    }

    fn muestras(&mut self, cuantas: usize) -> Vec<f64> {
        (0..cuantas)
            .map(|_| {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 17;
                self.0 ^= self.0 << 5;
                (f64::from(self.0) / f64::from(u32::MAX)) * 2.0 - 1.0
            })
            .collect()
    }
}

fn env(t: f64, tau: f64) -> f64 {
    (-t / tau).exp()
}

fn seno(f: f64, t: f64) -> f64 {
    (std::f64::consts::TAU * f * t).sin()
}

/// Cada muestra menos la anterior: el ruido sin graves (el `np.diff` con un cero delante).
fn sin_graves(r: &[f64]) -> Vec<f64> {
    (0..r.len())
        .map(|k| r[k] - if k > 0 { r[k - 1] } else { 0.0 })
        .collect()
}

/// Un golpe que empieza en `t0` y llega hasta el final, sumado en `salida`. `forma` recibe el
/// ruido de ese golpe ya sin graves, el numero de muestra desde que empieza y su tiempo.
fn golpe(
    salida: &mut [f64],
    sr: f64,
    ruido: &mut Ruido,
    t0: f64,
    forma: impl Fn(&[f64], usize, f64) -> f64,
) {
    let i = (t0 * sr) as usize;
    if i >= salida.len() {
        return;
    }
    let m = salida.len().saturating_sub(i);
    let hp = sin_graves(&ruido.muestras(m));
    for k in 0..m {
        salida[i + k] += forma(&hp, k, k as f64 / sr);
    }
}

fn a_f32(salida: Vec<f64>) -> Vec<f32> {
    salida.into_iter().map(|x| x as f32).collect()
}

/// El de fabrica: un chasquido seco y corto, sin pitido.
fn suave(sr: f64) -> Vec<f32> {
    let mut salida = vec![0.0f64; (sr * 0.055) as usize];
    let mut ruido = Ruido::nuevo();
    golpe(&mut salida, sr, &mut ruido, 0.0, |hp, k, t| {
        let caida = env(t, 0.0035);
        let cuerpo = env(t, 0.011);
        // El ruido filtrado da el «tic» de la pulsacion; los dos senos, el cuerpo de plastico.
        hp[k] * caida * 1.0 + seno(1_850.0, t) * cuerpo * 0.35 + seno(760.0, t) * cuerpo * 0.22
    });
    // Y el golpe de soltar, un poco mas flojo y tarde.
    golpe(&mut salida, sr, &mut ruido, 0.019, |hp, k, t| {
        hp[k] * env(t, 0.003) * 0.35 + seno(1_300.0, t) * env(t, 0.008) * 0.12
    });
    a_f32(salida)
}

/// Mas cuerpo y mas grave.
fn grave(sr: f64) -> Vec<f32> {
    let mut salida = vec![0.0f64; (sr * 0.08) as usize];
    let mut ruido = Ruido::nuevo();
    golpe(&mut salida, sr, &mut ruido, 0.0, |hp, k, t| {
        hp[k] * env(t, 0.005) * 0.7
            + seno(620.0, t) * env(t, 0.016) * 0.55
            + seno(310.0, t) * env(t, 0.024) * 0.35
    });
    golpe(&mut salida, sr, &mut ruido, 0.026, |hp, k, t| {
        hp[k] * env(t, 0.004) * 0.3 + seno(520.0, t) * env(t, 0.012) * 0.2
    });
    a_f32(salida)
}

/// Un solo «tic» de madera, sin golpe de soltar.
fn toque(sr: f64) -> Vec<f32> {
    let mut salida = vec![0.0f64; (sr * 0.045) as usize];
    let mut ruido = Ruido::nuevo();
    golpe(&mut salida, sr, &mut ruido, 0.0, |hp, k, t| {
        hp[k] * env(t, 0.0018) * 0.9
            + seno(2_400.0, t) * env(t, 0.0045) * 0.4
            + seno(1_100.0, t) * env(t, 0.007) * 0.2
    });
    a_f32(salida)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pico(muestras: &[f32]) -> f32 {
        muestras.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    }

    #[test]
    fn cada_sonido_dura_lo_que_tiene_que_durar_y_llega_al_uno() {
        for (cual, ms) in [
            (Some(ClicElegido::Suave), (40u64, 70u64)),
            (Some(ClicElegido::Grave), (60, 90)),
            (Some(ClicElegido::Toque), (30, 55)),
        ] {
            let s = sonido(cual.as_ref(), 48_000);
            let duracion = s.len() as u64 * 1000 / 48_000;
            assert!(
                (ms.0..=ms.1).contains(&duracion),
                "{cual:?} dura {duracion} ms"
            );
            assert!(
                (pico(&s) - 1.0).abs() < 1e-3,
                "{cual:?} con el pico en {}",
                pico(&s)
            );
        }
    }

    /// El de fabrica no lleva pitido agudo encima: eso fue justo lo que se descarto.
    #[test]
    fn el_suave_no_pita() {
        let s = sonido(None, 48_000);
        // La energia en 6 kHz no puede mandar sobre la de 1,8 kHz.
        let energia = |f: f64| {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (k, &m) in s.iter().enumerate() {
                let fase = std::f64::consts::TAU * f * k as f64 / 48_000.0;
                re += f64::from(m) * fase.cos();
                im -= f64::from(m) * fase.sin();
            }
            (re * re + im * im).sqrt()
        };
        assert!(energia(6000.0) < energia(1850.0), "sigue pitando");
    }

    /// El mismo sonido en cualquier maquina: el ruido va con semilla fija.
    #[test]
    fn el_mismo_clic_suena_igual_dos_veces() {
        assert_eq!(sonido(None, 48_000), sonido(None, 48_000));
    }

    #[test]
    fn a_otra_frecuencia_se_genera_a_esa_frecuencia() {
        let s = sonido(Some(&ClicElegido::Suave), 44_100);
        let duracion = s.len() as u64 * 1000 / 44_100;
        assert!((40..=70).contains(&duracion), "dura {duracion} ms");
    }

    /// Un propio que se puede leer suena; uno que no, cae en el suave en vez de reventar.
    #[test]
    fn un_propio_roto_suena_como_el_suave() {
        let roto = ClicElegido::Propio {
            ruta: "no-existe-esta-ruta.wav".into(),
        };
        assert_eq!(sonido(Some(&roto), 48_000), sonido(None, 48_000));
    }

    #[test]
    fn un_propio_de_verdad_suena_lo_que_trae() {
        let dir = std::env::temp_dir().join(format!("winshotx-clic-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let ruta = dir.join("propio.wav");
        let muestras: Vec<f32> = (0..4_800)
            .map(|k| (std::f32::consts::TAU * 500.0 * k as f32 / 48_000.0).sin() * 0.4)
            .collect();
        std::fs::write(&ruta, crate::encode::wav::escribir_mono16(&muestras, 48_000)).unwrap();
        let elegido = ClicElegido::Propio {
            ruta: ruta.to_string_lossy().to_string(),
        };
        let s = sonido(Some(&elegido), 48_000);
        assert_eq!(s.len(), muestras.len());
        assert!((pico(&s) - 1.0).abs() < 1e-3, "se normaliza al uno");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
