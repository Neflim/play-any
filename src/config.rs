use crate::models::RepeatMode;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadAnyInfo {
    pub detected: bool,
    pub config_path: Option<PathBuf>,
    pub output_dir: Option<String>,
    pub audio_format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub folders: Vec<String>,
    pub sync_download_any_folder: bool,
    pub auto_match_canvas_by_id: bool,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub show_canvas_panel: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut folders = Vec::new();
        let da = detect_download_any();
        if let Some(ref dir) = da.output_dir {
            push_unique_dir(&mut folders, dir);
        }
        if let Some(music_dir) = dirs::audio_dir()
            && music_dir.is_dir()
        {
            push_unique_dir(&mut folders, &music_dir.to_string_lossy());
        }
        if folders.is_empty()
            && let Some(dl_dir) = dirs::download_dir()
            && dl_dir.is_dir()
        {
            push_unique_dir(&mut folders, &dl_dir.to_string_lossy());
        }

        Self {
            folders,
            sync_download_any_folder: true,
            auto_match_canvas_by_id: true,
            volume: 0.85,
            muted: false,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
            show_canvas_panel: true,
        }
    }
}

pub fn push_unique_dir(list: &mut Vec<String>, dir: &str) {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return;
    }
    let norm = trimmed.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let exists = list.iter().any(|existing| {
        existing
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
            == norm
    });
    if !exists {
        list.push(trimmed.to_string());
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("play-any")
            .join("config.json")
    }

    pub fn data_dir() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("play-any")
    }

    pub fn covers_dir() -> PathBuf {
        Self::data_dir().join("covers")
    }

    pub fn canvases_dir() -> PathBuf {
        Self::data_dir().join("canvases")
    }

    pub fn state_path() -> PathBuf {
        Self::data_dir().join("library_state.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let mut cfg = match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str::<Self>(&content).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        if cfg.sync_download_any_folder {
            let da = detect_download_any();
            if let Some(dir) = da.output_dir {
                push_unique_dir(&mut cfg.folders, &dir);
            }
        }
        cfg.volume = cfg.volume.clamp(0.0, 1.0);
        cfg
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

/// Detects the installed `download-any` desktop config so Play Any can work seamlessly as a 2x1 companion.
pub fn detect_download_any() -> DownloadAnyInfo {
    let Some(cfg_root) = dirs::config_dir() else {
        return DownloadAnyInfo {
            detected: false,
            config_path: None,
            output_dir: None,
            audio_format: None,
        };
    };
    let da_cfg_path = cfg_root.join("download-any").join("config.json");
    let Ok(content) = fs::read_to_string(&da_cfg_path) else {
        return DownloadAnyInfo {
            detected: false,
            config_path: None,
            output_dir: None,
            audio_format: None,
        };
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) else {
        return DownloadAnyInfo {
            detected: true,
            config_path: Some(da_cfg_path),
            output_dir: None,
            audio_format: None,
        };
    };

    let output_dir = val
        .get("output_dir")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let audio_format = val
        .get("audio_format")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    DownloadAnyInfo {
        detected: true,
        config_path: Some(da_cfg_path),
        output_dir,
        audio_format,
    }
}

/// Optionally updates `download-any`'s preferred audio format (e.g. switching from Mp3 to Opus for lossless-from-YouTube quality).
pub fn set_download_any_audio_format(format_variant: &str) -> anyhow::Result<()> {
    let info = detect_download_any();
    let path = info
        .config_path
        .ok_or_else(|| anyhow::anyhow!("No se encontró la configuración de Download Any"))?;
    let content = fs::read_to_string(&path)?;
    let mut val: serde_json::Value = serde_json::from_str(&content)?;
    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "audio_format".to_string(),
            serde_json::Value::String(format_variant.to_string()),
        );
    }
    fs::write(&path, serde_json::to_string_pretty(&val)?)?;
    Ok(())
}

/// Finds `ffmpeg` (and sibling `ffprobe`) either from Download Any's bundled runtime or system PATH.
pub fn find_ffmpeg_binary() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

    // 1. Prefer Download Any's bundled runtime (zero extra install for the user!)
    if let Some(local_data) = dirs::data_local_dir() {
        let runtime_dir = local_data.join("download-any").join("runtime");
        if runtime_dir.is_dir() {
            // Collect matching ffmpeg binaries and pick the newest modified one
            let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = WalkDir::new(&runtime_dir)
                .max_depth(4)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.file_type().is_file()
                        && e.file_name()
                            .to_str()
                            .is_some_and(|n| n.eq_ignore_ascii_case(exe_name))
                })
                .map(|e| {
                    let mtime = e
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    (mtime, e.into_path())
                })
                .collect();
            candidates.sort_by(|a, b| b.0.cmp(&a.0));
            if let Some((_, path)) = candidates.into_iter().next() {
                return Some(path);
            }
        }
    }

    // 2. Fallback to PATH
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn find_ffprobe_binary(ffmpeg_path: &Path) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
    if let Some(parent) = ffmpeg_path.parent() {
        let sibling = parent.join(exe_name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
