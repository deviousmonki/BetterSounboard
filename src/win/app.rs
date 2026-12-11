//! Hauptprogramm: unsichtbares Fenster mit Nachrichtenschleife, Tray-Menue,
//! automatisches Neuladen der Config und Wiederverbinden von Audiogeraeten.

use super::{autostart, hook, tray, wide, wide_path, WM_APP_HOTKEY, WM_APP_TRAY};
use crate::audio::AudioEngine;
use crate::config::{self, AudioConfig, Config, DEFAULT_CONFIG};
use crate::decode::SoundData;
use crate::log;
use crate::sounds::SoundCache;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 1000;

const CMD_STOP: usize = 1;
const CMD_OPEN_CONFIG: usize = 2;
const CMD_OPEN_SOUNDS: usize = 3;
const CMD_RELOAD: usize = 4;
const CMD_OPEN_LOG: usize = 5;
const CMD_AUTOSTART: usize = 6;
const CMD_QUIT: usize = 7;

const TITLE: &str = "BetterSoundboard";

struct App {
    hwnd: HWND,
    icon: HICON,
    exe: PathBuf,
    exe_dir: PathBuf,
    config_path: PathBuf,
    log_path: PathBuf,
    config: Option<Config>,
    config_stamp: Option<(SystemTime, u64)>,
    sounds: Vec<Option<SoundData>>,
    cache: SoundCache,
    engine: AudioEngine,
    engine_cfg: Option<(AudioConfig, usize)>,
    audio_retry_at: Option<Instant>,
    device_sig: Vec<String>,
    last_audio_warnings: Vec<String>,
    taskbar_created: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Fuehrt `f` mit der App aus. Ist die App gerade in Benutzung (z.B. waehrend
/// ein Menue offen ist), wird nichts getan.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub fn run() {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("bettersoundboard.exe"));
    let exe_dir = exe
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let log_path = exe_dir.join("bettersoundboard.log");

    // Nur eine Instanz gleichzeitig.
    let mutex_name = wide("Local\\BetterSoundboard_SingleInstance");
    let _mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        message_box("BetterSoundboard laeuft bereits (siehe Tray-Icon unten rechts).", false);
        return;
    }

    crate::logger::init(&log_path);
    std::panic::set_hook(Box::new(|info| log!("ABSTURZ: {info}")));
    log!(
        "BetterSoundboard {} gestartet ({})",
        env!("CARGO_PKG_VERSION"),
        exe.display()
    );

    let hwnd = match create_window() {
        Ok(h) => h,
        Err(e) => {
            log!("{e}");
            message_box(&e, true);
            return;
        }
    };
    let icon = load_icon();
    tray::add(hwnd, icon, TITLE);

    if let Err(e) = hook::start(hwnd as isize) {
        log!("Tastatur-Hook: {e}");
        message_box(&format!("Tastatur-Hook konnte nicht gestartet werden:\n{e}"), true);
    }

    let app = App {
        hwnd,
        icon,
        exe: exe.clone(),
        config_path: exe_dir.join("config.toml"),
        exe_dir,
        log_path,
        config: None,
        config_stamp: None,
        sounds: Vec::new(),
        cache: SoundCache::default(),
        engine: AudioEngine::empty(),
        engine_cfg: None,
        audio_retry_at: None,
        device_sig: Vec::new(),
        last_audio_warnings: Vec::new(),
        taskbar_created: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    with_app(|app| app.reload(true));

    unsafe {
        SetTimer(hwnd, TIMER_ID, TIMER_MS, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    hook::stop();
    tray::remove(hwnd);
    APP.with(|a| a.borrow_mut().take());
    log!("Beendet");
}

impl App {
    fn notify(&self, title: &str, text: &str, warning: bool) {
        let enabled = self.config.as_ref().map(|c| c.notifications).unwrap_or(true);
        if enabled {
            tray::notify(self.hwnd, title, text, warning);
        }
    }

    fn file_stamp(&self) -> Option<(SystemTime, u64)> {
        let m = std::fs::metadata(&self.config_path).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    /// Liest die Config neu ein und wendet sie an.
    fn reload(&mut self, force_audio: bool) {
        if !self.config_path.exists() {
            match std::fs::write(&self.config_path, DEFAULT_CONFIG) {
                Ok(()) => {
                    log!("Neue config.toml angelegt");
                    self.notify(TITLE, "Erster Start: config.toml wurde angelegt. Rechtsklick auf das Tray-Icon -> \"Config oeffnen\".", false);
                }
                Err(e) => {
                    log!("Kann config.toml nicht anlegen: {e}");
                    self.notify(TITLE, &format!("Kann config.toml nicht anlegen: {e}"), true);
                }
            }
        }
        self.config_stamp = self.file_stamp();
        let text = match std::fs::read_to_string(&self.config_path) {
            Ok(t) => t,
            Err(e) => {
                log!("Kann config.toml nicht lesen: {e}");
                self.notify(TITLE, &format!("Kann config.toml nicht lesen: {e}"), true);
                return;
            }
        };
        let (cfg, mut warnings) = match config::parse(&text, &self.exe_dir) {
            Ok(r) => r,
            Err(e) => {
                log!("{e}");
                let keep = if self.config.is_some() {
                    "\nDie bisherigen Einstellungen bleiben aktiv."
                } else {
                    ""
                };
                self.notify("Fehler in config.toml", &format!("{e}{keep}"), true);
                if self.config.is_some() {
                    return;
                }
                // Ohne gueltige Config mit Standardwerten weiterlaufen (Audio, keine Sounds).
                match config::parse(DEFAULT_CONFIG, &self.exe_dir) {
                    Ok((c, _)) => (c, Vec::new()),
                    Err(_) => return,
                }
            }
        };

        if !cfg.sounds_folder.exists() {
            if let Err(e) = std::fs::create_dir_all(&cfg.sounds_folder) {
                warnings.push(format!(
                    "Soundordner {} kann nicht angelegt werden: {e}",
                    cfg.sounds_folder.display()
                ));
            }
        }

        // Sounds laden (nur geaenderte Dateien werden neu dekodiert).
        let t0 = Instant::now();
        let (sounds, errors) = self.cache.load_all(&cfg.sounds);
        warnings.extend(errors);
        let loaded = sounds.iter().filter(|s| s.is_some()).count();
        log!(
            "{loaded}/{} Sounds geladen ({} ms)",
            cfg.sounds.len(),
            t0.elapsed().as_millis()
        );
        self.sounds = sounds;

        // Audio nur neu aufbauen, wenn sich Audio-Einstellungen geaendert haben.
        let audio_key = (cfg.audio.clone(), cfg.max_voices);
        let audio_changed = self.engine_cfg.as_ref() != Some(&audio_key);
        self.config = Some(cfg);
        if force_audio || audio_changed {
            self.rebuild_audio(true);
        }

        // Hotkeys an den Hook uebergeben.
        let cfg = self.config.as_ref().unwrap();
        let mut bindings = HashMap::new();
        if let Some(h) = cfg.stop_all {
            bindings.insert(h, 0usize);
        }
        for (i, s) in cfg.sounds.iter().enumerate() {
            bindings.insert(s.hotkey, i + 1);
        }
        hook::update(hook::HookConfig {
            bindings,
            block: cfg.block_keys,
            numlock_independent: cfg.numlock_independent,
        });

        if let Err(e) = autostart::apply(cfg.autostart, &self.exe) {
            warnings.push(format!("Autostart: {e}"));
        }

        let tip = format!("{TITLE} - {loaded} Sounds");
        tray::set_tip(self.hwnd, &tip);

        for w in &warnings {
            log!("Warnung: {w}");
        }
        if !warnings.is_empty() {
            self.notify("BetterSoundboard - Hinweise", &summarize(&warnings), true);
        }
    }

    /// Baut die Audio-Geraete neu auf. Warnungen werden nur gemeldet, wenn
    /// sie sich vom letzten Versuch unterscheiden (kein Dauer-Popup).
    fn rebuild_audio(&mut self, user_triggered: bool) {
        let Some(cfg) = self.config.as_ref() else { return };
        // Alte Streams zuerst schliessen, damit Geraete frei werden.
        self.engine = AudioEngine::empty();
        self.device_sig = crate::audio::device_signature();
        let (engine, warnings) = AudioEngine::build(&cfg.audio, cfg.max_voices);
        self.engine = engine;
        self.engine_cfg = Some((cfg.audio.clone(), cfg.max_voices));
        if warnings.is_empty() {
            self.audio_retry_at = None;
            if !self.last_audio_warnings.is_empty() && !user_triggered {
                self.notify(TITLE, "Audiogeraete wieder verbunden.", false);
            }
        } else {
            // Regelmaessig pruefen, ob fehlende Geraete aufgetaucht sind (z.B. Headset eingesteckt).
            self.audio_retry_at = Some(Instant::now() + Duration::from_secs(5));
            if warnings != self.last_audio_warnings {
                for w in &warnings {
                    log!("Audio: {w}");
                }
                self.notify("BetterSoundboard - Audio", &summarize(&warnings), true);
            }
        }
        self.last_audio_warnings = warnings;
    }

    fn on_timer(&mut self) {
        let stamp = self.file_stamp();
        if stamp.is_some() && stamp != self.config_stamp {
            log!("config.toml geaendert, lade neu");
            self.reload(false);
            return;
        }
        if self.engine.failed.load(Ordering::Relaxed) {
            log!("Audiogeraet weg oder geaendert, verbinde neu");
            self.rebuild_audio(false);
        } else if self.audio_retry_at.is_some_and(|t| Instant::now() >= t) {
            // Nur neu verbinden, wenn sich die Geraeteliste geaendert hat. So werden
            // laufende Sounds nicht staendig unterbrochen.
            if crate::audio::device_signature() != self.device_sig {
                log!("Geraeteliste hat sich geaendert, verbinde neu");
                self.rebuild_audio(false);
            } else {
                self.audio_retry_at = Some(Instant::now() + Duration::from_secs(5));
            }
        }
    }

    fn on_hotkey(&mut self, action: usize) {
        if action == 0 {
            self.engine.stop_all();
            return;
        }
        let i = action - 1;
        let Some(cfg) = self.config.as_ref() else { return };
        match (cfg.sounds.get(i), self.sounds.get(i)) {
            (Some(entry), Some(Some(data))) => self.engine.play(data, entry.volume),
            (Some(entry), _) => log!("Sound nicht geladen: {}", entry.path.display()),
            _ => {}
        }
    }

    fn toggle_autostart(&mut self) {
        let enabled = !self.config.as_ref().map(|c| c.autostart).unwrap_or(false);
        let result = std::fs::read_to_string(&self.config_path)
            .map_err(|e| e.to_string())
            .and_then(|t| config::set_autostart_in_text(&t, enabled))
            .and_then(|t| std::fs::write(&self.config_path, t).map_err(|e| e.to_string()));
        match result {
            Ok(()) => self.reload(false),
            Err(e) => self.notify(TITLE, &format!("Autostart konnte nicht gespeichert werden: {e}"), true),
        }
    }
}

fn summarize(lines: &[String]) -> String {
    let mut s: String = lines.iter().take(3).map(|l| format!("- {l}\n")).collect();
    if lines.len() > 3 {
        s.push_str(&format!("... und {} weitere (siehe Log)", lines.len() - 3));
    }
    s
}

fn open_path(hwnd: HWND, path: &Path) {
    let verb = wide("open");
    let file = wide_path(path);
    let r = unsafe {
        ShellExecuteW(
            hwnd,
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (r as isize) <= 32 {
        // Keine Verknuepfung fuer .toml/.log: mit Editor oeffnen.
        let notepad = wide("notepad.exe");
        unsafe {
            ShellExecuteW(
                hwnd,
                verb.as_ptr(),
                notepad.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
    }
}

fn show_menu(hwnd: HWND) {
    let Some(autostart_on) = with_app(|a| a.config.as_ref().map(|c| c.autostart).unwrap_or(false)) else {
        return;
    };
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        let add = |flags: MENU_ITEM_FLAGS, id: usize, text: &str| {
            let t = wide(text);
            AppendMenuW(menu, flags, id, t.as_ptr());
        };
        add(
            MF_STRING | MF_GRAYED,
            0,
            &format!("{TITLE} {}", env!("CARGO_PKG_VERSION")),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(MF_STRING, CMD_STOP, "Alle Sounds stoppen");
        add(MF_STRING, CMD_OPEN_CONFIG, "Config oeffnen");
        add(MF_STRING, CMD_OPEN_SOUNDS, "Soundordner oeffnen");
        add(MF_STRING, CMD_RELOAD, "Neu laden (Config + Audiogeraete)");
        add(MF_STRING, CMD_OPEN_LOG, "Log oeffnen");
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(
            MF_STRING | if autostart_on { MF_CHECKED } else { MF_UNCHECKED },
            CMD_AUTOSTART,
            "Mit Windows starten",
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(MF_STRING, CMD_QUIT, "Beenden");

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        // Noetig, damit sich das Menue beim Klick daneben schliesst.
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        cmd as usize
    };
    match cmd {
        CMD_STOP => {
            with_app(|a| a.engine.stop_all());
        }
        CMD_OPEN_CONFIG => {
            if let Some(p) = with_app(|a| a.config_path.clone()) {
                open_path(hwnd, &p);
            }
        }
        CMD_OPEN_SOUNDS => {
            if let Some(p) = with_app(|a| {
                a.config
                    .as_ref()
                    .map(|c| c.sounds_folder.clone())
                    .unwrap_or_else(|| a.exe_dir.join("sounds"))
            }) {
                let _ = std::fs::create_dir_all(&p);
                open_path(hwnd, &p);
            }
        }
        CMD_RELOAD => {
            with_app(|a| a.reload(true));
        }
        CMD_OPEN_LOG => {
            if let Some(p) = with_app(|a| a.log_path.clone()) {
                open_path(hwnd, &p);
            }
        }
        CMD_AUTOSTART => {
            with_app(|a| a.toggle_autostart());
        }
        CMD_QUIT => unsafe {
            DestroyWindow(hwnd);
        },
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_HOTKEY => {
            if with_app(|a| a.on_hotkey(wparam)).is_none() {
                // App gerade beschaeftigt (z.B. Menue offen): gleich nochmal.
                PostMessageW(hwnd, WM_APP_HOTKEY, wparam, 0);
            }
            0
        }
        WM_APP_TRAY => {
            let event = (lparam & 0xFFFF) as u32;
            if event == WM_RBUTTONUP || event == WM_LBUTTONUP {
                show_menu(hwnd);
            }
            0
        }
        WM_TIMER if wparam == TIMER_ID => {
            with_app(|a| a.on_timer());
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => {
            // Explorer neu gestartet: Tray-Icon wieder hinzufuegen.
            let recreated = with_app(|a| {
                if a.taskbar_created != 0 && msg == a.taskbar_created {
                    tray::add(a.hwnd, a.icon, TITLE);
                    true
                } else {
                    false
                }
            });
            if recreated == Some(true) {
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

fn create_window() -> Result<HWND, String> {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("BetterSoundboardWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(format!(
                "RegisterClassW fehlgeschlagen ({})",
                std::io::Error::last_os_error()
            ));
        }
        let title = wide(TITLE);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err(format!(
                "CreateWindowExW fehlgeschlagen ({})",
                std::io::Error::last_os_error()
            ));
        }
        Ok(hwnd)
    }
}

fn load_icon() -> HICON {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cx = GetSystemMetrics(SM_CXSMICON);
        let cy = GetSystemMetrics(SM_CYSMICON);
        // Ressource 1 = eingebettetes Icon (siehe assets/app.rc)
        let icon = LoadImageW(hinst, 1 as _, IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR) as HICON;
        if icon.is_null() {
            LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}

fn message_box(text: &str, error: bool) {
    let t = wide(text);
    let c = wide(TITLE);
    let style = MB_OK | if error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), style) };
}
