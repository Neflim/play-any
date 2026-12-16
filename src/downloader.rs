use crate::canvas::{probe_video, trim_canvas_clip};
use crate::config::{
    AppConfig, detect_download_any, find_ffmpeg_binary, find_qjs_binary, find_ytdlp_binary,
};
use crate::library::metadata::track_id_for_path;
use crate::models::{CanvasTrimRequest, DownloadProgressEvent, QuickDownloadRequest};
use anyhow::{Context, Result, bail};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    emit: F,
) -> Result<QuickDownloadOutcome>
where
    F: Fn(DownloadProgressEvent),
{
    let raw_url = req.url.trim();
    if raw_url.is_empty() || (!raw_url.starts_with("http://") && !raw_url.starts_with("https://")) {
        bail!("Pegá un enlace válido (YouTube, YouTube Music, SoundCloud, Bandcamp, etc.)");
    }

    let ytdlp = find_ytdlp_binary().ok_or_else(|| {
        anyhow::anyhow!("No se encontró yt-dlp en el runtime de Download Any ni en PATH.")
    })?;
    let ffmpeg = find_ffmpeg_binary().ok_or_else(|| {
        anyhow::anyhow!("No se encontró ffmpeg en el runtime de Download Any ni en PATH.")
    })?;
    let ffmpeg_dir = ffmpeg
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let qjs = find_qjs_binary();
    let da = detect_download_any();

    let out_dir = config
        .folders
        .first()
        .cloned()
        .or(da.output_dir.clone())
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

    if let Some(ref q) = qjs {
        args.push("--no-js-runtimes".into());
        args.push("--js-runtimes".into());
        args.push(format!("quickjs:{}", q.to_string_lossy()));
    }
    if let Some(ref cookies) = da.cookies_file {
        args.push("--cookies".into());
        args.push(cookies.clone());
    }
    args.push(raw_url.to_string());

    let mut child = hidden_command(&ytdlp)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("No se pudo iniciar yt-dlp")?;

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

    let output = child.wait_with_output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "yt-dlp falló al descargar: {}",
            stderr.lines().last().unwrap_or("Error desconocido").trim()
        );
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

        let tmp_dir = std::env::temp_dir().join(format!("play_any_dl_canvas_{track_id}"));
        let _ = fs::create_dir_all(&tmp_dir);
        let tmp_video_tpl = tmp_dir.join("src.%(ext)s");

        let mut vargs: Vec<String> = vec![
            "--no-playlist".into(),
            "--playlist-items".into(),
            "1".into(),
            "--ffmpeg-location".into(),
            ffmpeg_dir.to_string_lossy().into_owned(),
            "-f".into(),
            "bestvideo[height<=720][ext=mp4]/bestvideo[height<=720]/best[height<=720]/best".into(),
            "-o".into(),
            tmp_video_tpl.to_string_lossy().into_owned(),
        ];
        if let Some(ref q) = qjs {
            vargs.push("--no-js-runtimes".into());
            vargs.push("--js-runtimes".into());
            vargs.push(format!("quickjs:{}", q.to_string_lossy()));
        }
        if let Some(ref cookies) = da.cookies_file {
            vargs.push("--cookies".into());
            vargs.push(cookies.clone());
        }
        vargs.push(raw_url.to_string());

        if let Ok(vout) = hidden_command(&ytdlp)
            .args(&vargs)
            .stdin(Stdio::null())
            .output()
            && vout.status.success()
            && let Ok(entries) = fs::read_dir(&tmp_dir)
            && let Some(src_vid) = entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .find(|p| p.is_file())
        {
            emit(DownloadProgressEvent {
                stage: "canvas".to_string(),
                percent: 88.0,
                detail: "Recortando loop Canvas de 10 segundos...".to_string(),
            });
            let total_dur = probe_video(&src_vid)
                .map(|p| p.duration_secs)
                .unwrap_or(0.0);
            let start_secs = if total_dur > 25.0 {
                (total_dur * 0.25).min((total_dur - 10.0).max(0.0))
            } else {
                0.0
            };
            if let Ok(saved_canvas) = trim_canvas_clip(&CanvasTrimRequest {
                track_id: track_id.clone(),
                source_video_path: src_vid.to_string_lossy().into_owned(),
                start_secs,
                duration_secs: 10.0,
            }) {
                canvas_path = Some(saved_canvas);
            }
        }
        let _ = fs::remove_dir_all(&tmp_dir);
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
