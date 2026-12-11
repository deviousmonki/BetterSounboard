//! Haelt dekodierte Sounds im Speicher. Unveraenderte Dateien werden beim
//! Neuladen der Config nicht erneut dekodiert.

use crate::config::SoundEntry;
use crate::decode::{self, SoundData};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Default)]
pub struct SoundCache {
    entries: HashMap<PathBuf, (Option<SystemTime>, u64, SoundData)>,
}

impl SoundCache {
    /// Laedt alle Sounds der Config. Gibt pro Eintrag die Daten (oder `None`)
    /// sowie Fehlermeldungen zurueck.
    pub fn load_all(&mut self, sounds: &[SoundEntry]) -> (Vec<Option<SoundData>>, Vec<String>) {
        let mut errors = Vec::new();
        let mut fresh = HashMap::new();
        let mut result = Vec::with_capacity(sounds.len());
        for s in sounds {
            let meta = std::fs::metadata(&s.path);
            let (mtime, len) = match &meta {
                Ok(m) => (m.modified().ok(), m.len()),
                Err(_) => {
                    errors.push(format!("Datei nicht gefunden: {}", s.path.display()));
                    result.push(None);
                    continue;
                }
            };
            let cached = self
                .entries
                .get(&s.path)
                .or_else(|| fresh.get(&s.path))
                .filter(|(t, l, _)| *t == mtime && *l == len)
                .map(|(_, _, d)| d.clone());
            let data = match cached {
                Some(d) => Some(d),
                None => match decode::load(&s.path) {
                    Ok(d) => Some(d),
                    Err(e) => {
                        errors.push(e);
                        None
                    }
                },
            };
            if let Some(d) = &data {
                fresh.insert(s.path.clone(), (mtime, len, d.clone()));
            }
            result.push(data);
        }
        // Nicht mehr benutzte Sounds freigeben.
        self.entries = fresh;
        (result, errors)
    }
}
