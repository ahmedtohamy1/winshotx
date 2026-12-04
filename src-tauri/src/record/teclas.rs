//! Enseñar los atajos que se pulsan durante la grabación, en una pastilla abajo. Y saber
//! cuándo alguien está escribiendo, sin quedarse con ninguna tecla.
//!
//! **Solo atajos, nunca texto suelto.** Se enseña lo que se pulsa junto a Ctrl, Alt, Win o
//! Mayúsculas, y nada más. Hay dos razones y las dos mandan por igual:
//!
//! 1. **Es lo único que hace falta ver.** En un tutorial importa que se sepa que has hecho
//!    `Ctrl+Shift+P`; que hayas escrito «hola» se ve en la pantalla igual.
//! 2. **Enseñar cada tecla convierte esto en un registrador de pulsaciones**, y encima uno
//!    que las escribe dentro de un vídeo. Si alguien teclea una contraseña mientras graba,
//!    esa contraseña acaba en el archivo que después comparte. Con esta regla no puede
//!    pasar: una contraseña no lleva Ctrl delante.
//!
//! Igual que los clics, se pregunta por el estado de las teclas en cada muestra en vez
//! de poner un enganche global de teclado. Un enganche mal hecho le deja el teclado a
//! tirones a quien lo tenga puesto.

#![cfg(windows)]

use crate::contrato::TramoEscritura;

/// Cuánto se queda la pastilla en pantalla desde la última pulsación, en milisegundos.
pub const DURACION_MS: u64 = 1_100;

/// Un atajo que se está viendo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Atajo {
    /// Ya escrito para leerse: «Ctrl + Mayús + P».
    pub texto: String,
    /// Cuándo se pulsó, desde que empezó la grabación.
    pub ms: u64,
    /// Dónde estaba el ratón al pulsarlo, en coordenadas de la región grabada.
    ///
    /// Un atajo no tiene sitio propio, pero quien lo pulsa está mirando a algún lado, y ese
    /// lado es donde está su ratón. De aquí sale el zoom al pulsar una tecla: sin esto, la
    /// cámara no sabría a dónde acercarse.
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
}

// --- Las teclas que están abajo ahora mismo ---

const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_LWIN: i32 = 0x5B;
const VK_RWIN: i32 = 0x5C;

/// Los rangos en los que se pregunta por las teclas: lo que puede ser un atajo o escribir.
const MIRADAS: [(i32, i32); 4] = [
    (0x08, 0x0D), // Retroceso, Tab, Intro
    (0x1B, 0x2E), // Escape, espacio, flechas, Inicio, Fin, Insertar, Suprimir
    (0x30, 0x5A), // números y letras
    (0x70, 0x7B), // F1 a F12
];

fn pulsado(tecla: i32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    // El bit de arriba dice si está pulsada AHORA. El de abajo dice si se pulsó desde la
    // última consulta, y ese no vale: lo consume quien lo lea primero.
    (unsafe { GetAsyncKeyState(tecla) } as u16 & 0x8000) != 0
}

/// Qué teclas están abajo en un instante, leído de una vez.
///
/// Se lee entero y se guarda como una lista de teclas pulsadas: preguntar por cada tecla cada
/// vez que se necesita saber algo costaría más de lo que cuesta leerlas todas. Una foto se
/// puede reutilizar para el atajo, el rato de escritura y la tecla de zoom, que es lo que se
/// hace en cada muestra.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Foto {
    /// Las teclas pulsadas que pueden ser de un atajo o escribir, en orden.
    pulsadas: Vec<u16>,
    /// Y los cuatro modificadores, que no son teclas de nada pero deciden qué es atajo.
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

impl Foto {
    /// Lee el teclado de verdad.
    pub fn leer() -> Self {
        let mut pulsadas = Vec::new();
        for (desde, hasta) in MIRADAS {
            for codigo in desde..=hasta {
                if pulsado(codigo) {
                    pulsadas.push(codigo as u16);
                }
            }
        }
        Self {
            pulsadas,
            ctrl: pulsado(VK_CONTROL),
            alt: pulsado(VK_MENU),
            shift: pulsado(VK_SHIFT),
            win: pulsado(VK_LWIN) || pulsado(VK_RWIN),
        }
    }

    /// Una foto hecha a mano, para las pruebas: solo las teclas que se le digan, sin
    /// modificadores. `Foto::con(&[0x41])` es la A sola.
    #[cfg(test)]
    pub fn con(teclas: &[u16]) -> Self {
        Self {
            pulsadas: teclas.to_vec(),
            ..Self::default()
        }
    }

    /// Si esa tecla está abajo en esta foto.
    pub fn pulsada(&self, vk: u16) -> bool {
        self.pulsadas.contains(&vk)
    }

    fn modificadores(&self) -> Modificadores {
        let altgr = self.ctrl && self.alt;
        Modificadores {
            ctrl: self.ctrl && !altgr,
            alt: self.alt && !altgr,
            shift: self.shift,
            win: self.win,
        }
    }

    fn pon(&mut self, vk: u16) {
        if !self.pulsadas.contains(&vk) {
            self.pulsadas.push(vk);
        }
    }
}

/// Lee el teclado sin preguntar tecla por tecla cuando nadie ha tocado nada.
///
/// Leer todas las teclas cuesta, y el muestreador lo hace sesenta veces por segundo. Pero
/// Windows apunta cuándo fue la última vez que alguien tocó el teclado o el ratón
/// (`GetLastInputInfo`), y eso es una sola pregunta: si no ha cambiado desde la vuelta
/// anterior y entonces no había nada pulsado, ahora tampoco lo hay.
#[derive(Debug, Default)]
pub struct Lector {
    ultimo_toque: Option<u32>,
    ultima: Foto,
}

impl Lector {
    pub fn leer(&mut self) -> Foto {
        let toque = ultimo_toque();
        if toque.is_some() && toque == self.ultimo_toque && self.ultima == Foto::default() {
            return Foto::default();
        }
        self.ultimo_toque = toque;
        self.ultima = Foto::leer();
        self.ultima.clone()
    }
}

/// Cuándo se tocó por última vez el teclado o el ratón, en el reloj de Windows.
fn ultimo_toque() -> Option<u32> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe { GetLastInputInfo(&mut info) }
        .as_bool()
        .then_some(info.dwTime)
}

/// Los modificadores que están abajo, con AltGr ya descontado: AltGr es escribir.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Modificadores {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

impl Modificadores {
    /// Los que convierten una tecla en un atajo. Mayúsculas sola no: con ella se escribe.
    fn de_atajo(&self) -> bool {
        self.ctrl || self.alt || self.win
    }

    /// En el orden en que se dicen.
    fn nombres(&self) -> Vec<String> {
        let mut partes = Vec::new();
        if self.ctrl {
            partes.push("Ctrl".to_string());
        }
        if self.alt {
            partes.push("Alt".to_string());
        }
        if self.shift {
            partes.push("Mayús".to_string());
        }
        if self.win {
            partes.push("Win".to_string());
        }
        partes
    }
}

// --- Los atajos de la pastilla ---

/// Lo que se sabía del teclado la última vez.
#[derive(Debug, Default)]
pub struct Vigilante {
    /// La última tecla principal que se vio pulsada, para no repetir el atajo en cada
    /// muestra mientras se mantiene el dedo encima.
    ultima: Option<u16>,
}

impl Vigilante {
    /// Mira el teclado de verdad y devuelve el atajo si acaba de empezar uno, con el ratón
    /// en coordenadas del escritorio.
    pub fn mirar(&mut self, ms: u64) -> Option<Atajo> {
        self.mirar_foto(&Foto::leer(), ms)
    }

    /// Lo mismo con una foto del teclado ya hecha. El atajo sale con `x` e `y` a cero:
    /// dónde estaba el ratón lo pone quien lo anota, que es el que sabe desde dónde se mide.
    pub fn mirar_foto(&mut self, foto: &Foto, ms: u64) -> Option<Atajo> {
        self.decidir(foto.modificadores().nombres(), tecla_principal(foto), ms)
    }

    /// La regla, separada de la lectura del teclado.
    ///
    /// **Se parte en dos a propósito.** Esta es la regla que impide que una contraseña
    /// tecleada durante la grabación acabe dentro del vídeo, y su prueba leía el teclado de
    /// verdad: fallaba si al correrla había una tecla pulsada, y **no podía comprobar lo que
    /// de verdad importa**, porque desde una prueba no se puede pulsar Ctrl.
    ///
    /// Así la regla se prueba entera y sin depender de lo que tenga nadie en las manos.
    fn decidir(
        &mut self,
        modificadores: Vec<String>,
        principal: Option<u16>,
        ms: u64,
    ) -> Option<Atajo> {
        if modificadores.is_empty() {
            self.ultima = None;
            return None;
        }
        // Mayúsculas sola con una letra, un número o un signo no es un atajo: es como se
        // escribe una mayúscula o una @, y una contraseña con mayúsculas no puede salir en
        // el vídeo letra a letra. Con Tab, las flechas o las de función sí lo es.
        let solo_mayus = modificadores.iter().all(|m| m == "Mayús");
        if solo_mayus && principal.is_some_and(escribe_un_caracter) {
            self.ultima = None;
            return None;
        }
        match principal {
            None => {
                // Solo modificadores: todavía no es un atajo, es un dedo esperando.
                self.ultima = None;
                None
            }
            Some(codigo) if self.ultima == Some(codigo) => None,
            Some(codigo) => {
                self.ultima = Some(codigo);
                let mut partes = modificadores;
                partes.push(nombre_de(codigo));
                Some(Atajo {
                    texto: partes.join(" + "),
                    ms,
                    x: 0,
                    y: 0,
                })
            }
        }
    }
}

/// La primera tecla que no sea un modificador y esté pulsada.
fn tecla_principal(foto: &Foto) -> Option<u16> {
    MIRADAS
        .iter()
        .flat_map(|&(desde, hasta)| desde..=hasta)
        .filter(|&codigo| codigo != VK_SHIFT && codigo != VK_CONTROL && codigo != VK_MENU)
        .find(|&codigo| foto.pulsada(codigo as u16))
        .map(|codigo| codigo as u16)
}

/// El nombre con el que se conoce esa tecla.
fn nombre_de(codigo: u16) -> String {
    match codigo {
        0x08 => "Retroceso".into(),
        0x09 => "Tab".into(),
        0x0D => "Intro".into(),
        0x1B => "Esc".into(),
        0x20 => "Espacio".into(),
        0x21 => "Re Pág".into(),
        0x22 => "Av Pág".into(),
        0x23 => "Fin".into(),
        0x24 => "Inicio".into(),
        0x25 => "←".into(),
        0x26 => "↑".into(),
        0x27 => "→".into(),
        0x28 => "↓".into(),
        // Entra en las que miran los atajos, y salía como «Ctrl + 0x2C».
        0x2C => "Impr Pant".into(),
        0x2D => "Insert".into(),
        0x2E => "Supr".into(),
        0x30..=0x39 => char::from(b'0' + (codigo - 0x30) as u8).to_string(),
        0x41..=0x5A => char::from(b'A' + (codigo - 0x41) as u8).to_string(),
        0x70..=0x7B => format!("F{}", codigo - 0x6F),
        otro => format!("{otro:#04X}"),
    }
}

/// ¿Pone una letra en la pantalla? Las letras, los números, los signos y el espacio.
fn escribe_un_caracter(vk: u16) -> bool {
    matches!(vk,
        VK_SPACE_U16 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

const VK_SPACE_U16: u16 = 0x20;
const VK_BACK_U16: u16 = 0x08;
const VK_RETURN_U16: u16 = 0x0D;
const VK_DELETE_U16: u16 = 0x2E;

/// ¿Es una tecla con la que se escribe? Letras, números, signos, espacio, Intro, borrar y
/// el teclado numérico. Las flechas, Tab, Esc y las de función no: con ellas se navega.
fn de_escribir(vk: u16) -> bool {
    matches!(vk, VK_BACK_U16 | VK_RETURN_U16 | VK_DELETE_U16) || escribe_un_caracter(vk)
}

// --- Los ratos de escritura ---

/// Dos pulsaciones a menos de esto son el mismo rato de escritura. Un segundo y medio es lo
/// que se para alguien entre dos palabras pensando la siguiente; más es que ha dejado de
/// escribir (ha ido al ratón, está leyendo).
pub const HUECO_MS: u64 = 1_500;

/// Una tecla sola no es escribir: es un Intro, un espacio para bajar la página o un
/// Retroceso. Hacen falta al menos estas para que el rato cuente.
const MINIMO: u32 = 2;

/// Un rato de escritura que todavía no ha terminado.
#[derive(Debug, Clone, Copy)]
struct Abierto {
    desde_ms: u64,
    ultimo_ms: u64,
    /// **Solo en memoria y solo para decidir si el rato cuenta** (`MINIMO`). No sale de
    /// aquí: el tramo que se guarda no dice cuántas teclas hubo, porque con eso ya se
    /// sabría cuánto mide una contraseña.
    pulsaciones: u32,
    caret: Option<(i32, i32)>,
}

/// Saca los ratos en los que se escribió, sin quedarse con ninguna tecla.
///
/// Ve qué teclas bajan (eso no se puede evitar: es lo que dice que se escribe) y de ahí solo
/// apunta cuándo. Dos pulsaciones cercanas son el mismo rato (`HUECO_MS`); con Ctrl, Alt o
/// Win abajo no se escribe, se pulsa un atajo, y eso no cuenta.
#[derive(Debug, Default)]
pub struct Escritura {
    /// Las teclas de escribir que estaban abajo la vez anterior: una pulsación es una tecla
    /// que ahora está abajo y antes no. Mantener el dedo cuenta una vez.
    antes: Foto,
    abierto: Option<Abierto>,
    tramos: Vec<TramoEscritura>,
}

impl Escritura {
    /// Mira esa foto del teclado. `caret` dice dónde está el cursor de texto, y solo se
    /// pregunta al empezar un rato: preguntarlo en cada vuelta costaría una llamada al
    /// sistema sesenta veces por segundo para nada.
    pub fn mirar_con(
        &mut self,
        ms: u64,
        foto: &Foto,
        ignorar: Option<&TeclaZoom>,
        caret: impl FnOnce() -> Option<(i32, i32)>,
    ) {
        let atajo = foto.modificadores().de_atajo() || ignorar.is_some_and(|t| t.pulsada(foto));
        let mut nuevas = 0u32;
        let mut ahora = Foto::default();
        for (desde, hasta) in MIRADAS {
            for vk in (desde..=hasta).filter_map(|c| u16::try_from(c).ok()) {
                if de_escribir(vk) && foto.pulsada(vk) {
                    ahora.pon(vk);
                    if !self.antes.pulsada(vk) {
                        nuevas += 1;
                    }
                }
            }
        }
        self.antes = ahora;

        // Si el último rato ya se enfrió, se cierra antes de mirar lo nuevo.
        if self
            .abierto
            .is_some_and(|a| ms.saturating_sub(a.ultimo_ms) > HUECO_MS)
        {
            self.cerrar();
        }
        if atajo || nuevas == 0 {
            return;
        }
        match self.abierto.as_mut() {
            Some(abierto) => {
                abierto.ultimo_ms = ms;
                abierto.pulsaciones = abierto.pulsaciones.saturating_add(nuevas);
            }
            None => {
                self.abierto = Some(Abierto {
                    desde_ms: ms,
                    ultimo_ms: ms,
                    pulsaciones: nuevas,
                    caret: caret(),
                });
            }
        }
    }

    /// Lo mismo, leyendo el teclado de verdad y preguntando dónde está el cursor de texto.
    pub fn mirar(&mut self, ms: u64) {
        let foto = Foto::leer();
        self.mirar_con(ms, &foto, None, caret);
    }

    fn cerrar(&mut self) {
        let Some(abierto) = self.abierto.take() else {
            return;
        };
        if abierto.pulsaciones >= MINIMO {
            self.tramos.push(TramoEscritura {
                desde_ms: abierto.desde_ms,
                hasta_ms: abierto.ultimo_ms,
                caret: abierto.caret,
            });
        }
    }

    /// Los ratos que hubo, cerrando el que siguiera abierto al parar.
    pub fn terminar(mut self) -> Vec<TramoEscritura> {
        self.cerrar();
        self.tramos
    }
}

/// Dónde está el cursor de texto de la ventana que tiene el teclado, en coordenadas del
/// escritorio. `None` si Windows no lo sabe.
///
/// Sale del cursor de texto del sistema (`CreateCaret`), que usan el Bloc de notas, Word,
/// los cuadros de texto de Windows y casi todo lo hecho con Win32. **Los navegadores y las
/// aplicaciones de Electron dibujan el suyo** y muchas veces no le dicen nada al sistema: ahí
/// sale `None`, y quien lo use se acerca al ratón.
pub fn caret() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, GUITHREADINFO};

    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // El 0 es el hilo de la ventana de delante.
    unsafe { GetGUIThreadInfo(0, &mut info) }.ok()?;
    if info.hwndCaret.is_invalid() {
        return None;
    }
    // El rectángulo viene en coordenadas de la ventana del cursor; se pasa al escritorio. Se
    // toma la mitad de su alto: es donde se ve la letra, no el borde de arriba.
    let r = info.rcCaret;
    let mut punto = POINT {
        x: r.left,
        y: r.top + (r.bottom - r.top) / 2,
    };
    unsafe { ClientToScreen(info.hwndCaret, &mut punto) }
        .as_bool()
        .then_some((punto.x, punto.y))
}

// --- La tecla de zoom ---

/// La tecla que, mientras se graba, deja una marca de zoom donde está el ratón.
///
/// Se lee con la misma foto del teclado que los atajos, sin registrarla en Windows. Eso
/// tiene una consecuencia que hay que saber al elegirla: **la pulsación llega también a la
/// aplicación que se graba**, igual que llega cualquier atajo que se enseña en la pastilla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeclaZoom {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    vk: u16,
}

impl TeclaZoom {
    /// Lee un atajo escrito como los guardan los ajustes («CmdOrCtrl+Shift+9»,
    /// «Super+Shift+KeyL», «Alt+F7»). `None` si no se entiende o no lleva modificador: una
    /// tecla suelta haría zoom cada vez que alguien la escribe.
    pub fn de_atajo(texto: &str) -> Option<Self> {
        let mut tecla = Self {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            vk: 0,
        };
        let mut principal = None;
        for parte in texto.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match parte.to_ascii_lowercase().as_str() {
                "cmdorctrl" | "commandorcontrol" | "ctrl" | "control" => tecla.ctrl = true,
                "alt" | "option" => tecla.alt = true,
                "shift" => tecla.shift = true,
                "super" | "win" | "meta" | "cmd" | "command" => tecla.win = true,
                _ => {
                    if principal.is_some() {
                        return None;
                    }
                    principal = Some(vk_de(parte)?);
                }
            }
        }
        tecla.vk = principal?;
        (tecla.ctrl || tecla.alt || tecla.shift || tecla.win).then_some(tecla)
    }

    /// Si está pulsada en esa foto, con exactamente sus modificadores: con uno de más ya es
    /// otro atajo, que puede ser de la aplicación que se graba.
    pub fn pulsada(&self, foto: &Foto) -> bool {
        let m = foto.modificadores();
        foto.pulsada(self.vk)
            && m.ctrl == self.ctrl
            && m.alt == self.alt
            && m.shift == self.shift
            && m.win == self.win
    }
}

/// El código de tecla de Windows de una tecla escrita como la escribe el navegador
/// (`KeyboardEvent.code`: «KeyZ», «Digit9», «F7», «Numpad3») o como venía de fábrica («9»).
///
/// Las letras y los números van por lo que pone en la tecla, igual que los registra el
/// plugin de atajos globales para los demás atajos de winshotx: así la tecla de zoom se
/// comporta como sus hermanas también en un teclado francés.
fn vk_de(nombre: &str) -> Option<u16> {
    let n = nombre.trim();
    let sin = |prefijo: &str| n.strip_prefix(prefijo).filter(|r| !r.is_empty());
    if let Some(letra) = sin("Key").or(Some(n)).filter(|r| r.len() == 1) {
        let c = letra.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u16);
        }
    }
    if let Some(cifra) = sin("Digit") {
        let c = cifra.chars().next().filter(char::is_ascii_digit)?;
        return (cifra.len() == 1).then_some(c as u16);
    }
    if let Some(cifra) = sin("Numpad") {
        if let Ok(d) = cifra.parse::<u16>() {
            return (d <= 9).then_some(0x60 + d);
        }
    }
    if let Some(f) = sin("F") {
        if let Ok(numero) = f.parse::<u16>() {
            return (1..=24).contains(&numero).then_some(0x6F + numero);
        }
    }
    Some(match n {
        "Space" => 0x20,
        "Enter" => 0x0D,
        "Tab" => 0x09,
        "Backspace" => 0x08,
        "Delete" => 0x2E,
        "Insert" => 0x2D,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "Semicolon" => 0xBA,
        "Equal" => 0xBB,
        "Comma" => 0xBC,
        "Minus" => 0xBD,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "Backquote" => 0xC0,
        "BracketLeft" => 0xDB,
        "Backslash" => 0xDC,
        "BracketRight" => 0xDD,
        "Quote" => 0xDE,
        "IntlBackslash" => 0xE2,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_letras_se_llaman_por_su_letra() {
        assert_eq!(nombre_de(0x41), "A");
        assert_eq!(nombre_de(0x5A), "Z");
    }

    #[test]
    fn los_numeros_por_su_numero() {
        assert_eq!(nombre_de(0x30), "0");
        assert_eq!(nombre_de(0x39), "9");
    }

    #[test]
    fn las_de_funcion_van_de_f1_a_f12() {
        assert_eq!(nombre_de(0x70), "F1");
        assert_eq!(nombre_de(0x7B), "F12");
    }

    #[test]
    fn las_flechas_se_dibujan_en_vez_de_escribirse() {
        assert_eq!(nombre_de(0x25), "←");
        assert_eq!(nombre_de(0x28), "↓");
    }

    #[test]
    fn una_tecla_rara_sale_con_su_numero_en_vez_de_reventar() {
        assert!(nombre_de(0xFF).starts_with("0x"));
    }

    /// Sin tocar el teclado no aparece ningún atajo. Es lo que impide que la pastilla salga
    /// sola en una grabación en la que nadie escribe.
    #[test]
    fn sin_pulsar_nada_no_hay_atajo() {
        let mut vigilante = Vigilante::default();
        assert!(vigilante.mirar_foto(&Foto::default(), 0).is_none());
        assert!(vigilante.mirar_foto(&Foto::default(), 33).is_none());
    }

    /// La letra A, que es lo que alguien teclearía escribiendo una contraseña.
    const A: u16 = 0x41;
    const B: u16 = 0x42;

    fn ctrl() -> Vec<String> {
        vec!["Ctrl".to_string()]
    }

    #[test]
    fn una_tecla_sola_nunca_es_un_atajo() {
        // **La regla de seguridad del proyecto.** Sin modificador no hay atajo, y por eso una
        // contraseña escrita durante la grabación no puede acabar dentro del vídeo: una
        // contraseña no lleva Ctrl delante.
        let mut vigilante = Vigilante::default();
        assert!(vigilante.decidir(Vec::new(), Some(A), 0).is_none());
    }

    #[test]
    fn ni_aunque_se_teclee_una_palabra_entera() {
        // Letra a letra, que es como se escribe una contraseña de verdad.
        let mut vigilante = Vigilante::default();
        for tecla in [0x68, 0x6F, 0x6C, 0x61, 0x31, 0x32, 0x33] {
            assert!(
                vigilante.decidir(Vec::new(), Some(tecla), 0).is_none(),
                "la tecla {tecla:#x} ha salido en el video"
            );
        }
    }

    /// Mayúsculas con una letra es escribir una mayúscula, no un atajo; con Tab o una flecha,
    /// sí es un atajo y se enseña.
    #[test]
    fn mayusculas_sola_con_una_letra_no_es_un_atajo() {
        let mut vigilante = Vigilante::default();
        let mayus = vec!["Mayús".to_string()];
        assert!(vigilante.decidir(mayus.clone(), Some(0x41), 0).is_none());
        assert!(vigilante.decidir(mayus, Some(0x0D), 10).is_some(), "Mayús+Intro sí");
    }

    #[test]
    fn con_modificador_si_es_un_atajo() {
        let mut vigilante = Vigilante::default();
        let atajo = vigilante.decidir(ctrl(), Some(A), 500).expect("tendria que salir");
        assert_eq!(atajo.texto, "Ctrl + A");
        assert_eq!(atajo.ms, 500);
    }

    #[test]
    fn los_modificadores_solos_no_bastan() {
        // Un dedo esperando encima de Ctrl no es un atajo todavía.
        let mut vigilante = Vigilante::default();
        assert!(vigilante.decidir(ctrl(), None, 0).is_none());
    }

    #[test]
    fn mantener_la_tecla_no_repite_el_atajo_en_cada_fotograma() {
        let mut vigilante = Vigilante::default();
        assert!(vigilante.decidir(ctrl(), Some(A), 0).is_some());
        assert!(vigilante.decidir(ctrl(), Some(A), 33).is_none());
        assert!(vigilante.decidir(ctrl(), Some(A), 66).is_none());
        // Otra tecla si abre uno nuevo.
        assert!(vigilante.decidir(ctrl(), Some(B), 99).is_some());
    }

    #[test]
    fn soltar_los_modificadores_permite_repetir_el_mismo_atajo() {
        // Pulsar Ctrl+C dos veces seguidas tiene que enseñarse dos veces.
        let mut vigilante = Vigilante::default();
        assert!(vigilante.decidir(ctrl(), Some(A), 0).is_some());
        assert!(vigilante.decidir(Vec::new(), None, 100).is_none());
        assert!(vigilante.decidir(ctrl(), Some(A), 200).is_some());
    }

    /// De una foto salen los modificadores y la tecla: se lee una vez y sirve para todo.
    #[test]
    fn la_foto_se_reutiliza_para_varios_usos() {
        let mut foto = Foto::con(&[0x41]);
        foto.ctrl = true;
        let mut vigilante = Vigilante::default();
        let atajo = vigilante.mirar_foto(&foto, 10).expect("Ctrl+A");
        assert_eq!(atajo.texto, "Ctrl + A");
        assert!(foto.pulsada(0x41));
        assert!(!foto.pulsada(0x42));
    }

    /// Los ratos de escritura: letras seguidas son uno, un parón largo abre otro, y una
    /// pulsación sola no cuenta.
    #[test]
    fn los_ratos_de_escritura_se_juntan_y_se_separan_por_el_hueco() {
        let mut escritura = Escritura::default();
        let mut ms = 1_000;
        for _ in 0..4 {
            escritura.mirar_con(ms, &Foto::con(&[0x48]), None, || None);
            escritura.mirar_con(ms + 40, &Foto::default(), None, || None);
            ms += 110;
        }
        // Un parón de dos segundos y otra palabra.
        ms += 2_000;
        for _ in 0..3 {
            escritura.mirar_con(ms, &Foto::con(&[0x4F]), None, || None);
            escritura.mirar_con(ms + 40, &Foto::default(), None, || None);
            ms += 110;
        }
        let tramos = escritura.terminar();
        assert_eq!(tramos.len(), 2, "{tramos:?}");
        assert_eq!(tramos[0].desde_ms, 1_000);
    }

    /// La regla que hace esto seguro: **las teclas no salen de aquí**. Un rato solo dice
    /// cuándo, y el tramo ni siquiera lleva el número de teclas.
    #[test]
    fn un_rato_de_escritura_solo_dice_cuando() {
        let mut escritura = Escritura::default();
        escritura.mirar_con(1_000, &Foto::con(&[0x41]), None, || Some((10, 20)));
        escritura.mirar_con(1_050, &Foto::default(), None, || None);
        escritura.mirar_con(1_100, &Foto::con(&[0x42]), None, || None);
        let tramos = escritura.terminar();
        assert_eq!(tramos.len(), 1);
        let json = serde_json::to_string(&tramos[0]).unwrap();
        assert!(!json.contains('A') && !json.contains('B'), "se ha colado una tecla: {json}");
        assert_eq!(tramos[0].caret, Some((10, 20)));
    }

    /// Con Ctrl abajo, una tecla es un atajo y no un rato de escritura.
    #[test]
    fn con_ctrl_abajo_no_cuenta_como_escribir() {
        let mut escritura = Escritura::default();
        let mut foto = Foto::con(&[0x43]);
        foto.ctrl = true;
        escritura.mirar_con(1_000, &foto, None, || None);
        escritura.mirar_con(1_040, &foto, None, || None);
        assert!(escritura.terminar().is_empty());
    }

    /// La tecla de zoom se lee de un atajo escrito, y solo vale con sus modificadores
    /// exactos.
    #[test]
    fn la_tecla_de_zoom_se_lee_de_un_atajo_y_pide_sus_modificadores() {
        let tecla = TeclaZoom::de_atajo("CmdOrCtrl+Shift+9").expect("se tiene que entender");
        assert_eq!(tecla.vk, 0x39);
        let mut foto = Foto::con(&[0x39]);
        foto.ctrl = true;
        assert!(!tecla.pulsada(&foto), "sin Shift no es la tecla");
        foto.shift = true;
        assert!(tecla.pulsada(&foto));
    }

    /// Una tecla sola no puede ser la de zoom: haría zoom cada vez que alguien la escribe.
    #[test]
    fn una_tecla_suelta_no_es_la_de_zoom() {
        assert!(TeclaZoom::de_atajo("9").is_none());
        assert!(TeclaZoom::de_atajo("Ctrl+").is_none());
        assert!(TeclaZoom::de_atajo("Ctrl+F7").is_some());
    }
}
