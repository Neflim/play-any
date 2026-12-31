use crate::config::{AppConfig, find_ffmpeg_binary, find_ffprobe_binary};
use crate::models::{CanvasExportSummary, CanvasTrimRequest, VideoProbeInfo};
use anyhow::{Context, Result, bail};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
fn hidden_command(program: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(not(windows))]
fn hidden_command(program: &Path) -> Command {
    Command::new(program)
}

pub fn is_video_extension(ext: &str) -> bool {
    matches!(ext, "mp4" | "webm" | "mov" | "mkv" | "gif" | "m4v")
}

pub fn is_webview_playable_video(ext: &str) -> bool {
    matches!(ext, "mp4" | "webm" | "gif" | "m4v" | "mov")
}

/// Extracts a YouTube video ID from standard `download-any` / `yt-dlp` filenames like `Title [dQw4w9WgXcQ].opus`.
pub fn extract_youtube_id(stem: &str) -> Option<String> {
    let close = stem.rfind(']')?;
    let open = stem[..close].rfind('[')?;
    let candidate = &stem[open + 1..close];
    if candidate.len() == 11
        && candidate
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Some(candidate.to_string())
    } else {
        None
    }
}

/// Strips `[youtube_id]` and common Download Any suffixes to get a clean comparison stem.
pub fn normalize_stem_key(stem: &str) -> String {
    let mut cleaned = stem.to_string();
    if let Some(close) = cleaned.rfind(']')
        && let Some(open) = cleaned[..close].rfind('[')
    {
        let inside = &cleaned[open + 1..close];
        if inside.len() == 11 {
            cleaned.replace_range(open..=close, "");
        }
    }
    cleaned
        .to_lowercase()
        .replace(".canvas", "")
        .trim()
        .to_string()
}

/// Index of candidate video files discovered in the watched folders for auto-matching Canvas loops.
#[derive(Debug, Default)]
pub struct VideoIndex {
    pub by_youtube_id: HashMap<String, PathBuf>,
    pub by_stem: HashMap<String, PathBuf>,
}

impl VideoIndex {
    pub fn insert(&mut self, path: PathBuf) {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return;
        };
        let ext_lower = ext.to_ascii_lowercase();
        if !is_webview_playable_video(&ext_lower) {
            return;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            return;
        };

        // Prefer .mp4 over .webm over .gif when multiple exist for the same ID
        let rank = |p: &Path| -> u8 {
            match p
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("mp4") | Some("m4v") => 3,
                Some("webm") => 2,
                Some("mov") => 1,
                _ => 0,
            }
        };

        if let Some(yt_id) = extract_youtube_id(stem) {
            let replace = match self.by_youtube_id.get(&yt_id) {
                Some(existing) => rank(&path) > rank(existing),
                None => true,
            };
            if replace {
                self.by_youtube_id.insert(yt_id, path.clone());
            }
        }

        let norm = normalize_stem_key(stem);
        if !norm.is_empty() {
            let replace = match self.by_stem.get(&norm) {
                Some(existing) => rank(&path) > rank(existing),
                None => true,
            };
            if replace {
                self.by_stem.insert(norm, path);
            }
        }
    }

    pub fn match_for_track(&self, youtube_id: Option<&str>, track_stem: &str) -> Option<PathBuf> {
        if let Some(id) = youtube_id
            && let Some(p) = self.by_youtube_id.get(id)
        {
            return Some(p.clone());
        }
        let norm = normalize_stem_key(track_stem);
        self.by_stem.get(&norm).cloned()
    }
}

/// Probes duration and basic metadata of a candidate Canvas video using Download Any's `ffprobe`.
pub fn probe_video(path: &Path) -> Result<VideoProbeInfo> {
    if !path.is_file() {
        bail!("El archivo de video no existe: {}", path.display());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("video")
        .to_string();

    let is_gif = ext == "gif";
    let mut duration_secs = 0.0;

    if let Some(ffmpeg) = find_ffmpeg_binary()
        && let Some(ffprobe) = find_ffprobe_binary(&ffmpeg)
    {
        let out = hidden_command(&ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
            ])
            .arg(path)
            .stdin(Stdio::null())
            .output();

        if let Ok(output) = out
            && output.status.success()
            && let Ok(text) = String::from_utf8(output.stdout)
            && let Ok(parsed) = text.trim().parse::<f64>()
            && parsed.is_finite()
            && parsed > 0.0
        {
            duration_secs = parsed;
        }
    }

    Ok(VideoProbeInfo {
        path: path.to_string_lossy().to_string(),
        file_name,
        duration_secs,
        is_gif,
    })
}

/// Creates a smooth, muted, WebView2-compatible Canvas loop (at least 10s when the video allows)
/// inside `%LOCALAPPDATA%\play-any\canvases\<track_id>.mp4` using Download Any's bundled `ffmpeg`.
pub fn trim_canvas_clip(req: &CanvasTrimRequest) -> Result<PathBuf> {
    let source = Path::new(&req.source_video_path);
    if !source.is_file() {
        bail!("No se encontró el video origen: {}", source.display());
    }

    let canvases_dir = AppConfig::canvases_dir();
    fs::create_dir_all(&canvases_dir).context("No se pudo crear la carpeta de Canvas")?;

    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    // If GIF, copy directly (already loops natively)
    if ext == "gif" {
        let dest = canvases_dir.join(format!("{}.gif", req.track_id));
        fs::copy(source, &dest).context("No se pudo copiar el GIF como Canvas")?;
        return Ok(dest);
    }

    let ffmpeg = find_ffmpeg_binary().ok_or_else(|| {
        anyhow::anyhow!(
            "No se encontró ffmpeg (ni en Download Any ni en PATH). Podés adjuntar el clip sin recortar."
        )
    })?;

    let start = req.start_secs.max(0.0);
    let duration = req.duration_secs.clamp(3.0, 30.0);
    let dest = canvases_dir.join(format!("{}.mp4", req.track_id));
    let tmp_dest = canvases_dir.join(format!("{}.tmp.mp4", req.track_id));

    let status = hidden_command(&ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-ss",
            &format!("{start:.3}"),
            "-t",
            &format!("{duration:.3}"),
            "-i",
        ])
        .arg(source)
        .args([
            "-an", // Spotify Canvas is silent; audio comes from our Opus/FLAC engine!
            "-vf",
            "scale='min(1280,iw)':'min(1280,ih)':force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "23",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(&tmp_dest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .context("Error al ejecutar ffmpeg para recortar el Canvas")?;

    if !status.status.success() {
        let _ = fs::remove_file(&tmp_dest);
        let stderr = String::from_utf8_lossy(&status.stderr);
        bail!("ffmpeg falló al generar el Canvas: {}", stderr.trim());
    }

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp_dest, &dest).context("No se pudo guardar el archivo Canvas final")?;

    Ok(dest)
}

/// Copies a local already-short video/GIF directly into Play Any's Canvas cache without re-encoding.
pub fn attach_canvas_direct(track_id: &str, source_path: &Path) -> Result<PathBuf> {
    if !source_path.is_file() {
        bail!("El archivo de Canvas no existe: {}", source_path.display());
    }
    let ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "mp4".to_string());

    if !is_webview_playable_video(&ext) {
        bail!(
            "Formato .{ext} no compatible directamente; usá la opción de recorte con ffmpeg para convertirlo a MP4."
        );
    }

    let canvases_dir = AppConfig::canvases_dir();
    fs::create_dir_all(&canvases_dir)?;
    let dest = canvases_dir.join(format!("{track_id}.{ext}"));
    fs::copy(source_path, &dest)?;
    Ok(dest)
}

/// Removes any cached Canvas file belonging to `track_id`.
pub fn remove_cached_canvas(track_id: &str) {
    let canvases_dir = AppConfig::canvases_dir();
    for ext in ["mp4", "webm", "gif", "mov", "m4v"] {
        let p = canvases_dir.join(format!("{track_id}.{ext}"));
        if p.exists() {
            let _ = fs::remove_file(p);
        }
    }
}

/// Copia los Canvas a `dest` con el nombre del archivo de cada canción, para que Play Any
/// en el celu los una solos. Recibe pares (video, ruta de la canción).
pub fn export_canvases(items: &[(PathBuf, PathBuf)], dest: &Path) -> Result<CanvasExportSummary> {
    fs::create_dir_all(dest).context("No se pudo crear la carpeta de destino")?;
    let mut summary = CanvasExportSummary::default();
    let mut used = HashSet::new();

    for (video, song) in items {
        let (Some(stem), Some(ext)) = (
            song.file_stem().and_then(|s| s.to_str()),
            video.extension().and_then(|e| e.to_str()),
        ) else {
            summary.failed += 1;
            continue;
        };
        let name = format!("{stem}.{}", ext.to_ascii_lowercase());
        // Windows no distingue mayúsculas en los nombres de archivo
        if !used.insert(name.to_lowercase()) {
            continue;
        }
        let Ok(source_len) = fs::metadata(video).map(|m| m.len()) else {
            summary.failed += 1;
            continue;
        };
        let target = dest.join(&name);
        // Ya estaba exportado (o el destino es la misma carpeta del video)
        if fs::metadata(&target).is_ok_and(|m| m.len() == source_len) {
            summary.already_there += 1;
            continue;
        }
        match fs::copy(video, &target) {
            Ok(bytes) => {
                summary.copied += 1;
                summary.total_bytes += bytes;
            }
            Err(_) => {
                let _ = fs::remove_file(&target);
                summary.failed += 1;
            }
        }
    }
    Ok(summary)
}

/// Borra la copia que se guardó en la carpeta de música, solo si es idéntica en tamaño al Canvas
/// de Play Any: un video que haya puesto el usuario con el mismo nombre no se toca.
pub fn remove_exported_copy(canvas: &Path, song: &Path, dir: &Path) {
    let (Some(stem), Some(ext)) = (
        song.file_stem().and_then(|s| s.to_str()),
        canvas.extension().and_then(|e| e.to_str()),
    ) else {
        return;
    };
    let copy = dir.join(format!("{stem}.{}", ext.to_ascii_lowercase()));
    if copy == canvas {
        return;
    }
    if let (Ok(a), Ok(b)) = (fs::metadata(canvas), fs::metadata(&copy))
        && a.len() == b.len()
    {
        let _ = fs::remove_file(copy);
    }
}

/// Muchas canciones de YouTube Music son la tapa quieta con audio: no sirven como Canvas.
/// Devuelve `true` solo si ffmpeg confirma que casi todo el clip está congelado.
pub fn is_still_image_clip(clip: &Path) -> bool {
    let Some(ffmpeg) = find_ffmpeg_binary() else {
        return false;
    };
    let Ok(probe) = probe_video(clip) else {
        return false;
    };
    if probe.duration_secs < 2.0 {
        return false;
    }
    let Ok(out) = hidden_command(&ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(clip)
        .args(["-vf", &format!("freezedetect=n=0.001:d={:.2}", probe.duration_secs * 0.9)])
        .args(["-an", "-f", "null", "-"])
        .stdin(Stdio::null())
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&out.stderr).contains("freeze_start")
}
