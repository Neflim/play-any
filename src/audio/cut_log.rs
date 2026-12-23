//! Registro liviano de cortes de audio.
//!
//! El hilo de audio solo hace un `try_send` a un canal acotado y ya reservado: no pide memoria,
//! no espera y no toca el disco. Un hilo aparte lee el canal, agrega el uso de CPU y escribe.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CHANNEL_CAPACITY: usize = 512;
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const SUMMARY_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutCause {
    /// El decodificador no llegó a preparar música a tiempo.
    BufferEmpty,
    /// Windows no le dio CPU a tiempo al hilo que entrega el sonido.
    AudioThreadLate,
    /// Silencio al abrir el tema siguiente durante un crossfade.
    CrossfadeGap,
    /// La salida de audio falló o cambió.
    OutputLost,
    /// Espera normal al cambiar de tema a mano (no es un corte).
    TrackChange,
    /// Espera normal al adelantar (no es un corte).
    Seek,
}

impl CutCause {
    pub fn label(self) -> &'static str {
        match self {
            Self::BufferEmpty => "sin_musica_preparada",
            Self::AudioThreadLate => "hilo_de_audio_tarde",
            Self::CrossfadeGap => "hueco_en_crossfade",
            Self::OutputLost => "salida_de_audio_caida",
            Self::TrackChange => "cambio_de_tema",
            Self::Seek => "adelantar",
        }
    }

    /// Las esperas que provoca el usuario se anotan, pero no cuentan como cortes.
    pub fn is_real_cut(self) -> bool {
        !matches!(self, Self::TrackChange | Self::Seek)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CutEvent {
    pub unix_ms: u64,
    pub cause: CutCause,
    pub duration_ms: f32,
    /// Música que quedaba preparada al empezar el corte.
    pub buffered_ms: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutTotals {
    pub cuts: u64,
    pub cut_us: u64,
    pub waits: u64,
    pub wait_us: u64,
}

struct Counters {
    cuts: AtomicU64,
    cut_us: AtomicU64,
    waits: AtomicU64,
    wait_us: AtomicU64,
    blocks: AtomicU64,
    min_buffered_us: AtomicU64,
    max_gap_us: AtomicU64,
    dropped: AtomicU64,
    stop: AtomicBool,
}

#[derive(Clone)]
pub struct CutLog {
    tx: SyncSender<CutEvent>,
    counters: Arc<Counters>,
}

impl CutLog {
    /// `path = None` cuenta los cortes sin escribir archivo.
    pub fn start(path: Option<PathBuf>) -> Self {
        let (tx, rx) = sync_channel(CHANNEL_CAPACITY);
        let counters = Arc::new(Counters {
            cuts: AtomicU64::new(0),
            cut_us: AtomicU64::new(0),
            waits: AtomicU64::new(0),
            wait_us: AtomicU64::new(0),
            blocks: AtomicU64::new(0),
            min_buffered_us: AtomicU64::new(u64::MAX),
            max_gap_us: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            stop: AtomicBool::new(false),
        });
        if let Some(path) = path {
            let writer_counters = Arc::clone(&counters);
            let _ = std::thread::Builder::new()
                .name("play-any-cut-log".to_string())
                .spawn(move || writer_loop(&path, &rx, &writer_counters));
        }
        Self { tx, counters }
    }

    /// Seguro para el hilo de audio.
    pub fn record(&self, ev: CutEvent) {
        let us = (ev.duration_ms.max(0.0) * 1000.0) as u64;
        let (count, total) = if ev.cause.is_real_cut() {
            (&self.counters.cuts, &self.counters.cut_us)
        } else {
            (&self.counters.waits, &self.counters.wait_us)
        };
        count.fetch_add(1, Ordering::Relaxed);
        total.fetch_add(us, Ordering::Relaxed);
        if self.tx.try_send(ev).is_err() {
            self.counters.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn totals(&self) -> CutTotals {
        CutTotals {
            cuts: self.counters.cuts.load(Ordering::Relaxed),
            cut_us: self.counters.cut_us.load(Ordering::Relaxed),
            waits: self.counters.waits.load(Ordering::Relaxed),
            wait_us: self.counters.wait_us.load(Ordering::Relaxed),
        }
    }

    pub fn stop(&self) {
        self.counters.stop.store(true, Ordering::Release);
    }
}

pub fn unix_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Lo que pasó en un bloque de audio, visto desde el hilo de audio.
#[derive(Debug, Clone, Copy)]
pub struct BlockReport {
    pub frames: usize,
    pub playing: bool,
    /// Cuadros que salieron en silencio cuando tenía que haber música.
    pub missing: usize,
    pub cause: CutCause,
    /// Música preparada antes de este bloque, en cuadros.
    pub buffered: usize,
}

/// Vive en el hilo de audio y junta los bloques seguidos con silencio en un solo corte.
pub struct CutTracker {
    log: CutLog,
    rate: f32,
    open: Option<CutEvent>,
    last_callback: Option<Instant>,
    last_playing: bool,
    device_buffer_frames: usize,
}

impl CutTracker {
    pub fn new(log: CutLog, rate: u32) -> Self {
        Self {
            log,
            rate: rate.max(1) as f32,
            open: None,
            last_callback: None,
            last_playing: false,
            device_buffer_frames: 0,
        }
    }

    /// La salida se cerró: el tiempo caído se anota aparte.
    pub fn restart(&mut self) {
        self.close();
        self.last_callback = None;
        self.device_buffer_frames = 0;
    }

    pub fn set_rate(&mut self, rate: u32) {
        self.rate = rate.max(1) as f32;
    }

    fn ms(&self, frames: usize) -> f32 {
        frames as f32 * 1000.0 / self.rate
    }

    pub fn on_block(&mut self, now: Instant, b: BlockReport) {
        let counters = &self.log.counters;
        counters.blocks.fetch_add(1, Ordering::Relaxed);
        self.device_buffer_frames = self.device_buffer_frames.max(b.frames);

        if let Some(prev) = self.last_callback
            && self.last_playing
            && b.playing
        {
            let gap = now.saturating_duration_since(prev);
            counters
                .max_gap_us
                .fetch_max(gap.as_micros() as u64, Ordering::Relaxed);
            // El bloque anterior dejó lleno el buffer de Windows: si tardamos más que eso, se vació.
            let gap_ms = gap.as_secs_f32() * 1000.0;
            let covered_ms = self.ms(self.device_buffer_frames);
            if gap_ms > covered_ms + 0.5 {
                self.log.record(CutEvent {
                    unix_ms: unix_ms_now(),
                    cause: CutCause::AudioThreadLate,
                    duration_ms: gap_ms - covered_ms,
                    buffered_ms: self.ms(b.buffered),
                });
            }
        }
        self.last_callback = Some(now);
        self.last_playing = b.playing;

        if b.playing {
            counters.min_buffered_us.fetch_min(
                (self.ms(b.buffered) * 1000.0) as u64,
                Ordering::Relaxed,
            );
        }

        let missing_ms = self.ms(b.missing);
        if b.playing && b.missing > 0 {
            if self.open.is_some_and(|cut| cut.cause != b.cause) {
                self.close();
            }
            let buffered_ms = self.ms(b.buffered);
            self.open
                .get_or_insert_with(|| CutEvent {
                    unix_ms: unix_ms_now(),
                    cause: b.cause,
                    duration_ms: 0.0,
                    buffered_ms,
                })
                .duration_ms += missing_ms;
        } else {
            self.close();
        }
    }

    fn close(&mut self) {
        if let Some(ev) = self.open.take() {
            self.log.record(ev);
        }
    }
}

impl Drop for CutTracker {
    fn drop(&mut self) {
        self.close();
    }
}

fn writer_loop(path: &Path, rx: &Receiver<CutEvent>, counters: &Counters) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut cpu = CpuMeter::new();
    append(
        path,
        &format!(
            "{{\"tipo\":\"inicio\",\"hora\":\"{}\",\"version\":\"{}\"}}\n",
            local_time(),
            env!("CARGO_PKG_VERSION")
        ),
    );
    let mut last_summary = Instant::now();
    loop {
        let stopping = counters.stop.load(Ordering::Acquire);
        let (system, process) = cpu.sample();
        let mut lines = String::new();
        for ev in rx.try_iter() {
            lines.push_str(&format!(
                "{{\"tipo\":\"{}\",\"hora\":\"{}\",\"unix_ms\":{},\"causa\":\"{}\",\"duro_ms\":{:.1},\"preparado_ms\":{:.0},\"cpu_total\":{system:.0},\"cpu_play_any\":{process:.1}}}\n",
                if ev.cause.is_real_cut() { "corte" } else { "espera" },
                local_time(),
                ev.unix_ms,
                ev.cause.label(),
                ev.duration_ms,
                ev.buffered_ms,
            ));
        }
        if stopping || last_summary.elapsed() >= SUMMARY_INTERVAL {
            last_summary = Instant::now();
            let min_buffered = counters.min_buffered_us.swap(u64::MAX, Ordering::Relaxed);
            if min_buffered != u64::MAX {
                lines.push_str(&format!(
                    "{{\"tipo\":\"resumen\",\"hora\":\"{}\",\"cortes_total\":{},\"bloques\":{},\"preparado_min_ms\":{},\"demora_max_ms\":{:.1},\"cpu_total\":{system:.0},\"cpu_play_any\":{process:.1},\"sin_anotar\":{}}}\n",
                    local_time(),
                    counters.cuts.load(Ordering::Relaxed),
                    counters.blocks.load(Ordering::Relaxed),
                    min_buffered / 1000,
                    counters.max_gap_us.swap(0, Ordering::Relaxed) as f64 / 1000.0,
                    counters.dropped.load(Ordering::Relaxed),
                ));
            }
        }
        if !lines.is_empty() {
            append(path, &lines);
        }
        if stopping {
            return;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn append(path: &Path, text: &str) {
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = fs::rename(path, path.with_extension("anterior.jsonl"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(text.as_bytes());
    }
}

#[cfg(windows)]
fn local_time() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

#[cfg(not(windows))]
fn local_time() -> String {
    unix_ms_now().to_string()
}

/// Uso de CPU en % de toda la PC, desde la muestra anterior.
struct CpuMeter {
    last: Option<[u64; 3]>,
}

impl CpuMeter {
    fn new() -> Self {
        Self { last: read_cpu_times() }
    }

    fn sample(&mut self) -> (f64, f64) {
        let Some(now) = read_cpu_times() else {
            return (0.0, 0.0);
        };
        let prev = self.last.replace(now).unwrap_or(now);
        let total = now[1].saturating_sub(prev[1]) as f64;
        if total <= 0.0 {
            return (0.0, 0.0);
        }
        let idle = now[0].saturating_sub(prev[0]) as f64;
        let own = now[2].saturating_sub(prev[2]) as f64;
        (100.0 * (1.0 - idle / total), 100.0 * own / total)
    }
}

/// `[inactivo, total, este proceso]` en unidades de 100 ns.
#[cfg(windows)]
fn read_cpu_times() -> Option<[u64; 3]> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
    let val = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    let (mut idle, mut kernel, mut user) = Default::default();
    let (mut created, mut exited, mut own_kernel, mut own_user) = Default::default();
    unsafe {
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut own_kernel,
            &mut own_user,
        )
        .ok()?;
    }
    // El tiempo de kernel del sistema ya incluye el inactivo.
    Some([
        val(idle),
        val(kernel) + val(user),
        val(own_kernel) + val(own_user),
    ])
}

#[cfg(not(windows))]
fn read_cpu_times() -> Option<[u64; 3]> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(playing: bool, missing: usize, cause: CutCause) -> BlockReport {
        BlockReport { frames: 480, playing, missing, cause, buffered: 4800 }
    }

    #[test]
    fn joins_consecutive_silent_blocks_into_one_cut() {
        let log = CutLog::start(None);
        let mut tracker = CutTracker::new(log.clone(), 48_000);
        let t0 = Instant::now();
        for (i, missing) in [0, 480, 480, 0].into_iter().enumerate() {
            tracker.on_block(
                t0 + Duration::from_millis(10 * i as u64),
                block(true, missing, CutCause::BufferEmpty),
            );
        }
        let totals = log.totals();
        assert_eq!(totals.cuts, 1);
        assert!((19_900..=20_100).contains(&totals.cut_us));
    }

    #[test]
    fn detects_late_audio_thread_only_while_playing() {
        let log = CutLog::start(None);
        let mut tracker = CutTracker::new(log.clone(), 48_000);
        let t0 = Instant::now();
        tracker.on_block(t0, block(false, 0, CutCause::BufferEmpty));
        tracker.on_block(t0 + Duration::from_millis(500), block(true, 0, CutCause::BufferEmpty));
        assert_eq!(log.totals().cuts, 0);
        tracker.on_block(t0 + Duration::from_millis(550), block(true, 0, CutCause::BufferEmpty));
        assert_eq!(log.totals().cuts, 1);
        assert!((39_000..=41_000).contains(&log.totals().cut_us));
    }

    #[test]
    fn user_waits_are_not_cuts() {
        let log = CutLog::start(None);
        let mut tracker = CutTracker::new(log.clone(), 48_000);
        let t0 = Instant::now();
        tracker.on_block(t0, block(true, 480, CutCause::Seek));
        tracker.on_block(t0 + Duration::from_millis(10), block(true, 0, CutCause::Seek));
        assert_eq!(log.totals().cuts, 0);
        assert_eq!(log.totals().waits, 1);
    }
}
