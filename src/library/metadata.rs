use crate::canvas::extract_youtube_id;
use crate::config::{AppConfig, find_ffmpeg_binary};
use crate::models::Track;
use crate::util::{hidden_command, modified_secs, short_hash};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::{MimeType, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub fn is_supported_audio_extension(ext: &str) -> bool {
    matches!(
        ext,
        "opus" | "flac" | "m4a" | "mp3" | "wav" | "ogg" | "oga" | "aac"
    )
}

pub fn track_id_for_path(path: &Path) -> String {
    short_hash(&path.to_string_lossy().replace('/', "\\").to_lowercase())
}

/// Cleans YouTube Music / yt-dlp channel suffixes such as ` - Topic`.
fn clean_artist_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_suffix(" - Topic")
        .or_else(|| trimmed.strip_suffix(" - topic"))
        .unwrap_or(trimmed)
        .trim();
    if stripped.is_empty() {
        "Artista desconocido".to_string()
    } else {
        stripped.to_string()
    }
}

/// Strips `[11-char-youtube-id]` from a filename stem for clean fallback titles.
fn strip_yt_id_from_stem(stem: &str) -> String {
    if let Some(close) = stem.rfind(']')
        && let Some(open) = stem[..close].rfind('[')
    {
        let inside = &stem[open + 1..close];
        if inside.len() == 11
            && inside
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            let mut s = stem.to_string();
            s.replace_range(open..=close, "");
            return s.trim().to_string();
        }
    }
    stem.trim().to_string()
}

/// Attempts to infer `(artist, title)` from common YouTube filenames like `Artist - Song Title`.
fn split_artist_title(clean_stem: &str) -> (Option<String>, String) {
    if let Some((left, right)) = clean_stem.split_once(" - ") {
        let a = left.trim();
        let t = right.trim();
        if !a.is_empty() && !t.is_empty() {
            return (Some(clean_artist_name(a)), t.to_string());
        }
    }
    (None, clean_stem.to_string())
}

fn format_sample_rate_khz(sr: u32) -> String {
    let khz = sr as f64 / 1000.0;
    if (khz - khz.round()).abs() < 0.05 {
        format!("{} kHz", khz.round() as u32)
    } else {
        format!("{khz:.1} kHz")
    }
}

pub fn find_cached_cover(track_id: &str) -> Option<PathBuf> {
    let dir = AppConfig::covers_dir();
    for ext in ["jpg", "png", "webp"] {
        let p = dir.join(format!("{track_id}.{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn cache_cover_bytes(track_id: &str, mime: Option<&MimeType>, data: &[u8]) -> bool {
    if data.len() < 64 {
        return false;
    }
    let dir = AppConfig::covers_dir();
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let ext = match mime {
        Some(MimeType::Png) => "png",
        Some(MimeType::Unknown(m)) if m.to_ascii_lowercase().contains("webp") => "webp",
        _ => {
            if data.starts_with(b"\x89PNG") {
                "png"
            } else if data.len() > 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
                "webp"
            } else {
                "jpg"
            }
        }
    };
    let dest = dir.join(format!("{track_id}.{ext}"));
    fs::write(dest, data).is_ok()
}

/// Así empieza la descripción de las canciones "solo audio" de YouTube Music.
pub const AUDIO_ONLY_MARK: &str = "Provided to YouTube by";

/// yt-dlp guarda la descripción del video en el archivo: así se reconocen las canciones de
/// YouTube Music que son solo la tapa quieta, sin volver a consultar a YouTube.
pub fn is_audio_only_upload(path: &Path) -> bool {
    // En MP3 la descripción va en un campo propio que lofty no expone: se busca en la cabecera
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")) {
        let mut head = Vec::new();
        return fs::File::open(path)
            .and_then(|f| f.take(1024 * 1024).read_to_end(&mut head))
            .is_ok_and(|_| head.windows(AUDIO_ONLY_MARK.len()).any(|w| w == AUDIO_ONLY_MARK.as_bytes()));
    }
    let Some(file) = Probe::open(path).ok().and_then(|p| p.read().ok()) else {
        return false;
    };
    file.tags().iter().any(|tag| {
        tag.get_string(ItemKey::Description).is_some_and(|d| d.starts_with(AUDIO_ONLY_MARK))
    })
}

/// Deja cuadrada la portada guardada de una canción: las de YouTube son 16:9, con la tapa en
/// el centro y relleno a los costados. No toca el archivo de audio.
pub fn square_cover(track_id: &str) -> Option<()> {
    let cover = find_cached_cover(track_id)?;
    let ffmpeg = find_ffmpeg_binary()?;
    let done = cover.with_extension("jpg");
    let tmp = cover.with_extension("tmp.jpg");
    let status = hidden_command(ffmpeg)
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(&cover)
        // Las de 4:3 traen además barras negras arriba y abajo
        .args(["-vf", "crop=iw:'if(eq(iw*3,ih*4),iw*9/16,ih)',crop='min(iw,ih)':'min(iw,ih)'"])
        .args(["-frames:v", "1", "-q:v", "2"])
        .arg(&tmp)
        .stdin(std::process::Stdio::null())
        .status();
    if !status.is_ok_and(|s| s.success()) || fs::rename(&tmp, &done).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    if cover != done {
        let _ = fs::remove_file(cover);
    }
    Some(())
}

pub fn read_track_metadata(path: &Path) -> Option<Track> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() < 512 {
        return None;
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !is_supported_audio_extension(&ext) {
        return None;
    }

    let id = track_id_for_path(path);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Sin título")
        .to_string();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Sin título");

    let youtube_id = extract_youtube_id(stem);
    let clean_stem = strip_yt_id_from_stem(stem);
    let (inferred_artist, inferred_title) = split_artist_title(&clean_stem);

    let modified_unix = modified_secs(path);

    let probed = Probe::open(path)
        .ok()
        .and_then(|p| p.guess_file_type().ok())
        .and_then(|p| p.read().ok());

    let mut title = inferred_title;
    let mut artist = inferred_artist.unwrap_or_else(|| "Artista desconocido".to_string());
    let mut album = "Sencillos".to_string();
    let mut album_artist: Option<String> = None;
    let mut year: Option<u32> = None;
    let mut track_number: Option<u32> = None;
    let mut duration_secs = 0.0;
    let mut bitrate_kbps: Option<u32> = None;
    let mut sample_rate: Option<u32> = None;
    let mut bit_depth: Option<u8> = None;
    let mut channels: Option<u8> = None;
    let mut has_cover = find_cached_cover(&id).is_some();
    let mut detected_file_type: Option<FileType> = None;

    if let Some(tagged) = probed {
        detected_file_type = Some(tagged.file_type());
        let props = tagged.properties();
        duration_secs = props.duration().as_secs_f64();
        bitrate_kbps = props.audio_bitrate().or_else(|| props.overall_bitrate());
        sample_rate = props.sample_rate();
        bit_depth = props.bit_depth();
        channels = props.channels();

        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(t) = tag.title() {
                let t = t.trim();
                if !t.is_empty() {
                    title = t.to_string();
                }
            }
            if let Some(a) = tag.artist() {
                let a = a.trim();
                if !a.is_empty() {
                    artist = clean_artist_name(a);
                }
            }
            if let Some(al) = tag.album() {
                let al = al.trim();
                if !al.is_empty() {
                    album = al.to_string();
                }
            }
            if let Some(aa) = tag.get_string(ItemKey::AlbumArtist) {
                let aa = aa.trim();
                if !aa.is_empty() {
                    album_artist = Some(clean_artist_name(aa));
                }
            }
            if let Some(ts) = tag.date()
                && ts.year > 0
            {
                year = Some(ts.year as u32);
            } else if let Some(date_str) = tag
                .get_string(ItemKey::RecordingDate)
                .or_else(|| tag.get_string(ItemKey::ReleaseDate))
                .or_else(|| tag.get_string(ItemKey::Year))
                && date_str.len() >= 4
                && let Ok(y) = date_str[..4].parse::<u32>()
            {
                year = Some(y);
            }
            track_number = tag.track();

            if !has_cover {
                let pic = tag
                    .pictures()
                    .iter()
                    .find(|p| p.pic_type() == PictureType::CoverFront)
                    .or_else(|| tag.pictures().first());
                if let Some(pic) = pic {
                    has_cover = cache_cover_bytes(&id, pic.mime_type(), pic.data());
                }
            }
        }
    }

    // Also look for sidecar cover images in the same folder (cover.jpg / folder.jpg) for album folders (e.g. FLAC albums)
    if !has_cover
        && let Some(parent) = path.parent()
        && album != "Sencillos"
    {
        for sidecar in ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg"] {
            let p = parent.join(sidecar);
            if p.is_file()
                && let Ok(bytes) = fs::read(&p)
                && cache_cover_bytes(&id, None, &bytes)
            {
                has_cover = true;
                break;
            }
        }
    }

    // Refine title/artist if yt-dlp put "Artist - Title" inside the title tag with channel as artist
    if title.contains(" - ") && artist.eq_ignore_ascii_case("Artista desconocido") {
        let (inf_a, inf_t) = split_artist_title(&title);
        if let Some(a) = inf_a {
            artist = a;
            title = inf_t;
        }
    }

    let (codec, is_lossless) = match (ext.as_str(), detected_file_type) {
        ("opus", _) | (_, Some(FileType::Opus)) => ("OPUS".to_string(), false),
        ("flac", _) | (_, Some(FileType::Flac)) => ("FLAC".to_string(), true),
        ("wav", _) | (_, Some(FileType::Wav)) => ("WAV".to_string(), true),
        ("aiff" | "aif", _) | (_, Some(FileType::Aiff)) => ("AIFF".to_string(), true),
        ("m4a" | "aac", _) | (_, Some(FileType::Mp4)) => ("M4A".to_string(), false),
        ("mp3", _) | (_, Some(FileType::Mpeg)) => ("MP3".to_string(), false),
        ("ogg" | "oga", _) | (_, Some(FileType::Vorbis)) => ("OGG".to_string(), false),
        _ => (ext.to_ascii_uppercase(), false),
    };

    // For Opus, Lofty's sample_rate is the input sample rate (often 48000 Hz)
    let display_sr = if codec == "OPUS" && sample_rate.unwrap_or(0) == 0 {
        Some(48_000)
    } else {
        sample_rate
    };

    // Estimate bitrate if Lofty returned None or 0
    if bitrate_kbps.unwrap_or(0) == 0 && duration_secs > 1.0 {
        let est = ((meta.len() as f64 * 8.0) / duration_secs / 1000.0).round() as u32;
        if est > 16 {
            bitrate_kbps = Some(est);
        }
    }

    let quality_badge = if codec == "FLAC" {
        match (bit_depth, display_sr) {
            (Some(bd), Some(sr)) if bd > 0 && sr > 0 => {
                format!("FLAC · {bd}-bit / {}", format_sample_rate_khz(sr))
            }
            (_, Some(sr)) if sr > 0 => format!("FLAC · {}", format_sample_rate_khz(sr)),
            _ => "FLAC · Lossless".to_string(),
        }
    } else if codec == "OPUS" {
        match bitrate_kbps {
            Some(br) if br > 0 => format!("OPUS · {br} kbps"),
            _ => "OPUS · 48 kHz".to_string(),
        }
    } else if is_lossless {
        match (bit_depth, display_sr) {
            (Some(bd), Some(sr)) if bd > 0 && sr > 0 => {
                format!("{codec} · {bd}-bit / {}", format_sample_rate_khz(sr))
            }
            _ => format!("{codec} · Lossless"),
        }
    } else {
        match bitrate_kbps {
            Some(br) if br > 0 => format!("{codec} · {br} kbps"),
            _ => codec.clone(),
        }
    };

    let cover_url = if has_cover {
        Some(format!("/cover/{id}"))
    } else {
        None
    };

    Some(Track {
        id,
        path: path.to_string_lossy().to_string(),
        file_name,
        title,
        artist,
        album,
        album_artist,
        year,
        track_number,
        duration_secs,
        codec,
        extension: ext,
        quality_badge,
        is_lossless,
        bitrate_kbps,
        sample_rate: display_sr,
        bit_depth,
        channels,
        file_size_bytes: meta.len(),
        modified_unix,
        has_cover,
        has_custom_cover: false,
        cover_url,
        youtube_id,
        canvas_path: None,
        canvas_url: None,
        canvas_is_auto: false,
        liked: false,
        play_count: 0,
        last_played_unix: None,
    })
}
