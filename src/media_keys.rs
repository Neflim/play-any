use crate::library::metadata::find_cached_cover;
use crate::models::Track;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::ffi::c_void;
use std::time::Duration;

pub struct OsMediaControls {
    controls: MediaControls,
}

// Wrapped behind a Mutex in Tauri state and only touched from command/event threads.
unsafe impl Send for OsMediaControls {}

impl OsMediaControls {
    pub fn init<F>(hwnd: Option<*mut c_void>, on_event: F) -> Option<Self>
    where
        F: Fn(MediaControlEvent) + Send + 'static,
    {
        let config = PlatformConfig {
            dbus_name: "io.github.playany.app",
            display_name: "Play Any",
            hwnd,
        };
        let mut controls = match MediaControls::new(config) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[play-any smtc] Error creando MediaControls: {e}");
                return None;
            }
        };
        if let Err(e) = controls.attach(on_event) {
            eprintln!("[play-any smtc] Error registrando eventos SMTC: {e}");
            return None;
        }
        Some(Self { controls })
    }

    pub fn update_track(&mut self, track: &Track, is_playing: bool, position_secs: f64) {
        // IMPORTANT (Windows souvlaki 0.9 quirk):
        // souvlaki strips ONLY "file://" (2 slashes) and passes the remainder straight to
        // WinRT `StorageFile::GetFileFromPathAsync`, which strictly requires native Win32 paths
        // with backslashes and NO leading slash (e.g. `file://C:\Users\...\cover.jpg`).
        let cover_uri = find_cached_cover(&track.id).map(|p| {
            #[cfg(windows)]
            {
                let native = p.to_string_lossy().replace('/', "\\");
                format!("file://{native}")
            }
            #[cfg(not(windows))]
            {
                format!("file://{}", p.to_string_lossy())
            }
        });

        let dur = if track.duration_secs > 0.0 {
            Some(Duration::from_secs_f64(track.duration_secs))
        } else {
            None
        };

        let meta_with_cover = MediaMetadata {
            title: Some(&track.title),
            album: Some(&track.album),
            artist: Some(&track.artist),
            cover_url: cover_uri.as_deref(),
            duration: dur,
        };

        if let Err(e) = self.controls.set_metadata(meta_with_cover) {
            eprintln!("[play-any smtc] set_metadata con carátula falló ({e}), reintentando sin carátula");
            let meta_fallback = MediaMetadata {
                title: Some(&track.title),
                album: Some(&track.album),
                artist: Some(&track.artist),
                cover_url: None,
                duration: dur,
            };
            if let Err(e2) = self.controls.set_metadata(meta_fallback) {
                eprintln!("[play-any smtc] set_metadata fallback falló: {e2}");
            }
        }

        self.update_playback(is_playing, position_secs);
    }

    pub fn update_playback(&mut self, is_playing: bool, position_secs: f64) {
        let progress = Some(MediaPosition(Duration::from_secs_f64(
            position_secs.max(0.0),
        )));
        let state = if is_playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };
        let _ = self.controls.set_playback(state);
    }

    pub fn set_stopped(&mut self) {
        let _ = self.controls.set_playback(MediaPlayback::Stopped);
    }
}
