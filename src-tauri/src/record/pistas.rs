//! El sonido del PC y el microfono, cada uno en su archivo.
//!
//! Antes el microfono se sumaba encima del sonido del sistema mientras se grababa
//! (`audio.rs`), y todo acababa en un solo `audio.pcm`: despues no habia forma de bajar la
//! musica sin bajar la voz. Ahora cada fuente va a su archivo, en el mismo reloj y con el
//! mismo largo, y la mezcla se hace al guardar con los volumenes del editor.
//!
//! Los archivos son WAV y no PCM en crudo para que el editor los pueda poner en un `<audio>`
//! tal cual: la vista previa suena con los dos a la vez y cada uno a su volumen. Por dentro
//! llevan lo mismo que iba a `audio.pcm` (PCM de 16 bits con signo, en el formato del
//! maestro), con la cabecera de 44 bytes de siempre delante.
//!
//! Las grabaciones de antes no traen `SessionData::pistas`: su pista es `audio.pcm` entera,
//! y se abren y se guardan como siempre.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::{AudioInfo, SessionData};

/// El archivo con lo que suena en el PC.
pub const ARCHIVO_PC: &str = "sonido-pc.wav";
/// Y el de la voz.
pub const ARCHIVO_MICROFONO: &str = "microfono.wav";
/// Lo que ocupa la cabecera de un WAV de PCM sin nada mas: donde empiezan las muestras.
pub const CABECERA_WAV: u64 = 44;

/// Que es lo que suena en un archivo de la sesion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueSuena {
    /// Todo junto, como se grababa antes (`audio.pcm`).
    Todo,
    Pc,
    Microfono,
}

/// Un archivo de sonido de la sesion, listo para leer: donde esta, desde que byte empiezan
/// las muestras y que lleva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoDeSonido {
    pub ruta: PathBuf,
    pub desde_byte: u64,
    pub que: QueSuena,
}

/// Los archivos de sonido de una sesion, del PC al microfono. Vacio si no se grabo sonido.
pub fn de_la_sesion(session: &SessionData) -> Vec<ArchivoDeSonido> {
    if session.audio.is_none() {
        return Vec::new();
    }
    let Some(pistas) = session.pistas.as_ref() else {
        return vec![ArchivoDeSonido {
            ruta: session.audio_path(),
            desde_byte: 0,
            que: QueSuena::Todo,
        }];
    };
    let wav = |nombre: &Option<String>, que| {
        nombre.as_ref().map(|nombre| ArchivoDeSonido {
            ruta: session.dir.join(nombre),
            desde_byte: CABECERA_WAV,
            que,
        })
    };
    [
        wav(&pistas.sistema, QueSuena::Pc),
        wav(&pistas.microfono, QueSuena::Microfono),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// La ruta entera de cada pista que trae la sesion, para que el editor la ponga a sonar.
/// `(None, None)` en las grabaciones de antes: ahi suena el video de vista previa.
pub fn rutas(session: &SessionData) -> (Option<String>, Option<String>) {
    let mut pc = None;
    let mut microfono = None;
    for archivo in de_la_sesion(session) {
        let ruta = Some(archivo.ruta.to_string_lossy().to_string());
        match archivo.que {
            QueSuena::Pc => pc = ruta,
            QueSuena::Microfono => microfono = ruta,
            QueSuena::Todo => {}
        }
    }
    (pc, microfono)
}

/// Todo el sonido de la sesion de una pieza, con las pistas sumadas como se grababa antes.
pub fn mezcla_entera(session: &SessionData) -> Option<Vec<u8>> {
    let mut mezcla: Option<Vec<u8>> = None;
    for archivo in de_la_sesion(session) {
        let mut datos = std::fs::read(&archivo.ruta).ok()?;
        datos.drain(..(archivo.desde_byte as usize).min(datos.len()));
        mezcla = Some(match mezcla {
            None => datos,
            Some(mut antes) => {
                sumar_pcm16(&mut antes, &datos, 1.0, 1.0);
                antes
            }
        });
    }
    mezcla
}

/// `base = base * a + encima * b`, muestra a muestra en PCM de 16 bits, sin dar la vuelta
/// en los topes: lo que se pasa se queda en el tope, que sonar mas alto es mejor que un
/// chasquido. Si `encima` es mas larga, `base` crece con silencio para que no se pierda.
pub fn sumar_pcm16(base: &mut Vec<u8>, encima: &[u8], a: f32, b: f32) {
    if encima.len() > base.len() {
        base.resize(encima.len() & !1, 0);
    }
    let mut otra = encima.chunks_exact(2);
    for muestra in base.chunks_exact_mut(2) {
        let de_base = f32::from(i16::from_le_bytes([muestra[0], muestra[1]])) * a;
        let de_encima = otra
            .next()
            .map_or(0.0, |m| f32::from(i16::from_le_bytes([m[0], m[1]])) * b);
        let suma = (de_base + de_encima)
            .round()
            .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        muestra.copy_from_slice(&suma.to_le_bytes());
    }
}

/// La cabecera de un WAV de PCM de 16 bits con `datos` bytes de sonido detras.
pub fn cabecera_wav(info: AudioInfo, datos: u64) -> [u8; 44] {
    // Un WAV mide como mucho cuatro gigas; por encima se dice el tope y quien lo lee sigue
    // hasta el final del archivo. A 48 kHz en estereo son seis horas.
    let datos = datos.min(u64::from(u32::MAX - 36)) as u32;
    let canales = info.channels.max(1);
    let bloque = canales * 2;
    let mut c = [0u8; 44];
    c[0..4].copy_from_slice(b"RIFF");
    c[4..8].copy_from_slice(&(36 + datos).to_le_bytes());
    c[8..12].copy_from_slice(b"WAVE");
    c[12..16].copy_from_slice(b"fmt ");
    c[16..20].copy_from_slice(&16u32.to_le_bytes());
    c[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM entero
    c[22..24].copy_from_slice(&canales.to_le_bytes());
    c[24..28].copy_from_slice(&info.sample_rate.to_le_bytes());
    c[28..32].copy_from_slice(&(info.sample_rate * u32::from(bloque)).to_le_bytes());
    c[32..34].copy_from_slice(&bloque.to_le_bytes());
    c[34..36].copy_from_slice(&16u16.to_le_bytes());
    c[36..40].copy_from_slice(b"data");
    c[40..44].copy_from_slice(&datos.to_le_bytes());
    c
}

/// Un WAV que se va escribiendo mientras se graba. La cabecera se escribe al abrir con el
/// tamanno a cero y se corrige al cerrar, cuando ya se sabe cuanto ha sonado.
pub struct EscritorWav {
    archivo: BufWriter<File>,
    /// Donde esta, para poder nivelarlo al cerrar (`cerrar_y_nivelar`).
    ruta: PathBuf,
    info: AudioInfo,
    escritos: u64,
    /// La muestra mas alta escrita, en valor absoluto: dice si la pista se oye (`pico`).
    pico: u16,
    /// Lo mas alto de cada trozo de 50 ms que sono (`nivel`), y el trozo que se esta llenando.
    picos_de_trozo: Vec<u16>,
    trozo_pico: u16,
    trozo_muestras: u32,
    muestras_por_trozo: u32,
}

/// Lo que dura cada trozo con el que se mide el nivel (`EscritorWav::nivel`).
const MS_POR_TROZO: u32 = 50;
/// Por debajo de esto (-72 dBFS) un trozo es silencio y no cuenta para el nivel: un video en
/// pausa no tiene que bajar la cuenta.
const SONANDO: u16 = 8;

impl EscritorWav {
    pub fn crear(ruta: &Path, info: AudioInfo) -> std::io::Result<Self> {
        let mut archivo = BufWriter::new(File::create(ruta)?);
        archivo.write_all(&cabecera_wav(info, 0))?;
        Ok(Self {
            archivo,
            ruta: ruta.to_path_buf(),
            info,
            escritos: 0,
            pico: 0,
            picos_de_trozo: Vec::new(),
            trozo_pico: 0,
            trozo_muestras: 0,
            muestras_por_trozo: (info.sample_rate * u32::from(info.channels) * MS_POR_TROZO
                / 1000)
                .max(1),
        })
    }

    /// Añade PCM de 16 bits. Lo que no se pueda escribir se pierde, pero no para la
    /// grabacion: la imagen vale mas que el sonido.
    pub fn escribir(&mut self, pcm: &[u8]) {
        if self.archivo.write_all(pcm).is_ok() {
            self.escritos += pcm.len() as u64;
            for muestra in pcm.chunks_exact(2) {
                let alto = i16::from_le_bytes([muestra[0], muestra[1]]).unsigned_abs();
                self.pico = self.pico.max(alto);
                self.trozo_pico = self.trozo_pico.max(alto);
                self.trozo_muestras += 1;
                if self.trozo_muestras == self.muestras_por_trozo {
                    if self.trozo_pico >= SONANDO {
                        self.picos_de_trozo.push(self.trozo_pico);
                    }
                    (self.trozo_pico, self.trozo_muestras) = (0, 0);
                }
            }
        }
    }

    /// Lo mas alto que sono la pista, en la escala de 16 bits (0 es silencio exacto y 32768
    /// el tope). Con esto el editor dice «no se grabo nada» en vez de dejar que parezca que
    /// la vista previa esta rota.
    pub fn pico(&self) -> u16 {
        self.pico
    }

    /// Lo alto que suena la pista casi todo el rato: el pico de los trozos de 50 ms que
    /// suenan, dejando fuera el 10 % mas alto. Es con lo que se decide si esta casi muda,
    /// y no con `pico`: un aviso de Windows a volumen normal en mitad de un video casi mudo
    /// lo dejaba sin subir. 0 si no sono nada.
    pub fn nivel(&self) -> u16 {
        let mut picos = self.picos_de_trozo.clone();
        if self.trozo_muestras > 0 && self.trozo_pico >= SONANDO {
            picos.push(self.trozo_pico);
        }
        if picos.is_empty() {
            return 0;
        }
        let i = ((picos.len() as f32 * 0.9).ceil() as usize).clamp(1, picos.len()) - 1;
        *picos.select_nth_unstable(i).1
    }

    /// Cierra el archivo con su tamanno de verdad en la cabecera. Devuelve cuantos bytes de
    /// sonido lleva: sin uno solo, esa pista no existe.
    pub fn cerrar(mut self) -> u64 {
        let cerrado = self.archivo.flush().is_ok()
            && self.archivo.get_mut().seek(SeekFrom::Start(0)).is_ok()
            && self
                .archivo
                .get_mut()
                .write_all(&cabecera_wav(self.info, self.escritos))
                .is_ok()
            && self.archivo.get_mut().flush().is_ok();
        if cerrado {
            self.escritos
        } else {
            0
        }
    }

    /// Cierra como `cerrar`, y si la pista llego casi muda la sube (`nivelar_si_casi_muda`).
    /// `con_voz`: si la grabacion trae una voz que se oye, para no taparla. Devuelve los
    /// bytes de sonido, el pico que queda en el archivo y por cuanto se multiplico, si se subio.
    pub fn cerrar_y_nivelar(self, con_voz: bool) -> (u64, u16, Option<f32>) {
        let ruta = self.ruta.clone();
        let (pico, nivel) = (self.pico, self.nivel());
        let escritos = self.cerrar();
        if escritos == 0 {
            return (0, pico, None);
        }
        match nivelar_si_casi_muda(&ruta, nivel, con_voz) {
            Some((nuevo, ganancia)) => (escritos, nuevo, Some(ganancia)),
            None => (escritos, pico, None),
        }
    }
}

/// Lo que queda de las dos pistas al cerrar una grabacion (`cerrar_las_dos`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cerradas {
    /// La del PC, si sono algo: su pico y, si llego casi muda, cuanto se subio.
    pub pc: Option<(u16, Option<f32>)>,
    /// La del microfono, si entro algo: su pico, ya sin el eco.
    pub microfono: Option<u16>,
    /// Lo que se quito del microfono de lo que oyo de los altavoces (`eco`).
    pub eco: Option<super::eco::EcoQuitado>,
}

/// Cierra las dos pistas de una grabacion, las que haya, y las deja listas para el editor.
///
/// En este orden, y por eso van juntas: primero se quita del microfono lo que oyo de los
/// altavoces (`eco::quitar_eco_del_microfono`), que necesita las dos cerradas; y despues se
/// sube la del PC si llego casi muda (`nivelar_si_casi_muda`), menos si queda una voz que se
/// oye. Mirarlo antes de quitar el eco contaba la tele que oyo el microfono como si fuera voz.
pub fn cerrar_las_dos(pc: Option<EscritorWav>, microfono: Option<EscritorWav>) -> Cerradas {
    let mut nivel_voz = microfono.as_ref().map_or(0, EscritorWav::nivel);
    let microfono = microfono.and_then(|wav| {
        let (ruta, pico) = (wav.ruta.clone(), wav.pico);
        (wav.cerrar() > 0).then_some((ruta, pico))
    });
    let pc = pc.and_then(|wav| {
        let (ruta, pico, nivel) = (wav.ruta.clone(), wav.pico, wav.nivel());
        (wav.cerrar() > 0).then_some((ruta, pico, nivel))
    });
    let mut cerradas = Cerradas {
        microfono: microfono.as_ref().map(|(_, pico)| *pico),
        ..Default::default()
    };
    if let (Some((ruta_mic, _)), Some((ruta_pc, _, _))) = (&microfono, &pc) {
        match super::eco::quitar_eco_del_microfono(ruta_mic, ruta_pc) {
            Ok(Some(hecho)) => {
                eprintln!(
                    "[sonido] quitado el eco de los altavoces del micrófono: llegaba {} ms tarde, la pista baja {:.1} dB",
                    hecho.retraso_ms, hecho.bajada_db
                );
                nivel_voz = hecho.nivel;
                cerradas.microfono = Some(hecho.pico);
                cerradas.eco = Some(hecho);
            }
            Ok(None) => {}
            // El archivo se queda como estaba: el limpio se escribe aparte y solo lo sustituye
            // si sale entero.
            Err(error) => eprintln!("[sonido] no se ha podido quitar el eco del micrófono: {error}"),
        }
    }
    let con_voz = nivel_voz >= PICO_CASI_MUDO;
    cerradas.pc = pc.map(|(ruta, pico, nivel)| match nivelar_si_casi_muda(&ruta, nivel, con_voz) {
        // En decibelios, que es como se dice en el editor.
        Some((nuevo, ganancia)) => (nuevo, Some((20.0 * ganancia.log10() * 10.0).round() / 10.0)),
        None => (pico, None),
    });
    cerradas
}

/// Por debajo de este pico (-40 dBFS) una pista no se oye: es el `CASI_MUDA` del editor.
pub const PICO_CASI_MUDO: u16 = 328;
/// Hasta donde se sube una pista casi muda: su nivel (`EscritorWav::nivel`) a -6 dBFS, como un
/// video normal. Lo que pase de ahi se dobla suave hacia el tope (`limitar`).
const PICO_NIVELADO: f32 = 16_384.0;
/// Y si la grabacion trae una voz que se oye, solo hasta -20 dBFS: de fondo, debajo de ella.
/// Alguien que pone la musica baja a proposito para hablar encima no quiere que le gane.
const PICO_NIVELADO_CON_VOZ: f32 = 3_277.0;
/// Y como mucho cuanto se multiplica: x100 son +40 dB. Mas que eso ya es subir el siseo.
const GANANCIA_MAXIMA: f32 = 100.0;

/// Sube una pista casi muda, en el mismo archivo, para que su `nivel` llegue a `PICO_NIVELADO`
/// (o a `PICO_NIVELADO_CON_VOZ`), y devuelve el pico que queda y por cuanto se multiplico. Una
/// muda del todo (nivel 0) o una que ya se oye se quedan como estan (`None`).
///
/// **Por que:** winshotx graba lo que suena en el PC DESPUES de la rueda de cada app en el
/// mezclador de Windows, y con un navegador al 10 % el video llego a -56 dB: se grababa, pero
/// no se oia ni en la vista previa ni en el archivo. Lo que sube es casi todo la senal: llega
/// ya en 16 bits, y a x100 el ruido de redondear queda por debajo de -55 dBFS, sin siseo de
/// microfono que agrandar. La voz no se toca: un microfono bajo trae su siseo, y subirlo lo
/// agranda.
pub fn nivelar_si_casi_muda(ruta: &Path, nivel: u16, con_voz: bool) -> Option<(u16, f32)> {
    if nivel == 0 || nivel >= PICO_CASI_MUDO {
        return None;
    }
    let objetivo = if con_voz {
        PICO_NIVELADO_CON_VOZ
    } else {
        PICO_NIVELADO
    };
    let ganancia = (objetivo / f32::from(nivel)).min(GANANCIA_MAXIMA);
    match multiplicar(ruta, ganancia) {
        Ok(nuevo) => Some((nuevo, ganancia)),
        Err(error) => {
            eprintln!("[sonido] no se ha podido subir {}: {error}", ruta.display());
            None
        }
    }
}

/// Lo que pasa de -6 dBFS tras subir se dobla suave hacia el tope en vez de cortarse: un aviso
/// de Windows en mitad de un video casi mudo sale x100 y, sin esto, se daria contra el tope.
fn limitar(x: f32) -> f32 {
    const UMBRAL: f32 = 16_384.0;
    const RESTO: f32 = 32_767.0 - UMBRAL;
    let a = x.abs();
    if a <= UMBRAL {
        return x;
    }
    (UMBRAL + RESTO * ((a - UMBRAL) / RESTO).tanh()).copysign(x)
}

/// Multiplica las muestras del WAV por `ganancia`, a trozos de un mega y en su sitio: una
/// grabacion de una hora son 690 MB y no tienen por que pasar enteros por la memoria.
fn multiplicar(ruta: &Path, ganancia: f32) -> std::io::Result<u16> {
    use std::io::Read;
    let mut archivo = std::fs::OpenOptions::new().read(true).write(true).open(ruta)?;
    let mut trozo = vec![0u8; 1 << 20];
    let mut posicion = CABECERA_WAV;
    let mut pico = 0u16;
    loop {
        archivo.seek(SeekFrom::Start(posicion))?;
        let mut leidos = 0;
        while leidos < trozo.len() {
            let n = archivo.read(&mut trozo[leidos..])?;
            if n == 0 {
                break;
            }
            leidos += n;
        }
        if leidos == 0 {
            break;
        }
        // A byte par, para no partir una muestra entre dos trozos.
        let usados = leidos & !1;
        for muestra in trozo[..usados].chunks_exact_mut(2) {
            let valor = f32::from(i16::from_le_bytes([muestra[0], muestra[1]])) * ganancia;
            let nuevo = limitar(valor).round().clamp(-32_768.0, 32_767.0) as i16;
            pico = pico.max(nuevo.unsigned_abs());
            muestra.copy_from_slice(&nuevo.to_le_bytes());
        }
        archivo.seek(SeekFrom::Start(posicion))?;
        archivo.write_all(&trozo[..usados])?;
        posicion += usados as u64;
        if leidos < trozo.len() {
            break;
        }
    }
    archivo.flush()?;
    Ok(pico)
}

/// Lee un WAV de los que escribe `EscritorWav`, entero, y devuelve su formato y sus
/// muestras crudas (PCM de 16 bits, con todos sus canales).
///
/// A diferencia de `encode::wav::leer`, que normaliza a -1..1 en mono y sirve para traer un
/// sonido de fuera, este devuelve los bytes tal cual: es para releer lo que grabo la propia
/// app, y ahi los bytes son la verdad.
pub fn leer_wav(ruta: &Path) -> Option<(AudioInfo, Vec<u8>)> {
    use std::io::Read;
    let mut todo = Vec::new();
    File::open(ruta).ok()?.read_to_end(&mut todo).ok()?;
    if todo.len() < 44
        || &todo[0..4] != b"RIFF"
        || &todo[8..12] != b"WAVE"
        || &todo[36..40] != b"data"
    {
        return None;
    }
    let u32_en = |i: usize| u32::from_le_bytes([todo[i], todo[i + 1], todo[i + 2], todo[i + 3]]);
    let info = AudioInfo {
        channels: u16::from_le_bytes([todo[22], todo[23]]),
        sample_rate: u32_en(24),
    };
    let datos = u32_en(40) as usize;
    if u32_en(4) as usize != 36 + datos || todo.len() != 44 + datos {
        return None;
    }
    Some((info, todo[44..].to_vec()))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "winshotx-pistas-{nombre}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const INFO: AudioInfo = AudioInfo {
        channels: 2,
        sample_rate: 48_000,
    };

    /// Las muestras de un WAV escrito por nosotros, para comprobar que llegan enteras.
    fn leer_pcm(ruta: &Path, canales: u16) -> Vec<i16> {
        let bytes = std::fs::read(ruta).unwrap();
        let (muestras, frecuencia) = crate::encode::wav::leer(&bytes).unwrap();
        assert_eq!(frecuencia, 48_000);
        // Se devuelven las de los dos canales tal cual, sin promediar.
        let datos = &bytes[CABECERA_WAV as usize..];
        let _ = canales;
        let _ = muestras;
        datos
            .chunks_exact(2)
            .map(|m| i16::from_le_bytes([m[0], m[1]]))
            .collect()
    }

    #[test]
    fn la_cabecera_cuadra_consigo_misma() {
        let c = cabecera_wav(INFO, 1_000);
        assert_eq!(&c[0..4], b"RIFF");
        assert_eq!(&c[8..12], b"WAVE");
        assert_eq!(&c[36..40], b"data");
        let leer16 = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
        let leer32 = |i: usize| u32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
        assert_eq!(leer16(22), 2, "estereo");
        assert_eq!(leer32(24), 48_000);
        assert_eq!(leer16(34), 16, "16 bits");
        assert_eq!(leer32(40), 1_000, "los bytes que se le dicen");
        assert_eq!(leer32(4), 36 + 1_000, "y el tamanno del RIFF");
    }

    #[test]
    fn una_pista_que_suena_se_cierra_con_su_tamanno_y_se_lee() {
        let dir = carpeta("escribir");
        let ruta = dir.join("pc.wav");
        let mut wav = EscritorWav::crear(&ruta, INFO).unwrap();
        // Un cuarto de segundo de un tono a la mitad de volumen.
        let muestras: Vec<i16> = (0..12_000)
            .map(|k| ((k as f32 * 0.1).sin() * 16_000.0) as i16)
            .collect();
        let bytes: Vec<u8> = muestras.iter().flat_map(|m| m.to_le_bytes()).collect();
        wav.escribir(&bytes);
        assert!(wav.pico() > 8_000, "el pico tiene que ver la senal");
        let escritos = wav.cerrar();
        assert_eq!(escritos, bytes.len() as u64);
        assert_eq!(leer_pcm(&ruta, 2), muestras);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn una_pista_en_silencio_no_cuenta_como_sonido() {
        let dir = carpeta("muda");
        let ruta = dir.join("pc.wav");
        let mut wav = EscritorWav::crear(&ruta, INFO).unwrap();
        wav.escribir(&vec![0u8; 4_800]);
        assert_eq!(wav.nivel(), 0, "el silencio no tiene nivel");
        assert_eq!(wav.pico(), 0);
        let (escritos, pico, subida) = wav.cerrar_y_nivelar(false);
        assert_eq!(escritos, 4_800, "los bytes estan, aunque no suenen");
        assert_eq!(pico, 0);
        assert_eq!(subida, None, "una muda del todo no se sube");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Lo de la 14-nov:** una pista grabada a -56 dB se sube al cerrar, que es lo que hace
    /// que el video se oiga.
    #[test]
    fn una_pista_casi_muda_se_sube_al_cerrar_y_suena() {
        let dir = carpeta("casi-muda");
        let ruta = dir.join("pc.wav");
        let mut wav = EscritorWav::crear(&ruta, INFO).unwrap();
        let flojas: Vec<i16> = (0..48_000)
            .map(|k| ((k as f32 * 0.05).sin() * 40.0) as i16)
            .collect();
        let bytes: Vec<u8> = flojas.iter().flat_map(|m| m.to_le_bytes()).collect();
        wav.escribir(&bytes);
        assert!(wav.nivel() < PICO_CASI_MUDO, "tiene que estar casi muda: {}", wav.nivel());
        let (_, pico, subida) = wav.cerrar_y_nivelar(false);
        assert!(subida.is_some(), "no se ha subido");
        assert!(
            pico >= PICO_CASI_MUDO,
            "despues de subirla tiene que oirse: {pico}"
        );
        let leidas = leer_pcm(&ruta, 2);
        let ahora = leidas.iter().fold(0u16, |m, v| m.max(v.unsigned_abs()));
        assert_eq!(ahora, pico, "el pico del archivo y el que se dice, el mismo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Con una voz que se oye, la del PC se queda de fondo y no la tapa.
    #[test]
    fn con_voz_la_del_pc_se_queda_debajo() {
        let dir = carpeta("con-voz");
        let ruta = dir.join("pc.wav");
        let mut wav = EscritorWav::crear(&ruta, INFO).unwrap();
        let flojas: Vec<i16> = (0..48_000)
            .map(|k| ((k as f32 * 0.05).sin() * 40.0) as i16)
            .collect();
        let bytes: Vec<u8> = flojas.iter().flat_map(|m| m.to_le_bytes()).collect();
        wav.escribir(&bytes);
        let (_, con_voz, _) = wav.cerrar_y_nivelar(true);
        // Y el mismo archivo otra vez, sin voz: tiene que quedar mas alto.
        let mut wav = EscritorWav::crear(&ruta, INFO).unwrap();
        wav.escribir(&bytes);
        let (_, sin_voz, _) = wav.cerrar_y_nivelar(false);
        assert!(
            con_voz < sin_voz,
            "debajo de la voz tiene que quedar mas bajo: {con_voz} contra {sin_voz}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lo que pasa del umbral se dobla hacia el tope en vez de cortarse en seco: un aviso en
    /// mitad de un video casi mudo sale x100 y sin esto se daria contra el tope.
    #[test]
    fn limitar_no_corta_en_seco() {
        let arriba = limitar(32_767.0);
        assert!(arriba < 32_767.0, "no llega al tope: {arriba}");
        assert!(arriba > 28_000.0, "pero se queda cerca: {arriba}");
        assert_eq!(limitar(1_000.0), 1_000.0, "por debajo no toca nada");
        assert!(limitar(-32_767.0) < 0.0, "y el signo se conserva");
        // Y no da la vuelta: lo que entra muy por encima sigue siendo positivo.
        assert!(limitar(80_000.0) > 0.0);
    }

    #[test]
    fn dos_pistas_del_mismo_largo_se_suman_sin_dar_la_vuelta() {
        let mut base: Vec<u8> = [30_000i16, -30_000]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let encima: Vec<u8> = [30_000i16, -30_000]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        sumar_pcm16(&mut base, &encima, 1.0, 1.0);
        let leidas: Vec<i16> = base
            .chunks_exact(2)
            .map(|m| i16::from_le_bytes([m[0], m[1]]))
            .collect();
        assert_eq!(
            leidas,
            vec![i16::MAX, i16::MIN],
            "al tope, no al reves: el negativo se queda en el suelo, no da la vuelta"
        );
    }

    #[test]
    fn una_grabacion_vieja_sin_pistas_suena_a_su_audio_pcm() {
        let sesion = SessionData {
            audio: Some(INFO),
            pistas: None,
            ..SessionData::de_prueba()
        };
        let archivos = de_la_sesion(&sesion);
        assert_eq!(archivos.len(), 1);
        assert_eq!(archivos[0].que, QueSuena::Todo);
        assert_eq!(archivos[0].desde_byte, 0);
        assert_eq!(rutas(&sesion), (None, None));
    }

    #[test]
    fn una_grabacion_con_dos_pistas_da_las_dos_rutas() {
        let sesion = SessionData {
            audio: Some(INFO),
            pistas: Some(crate::contrato::PistasGrabadas {
                sistema: Some(ARCHIVO_PC.to_string()),
                microfono: Some(ARCHIVO_MICROFONO.to_string()),
                ..Default::default()
            }),
            ..SessionData::de_prueba()
        };
        let (pc, microfono) = rutas(&sesion);
        assert!(pc.unwrap().ends_with(ARCHIVO_PC));
        assert!(microfono.unwrap().ends_with(ARCHIVO_MICROFONO));
    }
}
