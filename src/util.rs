//! Ayudas chicas que usan varios módulos.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Comando que en Windows no abre una ventana de consola.
pub fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// `curl` del sistema: evita sumar una biblioteca de red al ejecutable.
pub fn curl_command(user_agent: &str, max_secs: u32) -> Command {
    let mut cmd = hidden_command(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args(["-sSL", "--max-time", &max_secs.to_string(), "-A", user_agent]).stdin(Stdio::null());
    cmd
}

/// Pide una dirección y devuelve el código HTTP y el texto de la respuesta.
pub fn http_get(url: &str, user_agent: &str) -> Result<(u16, String)> {
    let output = curl_command(user_agent, 12)
        .args(["-w", "\n%{http_code}", url])
        .output()
        .context("No se pudo ejecutar curl")?;
    if !output.status.success() {
        bail!("Error de red: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let (body, status) = raw.rsplit_once('\n').context("Respuesta vacía")?;
    Ok((status.trim().parse().unwrap_or(0), body.to_string()))
}

/// Guarda un valor como JSON. Escribe aparte y recién al final reemplaza el archivo: si se corta
/// la luz a mitad de camino no se pierde lo anterior.
pub fn save_json(path: &Path, value: &impl Serialize) {
    let tmp = path.with_extension("json.tmp");
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&tmp, serde_json::to_string_pretty(value)?))
        .and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = saved {
        eprintln!("[play-any] No se pudo guardar {}: {e}", path.display());
    }
}

/// Tiempo desde 1970.
pub fn since_epoch(time: SystemTime) -> Duration {
    time.duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// Fecha de modificación de un archivo, en segundos desde 1970 (0 si no se puede leer).
pub fn modified_secs(path: &Path) -> u64 {
    path.metadata()
        .and_then(|m| m.modified())
        .map_or(0, |time| since_epoch(time).as_secs())
}

/// Identificador corto y estable para un texto.
pub fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Pasa a minúsculas, saca tildes y deja solo palabras, para comparar nombres.
pub fn words(text: &str) -> Vec<String> {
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
pub fn core_title(title: &str) -> String {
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

/// Cada artista de "Beyoncé, Shakira" por separado, sin espacios de más.
pub fn split_artists(artist: &str) -> impl Iterator<Item = &str> {
    artist.split([',', ';', '&', '/', '·']).map(str::trim).filter(|a| !a.is_empty())
}
