//! Tastennamen aus der Config in Hotkeys uebersetzen.
//!
//! Numpad-Tasten werden ueber ihren Scancode erkannt. Dadurch funktionieren sie
//! (auf Wunsch) auch bei ausgeschaltetem NumLock, ohne mit den normalen
//! Pfeil-/Pos1-/Ende-Tasten verwechselt zu werden.

use std::fmt;

pub const MOD_CTRL: u8 = 1;
pub const MOD_SHIFT: u8 = 2;
pub const MOD_ALT: u8 = 4;
pub const MOD_WIN: u8 = 8;

/// Eine Numpad-Taste: Scancode, Extended-Flag und der virtuelle Tastencode,
/// den Windows bei eingeschaltetem NumLock meldet.
#[derive(Debug, Clone, Copy)]
pub struct NumpadKey {
    pub name: &'static str,
    pub scan: u32,
    pub extended: bool,
    pub vk_numlock_on: u32,
}

pub const NUMPAD_KEYS: [NumpadKey; 16] = [
    NumpadKey {
        name: "Num0",
        scan: 0x52,
        extended: false,
        vk_numlock_on: 0x60,
    },
    NumpadKey {
        name: "Num1",
        scan: 0x4F,
        extended: false,
        vk_numlock_on: 0x61,
    },
    NumpadKey {
        name: "Num2",
        scan: 0x50,
        extended: false,
        vk_numlock_on: 0x62,
    },
    NumpadKey {
        name: "Num3",
        scan: 0x51,
        extended: false,
        vk_numlock_on: 0x63,
    },
    NumpadKey {
        name: "Num4",
        scan: 0x4B,
        extended: false,
        vk_numlock_on: 0x64,
    },
    NumpadKey {
        name: "Num5",
        scan: 0x4C,
        extended: false,
        vk_numlock_on: 0x65,
    },
    NumpadKey {
        name: "Num6",
        scan: 0x4D,
        extended: false,
        vk_numlock_on: 0x66,
    },
    NumpadKey {
        name: "Num7",
        scan: 0x47,
        extended: false,
        vk_numlock_on: 0x67,
    },
    NumpadKey {
        name: "Num8",
        scan: 0x48,
        extended: false,
        vk_numlock_on: 0x68,
    },
    NumpadKey {
        name: "Num9",
        scan: 0x49,
        extended: false,
        vk_numlock_on: 0x69,
    },
    NumpadKey {
        name: "Num*",
        scan: 0x37,
        extended: false,
        vk_numlock_on: 0x6A,
    },
    NumpadKey {
        name: "Num+",
        scan: 0x4E,
        extended: false,
        vk_numlock_on: 0x6B,
    },
    NumpadKey {
        name: "Num-",
        scan: 0x4A,
        extended: false,
        vk_numlock_on: 0x6D,
    },
    NumpadKey {
        name: "Num,",
        scan: 0x53,
        extended: false,
        vk_numlock_on: 0x6E,
    },
    NumpadKey {
        name: "Num/",
        scan: 0x35,
        extended: true,
        vk_numlock_on: 0x6F,
    },
    NumpadKey {
        name: "NumEnter",
        scan: 0x1C,
        extended: true,
        vk_numlock_on: 0x0D,
    },
];

/// Eine physische Taste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// Index in [`NUMPAD_KEYS`].
    Numpad(u8),
    /// Virtueller Windows-Tastencode.
    Vk(u32),
}

/// Taste plus Modifier (Strg, Umschalt, Alt, Win).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub mods: u8,
    pub key: Key,
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.mods & MOD_CTRL != 0 {
            write!(f, "Ctrl+")?;
        }
        if self.mods & MOD_SHIFT != 0 {
            write!(f, "Shift+")?;
        }
        if self.mods & MOD_ALT != 0 {
            write!(f, "Alt+")?;
        }
        if self.mods & MOD_WIN != 0 {
            write!(f, "Win+")?;
        }
        match self.key {
            Key::Numpad(i) => write!(f, "{}", NUMPAD_KEYS[i as usize].name),
            Key::Vk(vk) => match vk_name(vk) {
                Some(n) => write!(f, "{n}"),
                None => write!(f, "VK0x{vk:02X}"),
            },
        }
    }
}

/// Bestimmt die Taste aus den Daten des Tastatur-Hooks.
pub fn classify(vk: u32, scan: u32, extended: bool, numlock_independent: bool) -> Key {
    for (i, nk) in NUMPAD_KEYS.iter().enumerate() {
        if nk.scan == scan && nk.extended == extended {
            if numlock_independent || nk.vk_numlock_on == vk {
                return Key::Numpad(i as u8);
            }
            break;
        }
    }
    Key::Vk(vk)
}

fn numpad_index(name: &str) -> Option<u8> {
    let n = name.strip_prefix("numpad").or_else(|| name.strip_prefix("num"))?;
    let idx = match n {
        "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => n.parse::<u8>().ok()?,
        "*" | "mul" | "multiply" | "mal" => 10,
        "+" | "add" | "plus" => 11,
        "-" | "sub" | "subtract" | "minus" => 12,
        "," | "." | "decimal" | "komma" | "comma" | "del" | "entf" => 13,
        "/" | "div" | "divide" | "geteilt" => 14,
        "enter" | "return" => 15,
        _ => return None,
    };
    Some(idx)
}

const NAMED_VKS: &[(&str, u32)] = &[
    ("pause", 0x13),
    ("scrolllock", 0x91),
    ("rollen", 0x91),
    ("insert", 0x2D),
    ("einfg", 0x2D),
    ("delete", 0x2E),
    ("entf", 0x2E),
    ("home", 0x24),
    ("pos1", 0x24),
    ("end", 0x23),
    ("ende", 0x23),
    ("pageup", 0x21),
    ("bildauf", 0x21),
    ("pagedown", 0x22),
    ("bildab", 0x22),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("space", 0x20),
    ("leertaste", 0x20),
    ("tab", 0x09),
    ("escape", 0x1B),
    ("esc", 0x1B),
    ("backspace", 0x08),
    ("enter", 0x0D),
    ("printscreen", 0x2C),
    ("druck", 0x2C),
    ("numlock", 0x90),
    ("capslock", 0x14),
    ("mediaplaypause", 0xB3),
    ("mediastop", 0xB2),
    ("medianext", 0xB0),
    ("mediaprev", 0xB1),
    ("volumemute", 0xAD),
    ("volumedown", 0xAE),
    ("volumeup", 0xAF),
];

fn vk_name(vk: u32) -> Option<String> {
    match vk {
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        0x41..=0x5A | 0x30..=0x39 => Some((vk as u8 as char).to_string()),
        _ => NAMED_VKS.iter().find(|(_, v)| *v == vk).map(|(n, _)| n.to_string()),
    }
}

fn parse_key(name: &str) -> Option<Key> {
    if let Some(i) = numpad_index(name) {
        return Some(Key::Numpad(i));
    }
    if let Some(rest) = name.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some(Key::Vk(0x6F + n));
            }
        }
    }
    if name.len() == 1 {
        let c = name.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_alphanumeric() {
            return Some(Key::Vk(c as u32));
        }
    }
    if let Some(hex) = name.strip_prefix("vk0x").or_else(|| name.strip_prefix("vk:0x")) {
        return u32::from_str_radix(hex, 16)
            .ok()
            .filter(|v| *v > 0 && *v < 0xFF)
            .map(Key::Vk);
    }
    NAMED_VKS.iter().find(|(n, _)| *n == name).map(|(_, v)| Key::Vk(*v))
}

fn parse_mod(name: &str) -> Option<u8> {
    match name {
        "ctrl" | "strg" | "control" => Some(MOD_CTRL),
        "shift" | "umschalt" => Some(MOD_SHIFT),
        "alt" => Some(MOD_ALT),
        "win" | "windows" => Some(MOD_WIN),
        _ => None,
    }
}

/// Wandelt z.B. `"Num1"`, `"Ctrl+Num+"` oder `"F13"` in einen [`Hotkey`] um.
pub fn parse_hotkey(input: &str) -> Result<Hotkey, String> {
    let s: String = input
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    if s.is_empty() {
        return Err("leere Taste".into());
    }
    // "Num+" endet selbst auf '+', deshalb gesondert behandeln.
    let (mods_part, key_part) = if s == "num+" || s == "numpad+" {
        ("", s.as_str())
    } else if let Some(prefix) = s.strip_suffix("+num+") {
        (prefix, "num+")
    } else if let Some(prefix) = s.strip_suffix("+numpad+") {
        (prefix, "num+")
    } else {
        match s.rsplit_once('+') {
            Some((m, k)) => (m, k),
            None => ("", s.as_str()),
        }
    };
    let mut mods = 0u8;
    if !mods_part.is_empty() {
        for m in mods_part.split('+') {
            mods |= parse_mod(m).ok_or_else(|| format!("unbekannte Zusatztaste \"{m}\" in \"{input}\""))?;
        }
    }
    let key = parse_key(key_part).ok_or_else(|| format!("unbekannte Taste \"{input}\""))?;
    Ok(Hotkey { mods, key })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numpad() {
        assert_eq!(
            parse_hotkey("Num1").unwrap(),
            Hotkey {
                mods: 0,
                key: Key::Numpad(1)
            }
        );
        assert_eq!(parse_hotkey("numpad 9").unwrap().key, Key::Numpad(9));
        assert_eq!(parse_hotkey("Num+").unwrap().key, Key::Numpad(11));
        assert_eq!(parse_hotkey("NumEnter").unwrap().key, Key::Numpad(15));
        let h = parse_hotkey("Ctrl+Num+").unwrap();
        assert_eq!(
            h,
            Hotkey {
                mods: MOD_CTRL,
                key: Key::Numpad(11)
            }
        );
        assert_eq!(parse_hotkey("Num,").unwrap().key, Key::Numpad(13));
    }

    #[test]
    fn parses_other_keys() {
        assert_eq!(parse_hotkey("F12").unwrap().key, Key::Vk(0x7B));
        assert_eq!(
            parse_hotkey("Strg+Alt+P").unwrap(),
            Hotkey {
                mods: MOD_CTRL | MOD_ALT,
                key: Key::Vk(0x50)
            }
        );
        assert_eq!(parse_hotkey("Pause").unwrap().key, Key::Vk(0x13));
        assert!(parse_hotkey("Foo").is_err());
        assert!(parse_hotkey("Hyper+A").is_err());
        assert!(parse_hotkey("").is_err());
    }

    #[test]
    fn display_roundtrip() {
        for s in ["Num1", "Ctrl+Num+", "F13", "Alt+X", "NumEnter", "Ctrl+Shift+Num/"] {
            let h = parse_hotkey(s).unwrap();
            assert_eq!(parse_hotkey(&h.to_string()).unwrap(), h, "{s}");
        }
    }

    #[test]
    fn classify_numpad_independent_of_numlock() {
        // Num1 bei NumLock an
        assert_eq!(classify(0x61, 0x4F, false, true), Key::Numpad(1));
        // Num1 bei NumLock aus (meldet VK_END)
        assert_eq!(classify(0x23, 0x4F, false, true), Key::Numpad(1));
        // Num1 bei NumLock aus, aber Option deaktiviert -> normales "Ende"
        assert_eq!(classify(0x23, 0x4F, false, false), Key::Vk(0x23));
        // separate Ende-Taste (extended) bleibt "Ende"
        assert_eq!(classify(0x23, 0x4F, true, true), Key::Vk(0x23));
        // NumEnter vs. Enter
        assert_eq!(classify(0x0D, 0x1C, true, false), Key::Numpad(15));
        assert_eq!(classify(0x0D, 0x1C, false, true), Key::Vk(0x0D));
    }
}
