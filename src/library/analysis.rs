//! Mide las canciones en segundo plano, una sola vez cada una, y guarda el resultado.

use super::metadata::square_cover;
use crate::audio::loudness::Loudness;
use crate::audio::priority::lower_current_thread;
use crate::config::AppConfig;
use crate::models::Track;
use crate::util::save_json;
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Cada cuántas canciones medidas se guarda en el disco.
const SAVE_EVERY: usize = 10;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    /// Si el archivo cambia, hay que medirlo de nuevo.
    size_bytes: u64,
    modified_unix: u64,
    /// `None` si no se pudo medir: no se reintenta hasta que cambie.
    loudness: Option<Loudness>,
}

impl Entry {
    fn is_for(&self, track: &Track) -> bool {
        self.size_bytes == track.file_size_bytes && self.modified_unix == track.modified_unix
    }
}

pub struct TrackAnalysis {
    path: PathBuf,
    entries: Mutex<HashMap<String, Entry>>,
    /// Hay canciones nuevas para revisar.
    pending: Mutex<bool>,
    wake: Condvar,
}

impl TrackAnalysis {
    pub fn load() -> Self {
        Self::load_from(AppConfig::data_dir().join("audio_analysis.json"))
    }

    fn load_from(path: PathBuf) -> Self {
        let entries = fs::read(&path)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        Self { path, entries: Mutex::new(entries), pending: Mutex::new(true), wake: Condvar::new() }
    }

    pub fn get(&self, track: &Track) -> Option<Loudness> {
        self.entries.lock().get(&track.id).filter(|e| e.is_for(track))?.loudness
    }

    /// Avisa que la biblioteca pudo cambiar.
    pub fn notify(&self) {
        *self.pending.lock() = true;
        self.wake.notify_one();
    }

    /// Trabaja para siempre en este hilo, con la prioridad más baja. `tracks` devuelve la
    /// biblioteca actual.
    pub fn run(&self, tracks: impl Fn() -> Vec<Track>) -> ! {
        lower_current_thread();
        loop {
            {
                let mut pending = self.pending.lock();
                while !*pending {
                    self.wake.wait(&mut pending);
                }
                *pending = false;
            }
            self.measure_missing(&tracks());
        }
    }

    fn measure_missing(&self, tracks: &[Track]) {
        let mut unsaved = 0;
        for track in tracks {
            if self.entries.lock().get(&track.id).is_some_and(|e| e.is_for(track)) {
                continue;
            }
            square_cover(&track.id);
            let loudness = Loudness::measure(Path::new(&track.path))
                .inspect_err(|e| eprintln!("[play-any análisis] {}: {e:#}", track.file_name))
                .ok();
            let entry = Entry {
                size_bytes: track.file_size_bytes,
                modified_unix: track.modified_unix,
                loudness,
            };
            self.entries.lock().insert(track.id.clone(), entry);
            unsaved += 1;
            if unsaved >= SAVE_EVERY {
                self.save();
                unsaved = 0;
            }
            // Deja respirar al disco y al procesador entre canción y canción
            std::thread::sleep(Duration::from_millis(50));
        }
        if unsaved > 0 {
            // Las canciones que ya no están no se guardan más
            self.entries.lock().retain(|id, _| tracks.iter().any(|t| t.id == *id));
            self.save();
        }
    }

    fn save(&self) {
        save_json(&self.path, &*self.entries.lock());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_each_file_once_and_again_if_it_changes() {
        let path = std::env::temp_dir().join(format!("play_any_analysis_{}.json", std::process::id()));
        let _ = fs::remove_file(&path);
        let mut track = Track {
            id: "x".into(),
            path: "no_existe.opus".into(),
            file_size_bytes: 10,
            ..Track::default()
        };
        let analysis = TrackAnalysis::load_from(path.clone());
        analysis.measure_missing(std::slice::from_ref(&track));
        // No se pudo medir, pero queda anotado para no insistir
        assert!(analysis.get(&track).is_none());
        assert!(analysis.entries.lock()["x"].is_for(&track));

        let measured = Loudness { lufs: -9.0, peak: 1.0, start_secs: 0.5, end_secs: 9.0 };
        analysis.entries.lock().get_mut("x").unwrap().loudness = Some(measured);
        analysis.save();
        let reloaded = TrackAnalysis::load_from(path.clone());
        assert_eq!(reloaded.get(&track), Some(measured));
        track.file_size_bytes = 11;
        assert_eq!(reloaded.get(&track), None);
        let _ = fs::remove_file(path);
    }
}
