//! Leer y escribir WAV de PCM de 16 bits, sin dependencias.
//!
//! Lo usan los sonidos propios del usuario (`sonidos.rs`), el clic del obturador y la
//! pista de audio de los clics al exportar (`encode::clic`). Un WAV es lo unico que
//! `PlaySoundW` sabe tocar sin ayuda, y es lo que se lee de un archivo propio antes de
//! convertirlo a nuestras muestras.
//!
//! **Lo que entra es de 8, 16, 24 o 32 bits enteros o coma flotante**, en uno o varios
//! canales: lo que suelta cualquier editor. La salida son muestras de -1 a 1 en mono.

use crate::error::{AppError, Result};

/// Lee un WAV y devuelve sus muestras en mono, de -1 a 1, y su frecuencia.
///
/// Acepta los bloques `fmt ` y `data` en cualquier orden y se salta los que no conoce
/// (`LIST`, `fact`, los de metadatos). Los canales se promedian.
pub fn leer(bytes: &[u8]) -> Result<(Vec<f32>, u32)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AppError::Msg("eso no es un WAV".into()));
    }

    let mut canales = 0u16;
    let mut frecuencia = 0u32;
    let mut bits = 0u16;
    let mut formato = 1u16; // 1 es PCM entero, 3 es coma flotante
    let mut datos: Option<&[u8]> = None;

    let mut i = 12;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let tamanno = u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]])
            as usize;
        let cuerpo = i + 8;
        let fin = (cuerpo + tamanno).min(bytes.len());
        match id {
            b"fmt " if tamanno >= 16 => {
                formato = u16::from_le_bytes([bytes[cuerpo], bytes[cuerpo + 1]]);
                canales = u16::from_le_bytes([bytes[cuerpo + 2], bytes[cuerpo + 3]]);
                frecuencia = u32::from_le_bytes([
                    bytes[cuerpo + 4],
                    bytes[cuerpo + 5],
                    bytes[cuerpo + 6],
                    bytes[cuerpo + 7],
                ]);
                bits = u16::from_le_bytes([bytes[cuerpo + 14], bytes[cuerpo + 15]]);
                // El formato extensible (0xFFFE) dice el de verdad al final del bloque.
                if formato == 0xFFFE && tamanno >= 26 && cuerpo + 26 <= bytes.len() {
                    formato = u16::from_le_bytes([bytes[cuerpo + 24], bytes[cuerpo + 25]]);
                }
            }
            b"data" => datos = Some(&bytes[cuerpo..fin]),
            _ => {}
        }
        // Los bloques van a byte par: uno de tamanno impar lleva un relleno detras.
        i = cuerpo + tamanno + (tamanno & 1);
    }

    let datos = datos.ok_or_else(|| AppError::Msg("ese WAV no trae sonido".into()))?;
    if canales == 0 || frecuencia == 0 || bits == 0 {
        return Err(AppError::Msg("ese WAV no dice cómo suena".into()));
    }
    let muestras = a_flotantes(datos, u32::from(canales), bits, formato)?;
    Ok((muestras, frecuencia))
}

/// De los bytes crudos a muestras de -1 a 1, promediando los canales.
fn a_flotantes(datos: &[u8], canales: u32, bits: u16, formato: u16) -> Result<Vec<f32>> {
    let bloque = (u32::from(bits) / 8).max(1) as usize;
    let paso = bloque * canales as usize;
    if paso == 0 {
        return Err(AppError::Msg("ese WAV no dice cómo suena".into()));
    }
    let mut salida = Vec::with_capacity(datos.len() / paso);
    for instante in datos.chunks_exact(paso) {
        let mut suma = 0.0f32;
        for c in 0..canales as usize {
            let m = &instante[c * bloque..(c + 1) * bloque];
            suma += match (formato, bits) {
                (3, 32) => f32::from_le_bytes([m[0], m[1], m[2], m[3]]),
                (3, 64) => f64::from_le_bytes([
                    m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7],
                ]) as f32,
                (_, 8) => (f32::from(m[0]) - 128.0) / 128.0,
                (_, 16) => f32::from(i16::from_le_bytes([m[0], m[1]])) / 32_768.0,
                (_, 24) => {
                    let crudo = i32::from_le_bytes([0, m[0], m[1], m[2]]) >> 8;
                    crudo as f32 / 8_388_608.0
                }
                (_, 32) => {
                    i32::from_le_bytes([m[0], m[1], m[2], m[3]]) as f32 / 2_147_483_648.0
                }
                _ => return Err(AppError::Msg(format!("un WAV de {bits} bits no se lee"))),
            };
        }
        // Promediar los canales y recortar: un archivo mal normalizado no puede dar la
        // vuelta al convertirlo a entero al escribir el video.
        salida.push((suma / canales as f32).clamp(-1.0, 1.0));
    }
    Ok(salida)
}

/// Un WAV de un canal y 16 bits, que es lo que `PlaySoundW` sabe tocar.
pub fn escribir_mono16(muestras: &[f32], frecuencia: u32) -> Vec<u8> {
    let datos = muestras.len() * 2;
    let mut wav = Vec::with_capacity(44 + datos);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + datos) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM entero
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&frecuencia.to_le_bytes());
    wav.extend_from_slice(&(frecuencia * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(datos as u32).to_le_bytes());
    for m in muestras {
        let v = (m.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        wav.extend_from_slice(&v.to_le_bytes());
    }
    wav
}

/// Lleva unas muestras de una frecuencia a otra.
///
/// Interpolacion lineal: para un clic y para voz es indistinguible, y un remuestreador de
/// los buenos es una biblioteca entera para una diferencia que no se oye.
pub fn a_frecuencia(muestras: &[f32], de: u32, a: u32) -> Vec<f32> {
    if de == a || de == 0 || a == 0 || muestras.is_empty() {
        return muestras.to_vec();
    }
    let cuantas = ((muestras.len() as u64 * u64::from(a)) / u64::from(de)).max(1) as usize;
    let paso = muestras.len() as f32 / cuantas as f32;
    (0..cuantas)
        .map(|i| {
            let sitio = i as f32 * paso;
            let izquierda = sitio.floor() as usize;
            let derecha = (izquierda + 1).min(muestras.len() - 1);
            let peso = sitio - izquierda as f32;
            let a0 = muestras[izquierda.min(muestras.len() - 1)];
            let a1 = muestras[derecha];
            a0 + (a1 - a0) * peso
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seno(ms: u32, frecuencia: u32, hz: f32) -> Vec<f32> {
        (0..frecuencia * ms / 1000)
            .map(|k| (std::f32::consts::TAU * hz * k as f32 / frecuencia as f32).sin() * 0.5)
            .collect()
    }

    #[test]
    fn lo_que_se_escribe_se_vuelve_a_leer() {
        let original = seno(100, 48_000, 440.0);
        let wav = escribir_mono16(&original, 48_000);
        let (leido, frecuencia) = leer(&wav).unwrap();
        assert_eq!(frecuencia, 48_000);
        assert_eq!(leido.len(), original.len());
        let error = leido
            .iter()
            .zip(&original)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        // 16 bits son 1/32768 de paso: el redondeo no puede pasar de ahi.
        assert!(error < 1.0 / 30_000.0, "la mayor diferencia: {error}");
    }

    #[test]
    fn un_bloque_que_no_es_de_sonido_se_salta() {
        // Un `LIST` delante del `data`, que es lo que pone cualquier editor.
        let base = escribir_mono16(&seno(20, 44_100, 220.0), 44_100);
        let mut con_lista = base[..36].to_vec();
        con_lista.extend_from_slice(b"LIST");
        con_lista.extend_from_slice(&4u32.to_le_bytes());
        con_lista.extend_from_slice(b"INFO");
        con_lista.extend_from_slice(&base[36..]);
        let (muestras, frecuencia) = leer(&con_lista).unwrap();
        assert_eq!(frecuencia, 44_100);
        assert!(!muestras.is_empty());
    }

    #[test]
    fn el_estereo_se_promedia_a_un_canal() {
        // Dos canales en los que uno va a +0.5 y el otro a -0.5: la media es cero.
        let mut wav = escribir_mono16(&[0.0; 4], 48_000);
        wav[22] = 2; // dos canales
        wav[28..32].copy_from_slice(&(48_000u32 * 4).to_le_bytes());
        wav[32] = 4;
        // Un instante: 0.5 y -0.5 en 16 bits.
        let datos: Vec<u8> = [16_383i16, -16_384]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        wav[40..44].copy_from_slice(&(datos.len() as u32).to_le_bytes());
        wav.truncate(44);
        wav.extend_from_slice(&datos);
        let (muestras, _) = leer(&wav).unwrap();
        assert_eq!(muestras.len(), 1);
        assert!(muestras[0].abs() < 0.001, "quedo en {}", muestras[0]);
    }

    #[test]
    fn el_estereo_de_verdad_sale_a_la_mitad_de_largo() {
        let mono = seno(50, 48_000, 300.0);
        let mut wav = escribir_mono16(&mono, 48_000);
        let datos: Vec<u8> = mono
            .iter()
            .flat_map(|m| {
                let v = ((m * 32_767.0) as i16).to_le_bytes();
                [v[0], v[1], v[0], v[1]]
            })
            .collect();
        wav[22] = 2;
        wav[28..32].copy_from_slice(&(48_000u32 * 4).to_le_bytes());
        wav[32] = 4;
        wav[40..44].copy_from_slice(&(datos.len() as u32).to_le_bytes());
        wav.truncate(44);
        wav.extend_from_slice(&datos);
        let (muestras, _) = leer(&wav).unwrap();
        assert_eq!(muestras.len(), mono.len());
    }

    #[test]
    fn lo_que_no_es_un_wav_se_dice_sin_reventar() {
        assert!(leer(b"esto no es un sonido").is_err());
        assert!(leer(b"RIFF0000WAVE").is_err());
    }

    #[test]
    fn cambiar_la_frecuencia_cambia_el_largo_en_la_proporcion() {
        let muestras = vec![0.5f32; 44_100];
        assert_eq!(a_frecuencia(&muestras, 44_100, 48_000).len(), 48_000);
        assert_eq!(a_frecuencia(&muestras, 48_000, 24_000).len(), 22_050);
        // Y si ya esta a esa frecuencia, no se toca.
        assert_eq!(a_frecuencia(&muestras, 44_100, 44_100), muestras);
    }
}
