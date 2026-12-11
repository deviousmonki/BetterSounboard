pub mod app;
pub mod autostart;
pub mod hook;
pub mod tray;

/// UTF-16-String mit abschliessender Null fuer Win32-Funktionen.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn wide_path(p: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

/// Kopiert `s` (gekuerzt) in ein festes UTF-16-Feld.
pub fn copy_wide(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for c in s.encode_utf16() {
        if n + 1 >= dst.len() {
            break;
        }
        dst[n] = c;
        n += 1;
    }
    dst[n] = 0;
}

/// Eigene Fenstermeldungen.
pub const WM_APP_TRAY: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 1;
pub const WM_APP_HOTKEY: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 2;
