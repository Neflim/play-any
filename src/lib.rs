pub mod audio;
pub mod canvas;
pub mod config;
pub mod library;
pub mod media_keys;
pub mod models;
pub mod updater;

use crate::audio::AudioEngine;
use crate::canvas::{attach_canvas_direct, probe_video, trim_canvas_clip};
use crate::config::{
    AppConfig, detect_download_any, push_unique_dir, set_download_any_audio_format,
};
use crate::library::metadata::find_cached_cover;
use crate::library::{FolderWatcher, LibraryStore};
use crate::media_keys::OsMediaControls;
use crate::models::{
    CanvasTrimRequest, LibrarySnapshot, PlaybackStatus, Playlist, RepeatMode, UpdateCheckResult,
    VideoProbeInfo,
};
use http::{Response, StatusCode};
use http_range::HttpRange;
use parking_lot::Mutex;
use percent_encoding::percent_decode_str;
use souvlaki::MediaControlEvent;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Default)]
struct QueueState {
    track_ids: Vec<String>,
    current_index: Option<usize>,
    shuffle: bool,
    repeat_mode: RepeatMode,
}

pub struct AppState {
    config: Mutex<AppConfig>,
    library: Mutex<LibraryStore>,
    engine: Mutex<Option<AudioEngine>>,
    queue: Mutex<QueueState>,
    watcher: Mutex<Option<FolderWatcher>>,
    media_controls: Mutex<Option<OsMediaControls>>,
    app_handle: Mutex<Option<AppHandle>>,
    playback_seq: AtomicU64,
}

impl AppState {
    fn new() -> Self {
        let cfg = AppConfig::load();
        let mut lib = LibraryStore::new();
        lib.rescan(&cfg);
        let queue = QueueState {
            track_ids: lib.tracks.iter().map(|t| t.id.clone()).collect(),
            current_index: None,
            shuffle: cfg.shuffle,
            repeat_mode: cfg.repeat_mode,
        };
        Self {
            config: Mutex::new(cfg),
            library: Mutex::new(lib),
            engine: Mutex::new(None),
            queue: Mutex::new(queue),
            watcher: Mutex::new(None),
            media_controls: Mutex::new(None),
            app_handle: Mutex::new(None),
            playback_seq: AtomicU64::new(1),
        }
    }

    fn media_base_url() -> &'static str {
        if cfg!(windows) {
            "http://media.localhost"
        } else {
            "media://localhost"
        }
    }

    fn playback_status(&self) -> PlaybackStatus {
        let seq = self.playback_seq.fetch_add(1, Ordering::AcqRel);
        let q = self.queue.lock();
        let track_id = q
            .current_index
            .and_then(|i| q.track_ids.get(i))
            .cloned();
        let queue_vec = q.track_ids.clone();
        let queue_index = q.current_index;
        let shuffle = q.shuffle;
        let repeat_mode = q.repeat_mode;
        drop(q);

        if let Some(ref engine) = *self.engine.lock() {
            let snap = engine.snapshot();
            PlaybackStatus {
                seq,
                track_id,
                is_playing: snap.is_playing,
                position_secs: snap.position_secs,
                duration_secs: snap.duration_secs,
                volume: snap.volume,
                muted: snap.muted,
                shuffle,
                repeat_mode,
                queue: queue_vec,
                queue_index,
                rms_left: snap.rms_left,
                rms_right: snap.rms_right,
                sample_rate: snap.sample_rate,
                codec_active: snap.codec_active,
            }
        } else {
            let cfg = self.config.lock();
            PlaybackStatus {
                seq,
                track_id,
                is_playing: false,
                position_secs: 0.0,
                duration_secs: 0.0,
                volume: cfg.volume,
                muted: cfg.muted,
                shuffle,
                repeat_mode,
                queue: queue_vec,
                queue_index,
                rms_left: 0.0,
                rms_right: 0.0,
                sample_rate: 48_000,
                codec_active: None,
            }
        }
    }

    fn emit_playback(&self) -> PlaybackStatus {
        let status = self.playback_status();
        if let Some(ref handle) = *self.app_handle.lock() {
            let _ = handle.emit("playback-tick", &status);
        }
        status
    }

    fn emit_library(&self) {
        if let Some(ref handle) = *self.app_handle.lock() {
            let cfg = self.config.lock().clone();
            let snap = self.library.lock().snapshot(&cfg, Self::media_base_url());
            let _ = handle.emit("library-updated", snap);
        }
    }

    fn start_track_at_index(&self, index: usize, auto_play: bool) -> Result<PlaybackStatus, String> {
        let track_id = {
            let mut q = self.queue.lock();
            if index >= q.track_ids.len() {
                return Err("Índice de cola fuera de rango".to_string());
            }
            q.current_index = Some(index);
            q.track_ids[index].clone()
        };

        let track = {
            let mut lib = self.library.lock();
            lib.record_play(&track_id);
            lib.get_track(&track_id).cloned()
        }
        .ok_or_else(|| "No se encontró la canción en la biblioteca".to_string())?;

        if let Some(ref engine) = *self.engine.lock() {
            engine
                .load_and_play(
                    Path::new(&track.path),
                    track.quality_badge.clone(),
                    track.duration_secs,
                    auto_play,
                )
                .map_err(|e| format!("{e:#}"))?;
        } else {
            return Err("Motor de audio no inicializado".to_string());
        }

        if let Some(ref mut mc) = *self.media_controls.lock() {
            mc.update_track(&track, auto_play, 0.0);
        }

        Ok(self.emit_playback())
    }

    fn advance_track(&self, from_auto_end: bool) -> PlaybackStatus {
        let next_idx = {
            let q = self.queue.lock();
            if q.track_ids.is_empty() {
                None
            } else {
                let len = q.track_ids.len();
                let cur = q.current_index.unwrap_or(0);
                if from_auto_end && q.repeat_mode == RepeatMode::One {
                    Some(cur)
                } else if q.shuffle && len > 1 {
                    Some(pick_pseudo_random_index(len, cur))
                } else if cur + 1 < len {
                    Some(cur + 1)
                } else if q.repeat_mode == RepeatMode::All || !from_auto_end {
                    Some(0)
                } else {
                    None
                }
            }
        };

        if let Some(idx) = next_idx {
            if let Ok(status) = self.start_track_at_index(idx, true) {
                return status;
            }
        } else {
            if let Some(ref engine) = *self.engine.lock() {
                engine.stop();
            }
            if let Some(ref mut mc) = *self.media_controls.lock() {
                mc.set_stopped();
            }
        }
        self.emit_playback()
    }

    fn previous_track(&self) -> PlaybackStatus {
        let pos = self
            .engine
            .lock()
            .as_ref()
            .map(|e| e.snapshot().position_secs)
            .unwrap_or(0.0);

        if pos > 3.0 {
            if let Some(ref engine) = *self.engine.lock() {
                engine.seek(0.0);
            }
            return self.emit_playback();
        }

        let prev_idx = {
            let q = self.queue.lock();
            if q.track_ids.is_empty() {
                None
            } else {
                let len = q.track_ids.len();
                let cur = q.current_index.unwrap_or(0);
                if cur > 0 {
                    Some(cur - 1)
                } else {
                    Some(len - 1)
                }
            }
        };

        if let Some(idx) = prev_idx
            && let Ok(status) = self.start_track_at_index(idx, true)
        {
            return status;
        }
        self.emit_playback()
    }

    /// Zero-latency synchronous toggle using atomic engine state so clicking Pause works
    /// on the very first click with zero race conditions.
    fn toggle_play_pause_inner(&self) -> PlaybackStatus {
        let has_current = self.queue.lock().current_index.is_some();
        if !has_current {
            let has_any = !self.queue.lock().track_ids.is_empty();
            if has_any
                && let Ok(status) = self.start_track_at_index(0, true)
            {
                return status;
            }
            return self.emit_playback();
        }

        let (now_playing, pos) = if let Some(ref engine) = *self.engine.lock() {
            engine.toggle_play_pause()
        } else {
            (false, 0.0)
        };

        if let Some(ref mut mc) = *self.media_controls.lock() {
            mc.update_playback(now_playing, pos);
        }
        self.emit_playback()
    }

    fn rebuild_watcher(self: &Arc<Self>) {
        let folders = self.config.lock().folders.clone();
        let weak = Arc::downgrade(self);
        let watcher = FolderWatcher::start(&folders, move || {
            if let Some(state) = weak.upgrade() {
                let cfg = state.config.lock().clone();
                state.library.lock().rescan(&cfg);
                state.emit_library();
            }
        })
        .ok();
        *self.watcher.lock() = watcher;
    }
}

fn pick_pseudo_random_index(len: usize, exclude: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(1);
    let mut idx = nanos % len;
    if idx == exclude {
        idx = (idx + 1) % len;
    }
    idx
}

// ======================= Tauri Commands =======================

#[tauri::command]
fn get_library(state: State<'_, Arc<AppState>>) -> LibrarySnapshot {
    let cfg = state.config.lock().clone();
    state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url())
}

#[tauri::command]
fn rescan_library(state: State<'_, Arc<AppState>>) -> LibrarySnapshot {
    let cfg = state.config.lock().clone();
    let mut lib = state.library.lock();
    lib.rescan(&cfg);
    let snap = lib.snapshot(&cfg, AppState::media_base_url());
    drop(lib);

    let mut q = state.queue.lock();
    if q.track_ids.is_empty() {
        q.track_ids = snap.tracks.iter().map(|t| t.id.clone()).collect();
    }
    snap
}

#[tauri::command]
async fn add_music_folder(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<LibrarySnapshot>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("Elegí una carpeta con música (Opus / FLAC / MP3 / M4A)")
        .blocking_pick_folder();

    let Some(folder) = picked else {
        return Ok(None);
    };
    let folder_str = folder.to_string();

    {
        let mut cfg = state.config.lock();
        push_unique_dir(&mut cfg.folders, &folder_str);
        cfg.save();
    }

    let cfg = state.config.lock().clone();
    state.library.lock().rescan(&cfg);
    state.rebuild_watcher();
    let snap = state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url());
    Ok(Some(snap))
}

#[tauri::command]
fn remove_music_folder(state: State<'_, Arc<AppState>>, folder: String) -> LibrarySnapshot {
    let norm = folder
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    {
        let mut cfg = state.config.lock();
        cfg.folders.retain(|f| {
            f.replace('/', "\\")
                .trim_end_matches('\\')
                .to_lowercase()
                != norm
        });
        cfg.save();
    }
    let cfg = state.config.lock().clone();
    state.library.lock().rescan(&cfg);
    state.rebuild_watcher();
    state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url())
}

#[tauri::command]
fn play_track(
    state: State<'_, Arc<AppState>>,
    track_id: String,
    queue_ids: Option<Vec<String>>,
) -> Result<PlaybackStatus, String> {
    let target_idx = {
        let mut q = state.queue.lock();
        if let Some(new_queue) = queue_ids
            && !new_queue.is_empty()
        {
            q.track_ids = new_queue;
        }
        if let Some(pos) = q.track_ids.iter().position(|id| id == &track_id) {
            pos
        } else {
            q.track_ids.push(track_id.clone());
            q.track_ids.len() - 1
        }
    };

    state.start_track_at_index(target_idx, true)
}

#[tauri::command]
fn toggle_play_pause(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    state.toggle_play_pause_inner()
}

#[tauri::command]
fn next_track(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    state.advance_track(false)
}

#[tauri::command]
fn prev_track(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    state.previous_track()
}

#[tauri::command]
fn seek_to(state: State<'_, Arc<AppState>>, position_secs: f64) -> PlaybackStatus {
    if let Some(ref engine) = *state.engine.lock() {
        engine.seek(position_secs);
    }
    if let Some(ref mut mc) = *state.media_controls.lock() {
        let playing = state
            .engine
            .lock()
            .as_ref()
            .is_some_and(|e| e.is_playing_fast());
        mc.update_playback(playing, position_secs);
    }
    state.emit_playback()
}

#[tauri::command]
fn set_volume(state: State<'_, Arc<AppState>>, volume: f32) -> PlaybackStatus {
    let clamped = volume.clamp(0.0, 1.0);
    if let Some(ref engine) = *state.engine.lock() {
        engine.set_volume(clamped);
        if clamped > 0.0 {
            engine.set_muted(false);
        }
    }
    {
        let mut cfg = state.config.lock();
        cfg.volume = clamped;
        if clamped > 0.0 {
            cfg.muted = false;
        }
        cfg.save();
    }
    state.playback_status()
}

#[tauri::command]
fn toggle_mute(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    let now_muted = {
        let mut cfg = state.config.lock();
        cfg.muted = !cfg.muted;
        cfg.save();
        cfg.muted
    };
    if let Some(ref engine) = *state.engine.lock() {
        engine.set_muted(now_muted);
    }
    state.playback_status()
}

#[tauri::command]
fn toggle_shuffle(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    let now_shuffle = {
        let mut q = state.queue.lock();
        q.shuffle = !q.shuffle;
        q.shuffle
    };
    {
        let mut cfg = state.config.lock();
        cfg.shuffle = now_shuffle;
        cfg.save();
    }
    state.playback_status()
}

#[tauri::command]
fn cycle_repeat(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    let next_mode = {
        let mut q = state.queue.lock();
        q.repeat_mode = match q.repeat_mode {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        q.repeat_mode
    };
    {
        let mut cfg = state.config.lock();
        cfg.repeat_mode = next_mode;
        cfg.save();
    }
    state.playback_status()
}

#[tauri::command]
fn add_to_queue(state: State<'_, Arc<AppState>>, track_id: String) -> PlaybackStatus {
    state.queue.lock().track_ids.push(track_id);
    state.playback_status()
}

#[tauri::command]
fn play_next_in_queue(state: State<'_, Arc<AppState>>, track_id: String) -> PlaybackStatus {
    let mut q = state.queue.lock();
    let insert_at = q
        .current_index
        .map(|i| i + 1)
        .unwrap_or(0)
        .min(q.track_ids.len());
    q.track_ids.insert(insert_at, track_id);
    drop(q);
    state.playback_status()
}

#[tauri::command]
fn remove_from_queue(state: State<'_, Arc<AppState>>, index: usize) -> PlaybackStatus {
    let mut q = state.queue.lock();
    if index < q.track_ids.len() {
        q.track_ids.remove(index);
        if let Some(cur) = q.current_index {
            if index < cur {
                q.current_index = Some(cur - 1);
            } else if index == cur && cur >= q.track_ids.len() {
                q.current_index = q.track_ids.len().checked_sub(1);
            }
        }
    }
    drop(q);
    state.playback_status()
}

#[tauri::command]
fn get_playback_status(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    state.playback_status()
}

#[tauri::command]
fn toggle_like(state: State<'_, Arc<AppState>>, track_id: String) -> bool {
    let liked = state.library.lock().toggle_like(&track_id);
    state.emit_library();
    liked
}

#[tauri::command]
fn update_track_metadata(
    state: State<'_, Arc<AppState>>,
    track_id: String,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
) -> LibrarySnapshot {
    state
        .library
        .lock()
        .update_track_metadata(&track_id, title, artist, album);
    let cfg = state.config.lock().clone();
    state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url())
}

#[tauri::command]
fn create_playlist(
    state: State<'_, Arc<AppState>>,
    name: String,
    description: String,
) -> Playlist {
    let pl = state.library.lock().create_playlist(name, description);
    state.emit_library();
    pl
}

#[tauri::command]
fn delete_playlist(state: State<'_, Arc<AppState>>, playlist_id: String) {
    state.library.lock().delete_playlist(&playlist_id);
    state.emit_library();
}

#[tauri::command]
fn rename_playlist(
    state: State<'_, Arc<AppState>>,
    playlist_id: String,
    name: String,
    description: String,
) {
    state
        .library
        .lock()
        .rename_playlist(&playlist_id, name, description);
    state.emit_library();
}

#[tauri::command]
fn add_track_to_playlist(
    state: State<'_, Arc<AppState>>,
    playlist_id: String,
    track_id: String,
) {
    state
        .library
        .lock()
        .add_track_to_playlist(&playlist_id, &track_id);
    state.emit_library();
}

#[tauri::command]
fn remove_track_from_playlist(
    state: State<'_, Arc<AppState>>,
    playlist_id: String,
    track_id: String,
) {
    state
        .library
        .lock()
        .remove_track_from_playlist(&playlist_id, &track_id);
    state.emit_library();
}

// ======================= Canvas Commands =======================

#[tauri::command]
async fn pick_canvas_video(app: AppHandle) -> Result<Option<VideoProbeInfo>, String> {
    let picked = app
        .dialog()
        .file()
        .add_filter(
            "Videos y GIFs para Canvas",
            &["mp4", "webm", "mov", "mkv", "gif", "m4v"],
        )
        .set_title("Elegí un video o GIF para el Canvas de esta canción")
        .blocking_pick_file();

    let Some(file) = picked else {
        return Ok(None);
    };
    let path_str = file.to_string();
    let info = probe_video(Path::new(&path_str)).map_err(|e| format!("{e:#}"))?;
    Ok(Some(info))
}

#[tauri::command]
async fn probe_canvas_video(path: String) -> Result<VideoProbeInfo, String> {
    probe_video(Path::new(&path)).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn trim_and_set_canvas(
    state: State<'_, Arc<AppState>>,
    request: CanvasTrimRequest,
) -> Result<LibrarySnapshot, String> {
    let track_id = request.track_id.clone();
    let saved_path = tauri::async_runtime::spawn_blocking(move || trim_canvas_clip(&request))
        .await
        .map_err(|e| format!("Error interno al recortar Canvas: {e}"))?
        .map_err(|e| format!("{e:#}"))?;

    state
        .library
        .lock()
        .set_custom_canvas(&track_id, saved_path);
    let cfg = state.config.lock().clone();
    let snap = state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url());
    state.emit_library();
    Ok(snap)
}

#[tauri::command]
async fn attach_canvas_direct_cmd(
    state: State<'_, Arc<AppState>>,
    track_id: String,
    source_video_path: String,
) -> Result<LibrarySnapshot, String> {
    let tid = track_id.clone();
    let saved_path = tauri::async_runtime::spawn_blocking(move || {
        attach_canvas_direct(&tid, Path::new(&source_video_path))
    })
    .await
    .map_err(|e| format!("Error interno: {e}"))?
    .map_err(|e| format!("{e:#}"))?;

    state
        .library
        .lock()
        .set_custom_canvas(&track_id, saved_path);
    let cfg = state.config.lock().clone();
    let snap = state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url());
    state.emit_library();
    Ok(snap)
}

#[tauri::command]
fn clear_track_canvas(state: State<'_, Arc<AppState>>, track_id: String) -> LibrarySnapshot {
    state.library.lock().clear_canvas(&track_id);
    let cfg = state.config.lock().clone();
    let snap = state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url());
    state.emit_library();
    snap
}

// ======================= Download Any Sync, Config & Auto-Updater Commands =======================

#[tauri::command]
fn set_download_any_format(
    state: State<'_, Arc<AppState>>,
    format_variant: String,
) -> Result<LibrarySnapshot, String> {
    set_download_any_audio_format(&format_variant).map_err(|e| format!("{e:#}"))?;
    {
        let mut cfg = state.config.lock();
        cfg.preferred_download_any_format = Some(format_variant);
        cfg.save();
    }
    let cfg = state.config.lock().clone();
    Ok(state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url()))
}

#[tauri::command]
fn get_config(state: State<'_, Arc<AppState>>) -> AppConfig {
    state.config.lock().clone()
}

#[tauri::command]
fn update_preferences(
    state: State<'_, Arc<AppState>>,
    auto_match_canvas_by_id: Option<bool>,
    sync_download_any_folder: Option<bool>,
    show_canvas_panel: Option<bool>,
    ui_theme: Option<String>,
    auto_check_updates: Option<bool>,
) -> LibrarySnapshot {
    let mut needs_rescan = false;
    {
        let mut cfg = state.config.lock();
        if let Some(v) = auto_match_canvas_by_id {
            cfg.auto_match_canvas_by_id = v;
            needs_rescan = true;
        }
        if let Some(v) = sync_download_any_folder {
            cfg.sync_download_any_folder = v;
            needs_rescan = true;
            if v {
                let da = detect_download_any();
                if let Some(dir) = da.output_dir {
                    push_unique_dir(&mut cfg.folders, &dir);
                }
            }
        }
        if let Some(v) = show_canvas_panel {
            cfg.show_canvas_panel = v;
        }
        if let Some(theme) = ui_theme
            && matches!(
                theme.as_str(),
                "spotify" | "apple-glass" | "tidal-hifi" | "canvas-focus"
            )
        {
            cfg.ui_theme = theme;
        }
        if let Some(v) = auto_check_updates {
            cfg.auto_check_updates = v;
        }
        cfg.save();
    }
    let cfg = state.config.lock().clone();
    if needs_rescan {
        state.library.lock().rescan(&cfg);
        state.rebuild_watcher();
    }
    state
        .library
        .lock()
        .snapshot(&cfg, AppState::media_base_url())
}

#[tauri::command]
async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(updater::check_for_updates)
        .await
        .map_err(|e| format!("Error interno buscando actualizaciones: {e}"))?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn install_update(app: AppHandle, download_url: String) -> Result<(), String> {
    let emit_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        updater::download_and_install_update(&download_url, |ev| {
            let _ = emit_handle.emit("update-progress", ev);
        })
    })
    .await
    .map_err(|e| format!("Error interno instalando actualización: {e}"))?
    .map_err(|e| format!("{e:#}"))?;

    // Exit cleanly so the detached self-replacement script swaps the exe and relaunches Play Any
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn open_in_explorer(path: String) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .args(["/select,", &path])
            .spawn();
    }
}

#[tauri::command]
fn open_external_url(url: String) {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&url).spawn();
    }
}

// ======================= Custom Media Protocol (Covers + Range-Streaming Canvas Video) =======================

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("mp4") | Some("m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("mkv") => "video/x-matroska",
        _ => "application/octet-stream",
    }
}

fn serve_file_with_range(path: &Path, range_header: Option<&str>) -> Response<Vec<u8>> {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => {
            return Response::builder()
                .status(StatusCode::NOT_FOUND)
                .header("Access-Control-Allow-Origin", "*")
                .body(Vec::new())
                .unwrap();
        }
    };

    let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = mime_for_path(path);

    if let Some(range_str) = range_header
        && file_len > 0
    {
        match HttpRange::parse(range_str, file_len) {
            Ok(ranges) if !ranges.is_empty() => {
                let r = ranges[0];
                let capped_len = r.length.min(4 * 1024 * 1024);
                let mut buf = vec![0u8; capped_len as usize];
                if file.seek(SeekFrom::Start(r.start)).is_ok()
                    && file.read_exact(&mut buf).is_ok()
                {
                    let end = r.start + capped_len - 1;
                    return Response::builder()
                        .status(StatusCode::PARTIAL_CONTENT)
                        .header("Content-Type", mime)
                        .header("Accept-Ranges", "bytes")
                        .header("Access-Control-Allow-Origin", "*")
                        .header(
                            "Content-Range",
                            format!("bytes {}-{}/{}", r.start, end, file_len),
                        )
                        .header("Content-Length", capped_len.to_string())
                        .body(buf)
                        .unwrap();
                }
            }
            _ => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("Content-Range", format!("bytes */{file_len}"))
                    .header("Access-Control-Allow-Origin", "*")
                    .body(Vec::new())
                    .unwrap();
            }
        }
    }

    let mut buf = Vec::with_capacity(file_len.min(8 * 1024 * 1024) as usize);
    let _ = file.read_to_end(&mut buf);
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "public, max-age=3600")
        .header("Content-Length", buf.len().to_string())
        .body(buf)
        .unwrap()
}

fn handle_media_request(
    state: &Arc<AppState>,
    request: &http::Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let uri = request.uri();
    let path = uri.path();
    let range_header = request
        .headers()
        .get("range")
        .and_then(|v| v.to_str().ok());

    if let Some(track_id) = path.strip_prefix("/cover/") {
        let clean_id = track_id.trim_matches('/');
        if let Some(cover_path) = find_cached_cover(clean_id) {
            return serve_file_with_range(&cover_path, range_header);
        }
    } else if let Some(track_id) = path.strip_prefix("/canvas/") {
        let clean_id = track_id.trim_matches('/');
        let canvas_path = state
            .library
            .lock()
            .get_track(clean_id)
            .and_then(|t| t.canvas_path.clone());
        if let Some(p) = canvas_path {
            return serve_file_with_range(Path::new(&p), range_header);
        }
    } else if path == "/preview"
        && let Some(query) = uri.query()
    {
        for pair in query.split('&') {
            if let Some(raw_val) = pair.strip_prefix("path=") {
                let decoded = percent_decode_str(raw_val).decode_utf8_lossy();
                let preview_path = PathBuf::from(decoded.as_ref());
                if preview_path.is_file() {
                    return serve_file_with_range(&preview_path, range_header);
                }
            }
        }
    }

    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header("Access-Control-Allow-Origin", "*")
        .body(Vec::new())
        .unwrap()
}

// ======================= App Entry Point =======================

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    updater::cleanup_old_backup();

    let state = Arc::new(AppState::new());
    let protocol_state = Arc::clone(&state);
    let setup_state = Arc::clone(&state);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .register_uri_scheme_protocol("media", move |_ctx, request| {
            handle_media_request(&protocol_state, &request)
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            *setup_state.app_handle.lock() = Some(handle.clone());

            let (init_vol, init_muted) = {
                let cfg = setup_state.config.lock();
                (cfg.volume, cfg.muted)
            };
            let ended_state = Arc::downgrade(&setup_state);
            match AudioEngine::new(init_vol, init_muted, move || {
                if let Some(st) = ended_state.upgrade() {
                    st.advance_track(true);
                }
            }) {
                Ok(engine) => {
                    *setup_state.engine.lock() = Some(engine);
                }
                Err(e) => {
                    eprintln!("[play-any] No se pudo iniciar el motor de audio: {e:#}");
                }
            }

            setup_state.rebuild_watcher();

            #[cfg(windows)]
            let hwnd = app
                .get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0);
            #[cfg(not(windows))]
            let hwnd = None;

            let mc_state = Arc::downgrade(&setup_state);
            let controls = OsMediaControls::init(hwnd, move |event| {
                let Some(st) = mc_state.upgrade() else {
                    return;
                };
                match event {
                    MediaControlEvent::Play => {
                        let (playing, pos) = if let Some(ref eng) = *st.engine.lock() {
                            let ok = eng.play();
                            (ok, eng.snapshot().position_secs)
                        } else {
                            (false, 0.0)
                        };
                        if let Some(ref mut mc) = *st.media_controls.lock() {
                            mc.update_playback(playing, pos);
                        }
                        st.emit_playback();
                    }
                    MediaControlEvent::Pause => {
                        let pos = if let Some(ref eng) = *st.engine.lock() {
                            eng.pause();
                            eng.snapshot().position_secs
                        } else {
                            0.0
                        };
                        if let Some(ref mut mc) = *st.media_controls.lock() {
                            mc.update_playback(false, pos);
                        }
                        st.emit_playback();
                    }
                    MediaControlEvent::Toggle => {
                        st.toggle_play_pause_inner();
                    }
                    MediaControlEvent::Next => {
                        st.advance_track(false);
                    }
                    MediaControlEvent::Previous => {
                        st.previous_track();
                    }
                    MediaControlEvent::SetPosition(pos) => {
                        let target = pos.0.as_secs_f64();
                        let playing = if let Some(ref eng) = *st.engine.lock() {
                            eng.seek(target);
                            eng.is_playing_fast()
                        } else {
                            false
                        };
                        if let Some(ref mut mc) = *st.media_controls.lock() {
                            mc.update_playback(playing, target);
                        }
                        st.emit_playback();
                    }
                    MediaControlEvent::Stop => {
                        if let Some(ref eng) = *st.engine.lock() {
                            eng.stop();
                        }
                        if let Some(ref mut mc) = *st.media_controls.lock() {
                            mc.set_stopped();
                        }
                        st.emit_playback();
                    }
                    _ => {}
                }
            });
            *setup_state.media_controls.lock() = controls;

            // Low-overhead playback ticker (~12.5 fps while playing, sleeps quietly while paused)
            // Also syncs Windows SMTC timeline every ~2s so apps like Mezcladora show live progress!
            let tick_state = Arc::downgrade(&setup_state);
            std::thread::Builder::new()
                .name("play-any-ticker".to_string())
                .spawn(move || {
                    let mut ticks_since_smtc: u32 = 0;
                    loop {
                        std::thread::sleep(Duration::from_millis(80));
                        let Some(st) = tick_state.upgrade() else {
                            break;
                        };
                        let playing = st
                            .engine
                            .lock()
                            .as_ref()
                            .is_some_and(|e| e.is_playing_fast());
                        if playing {
                            let status = st.emit_playback();
                            ticks_since_smtc += 1;
                            if ticks_since_smtc >= 25 {
                                ticks_since_smtc = 0;
                                if let Some(ref mut mc) = *st.media_controls.lock() {
                                    mc.update_playback(true, status.position_secs);
                                }
                            }
                        } else {
                            ticks_since_smtc = 0;
                        }
                    }
                })
                .ok();

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_library,
            rescan_library,
            add_music_folder,
            remove_music_folder,
            play_track,
            toggle_play_pause,
            next_track,
            prev_track,
            seek_to,
            set_volume,
            toggle_mute,
            toggle_shuffle,
            cycle_repeat,
            add_to_queue,
            play_next_in_queue,
            remove_from_queue,
            get_playback_status,
            toggle_like,
            update_track_metadata,
            create_playlist,
            delete_playlist,
            rename_playlist,
            add_track_to_playlist,
            remove_track_from_playlist,
            pick_canvas_video,
            probe_canvas_video,
            trim_and_set_canvas,
            attach_canvas_direct_cmd,
            clear_track_canvas,
            set_download_any_format,
            get_config,
            update_preferences,
            check_for_updates,
            install_update,
            open_in_explorer,
            open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("Error al ejecutar Play Any");
}
