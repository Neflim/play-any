pub mod audio;
pub mod canvas;
pub mod config;
pub mod discord_rpc;
pub mod downloader;
pub mod flavor;
pub mod jump_list;
pub mod library;
pub mod media_keys;
pub mod models;
pub mod process;
pub mod taskbar_thumb;
pub mod updater;
pub mod webview_power;

use crate::audio::engine::EngineInitOptions;
use crate::audio::AudioEngine;
use crate::canvas::{
    attach_canvas_direct, export_canvases, probe_video, remove_exported_copy, trim_canvas_clip,
};
use crate::config::{
    AppConfig, detect_download_any, is_valid_ui_layout, is_valid_ui_palette, push_unique_dir,
    set_download_any_audio_format,
};
use crate::discord_rpc::DiscordRpc;
use crate::downloader::{
    CanvasSong, DownloadCancel, download_canvas, inspect_playlist, run_quick_download,
};
use crate::library::metadata::find_cached_cover;
use crate::library::{FolderWatcher, LibraryStore};
use crate::media_keys::OsMediaControls;
use crate::taskbar_thumb::{TaskbarThumbToolbar, ThumbAction};
use crate::models::{
    CanvasExportSummary, CanvasTrimRequest, DownloadProgressEvent, LibrarySnapshot,
    PlaybackStatus, Playlist, PlaylistDownloadRequest, PlaylistDownloadSummary, PlaylistEntry,
    PlaylistFailure, PlaylistInfo, QuickDownloadRequest, RepeatMode,
    Track, UpdateCheckResult, VideoProbeInfo,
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
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Size, State, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};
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
    taskbar_thumb: Mutex<Option<TaskbarThumbToolbar>>,
    discord_rpc: DiscordRpc,
    app_handle: Mutex<Option<AppHandle>>,
    playback_seq: AtomicU64,
    saved_window_size: Mutex<Option<(f64, f64)>>,
    is_mini_player: AtomicBool,
    tray_pinned: AtomicBool,
    quitting: AtomicBool,
    downloading: AtomicBool,
    download_cancel: DownloadCancel,
    /// Una sincronización a la vez: dos copiando el mismo video se pisarían
    canvas_sync: Mutex<()>,
}

impl AppState {
    fn new() -> Self {
        let cfg = AppConfig::load();
        let discord_enabled = cfg.discord_rpc_enabled;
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
            taskbar_thumb: Mutex::new(None),
            discord_rpc: DiscordRpc::start(discord_enabled),
            app_handle: Mutex::new(None),
            playback_seq: AtomicU64::new(1),
            saved_window_size: Mutex::new(None),
            is_mini_player: AtomicBool::new(false),
            tray_pinned: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
            downloading: AtomicBool::new(false),
            download_cancel: DownloadCancel::default(),
            canvas_sync: Mutex::new(()),
        }
    }

    fn media_base_url() -> &'static str {
        if cfg!(windows) {
            "http://media.localhost"
        } else {
            "media://localhost"
        }
    }

    fn current_track_cloned(&self) -> Option<crate::models::Track> {
        let tid = {
            let q = self.queue.lock();
            q.current_index
                .and_then(|i| q.track_ids.get(i))
                .cloned()
        }?;
        self.library.lock().get_track(&tid).cloned()
    }

    fn sync_discord(&self, is_playing: bool, position_secs: f64) {
        if let Some(track) = self.current_track_cloned() {
            self.discord_rpc.update(
                track.title,
                track.artist,
                track.album,
                track.codec,
                is_playing,
                position_secs,
                track.duration_secs,
            );
        } else {
            self.discord_rpc.clear();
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
        if let Some(ref tb) = *self.taskbar_thumb.lock() {
            tb.update_playing(status.is_playing);
        }
        if let Some(ref handle) = *self.app_handle.lock() {
            let _ = handle.emit("playback-tick", &status);
        }
        status
    }

    /// Lightweight continuous playback tick: avoids cloning & JSON-serializing the full
    /// track queue Vec<String>, and emits ONLY to currently visible window(s)!
    fn emit_playback_tick_light(&self, send_main: bool, send_tray: bool) -> f64 {
        #[derive(serde::Serialize)]
        struct PlaybackLightTick {
            seq: u64,
            window_in_front: bool,
            track_id: Option<String>,
            is_playing: bool,
            position_secs: f64,
            duration_secs: f64,
            volume: f32,
            muted: bool,
            shuffle: bool,
            repeat_mode: RepeatMode,
            queue_index: Option<usize>,
            rms_left: f32,
            rms_right: f32,
            sample_rate: u32,
            codec_active: Option<String>,
        }

        let seq = self.playback_seq.fetch_add(1, Ordering::AcqRel);
        let (track_id, queue_index, shuffle, repeat_mode) = {
            let q = self.queue.lock();
            (
                q.current_index.and_then(|i| q.track_ids.get(i)).cloned(),
                q.current_index,
                q.shuffle,
                q.repeat_mode,
            )
        };

        let Some(snap) = self.engine.lock().as_ref().map(|e| e.snapshot()) else {
            return 0.0;
        };
        let pos = snap.position_secs;
        let tick = PlaybackLightTick {
            seq,
            window_in_front: webview_power::main_in_front(),
            track_id,
            is_playing: snap.is_playing,
            position_secs: pos,
            duration_secs: snap.duration_secs,
            volume: snap.volume,
            muted: snap.muted,
            shuffle,
            repeat_mode,
            queue_index,
            rms_left: snap.rms_left,
            rms_right: snap.rms_right,
            sample_rate: snap.sample_rate,
            codec_active: snap.codec_active,
        };
        if let Some(ref handle) = *self.app_handle.lock() {
            if send_main {
                let _ = handle.emit_to("main", "playback-tick", &tick);
            }
            if send_tray {
                let _ = handle.emit_to("tray-menu", "playback-tick", &tick);
            }
        }
        pos
    }

    /// Pares (video, canción) de los Canvas. Con `only_own` deja afuera los que ya se
    /// detectaron solos dentro de la carpeta de música.
    fn canvas_pairs(&self, only_own: bool) -> Vec<(PathBuf, PathBuf)> {
        self.library
            .lock()
            .tracks
            .iter()
            .filter(|t| !(only_own && t.canvas_is_auto))
            .filter_map(|t| {
                let video = t.canvas_path.as_ref()?;
                Some((PathBuf::from(video), PathBuf::from(&t.path)))
            })
            .collect()
    }

    /// Mantiene la copia de los Canvas en `<música>/Canvas` cuando esa opción está activada.
    fn sync_music_canvases(&self) -> Option<CanvasExportSummary> {
        let cfg = self.config.lock().clone();
        if !cfg.canvas_in_music_folder {
            return None;
        }
        let dir = cfg.music_canvas_dir()?;
        let _guard = self.canvas_sync.lock();
        export_canvases(&self.canvas_pairs(true), &dir).ok()
    }

    fn library_snapshot(&self) -> LibrarySnapshot {
        let cfg = self.config.lock().clone();
        self.library.lock().snapshot(&cfg, Self::media_base_url())
    }

    /// Avisa a las ventanas que cambió la biblioteca y devuelve cómo quedó.
    fn publish_library(&self) -> LibrarySnapshot {
        let snap = self.library_snapshot();
        if let Some(ref handle) = *self.app_handle.lock() {
            let _ = handle.emit("library-updated", &snap);
        }
        snap
    }

    fn emit_library(&self) {
        self.publish_library();
    }

    /// Asigna el Canvas a la canción y actualiza su copia en la carpeta de música.
    fn attach_canvas(&self, track_id: &str, canvas: PathBuf) {
        self.library.lock().set_custom_canvas(track_id, canvas);
        self.sync_music_canvases();
    }

    fn start_track_at_index(
        &self,
        index: usize,
        auto_play: bool,
        allow_crossfade: bool,
    ) -> Result<PlaybackStatus, String> {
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
                    allow_crossfade,
                )
                .map_err(|e| format!("{e:#}"))?;
        } else {
            return Err("Motor de audio no inicializado".to_string());
        }

        if let Some(ref mut mc) = *self.media_controls.lock() {
            mc.update_track(&track, auto_play, 0.0);
        }
        self.discord_rpc.update(
            track.title,
            track.artist,
            track.album,
            track.codec,
            auto_play,
            0.0,
            track.duration_secs,
        );
        self.refresh_jump_list();

        Ok(self.emit_playback())
    }

    fn recent_tracks_for_menus(&self) -> Vec<Track> {
        self.library.lock().recent_tracks(5)
    }

    fn refresh_jump_list(&self) {
        let recent = self.recent_tracks_for_menus();
        jump_list::update_windows_jump_list(&recent);
    }

    fn play_track_by_id_now(&self, track_id: &str) {
        let idx = {
            let mut q = self.queue.lock();
            if let Some(pos) = q.track_ids.iter().position(|id| id == track_id) {
                pos
            } else {
                let all_ids: Vec<String> = self
                    .library
                    .lock()
                    .tracks
                    .iter()
                    .map(|t| t.id.clone())
                    .collect();
                if let Some(pos) = all_ids.iter().position(|id| id == track_id) {
                    q.track_ids = all_ids;
                    pos
                } else {
                    q.track_ids.insert(0, track_id.to_string());
                    0
                }
            }
        };
        let _ = self.start_track_at_index(idx, true, false);
    }

    fn show_main_window(app: &AppHandle) {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
            webview_power::sync(app);
        }
    }

    fn handle_external_command(&self, app: &AppHandle, raw_cmd: &str) {
        let cmd = raw_cmd.trim();
        if cmd == "show" {
            Self::show_main_window(app);
            return;
        }
        if let Some(track_id) = cmd.strip_prefix("play:") {
            self.play_track_by_id_now(track_id);
            let _ = app.emit("tray-menu-refresh", ());
            return;
        }
        if let Some(act) = cmd.strip_prefix("action:") {
            match act {
                "toggle" => {
                    self.toggle_play_pause_inner();
                    let _ = app.emit("tray-menu-refresh", ());
                }
                "next" => {
                    self.advance_track(false);
                    let _ = app.emit("tray-menu-refresh", ());
                }
                "prev" => {
                    self.previous_track();
                    let _ = app.emit("tray-menu-refresh", ());
                }
                "vinyl" => {
                    Self::show_main_window(app);
                    let _ = app.emit("app-command", "open-vinyl");
                }
                "mini" => {
                    Self::show_main_window(app);
                    let _ = app.emit("app-command", "toggle-mini");
                }
                "settings" => {
                    Self::show_main_window(app);
                    let _ = app.emit("app-command", "nav:settings");
                }
                "home" => {
                    Self::show_main_window(app);
                    let _ = app.emit("app-command", "nav:home");
                }
                "songs" => {
                    Self::show_main_window(app);
                    let _ = app.emit("app-command", "nav:songs");
                }
                "liked" => {
                    Self::show_main_window(app);
                    let _ = app.emit("app-command", "nav:liked");
                }
                "stats" => {
                    Self::show_main_window(app);
                    let _ = app.emit("app-command", "nav:stats");
                }
                _ => Self::show_main_window(app),
            }
        }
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
            if let Ok(status) = self.start_track_at_index(idx, true, true) {
                return status;
            }
        } else {
            if let Some(ref engine) = *self.engine.lock() {
                engine.stop();
            }
            if let Some(ref mut mc) = *self.media_controls.lock() {
                mc.set_stopped();
            }
            self.discord_rpc.clear();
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
            self.sync_discord(true, 0.0);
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
            && let Ok(status) = self.start_track_at_index(idx, true, false)
        {
            return status;
        }
        self.emit_playback()
    }

    fn toggle_play_pause_inner(&self) -> PlaybackStatus {
        let has_current = self.queue.lock().current_index.is_some();
        if !has_current {
            let has_any = !self.queue.lock().track_ids.is_empty();
            if has_any
                && let Ok(status) = self.start_track_at_index(0, true, false)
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
        self.sync_discord(now_playing, pos);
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

// ======================= Library & Folder Commands =======================

#[tauri::command]
fn get_library(state: State<'_, Arc<AppState>>) -> LibrarySnapshot {
    state.library_snapshot()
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
    Ok(Some(state.library_snapshot()))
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
    state.library_snapshot()
}

// ======================= Playback, Queue & Audio DSP Commands =======================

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

    state.start_track_at_index(target_idx, true, false)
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
    let playing = state
        .engine
        .lock()
        .as_ref()
        .is_some_and(|e| e.is_playing_fast());
    if let Some(ref mut mc) = *state.media_controls.lock() {
        mc.update_playback(playing, position_secs);
    }
    state.sync_discord(playing, position_secs);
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
fn set_audio_dsp(
    state: State<'_, Arc<AppState>>,
    eq_enabled: bool,
    eq_preset: String,
    eq_bands: Vec<f32>,
    loudness_normalize: bool,
    crossfade_secs: u8,
) -> AppConfig {
    let mut bands = [0.0f32; 10];
    for (i, val) in eq_bands.into_iter().take(10).enumerate() {
        bands[i] = val.clamp(-12.0, 12.0);
    }
    let cf = crossfade_secs.min(8);

    if let Some(ref engine) = *state.engine.lock() {
        engine.set_dsp(eq_enabled, bands, loudness_normalize);
        engine.set_crossfade_secs(cf);
    }

    let mut cfg = state.config.lock();
    cfg.eq_enabled = eq_enabled;
    cfg.eq_preset = eq_preset;
    cfg.eq_bands = bands;
    cfg.loudness_normalize = loudness_normalize;
    cfg.crossfade_secs = cf;
    cfg.save();
    cfg.clone()
}

#[tauri::command]
fn add_to_queue(state: State<'_, Arc<AppState>>, track_id: String) -> PlaybackStatus {
    state.queue.lock().track_ids.push(track_id);
    state.playback_status()
}

#[tauri::command]
fn add_tracks_to_queue(state: State<'_, Arc<AppState>>, track_ids: Vec<String>) -> PlaybackStatus {
    state.queue.lock().track_ids.extend(track_ids);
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
fn reorder_queue(
    state: State<'_, Arc<AppState>>,
    from_index: usize,
    to_index: usize,
) -> PlaybackStatus {
    let mut q = state.queue.lock();
    let len = q.track_ids.len();
    if from_index < len && to_index < len && from_index != to_index {
        let item = q.track_ids.remove(from_index);
        q.track_ids.insert(to_index, item);
        if let Some(cur) = q.current_index {
            let next_cur = if cur == from_index {
                to_index
            } else if from_index < cur && cur <= to_index {
                cur - 1
            } else if to_index <= cur && cur < from_index {
                cur + 1
            } else {
                cur
            };
            q.current_index = Some(next_cur);
        }
    }
    drop(q);
    state.playback_status()
}

#[tauri::command]
fn get_playback_status(state: State<'_, Arc<AppState>>) -> PlaybackStatus {
    state.playback_status()
}

// ======================= Likes, Metadata, Playlists & Custom Covers =======================

#[tauri::command]
fn toggle_like(state: State<'_, Arc<AppState>>, track_id: String) -> bool {
    let liked = state.library.lock().toggle_like(&track_id);
    state.emit_library();
    liked
}

#[tauri::command]
fn set_like_batch(state: State<'_, Arc<AppState>>, track_ids: Vec<String>, liked: bool) {
    state.library.lock().set_like_batch(&track_ids, liked);
    state.emit_library();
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
    state.library_snapshot()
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
fn add_tracks_to_playlist(
    state: State<'_, Arc<AppState>>,
    playlist_id: String,
    track_ids: Vec<String>,
) -> usize {
    let added = state
        .library
        .lock()
        .add_tracks_to_playlist(&playlist_id, &track_ids);
    state.emit_library();
    added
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

#[tauri::command]
fn remove_tracks_from_playlist(
    state: State<'_, Arc<AppState>>,
    playlist_id: String,
    track_ids: Vec<String>,
) {
    state
        .library
        .lock()
        .remove_tracks_from_playlist(&playlist_id, &track_ids);
    state.emit_library();
}

#[tauri::command]
fn reorder_playlist_tracks(
    state: State<'_, Arc<AppState>>,
    playlist_id: String,
    from_index: usize,
    to_index: usize,
) {
    state
        .library
        .lock()
        .reorder_playlist_tracks(&playlist_id, from_index, to_index);
    state.emit_library();
}

async fn pick_image_file(app: &AppHandle, title: &str) -> Option<PathBuf> {
    app.dialog()
        .file()
        .add_filter("Imágenes", &["png", "jpg", "jpeg", "webp", "gif"])
        .set_title(title)
        .blocking_pick_file()
        .map(|f| PathBuf::from(f.to_string()))
}

#[tauri::command]
async fn pick_playlist_cover(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    playlist_id: String,
) -> Result<Option<LibrarySnapshot>, String> {
    let Some(img_path) = pick_image_file(&app, "Elegí una foto para la playlist").await else {
        return Ok(None);
    };
    state
        .library
        .lock()
        .set_playlist_cover(&playlist_id, &img_path)
        .map_err(|e| format!("{e:#}"))?;
    Ok(Some(state.publish_library()))
}

#[tauri::command]
fn clear_playlist_cover(state: State<'_, Arc<AppState>>, playlist_id: String) -> LibrarySnapshot {
    state.library.lock().clear_playlist_cover(&playlist_id);
    state.publish_library()
}

#[tauri::command]
async fn pick_artist_cover(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    artist_name: String,
) -> Result<Option<LibrarySnapshot>, String> {
    let Some(img_path) = pick_image_file(&app, "Elegí una foto para el artista").await else {
        return Ok(None);
    };
    state
        .library
        .lock()
        .set_artist_cover(&artist_name, &img_path)
        .map_err(|e| format!("{e:#}"))?;
    Ok(Some(state.publish_library()))
}

#[tauri::command]
fn clear_artist_cover(state: State<'_, Arc<AppState>>, artist_name: String) -> LibrarySnapshot {
    state.library.lock().clear_artist_cover(&artist_name);
    state.publish_library()
}

#[tauri::command]
async fn pick_track_cover(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    track_id: String,
) -> Result<Option<LibrarySnapshot>, String> {
    let Some(img_path) = pick_image_file(&app, "Elegí una portada para esta canción").await else {
        return Ok(None);
    };
    state
        .library
        .lock()
        .set_track_cover(&track_id, &img_path)
        .map_err(|e| format!("{e:#}"))?;
    Ok(Some(state.publish_library()))
}

#[tauri::command]
fn clear_track_cover(state: State<'_, Arc<AppState>>, track_id: String) -> LibrarySnapshot {
    state.library.lock().clear_track_cover(&track_id);
    state.publish_library()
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

    state.attach_canvas(&track_id, saved_path);
    Ok(state.publish_library())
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

    state.attach_canvas(&track_id, saved_path);
    Ok(state.publish_library())
}

#[tauri::command]
fn clear_track_canvas(state: State<'_, Arc<AppState>>, track_id: String) -> LibrarySnapshot {
    let own_canvas = {
        let lib = state.library.lock();
        lib.tracks
            .iter()
            .find(|t| t.id == track_id && !t.canvas_is_auto)
            .and_then(|t| Some((PathBuf::from(t.canvas_path.as_ref()?), PathBuf::from(&t.path))))
    };
    let mirror = {
        let cfg = state.config.lock();
        cfg.canvas_in_music_folder.then(|| cfg.music_canvas_dir()).flatten()
    };
    if let (Some((canvas, song)), Some(dir)) = (own_canvas, mirror) {
        remove_exported_copy(&canvas, &song, &dir);
    }
    state.library.lock().clear_canvas(&track_id);
    state.publish_library()
}

/// Copia todos los Canvas a una carpeta elegida, con nombres que el celu reconoce.
#[tauri::command]
async fn export_canvases_for_phone(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<CanvasExportSummary>, String> {
    let items = state.canvas_pairs(false);
    if items.is_empty() {
        return Err("Todavía no hay canciones con Canvas".to_string());
    }

    let picked = app
        .dialog()
        .file()
        .set_title("Elegí dónde guardar los videos para el celu")
        .blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(None);
    };
    let dest = PathBuf::from(folder.to_string());
    tauri::async_runtime::spawn_blocking(move || export_canvases(&items, &dest))
        .await
        .map_err(|e| format!("Error interno al exportar: {e}"))?
        .map(Some)
        .map_err(|e| format!("{e:#}"))
}

// ======================= Quick Download via Download Any Runtime =======================

/// Una sola descarga a la vez; se libera sola al terminar, también si algo falla.
struct DownloadSlot(Arc<AppState>);

impl DownloadSlot {
    fn take(state: &Arc<AppState>) -> Result<Self, String> {
        if state.downloading.swap(true, Ordering::AcqRel) {
            return Err("Ya hay una descarga en curso".to_string());
        }
        state.download_cancel.reset();
        Ok(Self(state.clone()))
    }
}

impl Drop for DownloadSlot {
    fn drop(&mut self) {
        self.0.downloading.store(false, Ordering::Release);
    }
}

#[tauri::command]
async fn quick_download_track(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: QuickDownloadRequest,
) -> Result<LibrarySnapshot, String> {
    let slot = DownloadSlot::take(state.inner())?;
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _slot = slot;
        let cfg = st.config.lock().clone();
        let outcome = run_quick_download(&request, &cfg, &st.download_cancel, |ev| {
            let _ = app.emit("download-progress", ev);
        })
        .map_err(|e| format!("{e:#}"))?;
        st.library.lock().rescan(&cfg);
        if let Ok(Some(canvas)) = outcome.canvas {
            st.attach_canvas(&outcome.track_id, canvas);
        }
        Ok(st.publish_library())
    })
    .await
    .map_err(|e| format!("Error interno descargando: {e}"))?
}

/// Muestra qué trae una playlist y cuáles de esas canciones ya están en la biblioteca.
#[tauri::command]
async fn inspect_playlist_url(
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<PlaylistInfo, String> {
    let slot = DownloadSlot::take(state.inner())?;
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _slot = slot;
        let mut info =
            inspect_playlist(&url, &st.download_cancel).map_err(|e| format!("{e:#}"))?;
        let lib = st.library.lock();
        for entry in &mut info.entries {
            entry.already_in_library = lib
                .tracks
                .iter()
                .any(|t| t.youtube_id.as_deref() == Some(entry.id.as_str()));
        }
        Ok(info)
    })
    .await
    .map_err(|e| format!("Error interno leyendo la playlist: {e}"))?
}

#[tauri::command]
async fn download_playlist(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: PlaylistDownloadRequest,
) -> Result<PlaylistDownloadSummary, String> {
    let slot = DownloadSlot::take(state.inner())?;
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _slot = slot;
        run_playlist_download(&st, &request, |ev| {
            let _ = app.emit("download-progress", ev);
        })
    })
    .await
    .map_err(|e| format!("Error interno descargando: {e}"))
}

/// Canciones que se bajan a la vez. Con más, YouTube empieza a rechazar descargas.
const PARALLEL_DOWNLOADS: usize = 3;

/// Junta el avance de las canciones que se están bajando en un solo aviso.
struct ProgressBoard {
    total: usize,
    done: usize,
    active: std::collections::BTreeMap<usize, (String, f32)>,
}

impl ProgressBoard {
    fn new(total: usize) -> Self {
        Self { total, done: 0, active: Default::default() }
    }

    fn update(&mut self, i: usize, title: &str, percent: f32) -> DownloadProgressEvent {
        self.active.insert(i, (title.to_string(), percent.clamp(0.0, 100.0)));
        self.event()
    }

    fn finish(&mut self, i: usize) -> DownloadProgressEvent {
        self.active.remove(&i);
        self.done += 1;
        self.event()
    }

    fn event(&self) -> DownloadProgressEvent {
        let partial: f32 = self.active.values().map(|(_, p)| p / 100.0).sum();
        let titles: Vec<&str> = self.active.values().map(|(t, _)| t.as_str()).collect();
        DownloadProgressEvent {
            stage: "playlist".to_string(),
            percent: (self.done as f32 + partial) / self.total.max(1) as f32 * 100.0,
            detail: if titles.is_empty() {
                format!("{} de {} listas", self.done, self.total)
            } else {
                format!("{} de {} listas · Ahora: {}", self.done, self.total, titles.join(" · "))
            },
        }
    }
}

/// Baja una canción de la playlist, o le completa el Canvas si ya estaba.
/// Devuelve su ID en la biblioteca.
fn download_playlist_entry<F>(
    st: &AppState,
    request: &PlaylistDownloadRequest,
    entry: &PlaylistEntry,
    summary: &Mutex<PlaylistDownloadSummary>,
    progress: F,
) -> Option<String>
where
    F: Fn(DownloadProgressEvent),
{
    let cancel = &st.download_cancel;
    let failure = |error: anyhow::Error| PlaylistFailure {
        title: entry.title.clone(),
        error: format!("{error:#}"),
    };
    let cfg = st.config.lock().clone();

    // Si ya la tenés no se baja de nuevo, pero se le agrega el Canvas si le falta
    let existing = st
        .library
        .lock()
        .tracks
        .iter()
        .find(|t| !entry.id.is_empty() && t.youtube_id.as_deref() == Some(entry.id.as_str()))
        .cloned();
    let (track_id, canvas) = if let Some(track) = existing {
        summary.lock().already_there += 1;
        if !request.auto_canvas || track.canvas_path.is_some() {
            return Some(track.id);
        }
        progress(DownloadProgressEvent::new("canvas", 40.0, ""));
        let canvas = download_canvas(&entry.url, &track.id, &CanvasSong::from(&track), cancel);
        (track.id, canvas)
    } else {
        let single = QuickDownloadRequest {
            url: entry.url.clone(),
            format: request.format.clone(),
            auto_canvas: request.auto_canvas,
        };
        match run_quick_download(&single, &cfg, cancel, progress) {
            Ok(outcome) => {
                summary.lock().downloaded += 1;
                st.library.lock().rescan(&cfg);
                (outcome.track_id, outcome.canvas)
            }
            Err(e) => {
                if !cancel.is_cancelled() {
                    summary.lock().failed.push(failure(e));
                }
                return None;
            }
        }
    };

    match canvas {
        Ok(Some(path)) => {
            summary.lock().canvases += 1;
            st.attach_canvas(&track_id, path);
        }
        _ if cancel.is_cancelled() || !request.auto_canvas => {}
        Ok(None) => summary.lock().without_video += 1,
        Err(e) => summary.lock().canvas_failed.push(failure(e)),
    }
    st.emit_library();
    Some(track_id)
}

fn run_playlist_download<F>(
    st: &AppState,
    request: &PlaylistDownloadRequest,
    emit: F,
) -> PlaylistDownloadSummary
where
    F: Fn(DownloadProgressEvent) + Sync,
{
    let cancel = &st.download_cancel;
    let total = request.entries.len();
    let summary = Mutex::new(PlaylistDownloadSummary {
        title: request.title.trim().to_string(),
        total,
        ..Default::default()
    });
    // Cada canción guarda su lugar, para que la playlist quede en el orden original
    let slots: Mutex<Vec<Option<String>>> = Mutex::new(vec![None; total]);
    let board = Mutex::new(ProgressBoard::new(total));
    let next = AtomicUsize::new(0);

    std::thread::scope(|scope| {
        for _ in 0..PARALLEL_DOWNLOADS.min(total) {
            scope.spawn(|| {
                while !cancel.is_cancelled() {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(entry) = request.entries.get(i) else {
                        break;
                    };
                    let progress = |ev: DownloadProgressEvent| {
                        emit(board.lock().update(i, &entry.title, ev.percent));
                    };
                    let track_id = download_playlist_entry(st, request, entry, &summary, progress);
                    slots.lock()[i] = track_id;
                    emit(board.lock().finish(i));
                }
            });
        }
    });
    let mut summary = summary.into_inner();
    let track_ids: Vec<String> = slots.into_inner().into_iter().flatten().collect();
    summary.cancelled = cancel.is_cancelled();

    // Si ya hay una playlist con ese nombre (por ejemplo, se cortó y se vuelve a bajar), la completa
    if request.create_playlist && !track_ids.is_empty() {
        let mut lib = st.library.lock();
        let existing = lib
            .state
            .playlists
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&summary.title))
            .map(|p| p.id.clone());
        let id = existing
            .unwrap_or_else(|| lib.create_playlist(summary.title.clone(), String::new()).id);
        lib.add_tracks_to_playlist(&id, &track_ids);
        summary.playlist_created = true;
    }
    st.emit_library();
    summary
}

#[tauri::command]
async fn cancel_download(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || st.download_cancel.cancel())
        .await
        .map_err(|e| e.to_string())
}

/// Copia a `<música>/Canvas` todo lo que falte. Se usa al activar la opción.
#[tauri::command]
async fn sync_music_canvas_folder(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<CanvasExportSummary>, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || st.sync_music_canvases())
        .await
        .map_err(|e| e.to_string())
}

// ======================= Mini-Player Window, Config & Auto-Updater =======================

#[tauri::command]
fn set_mini_player(app: AppHandle, state: State<'_, Arc<AppState>>, enabled: bool) -> bool {
    let Some(win) = app.get_webview_window("main") else {
        return false;
    };

    if enabled && !state.is_mini_player.load(Ordering::Acquire) {
        if let Ok(outer) = win.inner_size() {
            let scale = win.scale_factor().unwrap_or(1.0);
            *state.saved_window_size.lock() =
                Some((outer.width as f64 / scale, outer.height as f64 / scale));
        }
        let _ = win.unmaximize();
        let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(340.0, 152.0))));
        let _ = win.set_size(Size::Logical(LogicalSize::new(396.0, 174.0)));
        let _ = win.set_always_on_top(true);
        state.is_mini_player.store(true, Ordering::Release);
    } else if !enabled && state.is_mini_player.load(Ordering::Acquire) {
        let _ = win.set_always_on_top(false);
        let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(980.0, 640.0))));
        let (w, h) = state
            .saved_window_size
            .lock()
            .unwrap_or((1360.0, 860.0));
        let _ = win.set_size(Size::Logical(LogicalSize::new(w.max(980.0), h.max(640.0))));
        state.is_mini_player.store(false, Ordering::Release);
    }

    state.is_mini_player.load(Ordering::Acquire)
}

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
    Ok(state.library_snapshot())
}

#[tauri::command]
fn get_config(state: State<'_, Arc<AppState>>) -> AppConfig {
    state.config.lock().clone()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_preferences(
    state: State<'_, Arc<AppState>>,
    auto_match_canvas_by_id: Option<bool>,
    canvas_in_music_folder: Option<bool>,
    sync_download_any_folder: Option<bool>,
    show_canvas_panel: Option<bool>,
    ui_theme: Option<String>,
    ui_layout: Option<String>,
    ui_palette: Option<String>,
    auto_check_updates: Option<bool>,
    minimize_to_tray: Option<bool>,
    discord_rpc_enabled: Option<bool>,
) -> LibrarySnapshot {
    let mut needs_rescan = false;
    {
        let mut cfg = state.config.lock();
        if let Some(v) = auto_match_canvas_by_id {
            cfg.auto_match_canvas_by_id = v;
            needs_rescan = true;
        }
        if let Some(v) = canvas_in_music_folder {
            cfg.canvas_in_music_folder = v;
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
                "spotify" | "apple-glass" | "tidal-hifi" | "canvas-focus" | "vinyl-retro"
            )
        {
            cfg.ui_theme = theme;
        }
        if let Some(layout) = ui_layout
            && is_valid_ui_layout(&layout)
        {
            cfg.ui_layout = layout;
        }
        if let Some(palette) = ui_palette
            && is_valid_ui_palette(&palette)
        {
            cfg.ui_palette = palette;
        }
        if let Some(v) = auto_check_updates {
            cfg.auto_check_updates = v;
        }
        if let Some(v) = minimize_to_tray {
            cfg.minimize_to_tray = v;
        }
        if let Some(v) = discord_rpc_enabled {
            cfg.discord_rpc_enabled = v;
            state.discord_rpc.set_enabled(v);
            if v {
                let snap = state
                    .engine
                    .lock()
                    .as_ref()
                    .map(|e| (e.is_playing_fast(), e.snapshot().position_secs));
                if let Some((playing, pos)) = snap {
                    state.sync_discord(playing, pos);
                }
            }
        }
        cfg.save();
    }
    let cfg = state.config.lock().clone();
    if needs_rescan {
        state.library.lock().rescan(&cfg);
        state.rebuild_watcher();
    }
    state.library_snapshot()
}

#[tauri::command]
async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(updater::check_for_updates)
        .await
        .map_err(|e| format!("Error interno buscando actualizaciones: {e}"))?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    download_url: String,
) -> Result<(), String> {
    let emit_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        updater::download_and_install_update(&download_url, |ev| {
            let _ = emit_handle.emit("update-progress", ev);
        })
    })
    .await
    .map_err(|e| format!("Error interno instalando actualización: {e}"))?
    .map_err(|e| format!("{e:#}"))?;

    state.quitting.store(true, Ordering::Release);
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

// ======================= Custom Media Protocol (Covers, Custom Art & Range-Streaming Canvas) =======================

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
    } else if let Some(raw_art) = path.strip_prefix("/art/") {
        let decoded = percent_decode_str(raw_art.trim_matches('/')).decode_utf8_lossy();
        if let Some(file_name) = Path::new(decoded.as_ref()).file_name() {
            let full = AppConfig::custom_art_dir().join(file_name);
            if full.is_file() {
                return serve_file_with_range(&full, range_header);
            }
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

// ======================= Steam-Style Custom Tray Menu & System Tray =======================

#[derive(serde::Serialize)]
struct TrayMenuTrackItem {
    id: String,
    title: String,
    artist: String,
    album: String,
    codec: String,
    cover_url: Option<String>,
}

#[derive(serde::Serialize)]
struct TrayMenuPayload {
    current_track: Option<TrayMenuTrackItem>,
    is_playing: bool,
    position_secs: f64,
    duration_secs: f64,
    shuffle: bool,
    repeat_mode: RepeatMode,
    pinned: bool,
    recent_tracks: Vec<TrayMenuTrackItem>,
    ui_palette: String,
    media_base_url: String,
}

fn track_to_tray_item(t: &Track) -> TrayMenuTrackItem {
    TrayMenuTrackItem {
        id: t.id.clone(),
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        codec: t.codec.clone(),
        cover_url: t.cover_url.clone(),
    }
}

#[tauri::command]
fn get_tray_menu_data(state: State<'_, Arc<AppState>>) -> TrayMenuPayload {
    let (is_playing, position_secs, duration_secs) = state
        .engine
        .lock()
        .as_ref()
        .map(|e| {
            let s = e.snapshot();
            (s.is_playing, s.position_secs, s.duration_secs)
        })
        .unwrap_or((false, 0.0, 0.0));
    let (cur_id, shuffle, repeat_mode) = {
        let q = state.queue.lock();
        (
            q.current_index.and_then(|i| q.track_ids.get(i)).cloned(),
            q.shuffle,
            q.repeat_mode,
        )
    };
    let ui_palette = state.config.lock().ui_palette.clone();
    let pinned = state.tray_pinned.load(Ordering::Acquire);

    let (current_track, fallback_dur, recent) = {
        let lib = state.library.lock();
        let cur_t = cur_id.as_deref().and_then(|cid| lib.get_track(cid));
        let dur = cur_t.map(|t| t.duration_secs).unwrap_or(0.0);
        (cur_t.map(track_to_tray_item), dur, lib.recent_tracks(5))
    };

    TrayMenuPayload {
        current_track,
        is_playing,
        position_secs,
        duration_secs: if duration_secs > 0.0 { duration_secs } else { fallback_dur },
        shuffle,
        repeat_mode,
        pinned,
        recent_tracks: recent.iter().map(track_to_tray_item).collect(),
        ui_palette,
        media_base_url: AppState::media_base_url().to_string(),
    }
}

#[tauri::command]
fn set_tray_pinned(state: State<'_, Arc<AppState>>, pinned: bool) -> bool {
    state.tray_pinned.store(pinned, Ordering::Release);
    pinned
}

#[tauri::command]
fn tray_menu_action(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: String,
    track_id: Option<String>,
) {
    let keep_open = matches!(
        action.as_str(),
        "toggle" | "next" | "prev" | "shuffle" | "repeat" | "play_track"
    );
    if !keep_open
        && (!state.tray_pinned.load(Ordering::Acquire) || action == "hide" || action == "quit")
        && let Some(menu_win) = app.get_webview_window("tray-menu")
    {
        if action == "hide" {
            state.tray_pinned.store(false, Ordering::Release);
        }
        let _ = menu_win.hide();
    }

    match action.as_str() {
        "hide" => {}
        "play_track" => {
            if let Some(tid) = track_id {
                state.play_track_by_id_now(&tid);
                let _ = app.emit("tray-menu-refresh", ());
            }
        }
        "toggle" => {
            state.toggle_play_pause_inner();
            let _ = app.emit("tray-menu-refresh", ());
        }
        "next" => {
            state.advance_track(false);
            let _ = app.emit("tray-menu-refresh", ());
        }
        "prev" => {
            state.previous_track();
            let _ = app.emit("tray-menu-refresh", ());
        }
        "shuffle" => {
            let next_val = {
                let mut q = state.queue.lock();
                q.shuffle = !q.shuffle;
                q.shuffle
            };
            {
                let mut cfg = state.config.lock();
                cfg.shuffle = next_val;
                cfg.save();
            }
            state.emit_playback();
            let _ = app.emit("tray-menu-refresh", ());
        }
        "repeat" => {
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
            state.emit_playback();
            let _ = app.emit("tray-menu-refresh", ());
        }
        "nav_home" => state.handle_external_command(&app, "action:home"),
        "nav_songs" => state.handle_external_command(&app, "action:songs"),
        "nav_liked" => state.handle_external_command(&app, "action:liked"),
        "nav_stats" => state.handle_external_command(&app, "action:stats"),
        "nav_settings" => state.handle_external_command(&app, "action:settings"),
        "open_vinyl" => state.handle_external_command(&app, "action:vinyl"),
        "toggle_mini" => state.handle_external_command(&app, "action:mini"),
        "quit" => {
            state.quitting.store(true, Ordering::Release);
            state.discord_rpc.clear();
            app.exit(0);
        }
        _ => {}
    }
}

fn toggle_custom_tray_menu(app: &AppHandle, state: &Arc<AppState>, cursor: PhysicalPosition<f64>) {
    // Lazily create the Media Flyout / Steam menu WebView2 window on first right-click!
    let menu_win = match app.get_webview_window("tray-menu") {
        Some(win) => win,
        None => {
            let Ok(created) = WebviewWindowBuilder::new(
                app,
                "tray-menu",
                WebviewUrl::App("tray-menu.html".into()),
            )
            .title("Play Any · Reproductor multimedia")
            .inner_size(364.0, 382.0)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .shadow(true)
            .build()
            else {
                return;
            };
            created
        }
    };

    if menu_win.is_visible().unwrap_or(false) && !state.tray_pinned.load(Ordering::Acquire) {
        let _ = menu_win.hide();
        return;
    }

    let logical_w = 364.0;
    let logical_h = 382.0;

    let monitor = app
        .monitor_from_point(cursor.x, cursor.y)
        .ok()
        .flatten()
        .or_else(|| menu_win.current_monitor().ok().flatten());

    let scale = monitor
        .as_ref()
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);
    let w_px = (logical_w * scale).round() as i32;
    let h_px = (logical_h * scale).round() as i32;
    let cx = cursor.x.round() as i32;
    let cy = cursor.y.round() as i32;

    let (x, y) = if let Some(mon) = monitor {
        let mx = mon.position().x;
        let my = mon.position().y;
        let mw = mon.size().width as i32;
        let mh = mon.size().height as i32;
        let margin = (8.0 * scale).round() as i32;

        let raw_x = cx - w_px + (32.0 * scale).round() as i32;
        let clamped_x = raw_x.clamp(mx + margin, (mx + mw - w_px - margin).max(mx + margin));

        // Open upward above the tray icon just like Steam; flip downward if tray is at top edge
        let above_y = cy - h_px - (10.0 * scale).round() as i32;
        let raw_y = if above_y >= my + margin {
            above_y
        } else {
            cy + (10.0 * scale).round() as i32
        };
        let clamped_y = raw_y.clamp(my + margin, (my + mh - h_px - margin).max(my + margin));
        (clamped_x, clamped_y)
    } else {
        ((cx - w_px).max(8), (cy - h_px).max(8))
    };

    let _ = menu_win.set_size(Size::Logical(LogicalSize::new(logical_w, logical_h)));
    let _ = menu_win.set_position(PhysicalPosition::new(x, y));
    let _ = app.emit("tray-menu-refresh", ());
    let _ = menu_win.show();
    webview_power::sync(app);
    let _ = menu_win.set_focus();
}

fn setup_system_tray(app: &tauri::App, state: &Arc<AppState>) -> tauri::Result<()> {
    let click_state = Arc::downgrade(state);
    let mut builder = TrayIconBuilder::with_id("play-any-tray")
        .tooltip(if flavor::IS_TEST_BUILD {
            "Play Any (prueba)"
        } else {
            "Play Any · Opus & FLAC"
        })
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |tray, event| {
            let app_handle = tray.app_handle();
            match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => {
                    if let Some(menu_win) = app_handle.get_webview_window("tray-menu") {
                        let _ = menu_win.hide();
                    }
                    AppState::show_main_window(app_handle);
                }
                TrayIconEvent::Click {
                    button: MouseButton::Right,
                    button_state: MouseButtonState::Up,
                    position,
                    ..
                } => {
                    if let Some(st) = click_state.upgrade() {
                        toggle_custom_tray_menu(app_handle, &st, position);
                    }
                }
                _ => {}
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

// ======================= App Entry Point =======================

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    flavor::prepare_data();
    updater::cleanup_old_backup();

    let state = Arc::new(AppState::new());
    let protocol_state = Arc::clone(&state);
    let setup_state = Arc::clone(&state);
    let win_event_state = Arc::clone(&state);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .register_uri_scheme_protocol("media", move |_ctx, request| {
            handle_media_request(&protocol_state, &request)
        })
        .on_window_event(move |window, event| {
            if window.label() == "tray-menu" {
                match event {
                    WindowEvent::Focused(false) => {
                        if !win_event_state.tray_pinned.load(Ordering::Acquire) {
                            let _ = window.hide();
                        }
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        win_event_state.tray_pinned.store(false, Ordering::Release);
                        let _ = window.hide();
                    }
                    _ => {}
                }
                return;
            }
            match event {
                WindowEvent::Resized(_) => webview_power::sync(window.app_handle()),
                WindowEvent::Focused(focused) => {
                    webview_power::sync(window.app_handle());
                    let _ = window.emit("window-power-state", *focused);
                    if *focused {
                        win_event_state.emit_playback_tick_light(true, false);
                    }
                }
                WindowEvent::CloseRequested { api, .. } => {
                    let hide_to_tray = win_event_state.config.lock().minimize_to_tray
                        && !win_event_state.quitting.load(Ordering::Acquire);
                    if hide_to_tray {
                        api.prevent_close();
                        let _ = window.emit("window-power-state", false);
                        let _ = window.hide();
                        webview_power::sync(window.app_handle());
                    } else {
                        win_event_state.quitting.store(true, Ordering::Release);
                        win_event_state.discord_rpc.clear();
                        window.app_handle().exit(0);
                    }
                }
                _ => {}
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            *setup_state.app_handle.lock() = Some(handle.clone());

            let _ = setup_system_tray(app, &setup_state);
            setup_state.refresh_jump_list();

            // Listen for Jump List / second-launch IPC commands
            let ipc_state = Arc::downgrade(&setup_state);
            let ipc_handle = handle.clone();
            jump_list::start_ipc_server(move |cmd| {
                if let Some(st) = ipc_state.upgrade() {
                    st.handle_external_command(&ipc_handle, &cmd);
                }
            });

            // Handle cold-start Jump List CLI arguments (e.g. launched directly via Taskbar Jump List)
            if let Some(cli_cmd) = jump_list::parse_cli_command() {
                let startup_state = Arc::downgrade(&setup_state);
                let startup_handle = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(650));
                    if let Some(st) = startup_state.upgrade() {
                        st.handle_external_command(&startup_handle, &cli_cmd);
                    }
                });
            }

            let init_opts = {
                let cfg = setup_state.config.lock();
                EngineInitOptions {
                    volume: cfg.volume,
                    muted: cfg.muted,
                    eq_enabled: cfg.eq_enabled,
                    eq_bands: cfg.eq_bands,
                    loudness_normalize: cfg.loudness_normalize,
                    crossfade_secs: cfg.crossfade_secs,
                    cut_log_path: Some(AppConfig::data_dir().join("registro-audio.jsonl")),
                }
            };
            let ended_state = Arc::downgrade(&setup_state);
            match AudioEngine::new(init_opts, move || {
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

            let tb_state = Arc::downgrade(&setup_state);
            let tb = TaskbarThumbToolbar::init(hwnd, move |action| {
                let Some(st) = tb_state.upgrade() else {
                    return;
                };
                match action {
                    ThumbAction::Previous => {
                        st.previous_track();
                    }
                    ThumbAction::TogglePlayPause => {
                        st.toggle_play_pause_inner();
                    }
                    ThumbAction::Next => {
                        st.advance_track(false);
                    }
                }
            });
            *setup_state.taskbar_thumb.lock() = tb;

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
                        st.sync_discord(playing, pos);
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
                        st.sync_discord(false, pos);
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
                        st.sync_discord(playing, target);
                        st.emit_playback();
                    }
                    MediaControlEvent::Stop => {
                        if let Some(ref eng) = *st.engine.lock() {
                            eng.stop();
                        }
                        if let Some(ref mut mc) = *st.media_controls.lock() {
                            mc.set_stopped();
                        }
                        st.discord_rpc.clear();
                        st.emit_playback();
                    }
                    _ => {}
                }
            });
            *setup_state.media_controls.lock() = controls;

            let tick_state = Arc::downgrade(&setup_state);
            std::thread::Builder::new()
                .name("play-any-ticker".to_string())
                .spawn(move || {
                    let mut ms_since_smtc: u64 = 0;
                    loop {
                        let Some(st) = tick_state.upgrade() else {
                            break;
                        };
                        let app = st.app_handle.lock().clone();
                        if let Some(app) = app {
                            webview_power::sync(&app);
                        }
                        let playing = st
                            .engine
                            .lock()
                            .as_ref()
                            .is_some_and(|e| e.is_playing_fast());
                        if playing {
                            let main_vis = webview_power::main_shown();
                            let tray_vis = webview_power::tray_menu_shown();
                            let focused = webview_power::main_in_front();
                            let mini = st.is_mini_player.load(Ordering::Acquire);

                            // Adaptive power-saving interval:
                            // - Hidden / minimized to tray: 0 UI ticks, 500ms sleep (SMTC only)
                            // - Focused / Mini-Player / Tray Flyout visible: 250ms (4 Hz)
                            // - Visible unfocused (behind a game / 2nd monitor): 1000ms (1 Hz)
                            let sleep_ms: u64 = if !main_vis && !tray_vis {
                                500
                            } else if (main_vis && (focused || mini)) || tray_vis {
                                250
                            } else {
                                1000
                            };

                            let pos = if main_vis || tray_vis {
                                st.emit_playback_tick_light(main_vis, tray_vis)
                            } else {
                                st.engine
                                    .lock()
                                    .as_ref()
                                    .map(|e| e.snapshot().position_secs)
                                    .unwrap_or(0.0)
                            };

                            ms_since_smtc += sleep_ms;
                            if ms_since_smtc >= 2000 {
                                ms_since_smtc = 0;
                                if let Some(ref mut mc) = *st.media_controls.lock() {
                                    mc.update_playback(true, pos);
                                }
                            }
                            drop(st);
                            std::thread::sleep(Duration::from_millis(sleep_ms));
                        } else {
                            ms_since_smtc = 0;
                            drop(st);
                            std::thread::sleep(Duration::from_millis(500));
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
            set_audio_dsp,
            add_to_queue,
            add_tracks_to_queue,
            play_next_in_queue,
            remove_from_queue,
            reorder_queue,
            get_playback_status,
            toggle_like,
            set_like_batch,
            update_track_metadata,
            create_playlist,
            delete_playlist,
            rename_playlist,
            add_track_to_playlist,
            add_tracks_to_playlist,
            remove_track_from_playlist,
            remove_tracks_from_playlist,
            reorder_playlist_tracks,
            pick_playlist_cover,
            clear_playlist_cover,
            pick_artist_cover,
            clear_artist_cover,
            pick_track_cover,
            clear_track_cover,
            pick_canvas_video,
            probe_canvas_video,
            trim_and_set_canvas,
            attach_canvas_direct_cmd,
            clear_track_canvas,
            export_canvases_for_phone,
            quick_download_track,
            inspect_playlist_url,
            download_playlist,
            cancel_download,
            sync_music_canvas_folder,
            set_mini_player,
            set_download_any_format,
            get_config,
            update_preferences,
            check_for_updates,
            install_update,
            get_tray_menu_data,
            set_tray_pinned,
            tray_menu_action,
            open_in_explorer,
            open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("Error al ejecutar Play Any");
}

#[cfg(test)]
mod playlist_tests {
    use super::*;

    #[test]
    fn progress_adds_up_the_songs_in_flight() {
        let mut board = ProgressBoard::new(4);
        board.update(0, "Uno", 50.0);
        let ev = board.update(1, "Dos", 50.0);
        assert_eq!(ev.percent, 25.0);
        assert_eq!(ev.detail, "0 de 4 listas · Ahora: Uno · Dos");
        board.finish(1);
        let ev = board.finish(0);
        assert_eq!((ev.percent, ev.detail.as_str()), (50.0, "2 de 4 listas"));
    }
}
