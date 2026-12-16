use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub struct FolderWatcher {
    _watcher: RecommendedWatcher,
}

impl FolderWatcher {
    /// Starts watching all configured library folders and invokes `on_change` (debounced)
    /// whenever audio or video files are added, renamed, or removed (e.g. from Download Any).
    pub fn start<F>(folders: &[String], on_change: F) -> anyhow::Result<Self>
    where
        F: Fn() + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
        let mut watcher = RecommendedWatcher::new(
            move |res| {
                let _ = tx.send(res);
            },
            Config::default(),
        )?;

        for folder in folders {
            let path = Path::new(folder);
            if path.is_dir() {
                let _ = watcher.watch(path, RecursiveMode::Recursive);
            }
        }

        std::thread::Builder::new()
            .name("play-any-watcher".to_string())
            .spawn(move || {
                let debounce = Duration::from_millis(900);
                let mut pending_since: Option<Instant> = None;

                loop {
                    let timeout = if pending_since.is_some() {
                        Duration::from_millis(200)
                    } else {
                        Duration::from_secs(60)
                    };

                    match rx.recv_timeout(timeout) {
                        Ok(Ok(event)) => {
                            let relevant = event.paths.iter().any(|p| {
                                p.extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| e.to_ascii_lowercase())
                                    .is_some_and(|ext| {
                                        matches!(
                                            ext.as_str(),
                                            "opus"
                                                | "flac"
                                                | "m4a"
                                                | "mp3"
                                                | "wav"
                                                | "ogg"
                                                | "oga"
                                                | "aac"
                                                | "mp4"
                                                | "webm"
                                                | "gif"
                                                | "mov"
                                        )
                                    })
                            });
                            if relevant {
                                pending_since = Some(Instant::now());
                            }
                        }
                        Ok(Err(_)) => {}
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Some(since) = pending_since
                                && since.elapsed() >= debounce
                            {
                                pending_since = None;
                                on_change();
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;

        Ok(Self { _watcher: watcher })
    }
}
