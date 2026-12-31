//! Letras de las canciones: primero lo que ya está en la computadora (archivo .lrc, etiqueta o
//! una búsqueda anterior) y si no, LRCLIB, que es gratis y no pide cuenta.

use crate::config::AppConfig;
use crate::models::Track;
use crate::util::{core_title, http_get, modified_secs, save_json, since_epoch, split_artists, words};
use anyhow::{Context, Result, bail};
use lofty::file::TaggedFileExt;
use lofty::tag::ItemKey;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const API: &str = "https://lrclib.net/api";
const USER_AGENT: &str = "music-player";
/// Si las duraciones difieren más que esto, los tiempos de la letra no coinciden con el audio.
const MAX_DRIFT_SECS: f64 = 3.0;
/// Cada cuánto se vuelve a buscar una letra que no se encontró.
const RETRY_AFTER: Duration = Duration::from_secs(14 * 24 * 3600);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub secs: f64,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    /// Vacío si la letra no tiene tiempos.
    pub synced: Vec<LyricLine>,
    pub plain: String,
    pub instrumental: bool,
}

impl Lyrics {
    fn is_empty(&self) -> bool {
        self.synced.is_empty() && self.plain.is_empty() && !self.instrumental
    }

    /// Lee una letra, tenga tiempos (LRC) o no.
    pub fn parse(text: &str) -> Self {
        let synced = parse_lrc(text);
        let plain = if synced.is_empty() {
            text.trim().to_string()
        } else {
            synced.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
        };
        Self { synced, plain, instrumental: false }
    }
}

/// Segundos de una marca `mm:ss.cc`.
fn parse_stamp(stamp: &str) -> Option<f64> {
    let (min, sec) = stamp.split_once(':')?;
    let secs = f64::from(min.trim().parse::<u32>().ok()?) * 60.0
        + sec.trim().replace(':', ".").parse::<f64>().ok()?;
    secs.is_finite().then_some(secs)
}

/// Interpreta el formato LRC: `[mm:ss.cc] texto`, con una o más marcas por línea.
fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut offset = 0.0;
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(secs) = parse_stamp(tag) {
                stamps.push(secs);
            } else if let Some(ms) = tag.strip_prefix("offset:") {
                offset = ms.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
            } else {
                break;
            }
            rest = after.trim_start();
        }
        // Algunas letras marcan además cada palabra: <mm:ss.cc>
        let mut clean = String::new();
        for (i, part) in rest.split('<').enumerate() {
            match part.split_once('>') {
                Some((stamp, after)) if i > 0 && parse_stamp(stamp).is_some() => clean += after,
                _ if i > 0 => clean.extend(["<", part]),
                _ => clean += part,
            }
        }
        let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        lines.extend(stamps.into_iter().map(|secs| LyricLine { secs, text: clean.clone() }));
    }
    for line in &mut lines {
        line.secs = (line.secs - offset).max(0.0);
    }
    lines.sort_by(|a, b| a.secs.total_cmp(&b.secs));
    lines
}

/// Letra guardada junto a la canción o dentro del archivo.
fn local_lyrics(audio: &Path) -> Option<Lyrics> {
    let sidecar = fs::read_to_string(audio.with_extension("lrc")).ok();
    let text = sidecar.or_else(|| {
        let file = lofty::read_from_path(audio).ok()?;
        file.tags().iter().find_map(|tag| {
            [ItemKey::Lyrics, ItemKey::UnsyncLyrics]
                .into_iter()
                .find_map(|key| tag.get_string(key).map(str::to_string))
        })
    })?;
    Some(Lyrics::parse(&text)).filter(|l| !l.is_empty())
}

/// Lo que se buscó y lo que se encontró; vacío si no hay letra.
#[derive(Serialize, Deserialize)]
struct Cached {
    query: String,
    lyrics: Lyrics,
}

fn cache_path(track: &Track) -> PathBuf {
    AppConfig::data_dir().join("lyrics").join(format!("{}.json", track.id))
}

fn read_cache(path: &Path, query: &str) -> Option<Lyrics> {
    let cached: Cached = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    let age = since_epoch(SystemTime::now()).as_secs().saturating_sub(modified_secs(path));
    let fresh = !cached.lyrics.is_empty() || age < RETRY_AFTER.as_secs();
    (cached.query == query && fresh).then_some(cached.lyrics)
}

/// Busca la letra de una canción. Vacía si no hay; error solo si falló la conexión.
pub fn find(track: &Track, online: bool) -> Result<Lyrics> {
    if let Some(found) = local_lyrics(Path::new(&track.path)) {
        return Ok(found);
    }
    let query = format!("{}|{}", track.artist, track.title);
    let path = cache_path(track);
    if let Some(found) = read_cache(&path, &query) {
        return Ok(found);
    }
    if !online {
        return Ok(Lyrics::default());
    }
    let cached = Cached { query, lyrics: search_online(track)? };
    save_json(&path, &cached);
    Ok(cached.lyrics)
}

fn request(endpoint: &str, params: &[(&str, &str)]) -> Result<Option<Value>> {
    let query: Vec<String> = params
        .iter()
        .map(|(key, value)| format!("{key}={}", utf8_percent_encode(value, NON_ALPHANUMERIC)))
        .collect();
    let (status, body) = http_get(&format!("{API}/{endpoint}?{}", query.join("&")), USER_AGENT)?;
    match status {
        200 => Ok(Some(serde_json::from_str(&body).context("LRCLIB devolvió datos inesperados")?)),
        404 => Ok(None),
        _ => bail!("LRCLIB respondió con estado HTTP {status}"),
    }
}

fn search_online(track: &Track) -> Result<Lyrics> {
    let title = core_title(&track.title);
    let artist = split_artists(&track.artist).next().unwrap_or(&track.artist);
    let names = [("track_name", title.as_str()), ("artist_name", artist)];
    let duration = track.duration_secs.round().to_string();
    let exact = [names[0], names[1], ("duration", &duration)];
    if let Some(found) = request("get", &exact)?.and_then(|v| from_result(&v, track)) {
        return Ok(found);
    }
    let results = request("search", &names)?.unwrap_or_default();
    Ok(pick_result(results.as_array().map_or(&[], Vec::as_slice), track).unwrap_or_default())
}

/// La mejor letra entre los resultados: con tiempos y de una versión que dure lo mismo.
fn pick_result(results: &[Value], track: &Track) -> Option<Lyrics> {
    results
        .iter()
        .filter_map(|r| {
            let lyrics = from_result(r, track)?;
            let drift = drift_secs(r, track);
            Some((lyrics.synced.is_empty(), drift, lyrics))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, lyrics)| lyrics)
}

fn drift_secs(result: &Value, track: &Track) -> f64 {
    (result["duration"].as_f64().unwrap_or(0.0) - track.duration_secs).abs()
}

/// Convierte un resultado de LRCLIB, si es de verdad la misma canción.
fn from_result(result: &Value, track: &Track) -> Option<Lyrics> {
    let text = |key: &str| result[key].as_str().unwrap_or_default();
    let same_title =
        words(&core_title(text("trackName"))) == words(&core_title(&track.title));
    let theirs = words(text("artistName")).concat();
    let same_artist = split_artists(&track.artist)
        .map(|a| words(a).concat())
        .any(|a| !a.is_empty() && theirs.contains(&a));
    if !same_title || !same_artist {
        return None;
    }
    let mut lyrics = Lyrics::parse(text("syncedLyrics"));
    if lyrics.synced.is_empty() || drift_secs(result, track) > MAX_DRIFT_SECS {
        let plain = text("plainLyrics").trim();
        if !plain.is_empty() {
            lyrics.plain = plain.to_string();
        }
        lyrics.synced.clear();
    }
    lyrics.instrumental = result["instrumental"].as_bool().unwrap_or(false);
    (!lyrics.is_empty()).then_some(lyrics)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn track(artist: &str, title: &str, duration_secs: f64) -> Track {
        Track { artist: artist.into(), title: title.into(), duration_secs, ..Track::default() }
    }

    #[test]
    fn reads_timed_lyrics() {
        let l = Lyrics::parse(
            "[ar:Alguien]\n[offset:500]\n[00:10.50] Uno\n[01:05.00][00:20.00]Coro\n\n[00:12.5]\n",
        );
        let lines: Vec<_> = l.synced.iter().map(|l| (l.secs, l.text.as_str())).collect();
        assert_eq!(lines, [(10.0, "Uno"), (12.0, ""), (19.5, "Coro"), (64.5, "Coro")]);
        assert_eq!(Lyrics::parse("[00:01.00] <00:01.00> Una <00:01.50> línea").synced[0].text, "Una línea");
        assert_eq!(Lyrics::parse("[00:01.00] a < b").synced[0].text, "a < b");
    }

    #[test]
    fn plain_lyrics_have_no_times() {
        let l = Lyrics::parse("Primera\n[Coro]\nSegunda\n");
        assert!(l.synced.is_empty());
        assert_eq!(l.plain, "Primera\n[Coro]\nSegunda");
        assert!(Lyrics::parse("  \n").is_empty());
    }

    #[test]
    fn picks_the_version_that_matches_the_audio() {
        let result = |title: &str, artist: &str, duration: f64, synced: Option<&str>| {
            json!({ "trackName": title, "artistName": artist, "duration": duration,
                    "syncedLyrics": synced, "plainLyrics": "sin tiempos", "instrumental": false })
        };
        let song = track("Beyoncé, Shakira", "Tema (Deluxe)", 200.0);
        let results = [
            result("Otro tema", "Shakira", 200.0, Some("[00:01.00] mal")),
            result("Tema", "Otra persona", 200.0, Some("[00:01.00] mal")),
            result("Tema", "BEYONCE feat. Shakira", 260.0, Some("[00:01.00] remix")),
            result("tema", "Beyoncé", 201.0, Some("[00:01.00] bien")),
            result("Tema", "Beyoncé", 200.0, None),
        ];
        assert_eq!(pick_result(&results, &song).unwrap().synced[0].text, "bien");
        // Si solo hay una versión de otra duración, sirve la letra pero no sus tiempos
        let other = pick_result(&results[2..3], &song).unwrap();
        assert_eq!((other.synced.len(), other.plain.as_str()), (0, "sin tiempos"));
        assert_eq!(pick_result(&results[..2], &song), None);
    }
}
