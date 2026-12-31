use crate::models::RepeatMode;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadAnyInfo {
    pub detected: bool,
    pub config_path: Option<PathBuf>,
    pub output_dir: Option<String>,
    pub audio_format: Option<String>,
    pub cookies_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub folders: Vec<String>,
    pub sync_download_any_folder: bool,
    pub auto_match_canvas_by_id: bool,
    /// Guarda una copia de cada Canvas en `<música>/Canvas`, para que viaje al copiar la música al celu
    pub canvas_in_music_folder: bool,
    pub preferred_download_any_format: Option<String>,
    /// Legacy v0.1–v0.4 combined visual theme (retained for automatic v0.5 migration)
    pub ui_theme: String,
    /// Structural UI layout: "spotify" | "apple-top" | "dock-floating" | "studio-deck" | "canvas-cinema" | "vinyl-retro"
    pub ui_layout: String,
    /// Independent color palette: "emerald" | "crimson" | "oled-cyan" | "amber-vinyl" | "violet-neon" | "rose-gold" | "ocean-blue" | "adaptive"
    pub ui_palette: String,
    pub auto_check_updates: bool,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub show_canvas_panel: bool,
    // v0.3.0 Audio DSP & Desktop features
    pub eq_enabled: bool,
    pub eq_preset: String,
    pub eq_bands: [f32; 10],
    pub loudness_normalize: bool,
    pub crossfade_secs: u8,
    pub minimize_to_tray: bool,
    pub discord_rpc_enabled: bool,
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
            canvas_in_music_folder: false,
            preferred_download_any_format: None,
            ui_theme: "spotify".to_string(),
            ui_layout: "spotify".to_string(),
            ui_palette: "emerald".to_string(),
            auto_check_updates: true,
            volume: 0.72,
            muted: false,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
            show_canvas_panel: true,
            eq_enabled: false,
            eq_preset: "flat".to_string(),
            eq_bands: [0.0; 10],
            loudness_normalize: false,
            crossfade_secs: 0,
            minimize_to_tray: false,
            discord_rpc_enabled: true,
        }
    }
}

pub fn push_unique_dir(list: &mut Vec<String>, dir: &str) {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return;
    }
    let norm = trimmed
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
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

pub fn is_valid_ui_layout(layout: &str) -> bool {
    matches!(
        layout,
        "spotify" | "apple-top" | "dock-floating" | "studio-deck" | "canvas-cinema" | "vinyl-retro"
    )
}

pub fn is_valid_ui_palette(palette: &str) -> bool {
    matches!(
        palette,
        "emerald"
            | "crimson"
            | "oled-cyan"
            | "amber-vinyl"
            | "violet-neon"
            | "rose-gold"
            | "ocean-blue"
            | "adaptive"
    )
}

pub fn migrate_legacy_theme(legacy_theme: &str) -> (&'static str, &'static str) {
    match legacy_theme {
        "apple-glass" => ("apple-top", "crimson"),
        "tidal-hifi" => ("studio-deck", "oled-cyan"),
        "canvas-focus" => ("canvas-cinema", "emerald"),
        "vinyl-retro" => ("vinyl-retro", "amber-vinyl"),
        _ => ("spotify", "emerald"),
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        crate::flavor::config_root().join("config.json")
    }

    pub fn data_dir() -> PathBuf {
        crate::flavor::data_root()
    }

    pub fn covers_dir() -> PathBuf {
        Self::data_dir().join("covers")
    }

    pub fn custom_art_dir() -> PathBuf {
        Self::data_dir().join("custom_art")
    }

    pub fn canvases_dir() -> PathBuf {
        Self::data_dir().join("canvases")
    }

    /// Carpeta `Canvas` dentro de la carpeta de música principal.
    pub fn music_canvas_dir(&self) -> Option<PathBuf> {
        self.folders.first().map(|f| PathBuf::from(f).join("Canvas"))
    }

    pub fn state_path() -> PathBuf {
        Self::data_dir().join("library_state.json")
    }

    pub fn metadata_cache_path() -> PathBuf {
        Self::data_dir().join("metadata_cache.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let raw_content = fs::read_to_string(&path).ok();
        let mut cfg = raw_content
            .as_deref()
            .and_then(|content| serde_json::from_str::<Self>(content).ok())
            .unwrap_or_default();

        // Seamless v0.4 -> v0.5 migration when older config.json only had `ui_theme`
        if let Some(raw_json) = raw_content
            .as_deref()
            .and_then(|c| serde_json::from_str::<serde_json::Value>(c).ok())
        {
            let has_layout = raw_json.get("ui_layout").is_some();
            let has_palette = raw_json.get("ui_palette").is_some();
            if !has_layout && !has_palette {
                let (migrated_layout, migrated_palette) =
                    migrate_legacy_theme(&cfg.ui_theme);
                cfg.ui_layout = migrated_layout.to_string();
                cfg.ui_palette = migrated_palette.to_string();
            }
        }

        let da = detect_download_any();
        if cfg.sync_download_any_folder
            && let Some(ref dir) = da.output_dir
        {
            push_unique_dir(&mut cfg.folders, dir);
        }

        if let Some(ref pref) = cfg.preferred_download_any_format
            && da.detected
            && da.audio_format.as_deref() != Some(pref.as_str())
        {
            let _ = set_download_any_audio_format(pref);
        }

        if !is_valid_ui_layout(&cfg.ui_layout) {
            cfg.ui_layout = "spotify".to_string();
        }
        if !is_valid_ui_palette(&cfg.ui_palette) {
            cfg.ui_palette = "emerald".to_string();
        }
        cfg.volume = cfg.volume.clamp(0.0, 1.0);
        cfg.crossfade_secs = cfg.crossfade_secs.min(8);
        for b in &mut cfg.eq_bands {
            *b = b.clamp(-12.0, 12.0);
        }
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

pub fn is_download_any_running() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq download_any.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout);
            return text.to_ascii_lowercase().contains("download_any.exe");
        }
    }
    false
}

pub fn detect_download_any() -> DownloadAnyInfo {
    let Some(cfg_root) = dirs::config_dir() else {
        return DownloadAnyInfo {
            detected: false,
            config_path: None,
            output_dir: None,
            audio_format: None,
            cookies_file: None,
        };
    };
    let da_cfg_path = cfg_root.join("download-any").join("config.json");
    let Ok(content) = fs::read_to_string(&da_cfg_path) else {
        return DownloadAnyInfo {
            detected: false,
            config_path: None,
            output_dir: None,
            audio_format: None,
            cookies_file: None,
        };
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) else {
        return DownloadAnyInfo {
            detected: true,
            config_path: Some(da_cfg_path),
            output_dir: None,
            audio_format: None,
            cookies_file: None,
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
    let cookies_file = val
        .get("cookies_file")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && Path::new(s).is_file());

    DownloadAnyInfo {
        detected: true,
        config_path: Some(da_cfg_path),
        output_dir,
        audio_format,
        cookies_file,
    }
}

pub fn set_download_any_audio_format(format_variant: &str) -> anyhow::Result<()> {
    if crate::flavor::IS_TEST_BUILD {
        anyhow::bail!("La versión de prueba no cambia la configuración de Download Any");
    }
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

fn find_in_download_any_runtime_or_path(exe_name: &str) -> Option<PathBuf> {
    if let Some(local_data) = dirs::data_local_dir() {
        let runtime_dir = local_data.join("download-any").join("runtime");
        if runtime_dir.is_dir() {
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
            candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
            if let Some((_, path)) = candidates.into_iter().next() {
                return Some(path);
            }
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

pub fn find_ffmpeg_binary() -> Option<PathBuf> {
    find_in_download_any_runtime_or_path(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" })
}

pub fn find_ytdlp_binary() -> Option<PathBuf> {
    find_in_download_any_runtime_or_path(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" })
}

pub fn find_qjs_binary() -> Option<PathBuf> {
    find_in_download_any_runtime_or_path(if cfg!(windows) { "qjs.exe" } else { "qjs" })
}

pub fn find_ffprobe_binary(ffmpeg_path: &Path) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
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
