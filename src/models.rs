use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibrarySnapshot {
    pub tracks: Vec<Track>,
    pub artists: Vec<ArtistSummary>,
    pub albums: Vec<AlbumSummary>,
    pub playlists: Vec<Playlist>,
    pub folders: Vec<String>,
    pub download_any_detected: bool,
    pub download_any_output_dir: Option<String>,
    pub download_any_audio_format: Option<String>,
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    pub media_base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackStatus {
    pub track_id: Option<String>,
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub queue: Vec<String>,
    pub queue_index: Option<usize>,
    pub rms_left: f32,
    pub rms_right: f32,
    pub sample_rate: u32,
    pub codec_active: Option<String>,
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
