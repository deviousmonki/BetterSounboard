#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! BetterSoundboard - ressourcenschonendes Soundboard fuer Windows.

mod config;
mod decode;
mod keys;
mod logger;
mod mixer;
mod sounds;

#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("BetterSoundboard laeuft nur unter Windows.");
}
