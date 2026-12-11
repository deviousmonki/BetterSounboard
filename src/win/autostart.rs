//! Autostart ueber HKCU\Software\Microsoft\Windows\CurrentVersion\Run
//! (nur fuer den aktuellen Benutzer, keine Adminrechte noetig).

use super::{wide, wide_path};
use std::path::Path;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "BetterSoundboard";

pub fn apply(enabled: bool, exe: &Path) -> Result<(), String> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let sub = wide(RUN_KEY);
        let rc = if enabled {
            // Schluessel bei Bedarf anlegen.
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_SET_VALUE, &mut key)
        };
        if !enabled && rc == ERROR_FILE_NOT_FOUND {
            return Ok(()); // nichts zu entfernen
        }
        if rc != ERROR_SUCCESS {
            return Err(format!("Registry-Schluessel nicht oeffenbar (Fehler {rc})"));
        }
        let name = wide(VALUE_NAME);
        let rc = if enabled {
            // Pfad in Anfuehrungszeichen, falls er Leerzeichen enthaelt.
            let mut cmd: Vec<u16> = vec!['"' as u16];
            let p = wide_path(exe);
            cmd.extend_from_slice(&p[..p.len() - 1]);
            cmd.push('"' as u16);
            cmd.push(0);
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                cmd.as_ptr() as *const u8,
                (cmd.len() * 2) as u32,
            )
        } else {
            let rc = RegDeleteValueW(key, name.as_ptr());
            if rc == ERROR_FILE_NOT_FOUND {
                ERROR_SUCCESS
            } else {
                rc
            }
        };
        RegCloseKey(key);
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("Registry-Fehler {rc}"))
        }
    }
}
