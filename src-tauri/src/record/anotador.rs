//! Lo que se apunta mientras se graba, aparte de la imagen: donde se hace clic, que
//! atajos se pulsan, por donde va el raton, que forma tiene el puntero y cuando se estuvo
//! escribiendo.
//!
//! Vivia dentro del bucle que escribe los fotogramas, en `recorder.rs`, mezclado con el
//! cache, el codificador de vista previa y el sonido: doscientas lineas en las que no se
//! distinguia que era grabar y que era anotar. Aqui esta solo lo segundo, con una regla que
//! no cambia: **se anota SIEMPRE, se pinte o no.** Los aros y la pastilla se dibujan al
//! vuelo solo si se pidieron; el cursor, las teclas y los clics del exportador salen de lo
//! anotado, y se deciden despues de grabar.
//!
//! Se pregunta por el raton y por el teclado en cada muestra, nunca con un enganche global:
//! ver `raton.rs` y `teclas.rs`, que explican por que un enganche mal hecho le deja el
//! escritorio a tirones a quien lo tenga puesto.
//!
//! **El muestreo va a su propio ritmo, no al de los fotogramas.** Antes se miraba una vez
//! por fotograma RECIBIDO, y sin el cursor cocido en la imagen un raton que se mueve sobre
//! una pantalla quieta no genera fotogramas: el rastro se quedaba sin puntos y el puntero
//! dibujado se clavaba y luego pegaba un salto.

#![cfg(windows)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use image::RgbaImage;
use parking_lot::Mutex;

use super::{pastilla, punteros, raton, realce, teclas};
use crate::capture::Rect;
use crate::contrato::TramoEscritura;
use crate::encode::zoom;

/// Lo que queda anotado al terminar, ya en coordenadas de la region grabada.
#[derive(Debug, Default)]
pub struct Anotaciones {
    pub clics: Vec<zoom::Clic>,
    pub teclas: Vec<teclas::Atajo>,
    /// Donde estaba el raton, muestreado a 60 por segundo.
    pub cursor: Vec<(u64, i32, i32)>,
    /// La forma del puntero cada vez que cambia: flecha, barra de texto o manita.
    pub formas: Vec<(u64, u8)>,
    /// Las imagenes de verdad de los punteros que hubo, en el orden en que aparecieron.
    pub punteros: Vec<punteros::Puntero>,
    /// Cual de ellas estaba puesta y desde cuando. `None` es una que no se pudo leer.
    pub cambios_puntero: Vec<(u64, Option<u32>)>,
    /// Los ratos en los que se escribio, sin ninguna tecla dentro.
    pub escritura: Vec<TramoEscritura>,
}

pub struct Anotador {
    /// La zona que se graba.
    region: Rect,
    /// Si los aros de los clics se pintan en los fotogramas mientras se graba.
    marcar_clics: bool,
    /// Y la pastilla con el atajo.
    marcar_teclas: bool,
    raton: raton::Vigilante,
    teclado: teclas::Vigilante,
    /// Los aros que todavia se ven. Se olvidan enseguida; los de `anotaciones` no.
    aros: Vec<realce::Clic>,
    /// El atajo que todavia se ve, si se estan pintando.
    atajo: Option<teclas::Atajo>,
    pastillas: pastilla::Cache,
    anotaciones: Anotaciones,
    /// La ultima forma vista, para apuntar solo los cambios. Empieza en un valor que no es
    /// ninguna forma, asi la primera muestra siempre deja la suya escrita.
    ultima_forma: u8,
    /// El identificador del ultimo cursor visto, y que imagen le corresponde a cada uno de
    /// los que ya se han leido. Leer la imagen cuesta; se hace una vez por cursor.
    ultimo_asa: isize,
    ids: HashMap<isize, u32>,
    escritura: teclas::Escritura,
    /// Donde se vio el raton la ultima vez, ya en coordenadas de la region.
    ultimo_raton: (i32, i32),
}

impl Anotador {
    pub fn new(region: Rect, marcar_clics: bool, marcar_teclas: bool) -> Self {
        Self {
            region,
            marcar_clics,
            marcar_teclas,
            raton: raton::Vigilante::default(),
            teclado: teclas::Vigilante::default(),
            aros: Vec::new(),
            atajo: None,
            pastillas: pastilla::Cache::default(),
            anotaciones: Anotaciones::default(),
            ultima_forma: u8::MAX,
            ultimo_asa: 0,
            ids: HashMap::new(),
            escritura: teclas::Escritura::default(),
            ultimo_raton: (0, 0),
        }
    }

    /// Mira el raton y el teclado en este instante y apunta lo que haya pasado.
    ///
    /// Cuesta dos llamadas al sistema por muestra. El raton viene en coordenadas del
    /// escritorio y se guarda en las de la region, como todo lo demas, para que el
    /// exportador no tenga que saber de monitores.
    pub fn mirar(&mut self, ts_ms: u64) {
        let (rx, ry) = (self.region.x, self.region.y);
        if let Some((cx, cy)) = raton::cursor() {
            self.anotaciones.cursor.push((ts_ms, cx - rx, cy - ry));
            self.ultimo_raton = (cx - rx, cy - ry);
        }
        // El puntero, con su imagen de verdad. Se lee UNA vez por cursor distinto: cada
        // lectura crea dos mapas de bits y hay que soltarlos.
        if let Some((asa, forma)) = raton::puntero_actual() {
            let forma = forma as u8;
            if forma != self.ultima_forma {
                self.anotaciones.formas.push((ts_ms, forma));
                self.ultima_forma = forma;
            }
            if asa != self.ultimo_asa {
                self.ultimo_asa = asa;
                let id = match self.ids.get(&asa) {
                    Some(id) => Some(*id),
                    None => {
                        let id = punteros::capturar(asa).map(|p| {
                            self.anotaciones.punteros.push(p);
                            (self.anotaciones.punteros.len() - 1) as u32
                        });
                        if let Some(id) = id {
                            self.ids.insert(asa, id);
                        }
                        id
                    }
                };
                self.anotaciones.cambios_puntero.push((ts_ms, id));
            }
        }
        if let Some(clic) = self.raton.mirar(ts_ms) {
            self.anotaciones.clics.push(zoom::Clic {
                ms: clic.ms,
                x: clic.x - rx,
                y: clic.y - ry,
                derecho: clic.derecho,
            });
            if self.marcar_clics {
                self.aros.push(clic);
            }
        }
        if self.marcar_clics {
            realce::olvidar_viejos(&mut self.aros, ts_ms);
        }
        self.mirar_teclado(ts_ms);
    }

    /// Lo que toca hacer con el teclado: el atajo y el rato de escritura. Va aparte de
    /// `mirar` para poder probarlo con un teclado de mentira: desde una prueba no se puede
    /// pulsar Ctrl.
    fn mirar_teclado(&mut self, ts_ms: u64) {
        if let Some(nuevo) = self.teclado.mirar(ts_ms) {
            let (x, y) = self.ultimo_raton;
            self.anotaciones.teclas.push(teclas::Atajo {
                x,
                y,
                ..nuevo.clone()
            });
            if self.marcar_teclas {
                self.atajo = Some(nuevo);
            }
        }
        self.escritura.mirar(ts_ms);
    }

    /// Pinta encima del fotograma lo que toque verse ahora: los aros y la pastilla.
    ///
    /// Si no hay nada que pintar no toca el fotograma, y si lo hay lo pinta en el sitio.
    pub fn pintar(&mut self, rgba: &mut Vec<u8>, width: u32, height: u32, ts_ms: u64) {
        let hay_teclas = self
            .atajo
            .as_ref()
            .is_some_and(|a| opacidad_de(a, ts_ms) > 0.0);
        if self.aros.is_empty() && !hay_teclas {
            return;
        }
        if rgba.len() != (width as usize) * (height as usize) * 4 {
            return;
        }
        let Some(mut imagen) = RgbaImage::from_raw(width, height, std::mem::take(rgba)) else {
            return;
        };
        if !self.aros.is_empty() {
            realce::pintar(&mut imagen, &self.aros, self.region.x, self.region.y, ts_ms);
        }
        if let Some(a) = self.atajo.as_ref().filter(|_| hay_teclas) {
            let opaca = opacidad_de(a, ts_ms);
            if let Some(dibujo) = self.pastillas.pastilla(&a.texto) {
                pastilla::pegar(&mut imagen, dibujo, opaca);
            }
        }
        *rgba = imagen.into_raw();
    }

    pub fn terminar(self) -> Anotaciones {
        let mut anotaciones = self.anotaciones;
        anotaciones.escritura = self.escritura.terminar();
        anotaciones
    }
}

/// Cuanto se ve todavia la pastilla de ese atajo en este instante.
fn opacidad_de(atajo: &teclas::Atajo, ts_ms: u64) -> f32 {
    pastilla::opacidad(ts_ms.saturating_sub(atajo.ms), teclas::DURACION_MS)
}

/// Cada cuanto se mira el raton. Sesenta veces por segundo, que es lo que se ve suave en la
/// vista previa y de sobra para exportar a treinta.
pub const CADA: Duration = Duration::from_millis(16);

/// El hilo que mira el raton y el teclado a su ritmo, no al de los fotogramas.
pub struct Muestreador {
    anotador: Arc<Mutex<Anotador>>,
    parar: Arc<AtomicBool>,
    hilo: Option<JoinHandle<()>>,
}

impl Muestreador {
    pub fn empezar(anotador: Anotador, pause: Arc<AtomicBool>) -> Self {
        let anotador = Arc::new(Mutex::new(anotador));
        let parar = Arc::new(AtomicBool::new(false));
        let hilo = {
            let anotador = Arc::clone(&anotador);
            let parar = Arc::clone(&parar);
            let pause = Arc::clone(&pause);
            std::thread::spawn(move || {
                let cero = Instant::now();
                let mut pausado_ms = 0u64;
                let mut ultimo = Instant::now();
                while !parar.load(Ordering::Relaxed) {
                    std::thread::sleep(CADA);
                    // En pausa no se mira: los fotogramas tampoco llegan, y el reloj descuenta
                    // la pausa solo al reanudar, asi que un punto tomado en medio llevaria un
                    // tiempo que luego va hacia atras.
                    let en_pausa = pause.load(Ordering::Relaxed);
                    if en_pausa {
                        pausado_ms += ultimo.elapsed().as_millis() as u64;
                    }
                    ultimo = Instant::now();
                    if parar.load(Ordering::Relaxed) {
                        break;
                    }
                    if en_pausa {
                        continue;
                    }
                    let ms = (cero.elapsed().as_millis() as u64).saturating_sub(pausado_ms);
                    anotador.lock().mirar(ms);
                }
            })
        };
        Self {
            anotador,
            parar,
            hilo: Some(hilo),
        }
    }

    /// Para pintar los aros y la pastilla en los fotogramas, si se pidieron al grabar.
    pub fn anotador(&self) -> &Arc<Mutex<Anotador>> {
        &self.anotador
    }

    /// Para el hilo y devuelve todo lo anotado.
    pub fn terminar(mut self) -> Anotaciones {
        self.parar.store(true, Ordering::Relaxed);
        if let Some(hilo) = self.hilo.take() {
            let _ = hilo.join();
        }
        let anotador = match Arc::try_unwrap(self.anotador) {
            Ok(m) => m.into_inner(),
            // No deberia pasar (el hilo ya ha soltado su copia), pero antes que reventar se
            // devuelve lo que haya.
            Err(compartido) => std::mem::replace(
                &mut *compartido.lock(),
                Anotador::new(
                    Rect {
                        x: 0,
                        y: 0,
                        width: 2,
                        height: 2,
                    },
                    false,
                    false,
                ),
            ),
        };
        anotador.terminar()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sin nada que pintar el fotograma no se toca, y sale del mismo tamanno: si `pintar` se
    /// llevara los bytes por el camino, el cache guardaria un fotograma vacio y no se veria
    /// hasta reproducir.
    #[test]
    fn sin_nada_que_pintar_el_fotograma_no_se_toca() {
        let mut anotador = Anotador::new(
            Rect {
                x: 0,
                y: 0,
                width: 64,
                height: 48,
            },
            true,
            true,
        );
        let mut rgba = vec![7u8; 64 * 48 * 4];
        let copia = rgba.clone();
        anotador.pintar(&mut rgba, 64, 48, 1_000);
        assert_eq!(rgba, copia);
    }

    /// El rato de escritura llega a las anotaciones.
    #[test]
    fn el_rato_de_escritura_llega_a_las_anotaciones() {
        let mut anotador = Anotador::new(
            Rect {
                x: 0,
                y: 0,
                width: 64,
                height: 48,
            },
            false,
            false,
        );
        // Cuatro letras seguidas, a 110 ms, sin nada pulsado entre medias.
        let mut ms = 1_000;
        for _ in 0..4 {
            anotador
                .escritura
                .mirar_con(ms, &teclas::Foto::con(&[0x48]), None, || None);
            anotador
                .escritura
                .mirar_con(ms + 40, &teclas::Foto::default(), None, || None);
            ms += 110;
        }
        let escritura = anotador.terminar().escritura;
        assert_eq!(escritura.len(), 1, "{escritura:?}");
        assert_eq!((escritura[0].desde_ms, escritura[0].hasta_ms), (1_000, 1_330));
    }
}
