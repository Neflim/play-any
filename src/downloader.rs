use crate::canvas::{is_still_image_clip, probe_video, trim_canvas_clip};
use crate::config::{
    AppConfig, detect_download_any, find_ffmpeg_binary, find_qjs_binary, find_ytdlp_binary,
};
use crate::library::metadata::{
    AUDIO_ONLY_MARK, is_audio_only_upload, read_track_metadata, track_id_for_path,
};
use crate::models::{
    CanvasTrimRequest, DownloadProgressEvent, PlaylistEntry, PlaylistInfo, QuickDownloadRequest,
    Track,
};
use crate::process::hidden_command;
use anyhow::{Context, Result, bail};
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

/// Tope de canciones por playlist: los "Mix" de YouTube no terminan nunca.
const MAX_PLAYLIST_ENTRIES: usize = 500;

/// Permite cortar una descarga en curso desde la interfaz.
#[derive(Default)]
pub struct DownloadCancel {
    cancelled: AtomicBool,
    /// Puede haber varios yt-dlp a la vez cuando se baja una playlist.
    pids: Mutex<HashSet<u32>>,
}

impl DownloadCancel {
    pub fn reset(&self) {
        self.cancelled.store(false, Ordering::Release);
        self.pids.lock().clear();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        let running: Vec<u32> = self.pids.lock().iter().copied().collect();
        running.into_iter().for_each(kill_tree);
    }

    /// Registra el proceso en curso; si se canceló justo antes, lo corta enseguida.
    fn track(&self, child: &Child) {
        self.pids.lock().insert(child.id());
        if self.is_cancelled() {
            kill_tree(child.id());
        }
    }

    fn untrack(&self, pid: u32) {
        self.pids.lock().remove(&pid);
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
    let pid = pid.to_string();
    let (program, args) = if cfg!(windows) {
        ("taskkill", vec!["/PID", &pid, "/T", "/F"])
    } else {
        ("kill", vec![pid.as_str()])
    };
    let _ = hidden_command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Arranca yt-dlp y lo registra para poder cancelarlo.
fn spawn_tracked(mut cmd: Command, cancel: &DownloadCancel) -> Result<Child> {
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("No se pudo iniciar yt-dlp")?;
    cancel.track(&child);
    Ok(child)
}

/// Espera a que yt-dlp termine; si pasa el límite, lo corta.
fn run_tracked(cmd: Command, cancel: &DownloadCancel, limit: Duration) -> Result<Output> {
    let child = spawn_tracked(cmd, cancel)?;
    let pid = child.id();
    let (done, waiting) = std::sync::mpsc::channel::<()>();
    let watchdog = std::thread::spawn(move || {
        if waiting.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            kill_tree(pid);
        }
    });
    let out = child.wait_with_output();
    drop(done);
    let _ = watchdog.join();
    cancel.untrack(pid);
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

/// yt-dlp del runtime de Download Any, con su salida siempre en UTF-8.
fn ytdlp_command() -> Result<Command> {
    let program = find_ytdlp_binary()
        .context("No se encontró yt-dlp en el runtime de Download Any ni en PATH.")?;
    let mut cmd = hidden_command(program);
    cmd.env("PYTHONIOENCODING", "utf-8:replace")
        .env("PYTHONUTF8", "1")
        .args(runtime_args());
    Ok(cmd)
}

/// Carpeta de ffmpeg, como la pide yt-dlp en `--ffmpeg-location`.
fn ffmpeg_dir() -> Result<PathBuf> {
    let ffmpeg = find_ffmpeg_binary()
        .context("No se encontró ffmpeg en el runtime de Download Any ni en PATH.")?;
    Ok(ffmpeg.parent().unwrap_or(Path::new(".")).to_path_buf())
}

fn youtube_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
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

/// YouTube está frenando la conexión o la cuenta: seguir pidiendo solo lo empeora.
pub fn is_rate_limited(error: &str) -> bool {
    let error = error.to_lowercase();
    ["try again later", "http error 429", "too many requests", "not a bot"]
        .iter()
        .any(|sign| error.contains(sign))
}

/// Lista los resultados de un enlace o búsqueda, sin descargar nada.
fn list_entries(target: &str, extra: &[&str], cancel: &DownloadCancel) -> Result<Value> {
    let mut cmd = ytdlp_command()?;
    cmd.args(["--flat-playlist", "-J", "--no-warnings"])
        .args(extra)
        .arg(target);
    let out = run_tracked(cmd, cancel, Duration::from_secs(90))?;
    if !out.status.success() {
        bail!("{}", last_error_line(&out.stderr));
    }
    serde_json::from_slice(&out.stdout).context("yt-dlp devolvió datos inesperados")
}

/// Texto de un campo del JSON de yt-dlp, o vacío si no está.
fn json_text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().trim().to_string()
}

/// Lee qué canciones trae una playlist, sin descargar nada.
pub fn inspect_playlist(raw_url: &str, cancel: &DownloadCancel) -> Result<PlaylistInfo> {
    let url = require_http_url(raw_url)?;
    let limit = MAX_PLAYLIST_ENTRIES.to_string();
    let json = list_entries(url, &["--yes-playlist", "--playlist-end", &limit], cancel)
        .context("No se pudo leer la playlist")?;
    let info = parse_playlist(&json);
    if info.entries.is_empty() {
        bail!("Ese enlace no tiene canciones para descargar (¿la playlist es privada?)");
    }
    Ok(info)
}

/// Interpreta el JSON de `yt-dlp --flat-playlist -J`.
pub fn parse_playlist(json: &Value) -> PlaylistInfo {
    let from_youtube =
        |v: &Value| ["ie_key", "extractor_key"].iter().any(|k| json_text(v, k).starts_with("Youtube"));

    let raw_title = json_text(json, "title");
    // YouTube Music antepone "Album - " al nombre de los discos
    let title = raw_title.strip_prefix("Album - ").unwrap_or(&raw_title);
    let mut info = PlaylistInfo {
        title: if title.is_empty() { "Playlist".into() } else { title.to_string() },
        ..Default::default()
    };

    let Some(entries) = json["entries"].as_array() else {
        return info;
    };
    let mut seen = HashSet::new();
    for entry in entries {
        let id = json_text(entry, "id");
        let title = json_text(entry, "title");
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
            youtube_url(&id)
        } else {
            let url = json_text(entry, "url");
            if url.is_empty() { json_text(entry, "webpage_url") } else { url }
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

/// Datos de la canción para encontrar su videoclip.
#[derive(Debug, Clone, Default)]
pub struct CanvasSong {
    pub artist: String,
    pub title: String,
    pub duration_secs: f64,
    /// Se sabe de antemano que su enlace es solo la tapa quieta: se va directo a buscar el video.
    pub audio_only: bool,
}

impl From<&Track> for CanvasSong {
    fn from(t: &Track) -> Self {
        Self {
            artist: t.artist.clone(),
            title: t.title.clone(),
            duration_secs: t.duration_secs,
            audio_only: is_audio_only_upload(Path::new(&t.path)),
        }
    }
}

/// Un resultado de la búsqueda de YouTube.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoCandidate {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_secs: f64,
}

/// Canal con el que YouTube Music sube las canciones "solo audio", con la tapa quieta de fondo.
const AUDIO_ONLY_CHANNEL: &str = " - Topic";

/// Pasa a minúsculas, saca tildes y deja solo palabras, para comparar nombres.
fn words(text: &str) -> Vec<String> {
    let folded: String = text
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '.'))
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            'ÿ' | 'ý' => 'y',
            '$' => 's',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().map(str::to_string).collect()
}

/// "Womanizer (Deluxe Version) [feat. X]" → "Womanizer"
fn core_title(title: &str) -> String {
    let cut = title.find(['(', '[']).filter(|i| *i > 0).unwrap_or(title.len());
    let base = &title[..cut];
    let lower = base.to_lowercase();
    // Solo se corta si los índices siguen siendo válidos en el texto original
    let end = [" feat", " ft.", " - remaster", " - 20", " - 19"]
        .iter()
        .filter_map(|m| lower.find(m))
        .filter(|i| *i > 0 && base.is_char_boundary(*i))
        .min()
        .unwrap_or(base.len());
    base[..end].trim().to_string()
}

/// Elige el videoclip de la canción entre los resultados, o ninguno si no hay uno confiable:
/// es mejor quedarse sin Canvas que poner el de otra canción.
pub fn pick_music_video<'a>(
    candidates: &'a [VideoCandidate],
    song: &CanvasSong,
) -> Option<&'a VideoCandidate> {
    let title = words(&core_title(&song.title));
    if title.is_empty() {
        return None;
    }
    let full_title = words(&song.title);
    let artists: Vec<String> = song
        .artist
        .split([',', ';', '&', '/', '·'])
        .chain(std::iter::once(song.artist.as_str()))
        .map(|a| words(a).concat())
        .filter(|a| !a.is_empty())
        .collect();

    let mut best: Option<(i32, &VideoCandidate)> = None;
    for c in candidates {
        let cand = words(&c.title);
        let has = |w: &str| cand.iter().any(|x| x == w);
        // Una palabra descarta al video solo si no es parte del nombre de la canción
        let extra = |list: &[&str]| {
            list.iter().any(|w| has(w) && !full_title.iter().any(|t| t == w))
        };
        if !title.iter().all(|w| has(w)) || c.channel.ends_with(AUDIO_ONLY_CHANNEL) {
            continue;
        }
        if extra(&[
            "audio", "cover", "karaoke", "reaction", "instrumental",
            "remix", "teaser", "trailer", "behind", "making", "sub", "subtitulado", "subtitulada",
            "traducida", "sped", "slowed", "8d", "nightcore", "hour", "hours", "hora", "horas",
            "tutorial", "choreography", "dance", "mashup",
        ]) {
            continue;
        }
        if c.duration_secs > 0.0
            && (c.duration_secs < 40.0
                || (song.duration_secs > 0.0 && (c.duration_secs - song.duration_secs).abs() > 150.0))
        {
            continue;
        }

        let channel = words(&c.channel).concat();
        let own_channel = artists.iter().any(|a| {
            channel.strip_prefix(a.as_str()).is_some_and(|rest| {
                matches!(rest, "" | "vevo" | "official" | "oficial" | "tv" | "music" | "musica")
            })
        });
        let joined = cand.concat();
        let named = artists.iter().any(|a| joined.contains(a.as_str()));
        let official = has("official") || has("oficial");
        // En cumbia y cuarteto el video oficial suele ser en vivo: vale solo si lo subió el artista
        let live = extra(&["live", "vivo", "concert", "concierto"]);
        if !own_channel && (live || !(named && official)) {
            continue;
        }

        let mut score = 0;
        if own_channel {
            score += 4;
        }
        if official {
            score += 3;
        }
        if ["video", "videoclip", "mv"].iter().any(|w| has(w)) {
            score += 3;
        }
        if live {
            score -= 7;
        }
        // Se mueven, pero son el último recurso
        if extra(&["lyric", "lyrics", "letra", "letras", "visualizer", "visualiser"]) {
            score -= 8;
        }
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, c));
        }
    }
    best.map(|(_, c)| c)
}

/// Interpreta el JSON de una búsqueda `ytsearchN:` con `--flat-playlist -J`.
pub fn parse_search(json: &Value) -> Vec<VideoCandidate> {
    json["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| VideoCandidate {
            id: json_text(e, "id"),
            title: json_text(e, "title"),
            channel: json_text(e, if e["channel"].is_string() { "channel" } else { "uploader" }),
            duration_secs: e["duration"].as_f64().unwrap_or(0.0),
        })
        .filter(|c| c.id.len() == 11)
        .collect()
}

fn search_music_video(
    song: &CanvasSong,
    cancel: &DownloadCancel,
) -> Result<Option<VideoCandidate>> {
    let query = format!("ytsearch8:{} {} official video", song.artist, core_title(&song.title));
    let json = list_entries(&query, &[], cancel).context("No se pudo buscar el videoclip")?;
    Ok(pick_music_video(&parse_search(&json), song).cloned())
}

/// Dónde empieza el loop: al 25% del video, para saltear las introducciones.
fn canvas_start(total_secs: f64) -> f64 {
    if total_secs > 25.0 {
        (total_secs * 0.25).min((total_secs - 10.0).max(0.0))
    } else {
        0.0
    }
}

/// Baja un video y deja un loop de 10 segundos. Si se sabe cuánto dura, baja solo ese tramo.
fn canvas_from_video(
    url: &str,
    track_id: &str,
    known_duration: f64,
    cancel: &DownloadCancel,
) -> Result<Option<PathBuf>> {
    let tmp_dir = std::env::temp_dir().join(format!("play_any_dl_canvas_{track_id}"));
    // Ok(None): yt-dlp lo salteó por ser "solo audio"
    let download = |section: Option<f64>| -> Result<Option<PathBuf>> {
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir)?;
        let mut cmd = ytdlp_command()?;
        cmd.args(["--no-playlist", "--playlist-items", "1", "--match-filters"])
            .arg(format!(
                "channel!$=?'{AUDIO_ONLY_CHANNEL}' & description!*=?'{AUDIO_ONLY_MARK}'"
            ))
            .arg("--ffmpeg-location")
            .arg(ffmpeg_dir()?)
            .args([
                "-f",
                "bestvideo[height<=720][ext=mp4]/bestvideo[height<=720]/best[height<=720]/best",
                "-o",
            ])
            .arg(tmp_dir.join("src.%(ext)s"));
        if let Some(start) = section {
            cmd.arg("--download-sections")
                .arg(format!("*{start:.1}-{:.1}", start + 11.0));
        }
        cmd.arg(url);
        // Si el tramo se traba, se corta y se baja el video completo
        let limit = Duration::from_secs(if section.is_some() { 40 } else { 180 });
        let out = run_tracked(cmd, cancel, limit)?;
        if !out.status.success() {
            bail!("{}", last_error_line(&out.stderr));
        }
        Ok(fs::read_dir(&tmp_dir)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|p| p.is_file()))
    };

    let saved = (|| {
        let section = (known_duration > 25.0).then(|| canvas_start(known_duration));
        let partial = section.map(|s| download(Some(s)));
        cancel.check()?;
        let (video, start_secs) = match partial {
            Some(Ok(video)) => (video, 0.0),
            _ => {
                let video = download(None)?;
                let total = video
                    .as_deref()
                    .and_then(|v| probe_video(v).ok())
                    .map_or(0.0, |p| p.duration_secs);
                (video, canvas_start(total))
            }
        };
        let Some(video) = video else {
            return Ok(None);
        };
        let clip = trim_canvas_clip(&CanvasTrimRequest {
            track_id: track_id.to_string(),
            source_video_path: video.to_string_lossy().into_owned(),
            start_secs,
            duration_secs: 10.0,
        })?;
        if is_still_image_clip(&clip) {
            let _ = fs::remove_file(&clip);
            return Ok(None);
        }
        Ok(Some(clip))
    })();
    let _ = fs::remove_dir_all(&tmp_dir);
    saved
}

/// Deja un loop de 10 segundos como Canvas de la canción. Si el enlace es "solo audio"
/// (la tapa quieta), busca el videoclip oficial en YouTube.
/// Devuelve `Ok(None)` si la canción no tiene un videoclip confiable.
pub fn download_canvas(
    raw_url: &str,
    track_id: &str,
    song: &CanvasSong,
    cancel: &DownloadCancel,
) -> Result<Option<PathBuf>> {
    let url = require_http_url(raw_url)?;
    if !song.audio_only {
        let own = canvas_from_video(url, track_id, song.duration_secs, cancel)?;
        if own.is_some() || song.title.is_empty() {
            return Ok(own);
        }
    }
    let Some(found) = search_music_video(song, cancel)? else {
        return Ok(None);
    };
    canvas_from_video(&youtube_url(&found.id), track_id, found.duration_secs, cancel)
}

pub struct QuickDownloadOutcome {
    pub saved_audio_path: PathBuf,
    pub track_id: String,
    /// `Ok(None)` si no se pidió o no tiene videoclip; `Err` si falló al bajarlo.
    pub canvas: Result<Option<PathBuf>>,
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

    emit(DownloadProgressEvent::new("starting", 5.0, format!("Resolviendo audio en {} con yt-dlp...", fmt.to_uppercase())));

    // Lo que está a medio bajar va aparte: a la biblioteca solo llega el archivo terminado
    static NEXT_JOB: AtomicU32 = AtomicU32::new(0);
    let work_dir = std::env::temp_dir().join(format!(
        "play_any_dl_{}_{}",
        std::process::id(),
        NEXT_JOB.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&work_dir);

    let mut cmd = ytdlp_command()?;
    cmd.args(["--newline", "--no-quiet", "--progress", "--progress-template"])
        .arg("download:DLPROG|%(progress._percent_str)s")
        // Como JSON (la `j`) la ruta llega solo con ASCII: el yt-dlp.exe de Windows no escribe
        // en UTF-8 y las canciones con tilde se perdían
        .args(["--no-simulate", "--print", "after_move:SAVED_FILE|%(filepath)j"])
        .arg("--ffmpeg-location")
        .arg(ffmpeg_dir()?)
        .args(["-P", &out_dir, "-P", &format!("temp:{}", work_dir.to_string_lossy())])
        .args(["-o", "%(title)s [%(id)s].%(ext)s", "-f", "bestaudio/best"])
        .args(["-x", "--audio-format", fmt, "--audio-quality", "0"])
        .args(["--no-playlist", "--playlist-items", "1"])
        .args(["--embed-thumbnail", "--embed-metadata"])
        .arg(raw_url);
    let mut child = spawn_tracked(cmd, cancel)?;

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
            emit(DownloadProgressEvent::new("downloading", scaled.clamp(10.0, 92.0), format!("Descargando audio ({:.0}%)...", pct_num)));
        } else if let Some(path) = line.strip_prefix("SAVED_FILE|") {
            saved_path = serde_json::from_str(path).ok();
        } else if line.contains("[ExtractAudio]") || line.contains("[EmbedThumbnail]") {
            emit(DownloadProgressEvent::new("processing", if req.auto_canvas { 68.0 } else { 90.0 }, "Incrustando portada y metadatos..."));
        }
    }

    let pid = child.id();
    let status = child.wait();
    cancel.untrack(pid);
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

    let canvas = if req.auto_canvas {
        emit(DownloadProgressEvent::new("canvas", 75.0, "Buscando su videoclip para el Canvas..."));
        let song = read_track_metadata(&audio_path)
            .map(|t| CanvasSong::from(&t))
            .unwrap_or_default();
        download_canvas(raw_url, &track_id, &song, cancel)
    } else {
        Ok(None)
    };

    emit(DownloadProgressEvent::new("done", 100.0, "¡Canción agregada a tu biblioteca!"));

    Ok(QuickDownloadOutcome {
        saved_audio_path: audio_path,
        track_id,
        canvas,
    })
}
