use crate::canvas::{VideoIndex, is_video_extension, remove_cached_canvas};
use crate::config::{AppConfig, detect_download_any, find_ffmpeg_binary, is_download_any_running};
use crate::library::metadata::{find_cached_cover, is_supported_audio_extension, read_track_metadata};
use crate::models::{AlbumSummary, ArtistSummary, LibrarySnapshot, Playlist, Track};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistentLibraryState {
    pub liked_track_ids: HashSet<String>,
    pub playlists: Vec<Playlist>,
    pub play_counts: HashMap<String, u32>,
    pub last_played: HashMap<String, u64>,
    /// Manual or trimmed canvas paths keyed by track_id.
    pub custom_canvases: HashMap<String, String>,
    /// Tracks where the user explicitly removed an auto-detected canvas.
    pub disabled_auto_canvases: HashSet<String>,
    /// Optional metadata overrides edited inside Play Any (title, artist, album).
    pub metadata_overrides: HashMap<String, TrackMetadataOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackMetadataOverride {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

impl PersistentLibraryState {
    pub fn load() -> Self {
        let path = AppConfig::state_path();
        match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let path = AppConfig::state_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

/// Persistent incremental track metadata cache keyed by lowercase file path,
/// skipping Lofty re-parsing on unchanged files for near-instant startups & rescans.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct TrackMetadataCache {
    version: u32,
    entries: HashMap<String, Track>,
}

const CACHE_VERSION: u32 = 2;

impl TrackMetadataCache {
    fn load() -> Self {
        let path = AppConfig::metadata_cache_path();
        match fs::read_to_string(&path) {
            Ok(content) => {
                let parsed: Self = serde_json::from_str(&content).unwrap_or_default();
                if parsed.version == CACHE_VERSION {
                    parsed
                } else {
                    Self {
                        version: CACHE_VERSION,
                        entries: HashMap::new(),
                    }
                }
            }
            Err(_) => Self {
                version: CACHE_VERSION,
                entries: HashMap::new(),
            },
        }
    }

    fn save(&self) {
        let path = AppConfig::metadata_cache_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(self) {
            let _ = fs::write(path, json);
        }
    }
}

pub struct LibraryStore {
    pub tracks: Vec<Track>,
    pub state: PersistentLibraryState,
    pub track_index: HashMap<String, usize>,
    metadata_cache: TrackMetadataCache,
}

impl Default for LibraryStore {
    fn default() -> Self {
        Self::new()
    }
}

impl LibraryStore {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            state: PersistentLibraryState::load(),
            track_index: HashMap::new(),
            metadata_cache: TrackMetadataCache::load(),
        }
    }

    pub fn rescan(&mut self, config: &AppConfig) {
        let mut discovered_audio: Vec<(PathBuf, String, u64, u64)> = Vec::new();
        let mut video_index = VideoIndex::default();
        let mut seen_paths: HashSet<String> = HashSet::new();

        for folder in &config.folders {
            let root = Path::new(folder);
            if !root.is_dir() {
                continue;
            }
            for entry in WalkDir::new(root)
                .follow_links(true)
                .max_depth(6)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.into_path();
                let Some(ext) = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                else {
                    continue;
                };

                if is_supported_audio_extension(&ext) {
                    let key = path.to_string_lossy().to_lowercase();
                    if seen_paths.insert(key.clone())
                        && let Ok(meta) = fs::metadata(&path)
                        && meta.len() >= 512
                    {
                        let mtime = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        discovered_audio.push((path, key, meta.len(), mtime));
                    }
                } else if is_video_extension(&ext) {
                    video_index.insert(path);
                }
            }
        }

        let mut cache_dirty = false;
        let mut next_cache_entries: HashMap<String, Track> =
            HashMap::with_capacity(discovered_audio.len());
        let mut tracks: Vec<Track> = Vec::with_capacity(discovered_audio.len());

        for (path, key, size_bytes, mtime) in discovered_audio {
            let base_track = if let Some(cached) = self.metadata_cache.entries.get(&key)
                && cached.file_size_bytes == size_bytes
                && cached.modified_unix == mtime
                && (!cached.has_cover || find_cached_cover(&cached.id).is_some())
            {
                Some(cached.clone())
            } else {
                cache_dirty = true;
                read_track_metadata(&path)
            };

            if let Some(base) = base_track {
                next_cache_entries.insert(key, base.clone());
                tracks.push(base);
            }
        }

        if next_cache_entries.len() != self.metadata_cache.entries.len() {
            cache_dirty = true;
        }
        if cache_dirty {
            self.metadata_cache.version = CACHE_VERSION;
            self.metadata_cache.entries = next_cache_entries;
            self.metadata_cache.save();
        }

        for track in &mut tracks {
            // Apply metadata overrides if any
            if let Some(ov) = self.state.metadata_overrides.get(&track.id) {
                if let Some(ref t) = ov.title
                    && !t.trim().is_empty()
                {
                    track.title = t.trim().to_string();
                }
                if let Some(ref a) = ov.artist
                    && !a.trim().is_empty()
                {
                    track.artist = a.trim().to_string();
                }
                if let Some(ref al) = ov.album
                    && !al.trim().is_empty()
                {
                    track.album = al.trim().to_string();
                }
            }

            track.liked = self.state.liked_track_ids.contains(&track.id);
            track.play_count = self.state.play_counts.get(&track.id).copied().unwrap_or(0);
            track.last_played_unix = self.state.last_played.get(&track.id).copied();

            // Resolve Canvas (manual/trimmed takes priority, then auto-match by YouTube ID or stem)
            if let Some(custom_path) = self.state.custom_canvases.get(&track.id)
                && Path::new(custom_path).is_file()
            {
                let v = file_mtime_secs(Path::new(custom_path));
                track.canvas_path = Some(custom_path.clone());
                track.canvas_url = Some(format!("/canvas/{}?v={v}", track.id));
                track.canvas_is_auto = false;
            } else if config.auto_match_canvas_by_id
                && !self.state.disabled_auto_canvases.contains(&track.id)
            {
                let stem = Path::new(&track.path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                if let Some(auto_video) =
                    video_index.match_for_track(track.youtube_id.as_deref(), stem)
                {
                    let v = file_mtime_secs(&auto_video);
                    track.canvas_path = Some(auto_video.to_string_lossy().to_string());
                    track.canvas_url = Some(format!("/canvas/{}?v={v}", track.id));
                    track.canvas_is_auto = true;
                }
            } else {
                track.canvas_path = None;
                track.canvas_url = None;
                track.canvas_is_auto = false;
            }
        }

        // Default order: newest downloaded first
        tracks.sort_by(|a, b| {
            b.modified_unix
                .cmp(&a.modified_unix)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });

        self.track_index.clear();
        for (idx, t) in tracks.iter().enumerate() {
            self.track_index.insert(t.id.clone(), idx);
        }
        self.tracks = tracks;
    }

    pub fn get_track(&self, id: &str) -> Option<&Track> {
        self.track_index.get(id).and_then(|&i| self.tracks.get(i))
    }

    pub fn get_track_mut(&mut self, id: &str) -> Option<&mut Track> {
        self.track_index
            .get(id)
            .copied()
            .and_then(|i| self.tracks.get_mut(i))
    }

    pub fn toggle_like(&mut self, track_id: &str) -> bool {
        let now_liked = if self.state.liked_track_ids.contains(track_id) {
            self.state.liked_track_ids.remove(track_id);
            false
        } else {
            self.state.liked_track_ids.insert(track_id.to_string());
            true
        };
        if let Some(t) = self.get_track_mut(track_id) {
            t.liked = now_liked;
        }
        self.state.save();
        now_liked
    }

    pub fn record_play(&mut self, track_id: &str) {
        let now = now_unix();
        let count = self
            .state
            .play_counts
            .entry(track_id.to_string())
            .or_insert(0);
        *count += 1;
        let updated_count = *count;
        self.state.last_played.insert(track_id.to_string(), now);
        if let Some(t) = self.get_track_mut(track_id) {
            t.play_count = updated_count;
            t.last_played_unix = Some(now);
        }
        self.state.save();
    }

    pub fn set_custom_canvas(&mut self, track_id: &str, canvas_path: PathBuf) {
        let path_str = canvas_path.to_string_lossy().to_string();
        let v = file_mtime_secs(&canvas_path);
        self.state
            .custom_canvases
            .insert(track_id.to_string(), path_str.clone());
        self.state.disabled_auto_canvases.remove(track_id);
        if let Some(t) = self.get_track_mut(track_id) {
            t.canvas_path = Some(path_str);
            t.canvas_url = Some(format!("/canvas/{track_id}?v={v}"));
            t.canvas_is_auto = false;
        }
        self.state.save();
    }

    pub fn clear_canvas(&mut self, track_id: &str) {
        self.state.custom_canvases.remove(track_id);
        self.state
            .disabled_auto_canvases
            .insert(track_id.to_string());
        remove_cached_canvas(track_id);
        if let Some(t) = self.get_track_mut(track_id) {
            t.canvas_path = None;
            t.canvas_url = None;
            t.canvas_is_auto = false;
        }
        self.state.save();
    }

    pub fn update_track_metadata(
        &mut self,
        track_id: &str,
        title: Option<String>,
        artist: Option<String>,
        album: Option<String>,
    ) {
        let ov = TrackMetadataOverride {
            title: title.clone(),
            artist: artist.clone(),
            album: album.clone(),
        };
        self.state
            .metadata_overrides
            .insert(track_id.to_string(), ov);
        if let Some(t) = self.get_track_mut(track_id) {
            if let Some(val) = title
                && !val.trim().is_empty()
            {
                t.title = val.trim().to_string();
            }
            if let Some(val) = artist
                && !val.trim().is_empty()
            {
                t.artist = val.trim().to_string();
            }
            if let Some(val) = album
                && !val.trim().is_empty()
            {
                t.album = val.trim().to_string();
            }
        }
        self.state.save();
    }

    pub fn create_playlist(&mut self, name: String, description: String) -> Playlist {
        let id = format!("pl-{}", now_unix_millis());
        let playlist = Playlist {
            id,
            name: name.trim().to_string(),
            description: description.trim().to_string(),
            track_ids: Vec::new(),
            created_at_unix: now_unix(),
        };
        self.state.playlists.push(playlist.clone());
        self.state.save();
        playlist
    }

    pub fn delete_playlist(&mut self, playlist_id: &str) {
        self.state.playlists.retain(|p| p.id != playlist_id);
        self.state.save();
    }

    pub fn rename_playlist(&mut self, playlist_id: &str, name: String, description: String) {
        if let Some(p) = self
            .state
            .playlists
            .iter_mut()
            .find(|p| p.id == playlist_id)
        {
            if !name.trim().is_empty() {
                p.name = name.trim().to_string();
            }
            p.description = description.trim().to_string();
            self.state.save();
        }
    }

    pub fn add_track_to_playlist(&mut self, playlist_id: &str, track_id: &str) {
        if let Some(p) = self
            .state
            .playlists
            .iter_mut()
            .find(|p| p.id == playlist_id)
            && !p.track_ids.iter().any(|id| id == track_id)
        {
            p.track_ids.push(track_id.to_string());
            self.state.save();
        }
    }

    pub fn remove_track_from_playlist(&mut self, playlist_id: &str, track_id: &str) {
        if let Some(p) = self
            .state
            .playlists
            .iter_mut()
            .find(|p| p.id == playlist_id)
        {
            p.track_ids.retain(|id| id != track_id);
            self.state.save();
        }
    }

    pub fn snapshot(&self, config: &AppConfig, media_base_url: &str) -> LibrarySnapshot {
        #[derive(Default)]
        struct ArtistAcc {
            track_count: usize,
            albums: BTreeSet<String>,
            cover_url: Option<String>,
            formats: BTreeSet<String>,
        }
        #[derive(Default)]
        struct AlbumAcc {
            year: Option<u32>,
            track_count: usize,
            total_duration_secs: f64,
            cover_url: Option<String>,
            has_lossless: bool,
            formats: BTreeSet<String>,
        }

        let mut artist_map: BTreeMap<String, ArtistAcc> = BTreeMap::new();
        let mut album_map: BTreeMap<(String, String), AlbumAcc> = BTreeMap::new();

        for t in &self.tracks {
            let a_entry = artist_map.entry(t.artist.clone()).or_default();
            a_entry.track_count += 1;
            a_entry.albums.insert(t.album.clone());
            if a_entry.cover_url.is_none() && t.cover_url.is_some() {
                a_entry.cover_url = t.cover_url.clone();
            }
            a_entry.formats.insert(t.codec.clone());

            let album_artist = t.album_artist.clone().unwrap_or_else(|| t.artist.clone());
            let al_entry = album_map
                .entry((t.album.clone(), album_artist))
                .or_default();
            if al_entry.year.is_none() {
                al_entry.year = t.year;
            }
            al_entry.track_count += 1;
            al_entry.total_duration_secs += t.duration_secs;
            if al_entry.cover_url.is_none() && t.cover_url.is_some() {
                al_entry.cover_url = t.cover_url.clone();
            }
            if t.is_lossless {
                al_entry.has_lossless = true;
            }
            al_entry.formats.insert(t.codec.clone());
        }

        let mut artists: Vec<ArtistSummary> = artist_map
            .into_iter()
            .map(|(name, acc)| ArtistSummary {
                name,
                track_count: acc.track_count,
                album_count: acc.albums.len(),
                cover_url: acc.cover_url,
                formats: acc.formats.into_iter().collect(),
            })
            .collect();
        artists.sort_by(|a, b| {
            b.track_count
                .cmp(&a.track_count)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let mut albums: Vec<AlbumSummary> = album_map
            .into_iter()
            .map(|((name, artist), acc)| AlbumSummary {
                name,
                artist,
                year: acc.year,
                track_count: acc.track_count,
                total_duration_secs: acc.total_duration_secs,
                cover_url: acc.cover_url,
                has_lossless: acc.has_lossless,
                formats: acc.formats.into_iter().collect(),
            })
            .collect();
        albums.sort_by(|a, b| {
            b.track_count
                .cmp(&a.track_count)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let da = detect_download_any();
        let ffmpeg = find_ffmpeg_binary();

        LibrarySnapshot {
            tracks: self.tracks.clone(),
            artists,
            albums,
            playlists: self.state.playlists.clone(),
            folders: config.folders.clone(),
            download_any_detected: da.detected,
            download_any_running: da.detected && is_download_any_running(),
            download_any_output_dir: da.output_dir,
            download_any_audio_format: da.audio_format,
            preferred_download_any_format: config.preferred_download_any_format.clone(),
            ffmpeg_available: ffmpeg.is_some(),
            ffmpeg_path: ffmpeg.map(|p| p.to_string_lossy().to_string()),
            media_base_url: media_base_url.to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(1)
}
