use crate::config::AppConfig;
use crate::models::{UpdateCheckResult, UpdateProgressEvent};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const GITHUB_OWNER: &str = "Neflim";
const GITHUB_REPO: &str = "play-any";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(windows)]
fn hidden_command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(not(windows))]
fn hidden_command(program: &str) -> Command {
    Command::new(program)
}

fn curl_program() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
}

/// Parses `v1.2.3` or `1.2.3` into a sortable `(major, minor, patch)` tuple.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => latest.trim_start_matches(['v', 'V']) != current.trim_start_matches(['v', 'V']),
    }
}

/// Queries the GitHub Releases API (`Neflim/play-any/releases/latest`) using the OS-native `curl`
/// (zero extra TLS/HTTP bloat in the binary).
pub fn check_for_updates() -> Result<UpdateCheckResult> {
    if crate::flavor::IS_TEST_BUILD {
        bail!("La versión de prueba no se actualiza sola");
    }
    let api_url = format!(
        "https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest"
    );

    let output = hidden_command(curl_program())
        .args([
            "-sS",
            "-L",
            "--max-time",
            "12",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: Play-Any/{CURRENT_VERSION}"),
            "-w",
            "\n%{http_code}",
            &api_url,
        ])
        .stdin(Stdio::null())
        .output()
        .context("No se pudo ejecutar curl para buscar actualizaciones")?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        bail!("Error de red al buscar actualizaciones: {}", err.trim());
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let (body, status_str) = raw.rsplit_once('\n').unwrap_or((raw.as_ref(), "0"));
    let status_code: u16 = status_str.trim().parse().unwrap_or(0);

    if status_code == 404 {
        // No GitHub Releases published yet — treat cleanly as up to date
        return Ok(UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            update_available: false,
            release_name: format!("v{CURRENT_VERSION}"),
            release_notes: "Todavía no hay releases publicados en GitHub. Ya estás usando la última compilación local.".to_string(),
            release_url: format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases"),
            asset_name: None,
            asset_download_url: None,
            asset_size_bytes: None,
            published_at: None,
        });
    }

    if status_code != 200 {
        bail!("GitHub respondió con estado HTTP {status_code}");
    }

    let json: serde_json::Value =
        serde_json::from_str(body).context("Respuesta inválida de GitHub Releases")?;

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(CURRENT_VERSION)
        .to_string();
    let latest_clean = tag.trim_start_matches(['v', 'V']).to_string();
    let release_name = json
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&tag)
        .to_string();
    let release_notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases"));
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    // Pick the Windows .exe binary asset from the release
    let mut asset_name: Option<String> = None;
    let mut asset_download_url: Option<String> = None;
    let mut asset_size_bytes: Option<u64> = None;

    if let Some(assets) = json.get("assets").and_then(|v| v.as_array()) {
        let best = assets
            .iter()
            .find(|a| {
                a.get("name")
                    .and_then(|n| n.as_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("play-any.exe"))
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    a.get("name")
                        .and_then(|n| n.as_str())
                        .is_some_and(|n| {
                            let low = n.to_ascii_lowercase();
                            low.ends_with(".exe") && low.contains("play")
                        })
                })
            });

        if let Some(a) = best {
            asset_name = a.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            asset_download_url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            asset_size_bytes = a.get("size").and_then(|v| v.as_u64());
        }
    }

    let update_available = is_newer_version(CURRENT_VERSION, &latest_clean);

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_clean,
        update_available,
        release_name,
        release_notes,
        release_url,
        asset_name,
        asset_download_url,
        asset_size_bytes,
        published_at,
    })
}

/// Downloads the latest `play-any.exe` asset, validates it as a real Windows PE executable,
/// and spawns a self-replacement script that swaps the running binary and relaunches Play Any.
pub fn download_and_install_update<F>(download_url: &str, emit_progress: F) -> Result<()>
where
    F: Fn(UpdateProgressEvent),
{
    if crate::flavor::IS_TEST_BUILD {
        bail!("La versión de prueba no se actualiza sola");
    }
    if !download_url.starts_with("https://") {
        bail!("URL de descarga inválida");
    }

    let current_exe =
        std::env::current_exe().context("No se pudo localizar el ejecutable actual")?;
    let updates_dir = AppConfig::data_dir().join("updates");
    fs::create_dir_all(&updates_dir).context("No se pudo crear la carpeta de actualizaciones")?;
    let staged_exe = updates_dir.join("play-any-update.exe");
    let _ = fs::remove_file(&staged_exe);

    emit_progress(UpdateProgressEvent {
        stage: "downloading".to_string(),
        percent: 15.0,
        detail: "Descargando nueva versión de Play Any desde GitHub...".to_string(),
    });

    let output = hidden_command(curl_program())
        .args([
            "-fSL",
            "--max-time",
            "180",
            "-H",
            &format!("User-Agent: Play-Any/{CURRENT_VERSION}"),
            "-o",
        ])
        .arg(&staged_exe)
        .arg(download_url)
        .stdin(Stdio::null())
        .output()
        .context("Error al descargar el ejecutable actualizado")?;

    if !output.status.success() {
        let _ = fs::remove_file(&staged_exe);
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Falló la descarga de la actualización: {}", stderr.trim());
    }

    emit_progress(UpdateProgressEvent {
        stage: "verifying".to_string(),
        percent: 80.0,
        detail: "Verificando integridad del ejecutable...".to_string(),
    });

    verify_windows_pe(&staged_exe)?;

    emit_progress(UpdateProgressEvent {
        stage: "installing".to_string(),
        percent: 95.0,
        detail: "Aplicando actualización y reiniciando Play Any...".to_string(),
    });

    spawn_windows_self_replace(&current_exe, &staged_exe)?;
    Ok(())
}

fn verify_windows_pe(path: &Path) -> Result<()> {
    let meta = fs::metadata(path).context("No se encontró el archivo descargado")?;
    if meta.len() < 1_000_000 {
        bail!("El archivo descargado es demasiado pequeño para ser Play Any");
    }
    let mut header = [0u8; 2];
    use std::io::Read;
    let mut f = fs::File::open(path)?;
    f.read_exact(&mut header)?;
    if &header != b"MZ" {
        bail!("El archivo descargado no es un ejecutable Windows válido");
    }
    Ok(())
}

#[cfg(windows)]
fn spawn_windows_self_replace(current_exe: &Path, staged_exe: &Path) -> Result<()> {
    let pid = std::process::id();
    let script_path = std::env::temp_dir().join(format!("play_any_update_{pid}.cmd"));
    let cur = current_exe.to_string_lossy();
    let stg = staged_exe.to_string_lossy();
    let backup = format!("{cur}.old");

    let script = format!(
        "@echo off\r\n\
         setlocal\r\n\
         :waitloop\r\n\
         tasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\n\
         if \"%ERRORLEVEL%\"==\"0\" (\r\n\
           timeout /t 1 /nobreak >NUL\r\n\
           goto waitloop\r\n\
         )\r\n\
         del /F /Q \"{backup}\" >NUL 2>&1\r\n\
         move /Y \"{cur}\" \"{backup}\" >NUL 2>&1\r\n\
         move /Y \"{stg}\" \"{cur}\" >NUL 2>&1\r\n\
         if errorlevel 1 (\r\n\
           move /Y \"{backup}\" \"{cur}\" >NUL 2>&1\r\n\
         ) else (\r\n\
           del /F /Q \"{backup}\" >NUL 2>&1\r\n\
         )\r\n\
         start \"\" \"{cur}\"\r\n\
         del \"%~f0\" >NUL 2>&1\r\n"
    );

    fs::write(&script_path, script).context("No se pudo preparar el script de actualización")?;

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;

    Command::new("cmd.exe")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("No se pudo iniciar el proceso de reemplazo")?;

    Ok(())
}

#[cfg(not(windows))]
fn spawn_windows_self_replace(_current_exe: &Path, _staged_exe: &Path) -> Result<()> {
    bail!("La auto-actualización directa solo está implementada para Windows en esta versión")
}

/// Cleans up leftover `.old` backup file from a previous update, if present.
pub fn cleanup_old_backup() {
    if let Ok(exe) = std::env::current_exe() {
        let mut s = exe.into_os_string();
        s.push(".old");
        let backup = PathBuf::from(s);
        if backup.is_file() {
            let _ = fs::remove_file(backup);
        }
    }
}
