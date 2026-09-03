//! Arranque con el sistema. En Windows es una entrada en el registro del usuario
//! o, cuando el binario pide UAC (requireAdministrator), una tarea programada con
//! privilegios elevados — el Run del registro no eleva y Windows lo bloquea al iniciar sesión.

use crate::error::Result;

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "winshotx";

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn set_registry(enabled: bool) -> Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    let exe = std::env::current_exe()?;
    let command = format!("\"{}\"", exe.to_string_lossy());
    let key_path = wide(RUN_KEY);
    let value_name = wide(VALUE_NAME);

    unsafe {
        let mut key = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_path.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut key,
        );
        if status.is_err() {
            return Err(crate::error::AppError::Msg(
                "no se ha podido abrir el registro de arranque".into(),
            ));
        }

        let result = if enabled {
            let data = wide(&command);
            let bytes = std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), data.len() * 2);
            RegSetValueExW(key, PCWSTR(value_name.as_ptr()), None, REG_SZ, Some(bytes))
        } else {
            // Si no estaba puesto, borrarlo no es un error que deba ver el usuario.
            let _ = RegDeleteValueW(key, PCWSTR(value_name.as_ptr()));
            windows::Win32::Foundation::WIN32_ERROR(0)
        };
        let _ = RegCloseKey(key);

        if result.is_err() {
            return Err(crate::error::AppError::Msg(
                "no se ha podido escribir el arranque automático".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn delete_registry() {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE};
    unsafe {
        let key_path = wide(RUN_KEY);
        let value_name = wide(VALUE_NAME);
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_path.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut key,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(key, PCWSTR(value_name.as_ptr()));
            let _ = RegCloseKey(key);
        }
    }
}

#[cfg(windows)]
pub fn set(enabled: bool) -> Result<()> {
    // Con requireAdministrator el Run no sirve: Windows no lo eleva al iniciar sesión
    // y lo bloquea. La tarea programada con /RL HIGHEST sí arranca elevada sin prompt extra.
    // Se intenta primero la tarea; si falla (p.ej. sin permisos), se vuelve al Run.
    if enabled {
        let exe = std::env::current_exe()?;
        let tr = format!("\"{}\"", exe.to_string_lossy());
        let task_try = std::process::Command::new("schtasks")
            .args([
                "/create", "/tn", "winshotx", "/tr", &tr, "/sc", "onlogon", "/rl", "highest", "/f",
            ])
            .output();

        if let Ok(output) = task_try {
            if output.status.success() {
                // Evita doble arranque (Run + Tarea)
                delete_registry();
                return Ok(());
            }
            // Si schtasks falló (p.ej. no admin), cae al Run
            eprintln!("schtasks create failed: {}", String::from_utf8_lossy(&output.stderr));
        }
        // Fallback Run (funciona para asInvoker, y para admin si el usuario acepta UAC al logon)
        return set_registry(true);
    } else {
        // Desactivar: borra ambos
        let _ = std::process::Command::new("schtasks")
            .args(["/delete", "/tn", "winshotx", "/f"])
            .output();
        delete_registry();
        // También borra el Run por si venía de una versión anterior
        let _ = set_registry(false);
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn set(_enabled: bool) -> Result<()> {
    Err(crate::error::AppError::Unsupported)
}
