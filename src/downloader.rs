use crate::canvas::{is_still_image_clip, probe_video, trim_canvas_clip};
use crate::config::{
    AppConfig, detect_download_any, find_ffmpeg_binary, find_qjs_binary, find_ytdlp_binary,
};
use crate::library::metadata::track_id_for_path;
use crate::models::{
    CanvasTrimRequest, DownloadProgressEvent, PlaylistEntry, PlaylistInfo, QuickDownloadRequest,
};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[cfg(windows)]
fn hidden_command(program: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.env("PYTHONIOENCODING", "utf-8:replace")
        .env("PYTHONUTF8", "1");
    cmd
}

#[cfg(not(windows))]
fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env("PYTHONIOENCODING", "utf-8:replace")
        .env("PYTHONUTF8", "1");
    cmd
}

/// Tope de canciones por playlist: los "Mix" de YouTube no terminan nunca.
const MAX_PLAYLIST_ENTRIES: usize = 500;

/// Permite cortar una descarga en curso desde la interfaz.
#[derive(Default)]
pub struct DownloadCancel {
    cancelled: AtomicBool,
    pid: AtomicU32,
}

impl DownloadCancel {
    pub fn reset(&self) {
        self.cancelled.store(false, Ordering::Release);
        self.pid.store(0, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        kill_tree(self.pid.load(Ordering::Acquire));
    }

    /// Registra el proceso en curso; si se canceló justo antes, lo corta enseguida.
    fn track(&self, child: &Child) {
        self.pid.store(child.id(), Ordering::Release);
        if self.is_cancelled() {
            kill_tree(child.id());
        }
    }

    fn untrack(&self) {
        self.pid.store(0, Ordering::Release);
    }

    fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            bail!("Descarga cancelada");
        }
        Ok(())
    }
}

/// yt-dlp lanza sus propios procesos (ffmpeg, qjs), así que hay que cortar el árbol completo.
fn kill_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = hidden_command(Path::new("taskkill"));
        c.args(["/PID", &pid.to_string(), "/T", "/F"]);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = hidden_command(Path::new("kill"));
        c.arg(pid.to_string());
        c
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn run_tracked(mut cmd: Command, cancel: &DownloadCancel) -> Result<Output> {
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("No se pudo iniciar yt-dlp")?;
    cancel.track(&child);
    let out = child.wait_with_output();
    cancel.untrack();
    cancel.check()?;
    Ok(out?)
}

fn require_http_url(raw: &str) -> Result<&str> {
    let url = raw.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        bail!("Pegá un enlace válido (YouTube, YouTube Music, SoundCloud, Bandcamp, etc.)");
    }
    Ok(url)
}

fn require_ytdlp() -> Result<PathBuf> {
    find_ytdlp_binary().ok_or_else(|| {
        anyhow::anyhow!("No se encontró yt-dlp en el runtime de Download Any ni en PATH.")
    })
}

/// Motor de JavaScript y cookies que ya tiene configurados Download Any.
fn runtime_args() -> Vec<String> {
    let mut args = Vec::new();
    if let Some(q) = find_qjs_binary() {
        args.push("--no-js-runtimes".into());
        args.push("--js-runtimes".into());
        args.push(format!("quickjs:{}", q.to_string_lossy()));
    }
    if let Some(cookies) = detect_download_any().cookies_file {
        args.push("--cookies".into());
        args.push(cookies);
    }
    args
}

/// yt-dlp puede agregar avisos después del error: se muestra la última línea que lo explica.
fn last_error_line(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    text.lines()
        .rev()
        .find(|l| l.starts_with("ERROR"))
        .or_else(|| text.lines().rev().find(|l| !l.trim().is_empty()))
        .unwrap_or("Error desconocido")
        .trim()
        .to_string()
}

/// Lee qué canciones trae una playlist, sin descargar nada.
pub fn inspect_playlist(raw_url: &str, cancel: &DownloadCancel) -> Result<PlaylistInfo> {
    let url = require_http_url(raw_url)?;
    let mut cmd = hidden_command(&require_ytdlp()?);
    cmd.args(["--flat-playlist", "--yes-playlist", "-J", "--no-warnings"])
        .arg("--playlist-end")
        .arg(MAX_PLAYLIST_ENTRIES.to_string())
        .args(runtime_args())
        .arg(url);
    let output = run_tracked(cmd, cancel)?;
    if !output.status.success() {
        bail!("No se pudo leer la playlist: {}", last_error_line(&output.stderr));
    }
    let json: Value =
        serde_json::from_slice(&output.stdout).context("yt-dlp devolvió datos inesperados")?;
    let info = parse_playlist(&json);
    if info.entries.is_empty() {
        bail!("Ese enlace no tiene canciones para descargar (¿la playlist es privada?)");
    }
    Ok(info)
}

/// Interpreta el JSON de `yt-dlp --flat-playlist -J`.
pub fn parse_playlist(json: &Value) -> PlaylistInfo {
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().trim().to_string();
    let from_youtube =
        |v: &Value| ["ie_key", "extractor_key"].iter().any(|k| text(v, k).starts_with("Youtube"));

    let raw_title = text(json, "title");
    // YouTube Music antepone "Album - " al nombre de los discos
    let title = raw_title.strip_prefix("Album - ").unwrap_or(&raw_title);
    let mut info = PlaylistInfo {
        title: if title.is_empty() { "Playlist".into() } else { title.to_string() },
        ..Default::default()
    };

    let Some(entries) = json["entries"].as_array() else {
        return info;
    };
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let id = text(entry, "id");
        let title = text(entry, "title");
        if entry.is_null()
            || matches!(title.as_str(), "[Private video]" | "[Deleted video]")
        {
            info.unavailable += 1;
            continue;
        }
        let url = if from_youtube(entry) {
            // Un canal trae pestañas y otras playlists: solo sirven los videos
            if id.len() != 11 {
                continue;
            }
            format!("https://www.youtube.com/watch?v={id}")
        } else {
            let url = text(entry, "url");
            if url.is_empty() { text(entry, "webpage_url") } else { url }
        };
        if require_http_url(&url).is_err() || !seen.insert(url.clone()) {
            continue;
        }
        info.entries.push(PlaylistEntry {
            title: if title.is_empty() { id.clone() } else { title },
            id,
            url,
            already_in_library: false,
        });
    }
    info
}

/// Descarga el videoclip y deja un loop de 10 segundos como Canvas de la canción.
/// Devuelve `None` si no hay video o si es solo la tapa quieta.
pub fn download_canvas(raw_url: &str, track_id: &str, cancel: &DownloadCancel) -> Option<PathBuf> {
    let url = require_http_url(raw_url).ok()?;
    let ytdlp = find_ytdlp_binary()?;
    let ffmpeg = find_ffmpeg_binary()?;
    let tmp_dir = std::env::temp_dir().join(format!("play_any_dl_canvas_{track_id}"));
    fs::create_dir_all(&tmp_dir).ok()?;

    let saved = (|| {
        let mut cmd = hidden_command(&ytdlp);
        cmd.args(["--no-playlist", "--playlist-items", "1"])
            .arg("--ffmpeg-location")
            .arg(ffmpeg.parent().unwrap_or(Path::new(".")))
            .args([
                "-f",
                "bestvideo[height<=720][ext=mp4]/bestvideo[height<=720]/best[height<=720]/best",
                "-o",
            ])
            .arg(tmp_dir.join("src.%(ext)s"))
            .args(runtime_args())
            .arg(url);
        if !run_tracked(cmd, cancel).ok()?.status.success() {
            return None;
        }
        let video = fs::read_dir(&tmp_dir)
            .ok()?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|p| p.is_file())?;
        let total = probe_video(&video).map(|p| p.duration_secs).unwrap_or(0.0);
        let start_secs = if total > 25.0 {
            (total * 0.25).min((total - 10.0).max(0.0))
        } else {
            0.0
        };
        let clip = trim_canvas_clip(&CanvasTrimRequest {
            track_id: track_id.to_string(),
            source_video_path: video.to_string_lossy().into_owned(),
            start_secs,
            duration_secs: 10.0,
        })
        .ok()?;
        if is_still_image_clip(&clip) {
            let _ = fs::remove_file(&clip);
            return None;
        }
        Some(clip)
    })();
    let _ = fs::remove_dir_all(&tmp_dir);
    saved
}

pub struct QuickDownloadOutcome {
    pub saved_audio_path: PathBuf,
    pub track_id: String,
    pub canvas_path: Option<PathBuf>,
}

/// Downloads a song directly using Download Any's bundled `yt-dlp` + `ffmpeg` + `qjs` runtime
/// into the user's primary library folder, embedding thumbnail & metadata and optionally generating
/// a 10-second muted Canvas loop right away!
pub fn run_quick_download<F>(
    req: &QuickDownloadRequest,
    config: &AppConfig,
    cancel: &DownloadCancel,
    emit: F,
) -> Result<QuickDownloadOutcome>
where
    F: Fn(DownloadProgressEvent),
{
    let raw_url = require_http_url(&req.url)?;
    let ytdlp = require_ytdlp()?;
    let ffmpeg = find_ffmpeg_binary().ok_or_else(|| {
        anyhow::anyhow!("No se encontró ffmpeg en el runtime de Download Any ni en PATH.")
    })?;
    let ffmpeg_dir = ffmpeg
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let out_dir = config
        .folders
        .first()
        .cloned()
        .or_else(|| detect_download_any().output_dir)
        .unwrap_or_else(|| {
            dirs::download_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .to_string_lossy()
                .to_string()
        });

    let fmt = match req.format.to_ascii_lowercase().as_str() {
        "flac" => "flac",
        "m4a" => "m4a",
        "mp3" => "mp3",
        _ => "opus",
    };

    emit(DownloadProgressEvent {
        stage: "starting".to_string(),
        percent: 5.0,
        detail: format!("Resolviendo audio en {} con yt-dlp...", fmt.to_uppercase()),
    });

    // Lo que está a medio bajar va aparte: a la biblioteca solo llega el archivo terminado
    let work_dir = std::env::temp_dir().join(format!("play_any_dl_{}", std::process::id()));
    let _ = fs::remove_dir_all(&work_dir);

    let mut args: Vec<String> = vec![
        "--newline".into(),
        "--no-quiet".into(),
        "--progress".into(),
        "--progress-template".into(),
        "download:DLPROG|%(progress._percent_str)s".into(),
        "--no-simulate".into(),
        "--print".into(),
        "after_move:SAVED_FILE|%(filepath)s".into(),
        "--ffmpeg-location".into(),
        ffmpeg_dir.to_string_lossy().into_owned(),
        "-P".into(),
        out_dir.clone(),
        "-P".into(),
        format!("temp:{}", work_dir.to_string_lossy()),
        "-o".into(),
        "%(title)s [%(id)s].%(ext)s".into(),
        "-f".into(),
        "bestaudio/best".into(),
        "-x".into(),
        "--audio-format".into(),
        fmt.into(),
        "--audio-quality".into(),
        "0".into(),
        "--no-playlist".into(),
        "--playlist-items".into(),
        "1".into(),
        "--embed-thumbnail".into(),
        "--embed-metadata".into(),
    ];

    args.extend(runtime_args());
    args.push(raw_url.to_string());

    let mut child = hidden_command(&ytdlp)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("No se pudo iniciar yt-dlp")?;
    cancel.track(&child);

    // stderr se lee aparte: si se llena, yt-dlp se queda esperando y la descarga se cuelga
    let stderr_reader = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let stdout = child.stdout.take().context("No stdout en yt-dlp")?;
    let mut reader = BufReader::new(stdout);
    let mut line_buf = Vec::new();
    let mut saved_path: Option<PathBuf> = None;

    loop {
        line_buf.clear();
        let n = reader.read_until(b'\n', &mut line_buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&line_buf).trim().to_string();
        if let Some(rest) = line.strip_prefix("DLPROG|") {
            let pct_num = rest
                .trim()
                .trim_end_matches('%')
                .trim()
                .parse::<f32>()
                .unwrap_or(0.0);
            let scaled = if req.auto_canvas {
                10.0 + pct_num * 0.55
            } else {
                10.0 + pct_num * 0.8
            };
            emit(DownloadProgressEvent {
                stage: "downloading".to_string(),
                percent: scaled.clamp(10.0, 92.0),
                detail: format!("Descargando audio ({:.0}%)...", pct_num),
            });
        } else if let Some(path_str) = line.strip_prefix("SAVED_FILE|") {
            let trimmed = path_str.trim();
            if !trimmed.is_empty() {
                saved_path = Some(PathBuf::from(trimmed));
            }
        } else if line.contains("[ExtractAudio]") || line.contains("[EmbedThumbnail]") {
            emit(DownloadProgressEvent {
                stage: "processing".to_string(),
                percent: if req.auto_canvas { 68.0 } else { 90.0 },
                detail: "Incrustando portada y metadatos...".to_string(),
            });
        }
    }

    let status = child.wait();
    cancel.untrack();
    let stderr = stderr_reader
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let _ = fs::remove_dir_all(&work_dir);
    cancel.check()?;
    if !status?.success() {
        bail!("yt-dlp falló al descargar: {}", last_error_line(&stderr));
    }

    let audio_path = saved_path
        .filter(|p| p.is_file())
        .ok_or_else(|| anyhow::anyhow!("La descarga terminó pero no se encontró el archivo guardado"))?;
    let track_id = track_id_for_path(&audio_path);

    let mut canvas_path: Option<PathBuf> = None;
    if req.auto_canvas {
        emit(DownloadProgressEvent {
            stage: "canvas".to_string(),
            percent: 75.0,
            detail: "Descargando video para generar Canvas de 10s...".to_string(),
        });

        canvas_path = download_canvas(raw_url, &track_id, cancel);
    }

    emit(DownloadProgressEvent {
        stage: "done".to_string(),
        percent: 100.0,
        detail: "¡Canción agregada a tu biblioteca!".to_string(),
    });

    Ok(QuickDownloadOutcome {
        saved_audio_path: audio_path,
        track_id,
        canvas_path,
    })
}
