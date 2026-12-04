//! Los tipos que comparten las piezas: lo que se guarda al grabar y lo que pide el editor
//! al exportar, fijado una sola vez para que dos modulos no inventen el mismo tipo.
//!
//! **Nada de esto cambia lo que salia antes.** Todo viene vacio o apagado de serie, y una
//! peticion sin estos campos exporta exactamente igual que antes. Su espejo en el editor es
//! `src/lib/contrato.ts`: si cambia uno, cambia el otro en el mismo commit.

use serde::{Deserialize, Serialize};

// --- Lo que se guarda al grabar (`record::SessionData`) ---

/// Un puntero leido de Windows al grabar y guardado como PNG en la carpeta de la sesion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PunteroGuardado {
    pub id: u32,
    pub ancho: u32,
    pub alto: u32,
    /// El punto caliente, en pixeles de la propia imagen.
    pub caliente: (u32, u32),
    /// El PNG con la imagen, con transparencia.
    pub archivo: String,
}

/// Un rato en el que se escribio: de aqui sale esconder el puntero mientras se escribe.
///
/// **Solo cuando, nunca que.** `SessionData::teclas` guarda unicamente atajos con Ctrl, Alt
/// o Win, para que una contrasenna tecleada no acabe en el disco, y por eso de ahi no se
/// puede sacar cuando se escribia. Esto guarda el rato y nada mas: ni una tecla, ni cuantas.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TramoEscritura {
    pub desde_ms: u64,
    pub hasta_ms: u64,
    /// Donde estaba el cursor de texto al empezar, en pixeles de la region grabada, si
    /// Windows lo dio. En navegadores y apps de Electron muchas veces no lo da.
    #[serde(default)]
    pub caret: Option<(i32, i32)>,
}

// --- Lo que pide el editor al exportar ---

/// Cuanto se suaviza el puntero dibujado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Suavizado {
    Nada,
    Poco,
    Mucho,
}

/// El sonido de cada clic: uno de los tres de serie, o uno propio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "camelCase")]
pub enum ClicElegido {
    /// Un chasquido seco y corto, sin pitido: el de fabrica.
    Suave,
    /// Mas cuerpo y mas grave.
    Grave,
    /// Un solo «tic» de madera, sin golpe de soltar.
    Toque,
    /// Un archivo del usuario, ya copiado a la carpeta de la app
    /// (`sonidos::importar_sonido_de_clic`).
    Propio { ruta: String },
}

// --- Lo que trae una grabacion: sus pistas de sonido ---

/// Que pistas de sonido trae una grabacion, cada una en su archivo (`record::pistas`).
///
/// Antes el microfono se sumaba encima del sonido del PC mientras se grababa, y todo iba a
/// un solo `audio.pcm` que ya no se podia separar. Las sesiones de antes no traen esto, y
/// se abren y se guardan como siempre.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PistasGrabadas {
    /// El archivo con lo que sono en el PC, dentro de la carpeta de la sesion.
    pub sistema: Option<String>,
    /// Y el de la voz.
    pub microfono: Option<String>,
    /// Lo mas alto que sono cada una, en la escala de 16 bits: con esto el editor avisa de
    /// una pista muda o casi muda en vez de dejar que parezca que la vista previa se rompio.
    pub pico_sistema: Option<u16>,
    pub pico_microfono: Option<u16>,
    /// Cuantos decibelios se subio la del PC al grabar porque llego casi muda
    /// (`pistas::nivelar_si_casi_muda`), para que el editor lo diga. Sin subir, `None`.
    pub subida_sistema: Option<f32>,
    /// Con cuanto suena cada pista al exportar, de 0 a 1. `None` es uno: no se toco. Es lo que
    /// deja bajar la musica sin bajar la voz.
    #[serde(default)]
    pub volumen_sistema: Option<f32>,
    #[serde(default)]
    pub volumen_microfono: Option<f32>,
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_clic_elegido_viaja_como_lo_espera_el_editor() {
        let suave: ClicElegido = serde_json::from_str(r#"{"tipo": "suave"}"#).unwrap();
        assert_eq!(suave, ClicElegido::Suave);
        let grave: ClicElegido = serde_json::from_str(r#"{"tipo": "grave"}"#).unwrap();
        assert_eq!(grave, ClicElegido::Grave);
        let toque: ClicElegido = serde_json::from_str(r#"{"tipo": "toque"}"#).unwrap();
        assert_eq!(toque, ClicElegido::Toque);
        let propio: ClicElegido =
            serde_json::from_str(r#"{"tipo": "propio", "ruta": "C:\\clic.wav"}"#).unwrap();
        assert_eq!(
            propio,
            ClicElegido::Propio {
                ruta: "C:\\clic.wav".into()
            }
        );
    }

    /// Una sesion de antes de las pistas no trae la clave: tiene que abrirse igual.
    #[test]
    fn las_pistas_de_una_grabacion_vieja_salen_vacias() {
        let pistas: PistasGrabadas = serde_json::from_str("{}").unwrap();
        assert_eq!(pistas, PistasGrabadas::default());
        assert!(pistas.sistema.is_none() && pistas.microfono.is_none());
    }

    #[test]
    fn los_tres_suavizados_van_en_el_json_en_minusculas() {
        assert_eq!(serde_json::to_string(&Suavizado::Nada).unwrap(), "\"nada\"");
        let leido: Suavizado = serde_json::from_str("\"mucho\"").unwrap();
        assert_eq!(leido, Suavizado::Mucho);
    }

    #[test]
    fn un_tramo_de_escritura_sin_caret_tambien_se_lee() {
        let tramo: TramoEscritura =
            serde_json::from_str(r#"{"desdeMs": 100, "hastaMs": 900}"#).unwrap();
        assert_eq!(tramo.desde_ms, 100);
        assert_eq!(tramo.caret, None);
    }
}
