//! Esquinas redondeadas de verdad. Dibujarlas en CSS sobre una ventana transparente
//! deja un halo negro alrededor; Windows 11 sabe recortarlas él mismo.

#[cfg(windows)]
pub fn rounded_corners(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    let Ok(handle) = window.hwnd() else { return };
    unsafe {
        let hwnd = HWND(handle.0);
        let preference = DWMWCP_ROUND;
        // En Windows 10 este atributo no existe: el error se ignora sin más.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const preference).cast(),
            std::mem::size_of_val(&preference) as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn rounded_corners(_window: &tauri::WebviewWindow) {}

/// Una ventana que no coge el foco JAMAS, ni al mostrarse ni al hacerle clic encima.
///
/// El `.focused(false)` del constructor solo vale para el primer momento: en cuanto se
/// esconde y se vuelve a mostrar, `ShowWindow` la activa como a cualquier otra. Para la
/// cuenta atras eso no es un detalle estetico, es lo unico que decide si la funcion sirve:
/// el temporizador existe para fotografiar un menu abierto, y robarle el foco al menu lo
/// cierra, que es exactamente lo que veniamos a evitar. `WS_EX_NOACTIVATE` se lo prohibe
/// a Windows, y `WS_EX_TOOLWINDOW` la deja fuera de Alt+Tab.
#[cfg(windows)]
pub fn never_focus(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    let Ok(handle) = window.hwnd() else { return };
    unsafe {
        let hwnd = HWND(handle.0);
        let actual = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let nuevo = actual | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, nuevo);
    }
}

#[cfg(not(windows))]
pub fn never_focus(_window: &tauri::WebviewWindow) {}

/// Deja la ventana fuera de lo que se graba, sin esconderla.
///
/// `WDA_EXCLUDEFROMCAPTURE` le dice al compositor de Windows que, para quien fotografia o
/// graba la pantalla, esa ventana no esta: quien esta delante la sigue viendo y la sigue
/// pulsando, y en el video sale lo que hay detras. Es lo mismo que hacen las aplicaciones de
/// videollamada para que su propia ventana no se cuele al compartir pantalla.
///
/// Existe desde Windows 10 2004. En uno mas viejo la llamada falla, se devuelve `false` y la
/// ventana se queda como estaba: es lo de antes.
#[cfg(windows)]
pub fn fuera_de_la_captura(window: &tauri::WebviewWindow, fuera: bool) -> bool {
    let Ok(handle) = window.hwnd() else {
        return false;
    };
    fuera_de_la_captura_hwnd(handle.0 as isize, fuera)
}

#[cfg(not(windows))]
pub fn fuera_de_la_captura(_window: &tauri::WebviewWindow, _fuera: bool) -> bool {
    false
}

/// Lo mismo, sobre una ventana de Windows a pelo. Va aparte para poder probarlo: crear un
/// `WebviewWindow` en una prueba significa levantar media aplicacion, y una ventana del
/// sistema son tres lineas.
#[cfg(windows)]
pub fn fuera_de_la_captura_hwnd(ventana: isize, fuera: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };

    let hwnd = HWND(ventana as *mut core::ffi::c_void);
    let afinidad = if fuera {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    let hecho = unsafe { SetWindowDisplayAffinity(hwnd, afinidad) }.is_ok();
    if hecho {
        let mut fuera_ahora = FUERA_DEL_VIDEO.lock();
        fuera_ahora.retain(|&v| v != ventana);
        if fuera {
            fuera_ahora.push(ventana);
        }
    }
    hecho
}

#[cfg(not(windows))]
pub fn fuera_de_la_captura_hwnd(_ventana: isize, _fuera: bool) -> bool {
    false
}

/// Si Windows tiene la ventana a la vista (aunque este aparcada fuera de las pantallas).
///
/// Para no cambiarle la afinidad a una escondida: al empezar y al parar una grabacion se le
/// cambiaba al menu de la bandeja y a la miniatura escondidos, y en su ultimo sitio salia un
/// recuadro en blanco que solo se iba al volver a ensennar la ventana.
#[cfg(windows)]
pub fn a_la_vista(ventana: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    ventana != 0
        && unsafe { IsWindowVisible(HWND(ventana as *mut core::ffi::c_void)) }.as_bool()
}

#[cfg(not(windows))]
pub fn a_la_vista(_ventana: isize) -> bool {
    false
}

/// Las ventanas de winshotx que ahora mismo no salen en lo que se graba
/// (`fuera_de_la_captura`).
///
/// Lo que se hace ENCIMA de ellas tampoco es del video: los clics de arrastrar una seleccion
/// entraban como clics del tutorial (zoom, aros y sonido de clic al exportar), y `Ctrl+S` en
/// la barra de grabar salia como un atajo con su pastilla.
#[cfg(windows)]
static FUERA_DEL_VIDEO: parking_lot::Mutex<Vec<isize>> = parking_lot::Mutex::new(Vec::new());

/// La ventana de arriba del todo de la que cuelga esta (las paginas de WebView2 son hijas).
#[cfg(windows)]
fn raiz(ventana: windows::Win32::Foundation::HWND) -> isize {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOT};
    unsafe { GetAncestor(ventana, GA_ROOT) }.0 as isize
}

/// Si en ese punto del escritorio hay una ventana de winshotx que no sale en el video.
#[cfg(windows)]
pub fn punto_fuera_del_video(x: i32, y: i32) -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::WindowFromPoint;
    let debajo = unsafe { WindowFromPoint(POINT { x, y }) };
    if debajo.0.is_null() {
        return false;
    }
    FUERA_DEL_VIDEO.lock().contains(&raiz(debajo))
}

#[cfg(not(windows))]
pub fn punto_fuera_del_video(_x: i32, _y: i32) -> bool {
    false
}

/// Si la ventana que tiene el teclado es una de winshotx que no sale en el video.
#[cfg(windows)]
pub fn delante_fuera_del_video() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let delante = unsafe { GetForegroundWindow() };
    if delante.0.is_null() {
        return false;
    }
    FUERA_DEL_VIDEO.lock().contains(&raiz(delante))
}

#[cfg(not(windows))]
pub fn delante_fuera_del_video() -> bool {
    false
}
