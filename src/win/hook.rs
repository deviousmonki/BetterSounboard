//! Systemweiter Tastatur-Hook in einem eigenen Thread.
//!
//! Der Hook macht pro Tastendruck nur einen Tabellen-Nachschlag und schickt bei
//! einem Treffer eine Nachricht an das Hauptfenster. Weil er in einem eigenen
//! Thread laeuft, kann das Laden von Sounds o.ae. Tastendruecke nie verzoegern.

use super::WM_APP_HOTKEY;
use crate::keys::{classify, Hotkey, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::RwLock;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION,
    KBDLLHOOKSTRUCT, LLKHF_EXTENDED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Aktion pro Hotkey: 0 = alles stoppen, n = Sound n-1.
pub struct HookConfig {
    pub bindings: HashMap<Hotkey, usize>,
    pub block: bool,
    pub numlock_independent: bool,
}

static CONFIG: RwLock<Option<HookConfig>> = RwLock::new(None);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static THREAD_ID: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// Gerade gedrueckte, gebundene Tasten -> wurde der Tastendruck blockiert?
    static PRESSED: RefCell<HashMap<(u32, bool, u32), bool>> = RefCell::new(HashMap::new());
}

pub fn update(cfg: HookConfig) {
    if let Ok(mut g) = CONFIG.write() {
        *g = Some(cfg);
    }
}

pub fn start(hwnd: isize) -> Result<(), String> {
    TARGET.store(hwnd, Ordering::Relaxed);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("keyboard-hook".into())
        .spawn(move || unsafe {
            THREAD_ID.store(GetCurrentThreadId(), Ordering::Relaxed);
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), GetModuleHandleW(std::ptr::null()), 0);
            if hook.is_null() {
                let _ = tx.send(Err(format!(
                    "SetWindowsHookExW fehlgeschlagen ({})",
                    std::io::Error::last_os_error()
                )));
                return;
            }
            let _ = tx.send(Ok(()));
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
            UnhookWindowsHookEx(hook);
        })
        .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

pub fn stop() {
    let tid = THREAD_ID.load(Ordering::Relaxed);
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
    }
}

fn pressed(vk: i32) -> bool {
    (unsafe { GetAsyncKeyState(vk) } as u16) & 0x8000 != 0
}

fn current_mods() -> u8 {
    let mut m = 0;
    if pressed(VK_CONTROL as i32) {
        m |= MOD_CTRL;
    }
    if pressed(VK_SHIFT as i32) {
        m |= MOD_SHIFT;
    }
    if pressed(VK_MENU as i32) {
        m |= MOD_ALT;
    }
    if pressed(VK_LWIN as i32) || pressed(VK_RWIN as i32) {
        m |= MOD_WIN;
    }
    m
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        let msg = wparam as u32;
        let ext = kb.flags & LLKHF_EXTENDED != 0;
        let id = (kb.scanCode, ext, kb.vkCode);
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            // Gehaltene Taste (Autorepeat): nicht erneut ausloesen.
            if let Some(blocked) = PRESSED.with(|p| p.borrow().get(&id).copied()) {
                if blocked {
                    return 1;
                }
            } else if let Ok(guard) = CONFIG.read() {
                if let Some(cfg) = guard.as_ref() {
                    if !cfg.bindings.is_empty() {
                        let key = classify(kb.vkCode, kb.scanCode, ext, cfg.numlock_independent);
                        let hk = Hotkey {
                            mods: current_mods(),
                            key,
                        };
                        if let Some(&action) = cfg.bindings.get(&hk) {
                            PostMessageW(TARGET.load(Ordering::Relaxed) as _, WM_APP_HOTKEY, action, 0);
                            let block = cfg.block;
                            PRESSED.with(|p| p.borrow_mut().insert(id, block));
                            if block {
                                return 1;
                            }
                        }
                    }
                }
            }
        } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
            if let Some(blocked) = PRESSED.with(|p| p.borrow_mut().remove(&id)) {
                if blocked {
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}
