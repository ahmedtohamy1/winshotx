//! Los aros de los clics, el puntero y la pastilla de los atajos, dibujados **al exportar**.
//!
//! Antes se pintaban sobre los fotogramas mientras se grababa, y eso tenía dos problemas.
//!
//! El primero es que quedaban cocidos: había que decidir antes de grabar si se querían, y
//! si te arrepentías, a grabar otra vez. El segundo aparece con el zoom: un aro cocido se
//! amplía con la imagen, así que al acercarse la cámara salía gordo y borroso. Dibujándolo
//! aquí sale del mismo tamaño y nítido, esté la cámara donde esté.
//!
//! Lo que se guarda al grabar es una lista de puntos, de textos y de posiciones del ratón.
//! Todo lo demás es aritmética sobre fotogramas que ya están en disco.

use std::collections::HashMap;

use image::RgbaImage;

use crate::contrato::{Suavizado, TramoEscritura};
use crate::encode::cursor::{pintar_forma_con, Forma};
use crate::encode::recorte::Recorte;
use crate::encode::zoom::Clic;
use crate::record::{pastilla, realce, teclas::Atajo};

/// Un puntero leído de Windows al grabar, ya cargado del disco.
#[derive(Debug, Clone)]
pub struct PunteroCargado {
    pub id: u32,
    /// El punto caliente, en píxeles de la propia imagen.
    pub caliente: (u32, u32),
    pub imagen: RgbaImage,
}

/// Todo lo que se anotó al grabar, tal como lo necesita el dibujo. Prestado: el exportador
/// lo tiene en la sesión y no hay que copiarlo por fotograma.
pub struct Fuente<'a> {
    pub clics: &'a [Clic],
    pub atajos: &'a [Atajo],
    pub rastro: &'a [(u64, i32, i32)],
    /// La forma del puntero cuando cambió, para dibujarlo a mano si no hay imagen.
    pub formas: &'a [(u64, u8)],
    /// Las imágenes de verdad de los punteros, y cuál estaba puesta desde cuándo.
    pub punteros: &'a [PunteroCargado],
    pub cambios_puntero: &'a [(u64, Option<u32>)],
    /// Cuándo se movió el ratón (ver `movimientos`), para saber cuánto lleva quieto.
    pub movimientos: &'a [u64],
    /// Los ratos en que se escribió, para esconder el puntero mientras tanto.
    pub escritura: &'a [TramoEscritura],
}

impl Fuente<'static> {
    /// Sin nada anotado. Para las pruebas y para una captura fija.
    pub const VACIA: Fuente<'static> = Fuente {
        clics: &[],
        atajos: &[],
        rastro: &[],
        formas: &[],
        punteros: &[],
        cambios_puntero: &[],
        movimientos: &[],
        escritura: &[],
    };
}

/// Lo que se guarda de un fotograma al siguiente para no repetir trabajo: la pastilla
/// dibujada con GDI y los punteros ya escalados al tamaño pedido.
#[derive(Default)]
pub struct Caches {
    pub pastillas: pastilla::Cache,
    punteros: HashMap<(u32, u32), RgbaImage>,
}

/// Qué se dibuja encima. Lo elige quien exporta.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ajustes {
    /// Un aro donde se pulsó.
    pub clics: bool,
    /// Una pastilla abajo con el atajo que se acaba de pulsar.
    pub teclas: bool,
    /// El alto del puntero dibujado, en píxeles del fotograma final. Cero es no dibujarlo.
    ///
    /// Se dibuja aquí en vez de usar el que capturó Windows porque así **se puede hacer
    /// grande sin pixelarlo**: no se amplía una imagen, se dibuja la forma a otra escala.
    pub cursor: f32,
    /// Quitarle al puntero los temblores de la mano (ver `sitio_con`).
    pub suave: bool,
    /// Esconder el puntero cuando lleva un rato quieto (ver `opacidad_del_puntero`).
    pub esconder: bool,
    /// Cuánto se suaviza, si se eligió. Cuando viene, manda sobre `suave`.
    pub suavizado: Option<Suavizado>,
    /// Esconder el puntero mientras se escribe (ver `opacidad_al_escribir`).
    pub esconder_al_escribir: bool,
    /// Una onda en cada clic, además del aro (ver `onda_en`).
    pub onda: bool,
    /// La estela al moverse, de 0 a 1 (ver `estela_del_puntero`). Cero es apagada.
    pub estela: f32,
}

impl Ajustes {
    pub fn hay_algo(&self) -> bool {
        self.clics || self.teclas || self.cursor > 0.0 || self.onda || self.estela() > 0.0
    }

    /// El suavizado que manda: el elegido, o si no, el del interruptor de antes.
    pub fn suavizado(&self) -> Suavizado {
        self.suavizado
            .unwrap_or(if self.suave { Suavizado::Poco } else { Suavizado::Nada })
    }

    /// La fuerza de la estela, acotada. Un número raro es apagada.
    pub fn estela(&self) -> f32 {
        if self.estela.is_finite() {
            self.estela.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// El alto del puntero que se dibuja si nadie dice otra cosa: un 4 % del alto del vídeo,
/// entre 24 y 64 píxeles. A 1080p son 43, que es lo que se ve bien en un vídeo compartido sin
/// tapar lo que se señala; el de Windows a ese tamaño mide 32 y se pierde.
pub fn puntero_normal(alto_video: u32) -> f32 {
    (alto_video as f32 * 0.04).clamp(24.0, 64.0).round()
}

/// Lo que se mira hacia atrás y hacia delante para suavizar el puntero: un cuarto de segundo
/// en total. Con menos se siguen viendo los temblores; con más, el puntero corta las curvas
/// y llega redondeado a donde se pulsó.
pub const SUAVE_MS: u64 = 120;

/// Lo que tiene que estar quieto el puntero para empezar a esconderse, y lo que tarda en irse.
pub const QUIETO_MS: u64 = 1_500;
pub const DESVANECE_MS: u64 = 300;

/// Dónde se dibuja el puntero en ese instante, en píxeles de la región grabada.
///
/// Sin `suave`, donde estaba. Con `suave`, la media de donde estuvo un poco antes y un poco
/// después (`SUAVE_MS` a cada lado, cada 8 ms, pesando más lo más cercano): quita los
/// temblores de la mano sin que el puntero vaya por detrás, que es lo que pasa con una media
/// solo hacia atrás.
pub fn sitio_del_puntero(rastro: &[(u64, i32, i32)], ms: u64, suave: bool) -> Option<(f32, f32)> {
    media_del_puntero(rastro, ms, if suave { SUAVE_MS } else { 0 })
}

/// Lo que mira `Mucho` hacia cada lado: algo más de medio segundo en total. Se nota como un
/// puntero que flota en vez de ir a tirones, que es lo que se pide cuando se elige «mucho».
pub const MUCHO_MS: u64 = 260;

/// Dónde se dibuja el puntero con el suavizado elegido.
///
/// `Nada` es el ratón tal cual y `Poco` es lo de siempre (`SUAVE_MS`). `Mucho` mira más
/// lejos, pero **se ciñe a los clics**: la ventana nunca es más ancha que lo que falta para el
/// clic más cercano, así que en el instante del clic el puntero está justo donde se pulsó.
/// Sin eso, con medio segundo de media, el aro se abría al lado del puntero.
pub fn sitio_con(
    rastro: &[(u64, i32, i32)],
    clics: &[Clic],
    ms: u64,
    suavizado: Suavizado,
) -> Option<(f32, f32)> {
    match suavizado {
        Suavizado::Nada => media_del_puntero(rastro, ms, 0),
        Suavizado::Poco => media_del_puntero(rastro, ms, SUAVE_MS),
        Suavizado::Mucho => {
            let cerca = clics
                .iter()
                .map(|c| c.ms.abs_diff(ms))
                .min()
                .unwrap_or(u64::MAX);
            media_del_puntero(rastro, ms, MUCHO_MS.min(cerca))
        }
    }
}

/// La media de donde estuvo el ratón `ventana` antes y después, cada 8 ms, pesando más lo
/// más cercano. Con `ventana` 0, donde estaba.
fn media_del_puntero(rastro: &[(u64, i32, i32)], ms: u64, ventana: u64) -> Option<(f32, f32)> {
    let (_, x, y) = donde_estaba(rastro, ms)?;
    const PASO: u64 = 8;
    let lado = ventana / PASO;
    if lado == 0 {
        return Some((x as f32, y as f32));
    }
    let (mut sx, mut sy, mut pesos) = (0.0f32, 0.0f32, 0.0f32);
    for k in 0..=2 * lado {
        let Some(t) = (ms + k * PASO).checked_sub(lado * PASO) else {
            continue;
        };
        let Some((_, px, py)) = donde_estaba(rastro, t) else {
            continue;
        };
        let peso = (lado + 1 - k.abs_diff(lado)) as f32;
        sx += px as f32 * peso;
        sy += py as f32 * peso;
        pesos += peso;
    }
    Some((sx / pesos, sy / pesos))
}

/// Los instantes en que el ratón cambió de sitio, sacados del rastro una vez por
/// exportación: con ellos, saber cuánto lleva quieto es una búsqueda y no recorrer hacia
/// atrás todo el rato que lleva parado.
pub fn movimientos(rastro: &[(u64, i32, i32)]) -> Vec<u64> {
    let mut salen = Vec::new();
    let mut antes: Option<(i32, i32)> = None;
    for &(t, x, y) in rastro {
        if antes != Some((x, y)) {
            salen.push(t);
            antes = Some((x, y));
        }
    }
    salen
}

/// Lo visible que está el puntero, de 0 a 1.
///
/// Del todo mientras se mueve. Si lleva más de `QUIETO_MS` sin moverse ni pulsar, se va
/// apagando en `DESVANECE_MS`, y vuelve entero en cuanto se mueve. Un clic cuenta como
/// moverse: quien pulsa está señalando algo, y es justo cuando hay que ver el puntero.
pub fn opacidad_del_puntero(movimientos: &[u64], clics: &[Clic], ms: u64) -> f32 {
    let movido = match movimientos.partition_point(|t| *t <= ms) {
        0 => return 1.0,
        i => movimientos[i - 1],
    };
    let pulsado = clics
        .iter()
        .filter(|c| c.ms <= ms)
        .map(|c| c.ms)
        .max()
        .unwrap_or(0);
    let quieto = ms.saturating_sub(movido.max(pulsado));
    if quieto <= QUIETO_MS {
        1.0
    } else {
        (1.0 - (quieto - QUIETO_MS) as f32 / DESVANECE_MS as f32).max(0.0)
    }
}

/// Lo que tarda el puntero en irse cuando se empieza a escribir, y en volver. Corto: se tiene
/// que ver que se va, no quedarse a medias mirando.
pub const FUNDIDO_ESCRIBIR_MS: u64 = 150;
/// Lo que se queda a la vista tras usar el ratón en mitad de lo escrito, antes de irse otra vez.
pub const VUELVE_MS: u64 = 800;

/// Lo visible que está el puntero según se esté escribiendo o no, de 0 a 1.
///
/// En cada rato de escritura se va con un fundido corto al empezar, y vuelve con otro al
/// acabar. **Usar el ratón en mitad de lo escrito lo enseña**: un rato de escritura junta las
/// teclas que van a menos de segundo y medio, así que pulsar el campo siguiente cae dentro
/// del rato, y ese clic es justo lo que hay que ver. Con un movimiento o un clic, el puntero
/// entra un poco antes (aquí se sabe lo que viene), se queda `VUELVE_MS` y se vuelve a ir si
/// se sigue escribiendo.
pub fn opacidad_al_escribir(
    escritura: &[TramoEscritura],
    movimientos: &[u64],
    clics: &[Clic],
    ms: u64,
) -> f32 {
    let f = FUNDIDO_ESCRIBIR_MS as f32;
    let Some(tramo) = escritura
        .iter()
        .find(|t| ms >= t.desde_ms && ms < t.hasta_ms.max(t.desde_ms) + FUNDIDO_ESCRIBIR_MS)
    else {
        return 1.0;
    };
    let (desde, hasta) = (tramo.desde_ms, tramo.hasta_ms.max(tramo.desde_ms));
    let entra = (ms - desde) as f32 / f;
    let sale = if ms > hasta {
        1.0 - (ms - hasta) as f32 / f
    } else {
        1.0
    };
    let escondido = entra.min(sale).clamp(0.0, 1.0);

    // Lo que lo enseña un gesto en `g`: entra en el fundido de antes, se queda y se va.
    let por_gesto = |g: u64| -> f32 {
        if g < desde || g > hasta {
            return 0.0;
        }
        let v = if ms < g {
            1.0 - (g - ms) as f32 / f
        } else if ms - g <= VUELVE_MS {
            1.0
        } else {
            1.0 - (ms - g - VUELVE_MS) as f32 / f
        };
        v.clamp(0.0, 1.0)
    };
    // El último gesto que no es posterior, y el primero que viene.
    let i = movimientos.partition_point(|t| *t <= ms);
    let mov_antes = i.checked_sub(1).map(|i| movimientos[i]);
    let mov_despues = movimientos.get(i).copied();
    let clic_antes = clics.iter().filter(|c| c.ms <= ms).map(|c| c.ms).max();
    let clic_despues = clics.iter().filter(|c| c.ms > ms).map(|c| c.ms).min();
    let antes = mov_antes.max(clic_antes);
    let despues = match (mov_despues, clic_despues) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let visible = antes.map_or(0.0, por_gesto).max(despues.map_or(0.0, por_gesto));
    1.0 - escondido.min(1.0 - visible)
}

/// Lo que dura la onda de un clic: algo más que el aro, para que se vea salir de él.
pub const ONDA_MS: u64 = 650;

/// La onda de un clic con ese avance (de 0 a 1), en un vídeo de ese alto: su radio, su
/// opacidad y su grosor. Sale de dentro del aro y se abre hasta casi tres veces su tamaño,
/// frenando, mientras se apaga.
pub fn onda_en(avance: f32, alto_video: u32) -> (f32, f32, f32) {
    let a = avance.clamp(0.0, 1.0);
    let grande = realce::radio_maximo(alto_video);
    let abre = 1.0 - (1.0 - a).powi(3);
    let radio = grande * (0.6 + 2.0 * abre);
    let opacidad = 0.6 * (1.0 - a) * (1.0 - a);
    let grosor = (grande / 7.0).clamp(2.5, 5.5) * 0.7 * (1.0 - 0.5 * a);
    (radio, opacidad, grosor)
}

/// Lo que dura la estela del puntero con la fuerza a tope: dos fotogramas a 30 por segundo.
/// Con más, el puntero deja un rastro que se lee como un fallo y no como velocidad.
pub const ESTELA_MS: u64 = 70;
/// Cuántas copias se pintan detrás del puntero.
pub const COPIAS_ESTELA: u64 = 4;

/// Las copias de la estela del puntero: el instante de cada una y lo opaca que va, de la más
/// vieja a la más nueva. Vacía con la fuerza a cero.
pub fn estela_del_puntero(ms: u64, estela: f32) -> Vec<(u64, f32)> {
    let ventana = (ESTELA_MS as f32 * estela.clamp(0.0, 1.0)).round() as u64;
    if ventana == 0 {
        return Vec::new();
    }
    (1..=COPIAS_ESTELA)
        .rev()
        .filter_map(|k| {
            let t = ms.checked_sub(ventana * k / COPIAS_ESTELA)?;
            Some((t, 0.55 * (1.0 - k as f32 / (COPIAS_ESTELA + 1) as f32)))
        })
        .collect()
}

/// Cuánto dura el apretón del puntero tras un clic: se encoge un poco y vuelve, que es lo que
/// hace que un clic se VEA aunque los aros estén apagados.
pub const PULSANDO_MS: u64 = 140;

/// Lo que mide el puntero en ese instante: más pequeño mientras dura el apretón del clic.
pub fn alto_del_puntero(alto: f32, clics: &[Clic], ms: u64) -> f32 {
    let pulsando = clics
        .iter()
        .any(|c| ms >= c.ms && ms - c.ms < PULSANDO_MS);
    if pulsando {
        alto * 0.82
    } else {
        alto
    }
}

/// Lleva un punto de la región grabada al fotograma que se va a escribir.
///
/// Por el mismo camino que las anotaciones: cada recorte lo vuelve a medir, y al final se
/// pasa al tamaño de salida. Sin esto, un aro dibujado con el zoom puesto caería donde
/// estaba el clic en la pantalla, no donde está ahora en el cuadro.
///
/// Devuelve `None` si el punto se quedó fuera de algún recorte: un clic que no se ve no tiene
/// aro.
fn colocar(
    x: i32,
    y: i32,
    origen: (u32, u32),
    recortes: &[Recorte],
    destino: (u32, u32),
) -> Option<(i32, i32)> {
    let (mut u, mut v) = (
        x as f32 / origen.0.max(1) as f32,
        y as f32 / origen.1.max(1) as f32,
    );
    for r in recortes {
        let (x1, y1, x2, y2) = (
            r.x1.min(r.x2),
            r.y1.min(r.y2),
            r.x1.max(r.x2),
            r.y1.max(r.y2),
        );
        u = (u - x1) / (x2 - x1).max(f32::EPSILON);
        v = (v - y1) / (y2 - y1).max(f32::EPSILON);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
    }
    Some((
        (u * destino.0 as f32).round() as i32,
        (v * destino.1 as f32).round() as i32,
    ))
}

/// Dibuja sobre el fotograma lo que toque en ese instante.
///
/// `origen` es el tamaño de la región grabada, que es en cuyo sistema están los clics.
/// `recortes` son los que se aplicaron antes de escalar, en orden.
pub fn pintar(
    imagen: &mut RgbaImage,
    ms: u64,
    fuente: &Fuente<'_>,
    origen: (u32, u32),
    recortes: &[Recorte],
    ajustes: &Ajustes,
    caches: &mut Caches,
) {
    let destino = (imagen.width(), imagen.height());
    let Fuente {
        clics,
        atajos,
        rastro,
        formas,
        punteros,
        cambios_puntero,
        movimientos,
        escritura,
    } = *fuente;

    // El puntero va DEBAJO del aro: el aro se abre desde donde se pulsó, y tapar el cursor
    // con él sería tapar justo lo que se está señalando.
    let mut opacidad = if ajustes.esconder {
        opacidad_del_puntero(movimientos, clics, ms)
    } else {
        1.0
    };
    if ajustes.esconder_al_escribir {
        opacidad *= opacidad_al_escribir(escritura, movimientos, clics, ms);
    }
    let suavizado = ajustes.suavizado();
    if ajustes.cursor > 0.0 && opacidad > 0.0 {
        if let Some((fx, fy)) = sitio_con(rastro, clics, ms, suavizado) {
            if let Some((px, py)) =
                colocar(fx.round() as i32, fy.round() as i32, origen, recortes, destino)
            {
                let alto = alto_del_puntero(ajustes.cursor, clics, ms);
                // Con la imagen de verdad del puntero si se pudo leer al grabar; si no, la
                // forma dibujada a mano, que es lo que había antes.
                let leido = puntero_en(cambios_puntero, ms)
                    .and_then(|id| punteros.iter().find(|p| p.id == id));
                let forma = forma_en(formas, ms);
                // La estela va detrás: unas copias del mismo puntero donde estuvo hace nada,
                // cada vez más claras. Quieto, no hay estela.
                for (t, alfa) in estela_del_puntero(ms, ajustes.estela()) {
                    let Some((gx, gy)) = sitio_con(rastro, clics, t, suavizado) else {
                        continue;
                    };
                    let Some((qx, qy)) =
                        colocar(gx.round() as i32, gy.round() as i32, origen, recortes, destino)
                    else {
                        continue;
                    };
                    if (qx - px).abs() + (qy - py).abs() >= 2 {
                        dibujar_puntero(
                            imagen,
                            leido,
                            forma,
                            qx,
                            qy,
                            alto,
                            opacidad * alfa,
                            &mut caches.punteros,
                        );
                    }
                }
                dibujar_puntero(imagen, leido, forma, px, py, alto, opacidad, &mut caches.punteros);
            }
        }
    }

    // La onda va debajo del aro: sale de él y se abre por fuera.
    if ajustes.onda {
        for c in clics
            .iter()
            .filter(|c| ms >= c.ms && ms - c.ms < ONDA_MS)
        {
            if let Some((x, y)) = colocar(c.x, c.y, origen, recortes, destino) {
                let avance = (ms - c.ms) as f32 / ONDA_MS as f32;
                let (radio, opacidad, grosor) = onda_en(avance, destino.1);
                realce::onda(imagen, x, y, radio, grosor, opacidad, c.derecho);
            }
        }
    }

    if ajustes.clics {
        // Solo los que todavía se ven: el aro dura menos de medio segundo.
        let visibles: Vec<realce::Clic> = clics
            .iter()
            .filter(|c| ms >= c.ms && ms - c.ms < realce::DURACION_MS)
            .filter_map(|c| {
                colocar(c.x, c.y, origen, recortes, destino).map(|(x, y)| realce::Clic {
                    x,
                    y,
                    ms: c.ms,
                    derecho: c.derecho,
                })
            })
            .collect();
        if !visibles.is_empty() {
            // Los puntos ya vienen en coordenadas del fotograma, así que no hay que restarle
            // ninguna región: eso ya lo hizo `colocar`.
            realce::pintar(imagen, &visibles, 0, 0, ms);
        }
    }

    if ajustes.teclas {
        // El último atajo que sigue vivo. Dos a la vez se taparían el uno al otro.
        if let Some(a) = atajos
            .iter()
            .rfind(|a| ms >= a.ms && ms - a.ms < teclas_duracion())
        {
            let opaca = pastilla::opacidad(ms - a.ms, teclas_duracion());
            if opaca > 0.0 {
                if let Some(dibujo) = caches.pastillas.pastilla(&a.texto) {
                    pastilla::pegar(imagen, dibujo, opaca);
                }
            }
        }
    }
}

/// Pinta el puntero en `(x, y)`: con su imagen leída al grabar si la hay, o la forma.
fn dibujar_puntero(
    imagen: &mut RgbaImage,
    leido: Option<&PunteroCargado>,
    forma: Forma,
    x: i32,
    y: i32,
    alto: f32,
    opacidad: f32,
    cache: &mut HashMap<(u32, u32), RgbaImage>,
) {
    match leido {
        Some(p) => pegar_puntero(imagen, p, x, y, alto, opacidad, cache),
        None => pintar_forma_con(imagen, x, y, alto, forma, opacidad),
    }
}

/// Qué puntero leído estaba puesto en ese instante, o `None` si ninguno (grabaciones de antes)
/// o si el que había no se pudo leer.
pub fn puntero_en(cambios: &[(u64, Option<u32>)], ms: u64) -> Option<u32> {
    let i = cambios.partition_point(|(t, _)| *t <= ms);
    match i {
        0 => None,
        i => cambios[i - 1].1,
    }
}

/// Pega la imagen del puntero, escalada a ese alto, con su punto caliente en `(x, y)`.
///
/// La escalada se guarda por `(puntero, alto)`: se pide la misma treinta veces por segundo y
/// escalar un cursor de 32 píxeles cuesta más que pegarlo.
fn pegar_puntero(
    imagen: &mut RgbaImage,
    p: &PunteroCargado,
    x: i32,
    y: i32,
    alto: f32,
    opacidad: f32,
    cache: &mut HashMap<(u32, u32), RgbaImage>,
) {
    if alto < 4.0 {
        return;
    }
    let (ow, oh) = p.imagen.dimensions();
    if ow == 0 || oh == 0 {
        return;
    }
    let alto_px = alto.round().max(4.0) as u32;
    let escala = alto_px as f32 / oh as f32;
    let ancho_px = ((ow as f32 * escala).round() as u32).max(1);
    let sprite = cache
        .entry((p.id, alto_px))
        .or_insert_with(|| super::escalar::ampliar(&p.imagen, ancho_px, alto_px));
    let x0 = x - (p.caliente.0 as f32 * escala).round() as i32;
    let y0 = y - (p.caliente.1 as f32 * escala).round() as i32;
    let (ancho, alto_img) = imagen.dimensions();
    for (sy, fila) in sprite.rows().enumerate() {
        let dy = y0 + sy as i32;
        if dy < 0 || dy >= alto_img as i32 {
            continue;
        }
        for (sx, pixel) in fila.enumerate() {
            let dx = x0 + sx as i32;
            if dx < 0 || dx >= ancho as i32 {
                continue;
            }
            let alfa = pixel.0[3] as f32 / 255.0 * opacidad;
            if alfa <= 0.0 {
                continue;
            }
            let destino = imagen.get_pixel_mut(dx as u32, dy as u32);
            for i in 0..3 {
                destino.0[i] =
                    (destino.0[i] as f32 * (1.0 - alfa) + pixel.0[i] as f32 * alfa).round() as u8;
            }
        }
    }
}

/// Qué forma tenía el puntero en ese instante: el último cambio que no es posterior. Sin nada
/// anotado (las grabaciones de antes), la flecha.
pub fn forma_en(formas: &[(u64, u8)], ms: u64) -> Forma {
    let i = formas.partition_point(|(t, _)| *t <= ms);
    match i {
        0 => Forma::Flecha,
        i => Forma::desde(formas[i - 1].1),
    }
}

fn teclas_duracion() -> u64 {
    crate::record::teclas::DURACION_MS
}

/// Dónde estaba el ratón en ese instante, según el rastro anotado al grabar.
///
/// Se coge la última anotación que no sea posterior. Con una búsqueda binaria porque esto se
/// pregunta una vez por cada fotograma exportado.
pub fn donde_estaba(rastro: &[(u64, i32, i32)], ms: u64) -> Option<(u64, i32, i32)> {
    match rastro.binary_search_by_key(&ms, |(t, _, _)| *t) {
        Ok(i) => rastro.get(i).copied(),
        Err(0) => None,
        Err(i) => rastro.get(i - 1).copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entera() -> Vec<Recorte> {
        Vec::new()
    }

    fn mitad_derecha() -> Vec<Recorte> {
        vec![Recorte {
            x1: 0.5,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
        }]
    }

    fn ajustes_de_prueba() -> Ajustes {
        Ajustes {
            clics: true,
            teclas: false,
            cursor: 0.0,
            ..Ajustes::default()
        }
    }

    fn clic(ms: u64) -> Clic {
        Clic {
            ms,
            x: 200,
            y: 150,
            derecho: false,
        }
    }

    #[test]
    fn sin_recortes_ni_escalado_el_punto_se_queda_donde_estaba() {
        let p = colocar(100, 50, (400, 300), &entera(), (400, 300));
        assert_eq!(p, Some((100, 50)));
    }

    #[test]
    fn al_exportar_al_doble_el_punto_va_al_doble() {
        let p = colocar(100, 50, (400, 300), &entera(), (800, 600));
        assert_eq!(p, Some((200, 100)));
    }

    #[test]
    fn con_un_recorte_el_punto_se_mide_sobre_el_trozo() {
        let p = colocar(300, 150, (400, 300), &mitad_derecha(), (200, 300));
        assert_eq!(p, Some((100, 150)));
    }

    #[test]
    fn un_punto_que_se_quedo_fuera_no_se_dibuja() {
        assert_eq!(colocar(20, 150, (400, 300), &mitad_derecha(), (200, 300)), None);
    }

    #[test]
    fn los_recortes_se_encadenan_igual_que_al_recortar_la_imagen() {
        let camara = Recorte {
            x1: 0.0,
            y1: 0.0,
            x2: 0.5,
            y2: 1.0,
        };
        let mut recortes = mitad_derecha();
        recortes.push(camara);
        let p = colocar(250, 150, (400, 300), &recortes, (100, 300));
        assert_eq!(p, Some((50, 150)));
    }

    #[test]
    fn un_aro_solo_se_dibuja_mientras_dura() {
        let c = clic(1000);
        let fuente = Fuente {
            clics: std::slice::from_ref(&c),
            ..Fuente::VACIA
        };
        let ajustes = ajustes_de_prueba();
        let mut cache = Caches::default();
        let mut tocado = |ms: u64| {
            let mut imagen = RgbaImage::from_pixel(400, 300, image::Rgba([0, 0, 0, 255]));
            pintar(
                &mut imagen,
                ms,
                &fuente,
                (400, 300),
                &entera(),
                &ajustes,
                &mut cache,
            );
            imagen.pixels().any(|p| p.0 != [0, 0, 0, 255])
        };
        assert!(tocado(1000), "en el momento del clic tendria que verse");
        assert!(
            !tocado(1000 + realce::DURACION_MS + 1),
            "medio segundo despues ya no tendria que quedar nada"
        );
        assert!(!tocado(500), "antes del clic no puede haber aro");
    }

    #[test]
    fn apagado_no_dibuja_nada() {
        let c = clic(1000);
        let fuente = Fuente {
            clics: std::slice::from_ref(&c),
            ..Fuente::VACIA
        };
        let mut imagen = RgbaImage::from_pixel(400, 300, image::Rgba([0, 0, 0, 255]));
        let mut cache = Caches::default();
        pintar(
            &mut imagen,
            1000,
            &fuente,
            (400, 300),
            &entera(),
            &Ajustes::default(),
            &mut cache,
        );
        assert!(imagen.pixels().all(|p| p.0 == [0, 0, 0, 255]));
    }

    #[test]
    fn el_aro_no_se_agranda_con_el_zoom() {
        // Es la razon de dibujarlo aqui y no al grabar: cocido, la camara lo ampliaba y salia
        // gordo y borroso. Dibujado ahora, mide lo mismo con zoom y sin el.
        let c = clic(1000);
        let fuente = Fuente {
            clics: std::slice::from_ref(&c),
            ..Fuente::VACIA
        };
        let ajustes = ajustes_de_prueba();
        let mut cache = Caches::default();
        let mut cuantos = |recortes: &[Recorte]| {
            let mut imagen = RgbaImage::from_pixel(400, 300, image::Rgba([0, 0, 0, 255]));
            pintar(&mut imagen, 1000, &fuente, (400, 300), recortes, &ajustes, &mut cache);
            imagen.pixels().filter(|p| p.0 != [0, 0, 0, 255]).count()
        };
        let sin_zoom = cuantos(&entera());
        let con_zoom = cuantos(&[Recorte {
            x1: 0.25,
            y1: 0.25,
            x2: 0.75,
            y2: 0.75,
        }]);
        assert_eq!(sin_zoom, con_zoom, "el aro cambia de tamanno con la camara");
    }

    // --- El puntero dibujado ---

    fn rastro_punteado(veces: u64, paso_ms: u64) -> Vec<(u64, i32, i32)> {
        (0..veces)
            .map(|k| (k * paso_ms, 100 + k as i32, 100 + k as i32))
            .collect()
    }

    /// Sin suavizado, el puntero está exactamente donde se anotó.
    #[test]
    fn sin_suavizar_el_puntero_va_donde_esta_el_raton() {
        let rastro = rastro_punteado(40, 33);
        let (x, y) = sitio_con(&rastro, &[], 330, Suavizado::Nada).unwrap();
        assert_eq!((x.round() as i32, y.round() as i32), (110, 110));
    }

    /// Un rastro que tiembla se queda casi quieto con suavizado, y sin él tiembla.
    #[test]
    fn el_suavizado_quita_los_temblores_de_la_mano() {
        let rastro: Vec<(u64, i32, i32)> = (0..40)
            .map(|k| (k * 16, 100 + (k % 2) as i32 * 6, 100))
            .collect();
        let temblor = |suave: bool| {
            let mut extremos = (f32::MAX, f32::MIN);
            for k in 10..30 {
                let (x, _) = sitio_con(&rastro, &[], k * 16, if suave { Suavizado::Poco } else { Suavizado::Nada }).unwrap();
                extremos = (extremos.0.min(x), extremos.1.max(x));
            }
            extremos.1 - extremos.0
        };
        let sin = temblor(false);
        let con = temblor(true);
        assert!(sin > 4.0, "sin suavizar tiene que temblar: {sin}");
        assert!(con < sin / 2.0, "con suavizado tembla menos: {con} contra {sin}");
    }

    /// Con «mucho», en el instante del clic el puntero está en el clic: sin eso, el aro se
    /// abriría al lado del puntero.
    #[test]
    fn con_suavizado_mucho_el_puntero_no_se_aleja_del_clic() {
        // Rastro que va de 0 a 400 en horizontal, con un clic en el ms 320.
        let rastro: Vec<(u64, i32, i32)> = (0..40).map(|k| (k * 16, (k * 10) as i32, 50)).collect();
        let clics = [Clic {
            ms: 320,
            x: 200,
            y: 50,
            derecho: false,
        }];
        let (x, _) = sitio_con(&rastro, &clics, 320, Suavizado::Mucho).unwrap();
        let (_, cx, _) = donde_estaba(&rastro, 320).unwrap();
        assert!(
            (x - cx as f32).abs() <= 1.0,
            "el puntero se ha ido a {x} con el clic en {cx}"
        );
    }

    /// La estela: apagada no hay copias, y encendida van de la más vieja a la más nueva y cada
    /// vez más opacas.
    #[test]
    fn la_estela_sale_en_orden_y_se_apaga_hacia_atras() {
        assert!(estela_del_puntero(1_000, 0.0).is_empty());
        let copias = estela_del_puntero(1_000, 1.0);
        assert_eq!(copias.len(), COPIAS_ESTELA as usize);
        assert!(copias.windows(2).all(|p| p[0].0 <= p[1].0), "{copias:?}");
        assert!(copias.windows(2).all(|p| p[0].1 <= p[1].1), "cada vez mas opaca");
        assert!(copias.last().unwrap().0 < 1_000, "todas detras del puntero");
    }

    /// Quieto, el puntero se va; con un clic, vuelve.
    #[test]
    fn el_puntero_se_esconde_si_lleva_quieto_y_vuelve_con_un_clic() {
        let movimientos = [100u64, 200];
        assert_eq!(opacidad_del_puntero(&movimientos, &[], 300), 1.0, "recien movido");
        assert_eq!(
            opacidad_del_puntero(&movimientos, &[], 200 + QUIETO_MS + DESVANECE_MS),
            0.0,
            "quieto del todo: se ha ido"
        );
        let clic = [Clic {
            ms: 1_000,
            x: 0,
            y: 0,
            derecho: false,
        }];
        assert_eq!(
            opacidad_del_puntero(&movimientos, &clic, 1_100),
            1.0,
            "un clic lo devuelve: es cuando hay que verlo"
        );
    }

    /// Mientras se escribe se va, y al parar de escribir vuelve.
    #[test]
    fn el_puntero_se_esconde_mientras_se_escribe() {
        let escritura = [TramoEscritura {
            desde_ms: 1_000,
            hasta_ms: 2_000,
            caret: None,
        }];
        assert_eq!(opacidad_al_escribir(&escritura, &[], &[], 500), 1.0, "antes de escribir");
        assert_eq!(opacidad_al_escribir(&escritura, &[], &[], 1_500), 0.0, "escribiendo");
        assert_eq!(
            opacidad_al_escribir(&escritura, &[], &[], 2_000 + FUNDIDO_ESCRIBIR_MS + 10),
            1.0,
            "al acabar vuelve"
        );
    }

    /// Y usar el ratón en mitad de lo escrito lo enseña, que es justo lo que hay que ver.
    #[test]
    fn usar_el_raton_escribiendo_ensena_el_puntero() {
        let escritura = [TramoEscritura {
            desde_ms: 1_000,
            hasta_ms: 2_000,
            caret: None,
        }];
        let movimientos = [1_500u64];
        assert!(
            opacidad_al_escribir(&escritura, &movimientos, &[], 1_550) > 0.9,
            "el raton usado en mitad del rato tiene que verse"
        );
    }

    /// La onda sale del aro y se abre más allá de él: es lo que hace que un clic se lea como
    /// un clic y no como un adorno.
    #[test]
    fn la_onda_se_abre_y_se_apaga() {
        let (radio_joven, opacidad_joven, _) = onda_en(0.0, 1080);
        let (radio_vieja, opacidad_vieja, _) = onda_en(1.0, 1080);
        assert!(radio_vieja > radio_joven * 3.0, "{radio_joven} -> {radio_vieja}");
        assert!(opacidad_joven > opacidad_vieja);
        assert_eq!(opacidad_vieja, 0.0, "al final ya no se ve");
    }

    /// El alto del puntero por defecto son 24 a 64 píxeles, y a 1080p sale 43.
    #[test]
    fn el_puntero_por_defecto_cabe_en_el_video() {
        assert_eq!(puntero_normal(1080), 43.0);
        assert_eq!(puntero_normal(200), 24.0, "un video pequenno no lleva un puntero enorme");
        assert_eq!(puntero_normal(4_000), 64.0);
    }

    /// Con su imagen leída se dibuja esa, con su punto caliente donde se pide.
    #[test]
    fn el_puntero_leido_se_pega_con_su_punto_caliente() {
        let imagen = RgbaImage::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]));
        let p = PunteroCargado {
            id: 0,
            caliente: (8, 8),
            imagen,
        };
        let mut cache = HashMap::new();
        let mut lienzo = RgbaImage::from_pixel(60, 60, image::Rgba([0, 0, 0, 255]));
        pegar_puntero(&mut lienzo, &p, 30, 30, 20.0, 1.0, &mut cache);
        // El punto caliente cae en (30, 30): ahi hay rojo.
        assert_eq!(lienzo.get_pixel(30, 30).0[0], 255);
        assert_eq!(lienzo.get_pixel(2, 2).0[0], 0, "y lejos del puntero no");
        // Y escalado al alto pedido: 20 px de alto.
        assert_eq!(cache[&(0, 20)].height(), 20);
    }

    /// Sin imagen leída (grabaciones de antes), la forma dibujada a mano.
    #[test]
    fn sin_imagen_leida_se_dibuja_la_forma() {
        let mut lienzo = RgbaImage::from_pixel(80, 80, image::Rgba([0, 0, 0, 255]));
        let mut cache = HashMap::new();
        dibujar_puntero(&mut lienzo, None, Forma::Flecha, 20, 20, 30.0, 1.0, &mut cache);
        assert!(lienzo.pixels().any(|p| p.0 != [0, 0, 0, 255]));
    }

    /// El puntero que estaba puesto sale del último cambio; sin cambios, no hay ninguno.
    #[test]
    fn el_puntero_puesto_sale_del_ultimo_cambio() {
        let cambios = [(100u64, Some(0u32)), (500, None), (900, Some(1))];
        assert_eq!(puntero_en(&cambios, 50), None);
        assert_eq!(puntero_en(&cambios, 200), Some(0));
        assert_eq!(puntero_en(&cambios, 600), None, "uno que no se pudo leer");
        assert_eq!(puntero_en(&cambios, 950), Some(1));
    }

    /// Y la forma, igual: el último cambio que no es posterior, y la flecha si no hubo.
    #[test]
    fn la_forma_sale_del_ultimo_cambio() {
        let formas = [(100u64, 1u8), (400, 2)];
        assert_eq!(forma_en(&formas, 50), Forma::Flecha);
        assert_eq!(forma_en(&formas, 200), Forma::Texto);
        assert_eq!(forma_en(&formas, 500), Forma::Mano);
    }

    /// Los movimientos se sacan del rastro sin repetir: es lo que dice cuánto lleva quieto.
    #[test]
    fn los_movimientos_son_solo_cuando_cambia_de_sitio() {
        let rastro = [(0u64, 10, 10), (16, 10, 10), (32, 20, 10), (48, 20, 10), (64, 20, 30)];
        assert_eq!(movimientos(&rastro), vec![0, 32, 64]);
    }
}

