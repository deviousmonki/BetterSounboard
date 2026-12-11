//! Einlesen und Pruefen der `config.toml`.

use crate::keys::{parse_hotkey, Hotkey};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_CONFIG: &str = r#"# =====================================================================
#  BetterSoundboard - Konfiguration
# =====================================================================
#  Aenderungen werden nach dem Speichern automatisch uebernommen
#  (kein Neustart noetig). Fehler werden als Windows-Benachrichtigung
#  angezeigt und in "bettersoundboard.log" protokolliert.
#
#  Moegliche Tastennamen:
#    Numpad:   Num0 ... Num9, Num+, Num-, Num*, Num/, Num, (Komma), NumEnter
#    Sonstige: F1 ... F24, A ... Z, 0 ... 9, Pause, ScrollLock, Insert,
#              Delete, Home, End, PageUp, PageDown, Up, Down, Left, Right,
#              Space, Tab, Escape, Enter, PrintScreen, MediaPlayPause, ...
#    Zusatztasten davor mit "+": Ctrl, Shift, Alt, Win
#              z.B. "Ctrl+Num1" oder "Ctrl+Alt+F12"
#    Hinweis:  "Shift" zusammen mit Numpad-Tasten funktioniert wegen
#              einer Windows-Eigenheit nicht zuverlaessig.
# =====================================================================

# Ordner mit deinen Sounds (mp3, wav, ogg).
# Relativ zum Programmordner oder als voller Pfad, z.B. 'D:\Sounds'
sounds_folder = "sounds"

# Taste, die alle laufenden Sounds sofort stoppt. "" = keine Taste.
stop_all_key = "NumEnter"

# Mit Windows starten (kann auch ueber das Tray-Icon umgeschaltet werden).
autostart = false

# true  = gebundene Tasten werden "verschluckt" (andere Programme sehen sie nicht,
#         Num1 tippt dann z.B. keine "1" mehr).
# false = Tasten werden zusaetzlich normal weitergegeben.
block_keys = true

# true = Numpad-Tasten funktionieren auch bei ausgeschaltetem NumLock.
numlock_independent = true

# Wie viele Sounds sich maximal gleichzeitig ueberlagern duerfen.
# Bei mehr wird der aelteste beendet.
max_voices = 16

# Windows-Benachrichtigungen bei Fehlern (z.B. Datei nicht gefunden) anzeigen.
notifications = true

[audio]
# Dein Mikrofon wird mit den Sounds gemischt und an das virtuelle Kabel
# geschickt. In Discord dann "CABLE Output" als Eingabegeraet waehlen.
mic_passthrough = true

# Geraetenamen: Es reicht ein Teil des Namens (Gross-/Kleinschreibung egal).
# "" = Windows-Standardgeraet. Alle gefundenen Geraete stehen im Log.
microphone = "PRO X"
virtual_cable = "CABLE Input"

# Sounds auch selbst hoeren?
monitor_enabled = true
monitor_device = ""        # "" = Windows-Standardausgabe (dein Headset)

# Gesamtlautstaerken (1.0 = 100 %). Werden mit der Lautstaerke des
# jeweiligen Sounds multipliziert.
discord_volume = 1.0       # was deine Freunde hoeren
monitor_volume = 1.0       # was du selbst hoerst
mic_volume = 1.0           # deine Stimme

# ---------------------------------------------------------------------
#  Sounds: pro Sound ein [[sound]]-Block.
#    key    = Taste
#    file   = Dateiname im Soundordner (oder voller Pfad)
#    volume = Faktor, Standard 1.0 (z.B. 0.5 = halb so laut, 1.5 = lauter)
# ---------------------------------------------------------------------

# [[sound]]
# key = "Num1"
# file = "beispiel.mp3"
# volume = 1.0

# [[sound]]
# key = "Num2"
# file = "noch_einer.ogg"
# volume = 0.7
"#;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RawConfig {
    pub sounds_folder: String,
    pub stop_all_key: String,
    pub autostart: bool,
    pub block_keys: bool,
    pub numlock_independent: bool,
    pub max_voices: usize,
    pub notifications: bool,
    pub audio: AudioConfig,
    #[serde(rename = "sound")]
    pub sounds: Vec<RawSound>,
}

impl Default for RawConfig {
    fn default() -> Self {
        Self {
            sounds_folder: "sounds".into(),
            stop_all_key: String::new(),
            autostart: false,
            block_keys: true,
            numlock_independent: true,
            max_voices: 16,
            notifications: true,
            audio: AudioConfig::default(),
            sounds: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    pub mic_passthrough: bool,
    pub microphone: String,
    pub virtual_cable: String,
    pub monitor_enabled: bool,
    pub monitor_device: String,
    pub discord_volume: f32,
    pub monitor_volume: f32,
    pub mic_volume: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            mic_passthrough: true,
            microphone: String::new(),
            virtual_cable: "CABLE Input".into(),
            monitor_enabled: true,
            monitor_device: String::new(),
            discord_volume: 1.0,
            monitor_volume: 1.0,
            mic_volume: 1.0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawSound {
    pub key: String,
    pub file: String,
    #[serde(default = "one")]
    pub volume: f32,
}

fn one() -> f32 {
    1.0
}

/// Ein gueltiger Sound-Eintrag.
#[derive(Debug, Clone)]
pub struct SoundEntry {
    pub hotkey: Hotkey,
    pub path: PathBuf,
    pub volume: f32,
}

/// Fertig gepruefte Konfiguration.
#[derive(Debug, Clone)]
pub struct Config {
    pub sounds_folder: PathBuf,
    pub stop_all: Option<Hotkey>,
    pub autostart: bool,
    pub block_keys: bool,
    pub numlock_independent: bool,
    pub max_voices: usize,
    pub notifications: bool,
    pub audio: AudioConfig,
    pub sounds: Vec<SoundEntry>,
}

const MAX_VOLUME: f32 = 10.0;

fn check_volume(name: &str, v: f32, warnings: &mut Vec<String>) -> f32 {
    if !v.is_finite() || v < 0.0 {
        warnings.push(format!("{name} = {v} ist ungueltig, verwende 1.0"));
        1.0
    } else if v > MAX_VOLUME {
        warnings.push(format!("{name} = {v} ist zu hoch, begrenzt auf {MAX_VOLUME}"));
        MAX_VOLUME
    } else {
        v
    }
}

/// Liest die Config. Syntaxfehler sind `Err`, kleinere Probleme
/// (z.B. unbekannte Taste bei einem Sound) landen in den Warnungen und der
/// betroffene Eintrag wird uebersprungen.
pub fn parse(text: &str, base_dir: &Path) -> Result<(Config, Vec<String>), String> {
    let raw: RawConfig = toml::from_str(text).map_err(|e| format!("Fehler in config.toml:\n{e}"))?;
    let mut warnings = Vec::new();

    let folder = PathBuf::from(raw.sounds_folder.trim());
    let sounds_folder = if folder.is_absolute() {
        folder
    } else {
        base_dir.join(folder)
    };

    let stop_all = if raw.stop_all_key.trim().is_empty() {
        None
    } else {
        match parse_hotkey(&raw.stop_all_key) {
            Ok(h) => Some(h),
            Err(e) => {
                warnings.push(format!("stop_all_key: {e}"));
                None
            }
        }
    };

    let mut audio = raw.audio.clone();
    audio.discord_volume = check_volume("discord_volume", audio.discord_volume, &mut warnings);
    audio.monitor_volume = check_volume("monitor_volume", audio.monitor_volume, &mut warnings);
    audio.mic_volume = check_volume("mic_volume", audio.mic_volume, &mut warnings);

    let mut used: HashMap<Hotkey, String> = HashMap::new();
    if let Some(h) = stop_all {
        used.insert(h, "stop_all_key".into());
    }
    let mut sounds = Vec::new();
    for (i, s) in raw.sounds.iter().enumerate() {
        let label = format!("Sound #{} ({})", i + 1, s.file);
        let hotkey = match parse_hotkey(&s.key) {
            Ok(h) => h,
            Err(e) => {
                warnings.push(format!("{label}: {e}"));
                continue;
            }
        };
        if let Some(other) = used.get(&hotkey) {
            warnings.push(format!(
                "{label}: Taste {hotkey} ist schon belegt ({other}), uebersprungen"
            ));
            continue;
        }
        if s.file.trim().is_empty() {
            warnings.push(format!("Sound #{}: keine Datei angegeben", i + 1));
            continue;
        }
        let p = PathBuf::from(s.file.trim());
        let path = if p.is_absolute() { p } else { sounds_folder.join(p) };
        let volume = check_volume(&format!("{label} volume"), s.volume, &mut warnings);
        used.insert(hotkey, label);
        sounds.push(SoundEntry { hotkey, path, volume });
    }

    Ok((
        Config {
            sounds_folder,
            stop_all,
            autostart: raw.autostart,
            block_keys: raw.block_keys,
            numlock_independent: raw.numlock_independent,
            max_voices: raw.max_voices.clamp(1, 64),
            notifications: raw.notifications,
            audio,
            sounds,
        },
        warnings,
    ))
}

/// Setzt `autostart = ...` in der Config, ohne Kommentare zu verlieren.
pub fn set_autostart_in_text(text: &str, enabled: bool) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    match doc.get_mut("autostart").and_then(|i| i.as_value_mut()) {
        Some(v) => {
            let decor = v.decor().clone();
            *v = toml_edit::Value::from(enabled);
            *v.decor_mut() = decor;
        }
        None => {
            doc["autostart"] = toml_edit::value(enabled);
        }
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Key;

    #[test]
    fn default_config_parses() {
        let (cfg, warnings) = parse(DEFAULT_CONFIG, Path::new("C:/x")).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(cfg.stop_all.unwrap().key, Key::Numpad(15));
        assert!(cfg.sounds.is_empty());
        assert!(cfg.audio.mic_passthrough);
        assert_eq!(cfg.audio.microphone, "PRO X");
    }

    #[test]
    fn sounds_and_duplicates() {
        let text = r#"
stop_all_key = ""
[[sound]]
key = "Num1"
file = "a.mp3"
volume = 0.5
[[sound]]
key = "num1"
file = "b.mp3"
[[sound]]
key = "Quatsch"
file = "c.mp3"
[[sound]]
key = "Num2"
file = "d.ogg"
"#;
        let (cfg, warnings) = parse(text, Path::new("base")).unwrap();
        assert!(cfg.stop_all.is_none());
        assert_eq!(cfg.sounds.len(), 2);
        assert_eq!(cfg.sounds[0].volume, 0.5);
        assert_eq!(cfg.sounds[1].volume, 1.0);
        assert_eq!(cfg.sounds[1].path, Path::new("base").join("sounds").join("d.ogg"));
        assert_eq!(warnings.len(), 2);
    }

    #[test]
    fn syntax_error_and_unknown_field() {
        assert!(parse("sounds_folder = ", Path::new(".")).is_err());
        assert!(parse("tippfehler = 1", Path::new(".")).is_err());
    }

    #[test]
    fn autostart_edit_keeps_comments() {
        let out = set_autostart_in_text(DEFAULT_CONFIG, true).unwrap();
        assert!(out.contains("autostart = true"));
        assert!(out.contains("# Mit Windows starten"));
        let (cfg, _) = parse(&out, Path::new(".")).unwrap();
        assert!(cfg.autostart);
        let back = set_autostart_in_text(&out, false).unwrap();
        assert_eq!(back, DEFAULT_CONFIG);
    }
}
