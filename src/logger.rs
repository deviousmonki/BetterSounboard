//! Minimaler Datei-Logger (nur lokal, `bettersoundboard.log` im Programmordner).

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

static LOG: Mutex<Option<File>> = Mutex::new(None);

/// Startet ein neues Log (alte Datei wird ueberschrieben, damit sie klein bleibt).
pub fn init(path: &Path) {
    if let Ok(f) = File::create(path) {
        *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }
}

pub fn write(msg: &str) {
    let line = format!("[{}] {msg}\n", timestamp());
    if let Some(f) = LOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let _ = f.write_all(line.as_bytes());
        let _ = f.flush();
    }
    #[cfg(debug_assertions)]
    eprint!("{line}");
}

#[cfg(windows)]
fn timestamp() -> String {
    let mut t = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!(
        "{:02}.{:02}. {:02}:{:02}:{:02}",
        t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond
    )
}

#[cfg(not(windows))]
fn timestamp() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{:02}:{:02}:{:02}", (s / 3600) % 24, (s / 60) % 60, s % 60)
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::logger::write(&format!($($arg)*)) };
}
