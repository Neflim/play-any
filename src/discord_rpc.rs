use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::mpsc::{self, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

/// Public Discord application client ID for Rich Presence ("Play Any").
/// Users can also override via `PLAY_ANY_DISCORD_APP_ID` env var if desired.
const DEFAULT_DISCORD_APP_ID: &str = "1318276492817096734";

#[derive(Debug, Clone)]
enum RpcCommand {
    Update {
        title: String,
        artist: String,
        album: String,
        codec: String,
        is_playing: bool,
        position_secs: f64,
        duration_secs: f64,
    },
    Clear,
    SetEnabled(bool),
}

/// Zero-dependency pure-Rust Discord Rich Presence client over Windows Named Pipes (`\\.\pipe\discord-ipc-*`).
/// Silently stays dormant if Discord isn't open and reconnects automatically when Discord starts.
pub struct DiscordRpc {
    tx: Sender<RpcCommand>,
}

impl DiscordRpc {
    pub fn start(initial_enabled: bool) -> Self {
        let (tx, rx) = mpsc::channel::<RpcCommand>();
        let app_id = std::env::var("PLAY_ANY_DISCORD_APP_ID")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_DISCORD_APP_ID.to_string());

        std::thread::Builder::new()
            .name("play-any-discord-rpc".to_string())
            .spawn(move || {
                let mut enabled = initial_enabled;
                let mut pipe: Option<File> = None;
                let mut nonce: u64 = 1;

                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        RpcCommand::SetEnabled(v) => {
                            enabled = v;
                            if !enabled {
                                if let Some(ref mut f) = pipe {
                                    let _ = send_clear(f, &mut nonce);
                                }
                                pipe = None;
                            }
                        }
                        RpcCommand::Clear => {
                            if let Some(ref mut f) = pipe
                                && send_clear(f, &mut nonce).is_err()
                            {
                                pipe = None;
                            }
                        }
                        RpcCommand::Update {
                            title,
                            artist,
                            album,
                            codec,
                            is_playing,
                            position_secs,
                            duration_secs,
                        } => {
                            if !enabled {
                                continue;
                            }
                            if pipe.is_none() {
                                pipe = connect_and_handshake(&app_id);
                            }
                            let Some(ref mut f) = pipe else {
                                continue;
                            };
                            let res = if is_playing {
                                send_listening_activity(
                                    f,
                                    &mut nonce,
                                    &title,
                                    &artist,
                                    &album,
                                    &codec,
                                    position_secs,
                                    duration_secs,
                                )
                            } else {
                                send_paused_activity(f, &mut nonce, &title, &artist, &codec)
                            };
                            if res.is_err() {
                                pipe = None;
                            }
                        }
                    }
                }
            })
            .ok();

        Self { tx }
    }

    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.tx.send(RpcCommand::SetEnabled(enabled));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &self,
        title: String,
        artist: String,
        album: String,
        codec: String,
        is_playing: bool,
        position_secs: f64,
        duration_secs: f64,
    ) {
        let _ = self.tx.send(RpcCommand::Update {
            title,
            artist,
            album,
            codec,
            is_playing,
            position_secs,
            duration_secs,
        });
    }

    pub fn clear(&self) {
        let _ = self.tx.send(RpcCommand::Clear);
    }
}

#[cfg(windows)]
fn connect_and_handshake(client_id: &str) -> Option<File> {
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{i}");
        if let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) {
            let handshake = serde_json::json!({
                "v": 1,
                "client_id": client_id,
            });
            if write_frame(&mut file, 0, &handshake.to_string()).is_ok()
                && read_frame(&mut file).is_ok()
            {
                return Some(file);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn connect_and_handshake(_client_id: &str) -> Option<File> {
    None
}

fn write_frame(file: &mut File, op: u32, payload: &str) -> std::io::Result<()> {
    let bytes = payload.as_bytes();
    let mut header = [0u8; 8];
    header[0..4].copy_from_slice(&op.to_le_bytes());
    header[4..8].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    file.write_all(&header)?;
    file.write_all(bytes)?;
    file.flush()
}

fn read_frame(file: &mut File) -> std::io::Result<String> {
    let mut header = [0u8; 8];
    file.read_exact(&mut header)?;
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 256 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Discord IPC frame too large",
        ));
    }
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

#[allow(clippy::too_many_arguments)]
fn send_listening_activity(
    file: &mut File,
    nonce: &mut u64,
    title: &str,
    artist: &str,
    album: &str,
    codec: &str,
    position_secs: f64,
    duration_secs: f64,
) -> std::io::Result<()> {
    *nonce += 1;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let start = now.saturating_sub(position_secs.max(0.0) as u64);
    let timestamps = if duration_secs > 1.0 {
        let end = start + (duration_secs as u64);
        serde_json::json!({ "start": start, "end": end })
    } else {
        serde_json::json!({ "start": start })
    };

    let state_line = if album.is_empty() || album == "Sencillos" {
        format!("{artist} · {codec}")
    } else {
        format!("{artist} — {album}")
    };

    let payload = serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": {
                "type": 2,
                "details": truncate_discord(title, 120),
                "state": truncate_discord(&state_line, 120),
                "timestamps": timestamps,
                "assets": {
                    "large_text": format!("Play Any · {codec}"),
                }
            }
        },
        "nonce": nonce.to_string()
    });
    write_frame(file, 1, &payload.to_string())?;
    let _ = read_frame(file);
    Ok(())
}

fn send_paused_activity(
    file: &mut File,
    nonce: &mut u64,
    title: &str,
    artist: &str,
    codec: &str,
) -> std::io::Result<()> {
    *nonce += 1;
    let payload = serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": {
                "type": 2,
                "details": truncate_discord(title, 120),
                "state": truncate_discord(&format!("En pausa · {artist} · {codec}"), 120),
            }
        },
        "nonce": nonce.to_string()
    });
    write_frame(file, 1, &payload.to_string())?;
    let _ = read_frame(file);
    Ok(())
}

fn send_clear(file: &mut File, nonce: &mut u64) -> std::io::Result<()> {
    *nonce += 1;
    let payload = serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": serde_json::Value::Null
        },
        "nonce": nonce.to_string()
    });
    write_frame(file, 1, &payload.to_string())?;
    let _ = read_frame(file);
    Ok(())
}

fn truncate_discord(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
