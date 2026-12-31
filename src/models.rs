use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub path: String,
    pub file_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub duration_secs: f64,
    pub codec: String,
    pub extension: String,
    pub quality_badge: String,
    pub is_lossless: bool,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub file_size_bytes: u64,
    pub modified_unix: u64,
    pub has_cover: bool,
    #[serde(default)]
    pub has_custom_cover: bool,
    pub cover_url: Option<String>,
    pub youtube_id: Option<String>,
    pub canvas_path: Option<String>,
    pub canvas_url: Option<String>,
    pub canvas_is_auto: bool,
    pub liked: bool,
    pub play_count: u32,
    pub last_played_unix: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistSummary {
    pub name: String,
    pub track_count: usize,
    pub album_count: usize,
    pub cover_url: Option<String>,
    pub has_custom_cover: bool,
    pub formats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumSummary {
    pub name: String,
    pub artist: String,
    pub year: Option<u32>,
    pub track_count: usize,
    pub total_duration_secs: f64,
    pub cover_url: Option<String>,
    pub has_lossless: bool,
    pub formats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: String,
    pub track_ids: Vec<String>,
    pub created_at_unix: u64,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub collage_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibrarySnapshot {
    pub tracks: Vec<Track>,
    pub artists: Vec<ArtistSummary>,
    pub albums: Vec<AlbumSummary>,
    pub playlists: Vec<Playlist>,
    pub folders: Vec<String>,
    pub download_any_detected: bool,
    pub download_any_running: bool,
    pub download_any_output_dir: Option<String>,
    pub download_any_audio_format: Option<String>,
    pub preferred_download_any_format: Option<String>,
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    pub ytdlp_available: bool,
    pub media_base_url: String,
    pub app_version: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaybackStatus {
    pub seq: u64,
    pub track_id: Option<String>,
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    /// Falta en los avisos periódicos, que solo actualizan la posición.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue: Option<Vec<String>>,
    pub queue_index: Option<usize>,
    pub rms_left: f32,
    pub rms_right: f32,
    pub sample_rate: u32,
    pub codec_active: Option<String>,
    /// Si la ventana principal es la que se está usando.
    pub window_in_front: bool,
}

/// Ajustes del Estudio de Audio.
#[derive(Debug, Clone, Deserialize)]
pub struct AudioSettings {
    pub eq_enabled: bool,
    pub eq_preset: String,
    pub eq_bands: [f32; 10],
    pub loudness_normalize: bool,
    pub crossfade_secs: u8,
    pub skip_silence: bool,
}

/// Preferencias que cambian; lo que falta queda como estaba.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PreferencesPatch {
    pub auto_match_canvas_by_id: Option<bool>,
    pub canvas_in_music_folder: Option<bool>,
    pub sync_download_any_folder: Option<bool>,
    pub show_canvas_panel: Option<bool>,
    pub ui_layout: Option<String>,
    pub ui_palette: Option<String>,
    pub auto_check_updates: Option<bool>,
    pub minimize_to_tray: Option<bool>,
    pub discord_rpc_enabled: Option<bool>,
    pub online_lyrics: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanvasTrimRequest {
    pub track_id: String,
    pub source_video_path: String,
    pub start_secs: f64,
    pub duration_secs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoProbeInfo {
    pub path: String,
    pub file_name: String,
    pub duration_secs: f64,
    pub is_gif: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_size_bytes: Option<u64>,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub percent: f32,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickDownloadRequest {
    pub url: String,
    /// "opus" | "flac" | "m4a" | "mp3"
    pub format: String,
    pub auto_canvas: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgressEvent {
    pub stage: String,
    pub percent: f32,
    pub detail: String,
}

impl DownloadProgressEvent {
    pub fn new(stage: &str, percent: f32, detail: impl Into<String>) -> Self {
        Self { stage: stage.to_string(), percent, detail: detail.into() }
    }
}

/// Una canción de una playlist, tal como la informa yt-dlp antes de descargarla.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    /// Ya está en la biblioteca (mismo ID de YouTube).
    #[serde(default)]
    pub already_in_library: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaylistInfo {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
    /// Videos privados o borrados, que no se pueden descargar.
    pub unavailable: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistDownloadRequest {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
    pub format: String,
    pub auto_canvas: bool,
    pub create_playlist: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaylistDownloadSummary {
    pub title: String,
    pub total: usize,
    pub downloaded: usize,
    pub already_there: usize,
    pub canvases: usize,
    /// Canciones a las que se les buscó videoclip y no se encontró uno confiable.
    pub without_video: usize,
    pub failed: Vec<PlaylistFailure>,
    /// Canciones que quedaron bien, pero cuyo video no se pudo bajar.
    pub canvas_failed: Vec<PlaylistFailure>,
    pub cancelled: bool,
    /// YouTube frenó las descargas y se cortó para no insistir.
    pub rate_limited: bool,
    /// Canciones que no se llegaron a intentar.
    pub pending: usize,
    pub playlist_created: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaylistFailure {
    pub title: String,
    pub error: String,
}

/// Resultado de exportar los Canvas para el celu.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CanvasExportSummary {
    pub copied: usize,
    pub already_there: usize,
    pub failed: usize,
    pub total_bytes: u64,
}
