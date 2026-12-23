use crate::audio::cut_log::{
    BlockReport, CutCause, CutEvent, CutLog, CutTotals, CutTracker, unix_ms_now,
};
use crate::audio::deck::Deck;
use crate::audio::dsp::AudioDsp;
use crate::audio::priority::{AudioRole, raise_current_thread};
use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia_opus::OpusDecoder;

/// Segundos de música preparada por encima de lo que pide el crossfade.
const READ_AHEAD_SECS: f64 = 4.0;
/// Al bajar de esto se vuelve a llenar; así el decodificador duerme de a ratos largos.
const REFILL_BELOW_SECS: f64 = 3.0;
const MAX_CROSSFADE_SECS: u8 = 8;
/// Lo mínimo que se prepara de un tema antes de pasar a él.
const PRIME_SECS: f64 = 0.06;
const FALLBACK_RATE: u32 = 48_000;
const OUTPUT_RETRY: Duration = Duration::from_millis(700);
const OUTPUT_CHECK: Duration = Duration::from_secs(2);

/// Snapshot of live engine playback metrics.
#[derive(Debug, Clone)]
pub struct AudioSnapshot {
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f32,
    pub muted: bool,
    pub rms_left: f32,
    pub rms_right: f32,
    pub sample_rate: u32,
    pub codec_active: Option<String>,
}

#[derive(Debug, Clone, Copy)]
struct DspConfigAtomic {
    eq_enabled: bool,
    eq_bands: [f32; 10],
    loudness_normalize: bool,
    revision: u64,
}

enum EngineCommand {
    LoadAndPlay {
        path: PathBuf,
        codec_label: String,
        known_duration: f64,
        crossfade: bool,
        seq: u64,
    },
    Stop,
    Seek {
        secs: f64,
        seq: u64,
    },
    /// La salida nueva usa otra frecuencia: hay que volver a preparar la música desde acá.
    OutputRateChanged {
        rate: u32,
        resume_at: f64,
    },
    Shutdown,
}

const KIND_TRACK: u8 = 1;
const KIND_CROSSFADE: u8 = 2;
const KIND_SEEK: u8 = 3;

fn cause_for(kind: u8) -> CutCause {
    match kind {
        KIND_TRACK => CutCause::TrackChange,
        KIND_CROSSFADE => CutCause::CrossfadeGap,
        KIND_SEEK => CutCause::Seek,
        _ => CutCause::BufferEmpty,
    }
}

/// Orden del decodificador al hilo de audio: "pasá a esta cola". Viaja entera en un solo
/// `AtomicU64`, así el hilo de audio nunca ve una orden a medias.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DeckSwitch {
    deck: usize,
    new_track: bool,
    fade_frames: u32,
    anchor_ms: u32,
}

impl DeckSwitch {
    const FADE_BITS: u32 = 21;

    fn pack(self) -> u64 {
        let fade = self.fade_frames.min((1 << Self::FADE_BITS) - 1);
        (1 << 63)
            | ((self.deck as u64 & 1) << 62)
            | (u64::from(self.new_track) << 61)
            | (u64::from(fade) << 32)
            | u64::from(self.anchor_ms)
    }

    fn unpack(v: u64) -> Option<Self> {
        (v != 0).then_some(Self {
            deck: ((v >> 62) & 1) as usize,
            new_track: (v >> 61) & 1 == 1,
            fade_frames: (v >> 32) as u32 & ((1 << Self::FADE_BITS) - 1),
            anchor_ms: v as u32,
        })
    }
}

struct SharedAudio {
    /// Mientras una cola suena, la otra se prepara con el tema siguiente o el punto buscado.
    decks: [Deck; 2],
    pending_switch: AtomicU64,
    /// Último cambio pedido y último resuelto: si difieren, hay uno en camino.
    requested_seq: AtomicU64,
    resolved_seq: AtomicU64,
    request_kind: AtomicU8,
    has_active_track: AtomicBool,
    is_playing: AtomicBool,
    volume_bits: AtomicU32,
    muted: AtomicBool,
    duration_ms: AtomicU64,
    rms_left_bits: AtomicU32,
    rms_right_bits: AtomicU32,
    played_frames_since_anchor: AtomicU64,
    anchor_position_ms: AtomicU64,
    device_sample_rate: AtomicU32,
    active_codec: Mutex<Option<String>>,
    crossfade_secs: AtomicU8,
    dsp_config: Mutex<DspConfigAtomic>,
    track_ended: AtomicBool,
    shutting_down: AtomicBool,
    callbacks: AtomicU64,
    started: Instant,
    /// Momento del último adelantar / cambio de tema, y cuánto tardó en sonar.
    command_us: AtomicU64,
    response_us: AtomicU64,
}

impl SharedAudio {
    fn new(opts: &EngineInitOptions, rate: u32) -> Self {
        let capacity =
            (rate as f64 * (f64::from(MAX_CROSSFADE_SECS) + READ_AHEAD_SECS + 1.0)) as usize;
        Self {
            decks: [Deck::new(capacity), Deck::new(capacity)],
            pending_switch: AtomicU64::new(0),
            requested_seq: AtomicU64::new(0),
            resolved_seq: AtomicU64::new(0),
            request_kind: AtomicU8::new(0),
            has_active_track: AtomicBool::new(false),
            is_playing: AtomicBool::new(false),
            volume_bits: AtomicU32::new(opts.volume.clamp(0.0, 1.0).to_bits()),
            muted: AtomicBool::new(opts.muted),
            duration_ms: AtomicU64::new(0),
            rms_left_bits: AtomicU32::new(0.0f32.to_bits()),
            rms_right_bits: AtomicU32::new(0.0f32.to_bits()),
            played_frames_since_anchor: AtomicU64::new(0),
            anchor_position_ms: AtomicU64::new(0),
            device_sample_rate: AtomicU32::new(rate),
            active_codec: Mutex::new(None),
            crossfade_secs: AtomicU8::new(opts.crossfade_secs.min(MAX_CROSSFADE_SECS)),
            dsp_config: Mutex::new(DspConfigAtomic {
                eq_enabled: opts.eq_enabled,
                eq_bands: opts.eq_bands,
                loudness_normalize: opts.loudness_normalize,
                revision: 1,
            }),
            track_ended: AtomicBool::new(false),
            shutting_down: AtomicBool::new(false),
            callbacks: AtomicU64::new(0),
            started: Instant::now(),
            command_us: AtomicU64::new(0),
            response_us: AtomicU64::new(0),
        }
    }

    fn new_request(&self, kind: u8) -> u64 {
        self.response_us.store(0, Ordering::Release);
        self.command_us
            .store(self.started.elapsed().as_micros() as u64, Ordering::Release);
        self.request_kind.store(kind, Ordering::Relaxed);
        self.requested_seq.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn change_in_progress(&self) -> bool {
        self.requested_seq.load(Ordering::Acquire) != self.resolved_seq.load(Ordering::Acquire)
    }

    fn effective_gain(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) {
            return 0.0;
        }
        let v = f32::from_bits(self.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        v.powf(1.85)
    }

    fn set_anchor(&self, pos_secs: f64) {
        self.set_anchor_ms((pos_secs.max(0.0) * 1000.0) as u64);
    }

    fn set_anchor_ms(&self, ms: u64) {
        self.anchor_position_ms.store(ms, Ordering::Release);
        self.played_frames_since_anchor.store(0, Ordering::Release);
    }

    fn current_position_secs(&self) -> f64 {
        let anchor_ms = self.anchor_position_ms.load(Ordering::Acquire) as f64;
        let frames = self.played_frames_since_anchor.load(Ordering::Acquire) as f64;
        let rate = self.device_sample_rate.load(Ordering::Relaxed).max(1) as f64;
        let pos = (anchor_ms / 1000.0) + (frames / rate);
        let dur = self.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0;
        if dur > 0.0 { pos.min(dur) } else { pos }
    }
}

/// Holds the pure-Rust audio playback engine (Symphonia 0.6 + `symphonia-opus` + CPAL + 10-band EQ + Loudness + Crossfade).
pub struct AudioEngine {
    cmd_tx: Sender<EngineCommand>,
    output_tx: Sender<OutputEvent>,
    ended_thread: std::thread::Thread,
    shared: Arc<SharedAudio>,
    cut_log: CutLog,
}

pub struct EngineInitOptions {
    pub volume: f32,
    pub muted: bool,
    pub eq_enabled: bool,
    pub eq_bands: [f32; 10],
    pub loudness_normalize: bool,
    pub crossfade_secs: u8,
    /// Dónde anotar los cortes (`None` = solo contarlos).
    pub cut_log_path: Option<PathBuf>,
}

impl AudioEngine {
    pub fn new<F>(opts: EngineInitOptions, on_track_ended: F) -> Result<Self>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let rate = default_output_rate().unwrap_or(FALLBACK_RATE);
        let shared = Arc::new(SharedAudio::new(&opts, rate));
        let cut_log = CutLog::start(opts.cut_log_path);
        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCommand>();
        let (output_tx, output_rx) = mpsc::channel::<OutputEvent>();

        // El hilo de audio solo levanta una bandera; el aviso corre acá.
        let ended_shared = Arc::clone(&shared);
        let ended_thread = std::thread::Builder::new()
            .name("play-any-track-ended".to_string())
            .spawn(move || {
                // De acá sale el pedido del tema siguiente: si llega tarde, se corta el crossfade.
                raise_current_thread(AudioRole::Decoder);
                while !ended_shared.shutting_down.load(Ordering::Acquire) {
                    if ended_shared.track_ended.swap(false, Ordering::AcqRel) {
                        on_track_ended();
                    } else {
                        std::thread::park();
                    }
                }
            })
            .context("No se pudo lanzar el hilo de fin de tema")?
            .thread()
            .clone();

        let decoder_shared = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("play-any-decoder".to_string())
            .spawn(move || {
                raise_current_thread(AudioRole::Decoder);
                Decoder::new(decoder_shared, rate).run(&cmd_rx);
            })
            .context("No se pudo lanzar el hilo decodificador de audio")?;

        let render = Arc::new(Mutex::new(RenderState::new(
            Arc::clone(&shared),
            &cut_log,
            ended_thread.clone(),
        )));
        let supervisor = OutputSupervisor {
            shared: Arc::clone(&shared),
            render,
            cmd_tx: cmd_tx.clone(),
            cut_log: cut_log.clone(),
        };
        let event_tx = output_tx.clone();
        std::thread::Builder::new()
            .name("play-any-output".to_string())
            .spawn(move || {
                supervisor.run(&output_rx, |s| s.open_default_output(&event_tx));
            })
            .context("No se pudo lanzar el hilo de salida de audio")?;

        Ok(Self {
            cmd_tx,
            output_tx,
            ended_thread,
            shared,
            cut_log,
        })
    }

    pub fn load_and_play(
        &self,
        path: &Path,
        codec_label: String,
        known_duration: f64,
        auto_play: bool,
        allow_crossfade: bool,
    ) -> Result<()> {
        if !path.is_file() {
            bail!("El archivo de audio no existe: {}", path.display());
        }
        let crossfade = allow_crossfade
            && auto_play
            && self.shared.crossfade_secs.load(Ordering::Relaxed) > 0
            && self.shared.has_active_track.load(Ordering::Acquire);

        let seq = self
            .shared
            .new_request(if crossfade { KIND_CROSSFADE } else { KIND_TRACK });
        self.shared.has_active_track.store(true, Ordering::Release);
        self.shared
            .duration_ms
            .store((known_duration.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
        self.shared.set_anchor(0.0);
        self.shared.is_playing.store(auto_play, Ordering::Release);

        self.cmd_tx
            .send(EngineCommand::LoadAndPlay {
                path: path.to_path_buf(),
                codec_label,
                known_duration,
                crossfade,
                seq,
            })
            .map_err(|_| anyhow::anyhow!("El hilo de audio se detuvo inesperadamente"))?;
        Ok(())
    }

    pub fn play(&self) -> bool {
        if self.shared.has_active_track.load(Ordering::Acquire) {
            self.shared.is_playing.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    pub fn pause(&self) {
        self.shared.is_playing.store(false, Ordering::Release);
    }

    pub fn toggle_play_pause(&self) -> (bool, f64) {
        if !self.shared.has_active_track.load(Ordering::Acquire) {
            return (false, 0.0);
        }
        let was_playing = self.shared.is_playing.fetch_xor(true, Ordering::AcqRel);
        let now_playing = !was_playing;
        (now_playing, self.shared.current_position_secs())
    }

    pub fn is_playing_fast(&self) -> bool {
        self.shared.is_playing.load(Ordering::Acquire)
    }

    pub fn stop(&self) {
        self.shared.is_playing.store(false, Ordering::Release);
        self.shared.has_active_track.store(false, Ordering::Release);
        self.shared.set_anchor(0.0);
        let _ = self.cmd_tx.send(EngineCommand::Stop);
    }

    pub fn seek(&self, secs: f64) {
        let clamped = secs.max(0.0);
        let seq = self.shared.new_request(KIND_SEEK);
        self.shared.set_anchor(clamped);
        let _ = self.cmd_tx.send(EngineCommand::Seek { secs: clamped, seq });
    }

    pub fn set_volume(&self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        self.shared
            .volume_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    pub fn set_dsp(&self, eq_enabled: bool, eq_bands: [f32; 10], loudness_normalize: bool) {
        let mut cfg = self.shared.dsp_config.lock();
        cfg.eq_enabled = eq_enabled;
        cfg.eq_bands = eq_bands;
        cfg.loudness_normalize = loudness_normalize;
        cfg.revision = cfg.revision.wrapping_add(1);
    }

    pub fn set_crossfade_secs(&self, secs: u8) {
        self.shared
            .crossfade_secs
            .store(secs.min(MAX_CROSSFADE_SECS), Ordering::Relaxed);
    }

    pub fn cut_totals(&self) -> CutTotals {
        self.cut_log.totals()
    }

    /// Cuánto tardó en sonar el último adelantar o cambio de tema (`None` = todavía no sonó).
    pub fn last_response(&self) -> Option<Duration> {
        match self.shared.response_us.load(Ordering::Acquire) {
            0 => None,
            us => Some(Duration::from_micros(us)),
        }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        AudioSnapshot {
            is_playing: self.shared.is_playing.load(Ordering::Acquire),
            position_secs: self.shared.current_position_secs(),
            duration_secs: self.shared.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0,
            volume: f32::from_bits(self.shared.volume_bits.load(Ordering::Relaxed)),
            muted: self.shared.muted.load(Ordering::Relaxed),
            rms_left: f32::from_bits(self.shared.rms_left_bits.load(Ordering::Relaxed)),
            rms_right: f32::from_bits(self.shared.rms_right_bits.load(Ordering::Relaxed)),
            sample_rate: self.shared.device_sample_rate.load(Ordering::Relaxed),
            codec_active: self.shared.active_codec.lock().clone(),
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shared.shutting_down.store(true, Ordering::Release);
        self.ended_thread.unpark();
        let _ = self.output_tx.send(OutputEvent::Quit);
        let _ = self.cmd_tx.send(EngineCommand::Shutdown);
        self.cut_log.stop();
    }
}

// ======================= Salida de audio =======================

enum OutputEvent {
    Lost,
    Quit,
}

fn default_output_rate() -> Option<u32> {
    let device = cpal::default_host().default_output_device()?;
    Some(device.default_output_config().ok()?.sample_rate())
}

/// Mantiene viva la salida: si se cae o cambia el dispositivo, la vuelve a abrir en el mismo punto.
struct OutputSupervisor {
    shared: Arc<SharedAudio>,
    render: Arc<Mutex<RenderState>>,
    cmd_tx: Sender<EngineCommand>,
    cut_log: CutLog,
}

impl OutputSupervisor {
    /// `open` devuelve algo que mantiene viva la salida mientras no se suelte.
    fn run<S>(&self, events: &Receiver<OutputEvent>, mut open: impl FnMut(&Self) -> Result<S>) {
        let mut lost_at: Option<(Instant, u64)> = None;
        loop {
            match open(self) {
                Ok(output) => {
                    if let Some((since, unix_ms)) = lost_at.take()
                        && self.shared.is_playing.load(Ordering::Acquire)
                    {
                        self.cut_log.record(CutEvent {
                            unix_ms,
                            cause: CutCause::OutputLost,
                            duration_ms: since.elapsed().as_secs_f32() * 1000.0,
                            buffered_ms: 0.0,
                        });
                    }
                    let quit = self.wait_until_lost(events);
                    drop(output);
                    if quit {
                        return;
                    }
                    lost_at = Some((Instant::now(), unix_ms_now()));
                    self.render.lock().tracker.restart();
                }
                Err(e) => {
                    eprintln!("[play-any] Salida de audio no disponible: {e:#}");
                    lost_at.get_or_insert_with(|| (Instant::now(), unix_ms_now()));
                    if matches!(events.recv_timeout(OUTPUT_RETRY), Ok(OutputEvent::Quit)) {
                        return;
                    }
                }
            }
            // Avisos viejos de la salida que ya se cerró.
            while let Ok(ev) = events.try_recv() {
                if matches!(ev, OutputEvent::Quit) {
                    return;
                }
            }
        }
    }

    /// Devuelve `true` si hay que terminar. También detecta una salida que dejó de pedir audio.
    fn wait_until_lost(&self, events: &Receiver<OutputEvent>) -> bool {
        let mut last = self.shared.callbacks.load(Ordering::Relaxed);
        let mut silent_checks = 0;
        loop {
            match events.recv_timeout(OUTPUT_CHECK) {
                Ok(OutputEvent::Lost) => return false,
                Ok(OutputEvent::Quit) | Err(RecvTimeoutError::Disconnected) => return true,
                Err(RecvTimeoutError::Timeout) => {
                    let now = self.shared.callbacks.load(Ordering::Relaxed);
                    silent_checks = if now == last { silent_checks + 1 } else { 0 };
                    last = now;
                    if silent_checks >= 2 {
                        return false;
                    }
                }
            }
        }
    }

    fn open_default_output(&self, event_tx: &Sender<OutputEvent>) -> Result<Stream> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No se encontró ningún dispositivo de salida de audio")?;
        let supported = device
            .default_output_config()
            .context("No se pudo obtener la configuración de audio del sistema")?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();
        self.apply_rate(config.sample_rate);

        let stream = build_cpal_stream(&device, config, format, &self.render, event_tx.clone())?;
        stream.play().context("No se pudo iniciar el stream de audio")?;
        Ok(stream)
    }

    fn apply_rate(&self, rate: u32) {
        if self.shared.device_sample_rate.load(Ordering::Relaxed) == rate {
            return;
        }
        let resume_at = self.shared.current_position_secs();
        self.shared.set_anchor(resume_at);
        self.shared.device_sample_rate.store(rate, Ordering::Release);
        self.render.lock().set_rate(rate);
        let _ = self
            .cmd_tx
            .send(EngineCommand::OutputRateChanged { rate, resume_at });
    }
}

fn build_cpal_stream(
    device: &cpal::Device,
    config: StreamConfig,
    format: SampleFormat,
    render: &Arc<Mutex<RenderState>>,
    event_tx: Sender<OutputEvent>,
) -> Result<Stream> {
    let err_fn = move |err: cpal::Error| {
        eprintln!("[play-any audio stream error] {err}");
        // Estos avisos no detienen la salida.
        if !matches!(
            err.kind(),
            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
        ) {
            let _ = event_tx.send(OutputEvent::Lost);
        }
    };
    let channels = config.channels as usize;
    let mut fill = output_filler(Arc::clone(render), channels);

    let stream = match format {
        SampleFormat::F32 => device.build_output_stream(
            config,
            move |data: &mut [f32], _| fill(data),
            err_fn,
            None,
        )?,
        SampleFormat::I16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    scratch.resize(data.len(), 0.0);
                    fill(&mut scratch);
                    for (dst, &s) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    }
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config,
                move |data: &mut [u16], _| {
                    scratch.resize(data.len(), 0.0);
                    fill(&mut scratch);
                    for (dst, &s) in data.iter_mut().zip(scratch.iter()) {
                        let norm = (s.clamp(-1.0, 1.0) * 0.5 + 0.5).clamp(0.0, 1.0);
                        *dst = (norm * u16::MAX as f32) as u16;
                    }
                },
                err_fn,
                None,
            )?
        }
        other => bail!("Formato de salida de audio no soportado por el dispositivo: {other:?}"),
    };

    Ok(stream)
}

/// El `Mutex` nunca se disputa mientras suena: hay una sola salida viva y el supervisor
/// solo lo toma después de cerrarla.
fn output_filler(render: Arc<Mutex<RenderState>>, channels: usize) -> impl FnMut(&mut [f32]) + Send {
    let mut raised = false;
    move |out: &mut [f32]| {
        if !raised {
            raised = true;
            raise_current_thread(AudioRole::Output);
        }
        match render.try_lock() {
            Some(mut state) => state.fill(out, channels, Instant::now()),
            None => out.fill(0.0),
        }
    }
}

/// Final del tema anterior, que sigue sonando por debajo del nuevo.
struct FadeOut {
    deck: usize,
    end: u64,
    total: u64,
    remaining: u64,
}

struct RenderState {
    shared: Arc<SharedAudio>,
    ended_thread: std::thread::Thread,
    deck: usize,
    fade: Option<FadeOut>,
    /// Ya se avisó el fin de este tema.
    end_notified: bool,
    awaiting_first_frame: bool,
    smooth_gain: f32,
    play_ramp: f32,
    last_l: f32,
    last_r: f32,
    dsp: AudioDsp,
    dsp_revision: u64,
    tracker: CutTracker,
}

impl RenderState {
    fn new(shared: Arc<SharedAudio>, cut_log: &CutLog, ended_thread: std::thread::Thread) -> Self {
        let rate = shared.device_sample_rate.load(Ordering::Relaxed);
        Self {
            ended_thread,
            deck: 0,
            fade: None,
            end_notified: true,
            awaiting_first_frame: false,
            smooth_gain: shared.effective_gain(),
            play_ramp: 0.0,
            last_l: 0.0,
            last_r: 0.0,
            dsp: AudioDsp::new(rate),
            dsp_revision: 0,
            tracker: CutTracker::new(cut_log.clone(), rate),
            shared,
        }
    }

    fn set_rate(&mut self, rate: u32) {
        self.dsp = AudioDsp::new(rate);
        self.dsp_revision = 0;
        self.tracker.set_rate(rate);
    }

    fn fill(&mut self, out: &mut [f32], channels: usize, now: Instant) {
        self.shared.callbacks.fetch_add(1, Ordering::Relaxed);
        let report = self.render(out, channels.max(1));
        self.tracker.on_block(now, report);
    }

    fn sync_dsp(&mut self) {
        // Si justo la están cambiando, se toma en el próximo bloque.
        if let Some(cfg) = self.shared.dsp_config.try_lock()
            && cfg.revision != self.dsp_revision
        {
            self.dsp.update_eq(cfg.eq_enabled, cfg.eq_bands);
            self.dsp.set_normalize(cfg.loudness_normalize);
            self.dsp_revision = cfg.revision;
        }
    }

    fn take_switch(&mut self) {
        let packed = self.shared.pending_switch.swap(0, Ordering::AcqRel);
        let Some(sw) = DeckSwitch::unpack(packed) else {
            return;
        };
        let old = &self.shared.decks[self.deck];
        let frames = u64::from(sw.fade_frames).min(old.len() as u64);
        self.fade = (sw.deck != self.deck && frames > 1000).then(|| FadeOut {
            deck: self.deck,
            end: old.write_position(),
            total: frames,
            remaining: frames,
        });
        self.deck = sw.deck;
        self.end_notified = false;
        self.awaiting_first_frame = true;
        self.shared.set_anchor_ms(u64::from(sw.anchor_ms));
        if sw.new_track {
            self.dsp.reset_for_new_track();
        }
    }

    fn render(&mut self, out: &mut [f32], ch: usize) -> BlockReport {
        self.sync_dsp();
        self.take_switch();

        let shared = Arc::clone(&self.shared);
        let frames_requested = out.len() / ch;
        let target_gain = shared.effective_gain();
        let ramp_step = 1.0 / 384.0;
        let deck = &shared.decks[self.deck];
        // Se mira antes de leer: si ya terminó, lo que hay en la cola es todo lo que queda.
        let eof = deck.is_eof();
        let mut reader = deck.reader(u64::MAX);
        let buffered = reader.remaining();

        if !shared.is_playing.load(Ordering::Acquire) {
            for frame_idx in 0..frames_requested {
                self.play_ramp = (self.play_ramp - ramp_step).max(0.0);
                let l = self.last_l * self.play_ramp;
                let r = self.last_r * self.play_ramp;
                write_frame(out, frame_idx, ch, l, r);
            }
            if self.play_ramp <= 0.0 {
                self.last_l = 0.0;
                self.last_r = 0.0;
            }
            decay_rms(&shared);
            return BlockReport {
                frames: frames_requested,
                playing: false,
                missing: 0,
                cause: CutCause::BufferEmpty,
                buffered,
            };
        }

        let mut tail = self
            .fade
            .as_ref()
            .map(|f| shared.decks[f.deck].reader(f.end));
        let mut frames_rendered = 0usize;
        let mut sum_sq_l = 0.0f32;
        let mut sum_sq_r = 0.0f32;

        for frame_idx in 0..frames_requested {
            self.smooth_gain += (target_gain - self.smooth_gain) * 0.012;
            self.play_ramp = (self.play_ramp + ramp_step).min(1.0);
            let g = self.smooth_gain * self.play_ramp;

            let Some((mut raw_l, mut raw_r)) = reader.next() else {
                write_frame(out, frame_idx, ch, 0.0, 0.0);
                continue;
            };

            // Equal-power crossfade blend when transitioning between tracks
            if let Some(ref mut fade) = self.fade
                && fade.remaining > 0
            {
                let progress = 1.0 - (fade.remaining as f32 / fade.total as f32);
                let angle = progress * std::f32::consts::FRAC_PI_2;
                let (in_gain, out_gain) = angle.sin_cos();
                let (ol, or) = tail.as_mut().and_then(|t| t.next()).unwrap_or((0.0, 0.0));
                raw_l = raw_l * in_gain + ol * out_gain;
                raw_r = raw_r * in_gain + or * out_gain;
                fade.remaining -= 1;
            }

            let (proc_l, proc_r) = self.dsp.process_frame(raw_l, raw_r);
            let l = proc_l * g;
            let r = proc_r * g;
            self.last_l = proc_l * self.smooth_gain;
            self.last_r = proc_r * self.smooth_gain;
            frames_rendered += 1;

            sum_sq_l += l * l;
            sum_sq_r += r * r;

            write_frame(out, frame_idx, ch, l, r);
        }

        let remaining = reader.remaining();
        drop(reader);
        drop(tail);
        if self.fade.as_ref().is_some_and(|f| f.remaining == 0) {
            self.fade = None;
        }

        if frames_rendered > 0 {
            if self.awaiting_first_frame {
                self.awaiting_first_frame = false;
                let asked = shared.command_us.load(Ordering::Acquire);
                let took = (shared.started.elapsed().as_micros() as u64).saturating_sub(asked);
                shared.response_us.store(took.max(1), Ordering::Release);
            }
            shared
                .played_frames_since_anchor
                .fetch_add(frames_rendered as u64, Ordering::Release);
            let rms_l = (sum_sq_l / frames_rendered as f32).sqrt().min(1.0);
            let rms_r = (sum_sq_r / frames_rendered as f32).sqrt().min(1.0);
            shared
                .rms_left_bits
                .store(rms_l.to_bits(), Ordering::Relaxed);
            shared
                .rms_right_bits
                .store(rms_r.to_bits(), Ordering::Relaxed);
        } else {
            decay_rms(&shared);
        }

        let change_in_progress = shared.change_in_progress();
        let cf_secs = u64::from(shared.crossfade_secs.load(Ordering::Relaxed));
        let rate = u64::from(shared.device_sample_rate.load(Ordering::Relaxed));

        // Trigger next track either right at EOF or `crossfade_secs` before EOF when crossfade is enabled!
        if eof
            && remaining as u64 <= (cf_secs * rate).max(1)
            && !self.end_notified
            && !change_in_progress
        {
            self.end_notified = true;
            if cf_secs == 0 {
                shared.is_playing.store(false, Ordering::Release);
            }
            shared.track_ended.store(true, Ordering::Release);
            self.ended_thread.unpark();
        }

        // Fin natural del tema: no falta música.
        let natural_end = eof && !change_in_progress;
        BlockReport {
            frames: frames_requested,
            playing: true,
            missing: if natural_end { 0 } else { frames_requested - frames_rendered },
            cause: if change_in_progress {
                cause_for(shared.request_kind.load(Ordering::Relaxed))
            } else {
                CutCause::BufferEmpty
            },
            buffered,
        }
    }
}

#[inline]
fn write_frame(out: &mut [f32], frame_idx: usize, ch: usize, l: f32, r: f32) {
    let base = frame_idx * ch;
    if ch == 1 {
        out[base] = (l + r) * 0.5;
    } else {
        out[base] = l;
        out[base + 1] = r;
        for extra in 2..ch {
            out[base + extra] = 0.0;
        }
    }
}

fn decay_rms(shared: &SharedAudio) {
    let l = f32::from_bits(shared.rms_left_bits.load(Ordering::Relaxed)) * 0.78;
    let r = f32::from_bits(shared.rms_right_bits.load(Ordering::Relaxed)) * 0.78;
    shared
        .rms_left_bits
        .store((if l < 0.002 { 0.0 } else { l }).to_bits(), Ordering::Relaxed);
    shared
        .rms_right_bits
        .store((if r < 0.002 { 0.0 } else { r }).to_bits(), Ordering::Relaxed);
}

struct ActiveStream {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track_id: u32,
    src_rate: u32,
    src_channels: usize,
    resampler: StereoResampler,
    decode_scratch: Vec<f32>,
}

struct StereoResampler {
    src_rate: u32,
    dst_rate: u32,
    pos: f64,
    hist_l: [f32; 4],
    hist_r: [f32; 4],
    history_filled: usize,
}

impl StereoResampler {
    fn new(src_rate: u32, dst_rate: u32) -> Self {
        Self {
            src_rate: src_rate.max(1),
            dst_rate: dst_rate.max(1),
            pos: 0.0,
            hist_l: [0.0; 4],
            hist_r: [0.0; 4],
            history_filled: 0,
        }
    }

    fn reset(&mut self) {
        self.pos = 0.0;
        self.hist_l = [0.0; 4];
        self.hist_r = [0.0; 4];
        self.history_filled = 0;
    }

    fn push_interleaved(&mut self, interleaved: &[f32], src_channels: usize, out: &mut Vec<f32>) {
        if src_channels == 0 || interleaved.is_empty() {
            return;
        }
        let frames = interleaved.len() / src_channels;

        if self.src_rate == self.dst_rate {
            out.reserve(frames * 2);
            for i in 0..frames {
                let (l, r) = extract_stereo(interleaved, i, src_channels);
                out.push(l);
                out.push(r);
            }
            return;
        }

        let ratio = self.src_rate as f64 / self.dst_rate as f64;
        let est_out = ((frames as f64 / ratio) as usize + 8) * 2;
        out.reserve(est_out);

        for i in 0..frames {
            let (l, r) = extract_stereo(interleaved, i, src_channels);
            self.hist_l[0] = self.hist_l[1];
            self.hist_l[1] = self.hist_l[2];
            self.hist_l[2] = self.hist_l[3];
            self.hist_l[3] = l;

            self.hist_r[0] = self.hist_r[1];
            self.hist_r[1] = self.hist_r[2];
            self.hist_r[2] = self.hist_r[3];
            self.hist_r[3] = r;

            if self.history_filled < 4 {
                self.history_filled += 1;
                if self.history_filled < 4 {
                    continue;
                }
            }

            while self.pos < 1.0 {
                let t = self.pos as f32;
                out.push(hermite4(
                    self.hist_l[0],
                    self.hist_l[1],
                    self.hist_l[2],
                    self.hist_l[3],
                    t,
                ));
                out.push(hermite4(
                    self.hist_r[0],
                    self.hist_r[1],
                    self.hist_r[2],
                    self.hist_r[3],
                    t,
                ));
                self.pos += ratio;
            }
            self.pos -= 1.0;
        }
    }
}

#[inline]
fn extract_stereo(interleaved: &[f32], frame: usize, channels: usize) -> (f32, f32) {
    let base = frame * channels;
    if channels == 1 {
        let s = interleaved[base];
        (s, s)
    } else {
        (interleaved[base], interleaved[base + 1])
    }
}

#[inline]
fn hermite4(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let c0 = y1;
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + c0
}

fn build_codec_registry() -> CodecRegistry {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
    registry
}

fn open_audio_stream(
    path: &Path,
    codecs: &CodecRegistry,
    device_rate: u32,
) -> Result<(ActiveStream, f64)> {
    let file = File::open(path)
        .with_context(|| format!("No se pudo abrir el archivo de audio: {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }

    let format_opts = FormatOptions::default().seek_index_fill_period_ms(500);
    let format = symphonia::default::get_probe()
        .probe(&hint, mss, format_opts, MetadataOptions::default())
        .with_context(|| format!("No se pudo reconocer el formato de: {}", path.display()))?;

    let track = format
        .default_track(TrackType::Audio)
        .or_else(|| format.first_track(TrackType::Audio))
        .ok_or_else(|| anyhow::anyhow!("El archivo no contiene pista de audio"))?;

    let track_id = track.id;
    let duration_secs = match (track.time_base, track.duration) {
        (Some(tb), Some(dur)) => tb.calc_duration_saturating(dur).as_secs_f64(),
        _ => 0.0,
    };

    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| anyhow::anyhow!("No se encontraron parámetros de códec de audio"))?
        .clone();

    let src_rate = codec_params.sample_rate.unwrap_or(48_000);
    let src_channels = codec_params
        .channels
        .as_ref()
        .map(|c| c.count())
        .unwrap_or(2)
        .max(1);

    let decoder = codecs
        .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
        .context("No se pudo inicializar el decodificador para este formato de audio")?;

    Ok((
        ActiveStream {
            format,
            decoder,
            track_id,
            src_rate,
            src_channels,
            resampler: StereoResampler::new(src_rate, device_rate),
            decode_scratch: Vec::with_capacity(8192),
        },
        duration_secs,
    ))
}

/// Tema o punto nuevo que se está preparando y todavía no suena.
struct PendingChange {
    fade_frames: u32,
    anchor_ms: u32,
    new_track: bool,
}

struct Decoder {
    shared: Arc<SharedAudio>,
    codecs: CodecRegistry,
    rate: u32,
    active: Option<ActiveStream>,
    /// Cola donde se escribe ahora.
    writing: usize,
    /// Cola que el hilo de audio está usando, según la última orden que tomó.
    front: usize,
    pending: Option<PendingChange>,
    /// Hay una orden publicada que quizá el hilo de audio todavía no tomó.
    published: bool,
    handled_seq: u64,
    refilling: bool,
    chunk: Vec<f32>,
    chunk_sent: usize,
}

impl Decoder {
    fn new(shared: Arc<SharedAudio>, rate: u32) -> Self {
        Self {
            shared,
            codecs: build_codec_registry(),
            rate,
            active: None,
            writing: 0,
            front: 0,
            pending: None,
            published: false,
            handled_seq: 0,
            refilling: false,
            chunk: Vec::with_capacity(8192),
            chunk_sent: 0,
        }
    }

    fn run(&mut self, cmd_rx: &Receiver<EngineCommand>) {
        loop {
            let cmd = match self.step() {
                Some(wait) => match cmd_rx.recv_timeout(wait) {
                    Ok(cmd) => Some(cmd),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => cmd_rx.try_recv().ok(),
            };
            if let Some(cmd) = cmd
                && self.handle(cmd)
            {
                return;
            }
        }
    }

    fn frames(&self, secs: f64) -> usize {
        (f64::from(self.rate) * secs) as usize
    }

    /// Avanza un poco el trabajo. Devuelve cuánto se puede dormir, o `None` si queda por hacer.
    fn step(&mut self) -> Option<Duration> {
        self.publish_if_ready();
        if self.published && self.shared.pending_switch.load(Ordering::Acquire) == 0 {
            self.published = false;
            self.front = self.writing;
        }
        if !self.published && self.pending.is_none() {
            self.shared
                .resolved_seq
                .store(self.handled_seq, Ordering::Release);
        }
        let settle = if self.published { 10 } else { 250 };

        let deck = &self.shared.decks[self.writing];
        if self.chunk_sent < self.chunk.len() {
            self.chunk_sent += deck.push(&self.chunk[self.chunk_sent..]);
            if self.chunk_sent < self.chunk.len() {
                return Some(Duration::from_millis(10));
            }
        }
        if self.active.is_none() || deck.is_eof() {
            return Some(Duration::from_millis(settle));
        }

        let crossfade = f64::from(self.shared.crossfade_secs.load(Ordering::Relaxed));
        let room = deck.capacity() * 9 / 10;
        let full = self.frames(crossfade + READ_AHEAD_SECS).min(room);
        let low = self.frames(crossfade + REFILL_BELOW_SECS).min(room * 3 / 4);
        let len = deck.len();
        if len >= full {
            self.refilling = false;
        } else if len < low {
            self.refilling = true;
        }
        if !self.refilling {
            return Some(Duration::from_millis(settle));
        }
        self.decode_packet();
        None
    }

    fn publish_if_ready(&mut self) {
        let deck = &self.shared.decks[self.writing];
        let ready = deck.len() >= self.frames(PRIME_SECS) || deck.is_eof();
        if !ready {
            return;
        }
        if let Some(p) = self.pending.take() {
            let sw = DeckSwitch {
                deck: self.writing,
                new_track: p.new_track,
                fade_frames: p.fade_frames,
                anchor_ms: p.anchor_ms,
            };
            self.shared.pending_switch.store(sw.pack(), Ordering::Release);
            self.published = true;
        }
    }

    /// Deja lista para escribir la cola que no está sonando.
    fn begin_change(&mut self, change: PendingChange) {
        self.retract_published();
        self.writing = 1 - self.front;
        self.shared.decks[self.writing].clear();
        self.chunk.clear();
        self.chunk_sent = 0;
        self.refilling = true;
        self.pending = Some(change);
    }

    fn retract_published(&mut self) {
        // Si la orden seguía ahí, el hilo de audio nunca pasó a esa cola.
        if self.published && self.shared.pending_switch.swap(0, Ordering::AcqRel) == 0 {
            self.front = self.writing;
        }
        self.published = false;
    }

    fn silence(&mut self) {
        self.retract_published();
        self.pending = None;
        self.active = None;
        self.chunk.clear();
        self.chunk_sent = 0;
        for deck in &self.shared.decks {
            deck.clear();
        }
        self.writing = self.front;
    }

    fn handle(&mut self, cmd: EngineCommand) -> bool {
        match cmd {
            EngineCommand::LoadAndPlay {
                path,
                codec_label,
                known_duration,
                crossfade,
                seq,
            } => {
                self.handled_seq = seq;
                match open_audio_stream(&path, &self.codecs, self.rate) {
                    Ok((stream, probed_dur)) => {
                        let dur = if probed_dur > 0.1 {
                            probed_dur
                        } else {
                            known_duration.max(0.0)
                        };
                        self.shared
                            .duration_ms
                            .store((dur * 1000.0) as u64, Ordering::Relaxed);
                        *self.shared.active_codec.lock() = Some(codec_label);
                        self.active = Some(stream);
                        let fade_secs = self.shared.crossfade_secs.load(Ordering::Relaxed);
                        self.begin_change(PendingChange {
                            fade_frames: if crossfade {
                                u32::from(fade_secs) * self.rate
                            } else {
                                0
                            },
                            anchor_ms: 0,
                            new_track: true,
                        });
                    }
                    Err(e) => {
                        eprintln!("[play-any decoder] Error al abrir {path:?}: {e:#}");
                        self.silence();
                        *self.shared.active_codec.lock() = None;
                        // Si mientras tanto pidieron otro tema, ese decide el estado.
                        if self.shared.requested_seq.load(Ordering::Acquire) == seq {
                            self.shared.has_active_track.store(false, Ordering::Release);
                            self.shared.is_playing.store(false, Ordering::Release);
                        }
                    }
                }
            }
            EngineCommand::Stop => self.silence(),
            EngineCommand::Seek { secs, seq } => {
                self.handled_seq = seq;
                self.seek(secs);
            }
            EngineCommand::OutputRateChanged { rate, resume_at } => {
                self.rate = rate;
                if let Some(ref mut stream) = self.active {
                    stream.resampler = StereoResampler::new(stream.src_rate, rate);
                }
                // Lo ya preparado está a la frecuencia vieja.
                for deck in &self.shared.decks {
                    deck.clear();
                }
                self.seek(resume_at);
            }
            EngineCommand::Shutdown => return true,
        }
        false
    }

    fn seek(&mut self, target_secs: f64) {
        let Some(stream) = self.active.as_mut() else {
            return;
        };
        let dur = self.shared.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0;
        let clamped = if dur > 0.0 {
            target_secs.clamp(0.0, (dur - 0.05).max(0.0))
        } else {
            target_secs.max(0.0)
        };
        let seek_to = SeekTo::Time {
            time: Time::try_from_secs_f64(clamped).unwrap_or_default(),
            track_id: Some(stream.track_id),
        };
        if let Err(e) = stream.format.seek(SeekMode::Accurate, seek_to) {
            eprintln!("[play-any seek] Error al buscar a {clamped:.2}s: {e}");
            return;
        }
        stream.decoder.reset();
        stream.resampler.reset();
        // Adelantar un tema que todavía no empezó a sonar sigue siendo un tema nuevo.
        let new_track = self.pending.as_ref().is_some_and(|p| p.new_track);
        self.begin_change(PendingChange {
            fade_frames: 0,
            anchor_ms: (clamped * 1000.0) as u32,
            new_track,
        });
    }

    fn decode_packet(&mut self) {
        let Some(stream) = self.active.as_mut() else {
            return;
        };
        let deck = &self.shared.decks[self.writing];
        let packet = match stream.format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => return deck.set_eof(),
            Err(SymphoniaError::IoError(ref io_err))
                if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                return deck.set_eof();
            }
            Err(e) => {
                eprintln!("[play-any demuxer] Error leyendo paquete: {e}");
                return deck.set_eof();
            }
        };
        if packet.track_id != stream.track_id {
            return;
        }
        match stream.decoder.decode(&packet) {
            Ok(decoded) => {
                let actual_rate = decoded.spec().rate();
                if actual_rate != stream.src_rate && actual_rate > 0 {
                    stream.src_rate = actual_rate;
                    stream.resampler = StereoResampler::new(actual_rate, self.rate);
                }
                stream.src_channels = decoded.num_planes().max(1);

                stream.decode_scratch.clear();
                decoded.copy_to_vec_interleaved::<f32>(&mut stream.decode_scratch);

                self.chunk.clear();
                stream.resampler.push_interleaved(
                    &stream.decode_scratch,
                    stream.src_channels,
                    &mut self.chunk,
                );
                self.chunk_sent = deck.push(&self.chunk);
            }
            Err(SymphoniaError::DecodeError(_)) => {}
            Err(SymphoniaError::ResetRequired) => {
                stream.decoder.reset();
                stream.resampler.reset();
            }
            Err(e) => {
                eprintln!("[play-any decoder] Error decodificando paquete: {e}");
                deck.set_eof();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const BLOCK: usize = 480;

    fn write_wav(name: &str, secs: f32, value: f32) -> PathBuf {
        let path = std::env::temp_dir().join(format!("play_any_{}_{name}.wav", std::process::id()));
        let frames = (RATE as f32 * secs) as u32;
        let data_len = frames * 4;
        let mut b = Vec::with_capacity(44 + data_len as usize);
        b.extend(b"RIFF");
        b.extend((36 + data_len).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(RATE.to_le_bytes());
        b.extend((RATE * 4).to_le_bytes());
        b.extend(4u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(data_len.to_le_bytes());
        let sample = ((value * 32767.0) as i16).to_le_bytes();
        for _ in 0..frames * 2 {
            b.extend(sample);
        }
        std::fs::write(&path, b).unwrap();
        path
    }

    /// Motor sin tarjeta de sonido: la prueba hace de hilo de audio y de decodificador.
    struct Rig {
        shared: Arc<SharedAudio>,
        decoder: Decoder,
        render: RenderState,
        log: CutLog,
        clock: Instant,
    }

    impl Rig {
        fn new(crossfade_secs: u8) -> Self {
            let opts = EngineInitOptions {
                volume: 1.0,
                muted: false,
                eq_enabled: false,
                eq_bands: [0.0; 10],
                loudness_normalize: false,
                crossfade_secs,
                cut_log_path: None,
            };
            let shared = Arc::new(SharedAudio::new(&opts, RATE));
            let log = CutLog::start(None);
            Self {
                decoder: Decoder::new(Arc::clone(&shared), RATE),
                render: RenderState::new(Arc::clone(&shared), &log, std::thread::current()),
                shared,
                log,
                clock: Instant::now(),
            }
        }

        fn load(&mut self, path: &Path, crossfade: bool) {
            let kind = if crossfade { KIND_CROSSFADE } else { KIND_TRACK };
            let seq = self.shared.new_request(kind);
            self.shared.has_active_track.store(true, Ordering::Release);
            self.shared.is_playing.store(true, Ordering::Release);
            self.shared.set_anchor(0.0);
            self.decoder.handle(EngineCommand::LoadAndPlay {
                path: path.to_path_buf(),
                codec_label: "WAV".into(),
                known_duration: 0.0,
                crossfade,
                seq,
            });
        }

        fn seek(&mut self, secs: f64) {
            let seq = self.shared.new_request(KIND_SEEK);
            self.shared.set_anchor(secs);
            self.decoder.handle(EngineCommand::Seek { secs, seq });
        }

        fn decode(&mut self) {
            while self.decoder.step().is_none() {}
        }

        fn block(&mut self) -> Vec<f32> {
            let mut out = vec![0.0; BLOCK * 2];
            self.clock += Duration::from_millis(10);
            self.render.fill(&mut out, 2, self.clock);
            out
        }

        fn last_sample(&mut self, blocks: usize) -> f32 {
            (0..blocks).map(|_| *self.block().last().unwrap()).last().unwrap()
        }
    }

    #[test]
    fn deck_switch_survives_packing() {
        let sw = DeckSwitch { deck: 1, new_track: true, fade_frames: 384_000, anchor_ms: 7_654_321 };
        assert_eq!(DeckSwitch::unpack(sw.pack()), Some(sw));
        assert_eq!(DeckSwitch::unpack(0), None);
    }

    #[test]
    fn four_seconds_survive_a_frozen_decoder() {
        let a = write_wav("frozen", 20.0, 0.5);
        let mut rig = Rig::new(0);
        rig.load(&a, false);
        rig.decode();
        rig.block();
        rig.decode();
        for _ in 0..390 {
            rig.block();
        }
        assert_eq!(rig.log.totals().cuts, 0);
        for _ in 0..30 {
            rig.block();
        }
        rig.decode();
        rig.block();
        assert_eq!(rig.log.totals().cuts, 1, "pasados los 4 s sí tiene que anotarlo");
        let _ = std::fs::remove_file(a);
    }

    #[test]
    fn current_track_keeps_sounding_while_the_next_one_opens() {
        let (a, b) = (write_wav("open_a", 5.0, 0.5), write_wav("open_b", 5.0, 0.25));
        let mut rig = Rig::new(2);
        rig.load(&a, false);
        rig.decode();
        assert!((rig.last_sample(100) - 0.5).abs() < 0.01);
        // Pedido hecho, archivo nuevo todavía sin abrir.
        rig.shared.new_request(KIND_CROSSFADE);
        assert!((rig.last_sample(50) - 0.5).abs() < 0.01);
        rig.load(&b, true);
        rig.decode();
        let middle = rig.last_sample(100);
        assert!(middle > 0.45, "a mitad del crossfade suenan los dos: {middle}");
        assert!((rig.last_sample(110) - 0.25).abs() < 0.01);
        assert_eq!(rig.log.totals(), CutTotals::default());
        for p in [a, b] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn fast_track_changes_end_on_the_last_one() {
        let files: Vec<_> = (1..=5)
            .map(|i| write_wav(&format!("fast{i}"), 5.0, i as f32 * 0.1))
            .collect();
        let mut rig = Rig::new(2);
        for (i, f) in files.iter().enumerate() {
            rig.load(f, i > 0);
            // Unos llegan a sonar un bloque y otros no.
            if i % 2 == 0 {
                rig.decode();
                rig.block();
            }
        }
        for _ in 0..10 {
            rig.decode();
            rig.block();
        }
        rig.decode();
        assert!((rig.last_sample(230) - 0.5).abs() < 0.01);
        assert_eq!(rig.log.totals().cuts, 0);
        for p in files {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn seek_moves_position_and_works_while_paused() {
        let a = write_wav("seek", 10.0, 0.5);
        let mut rig = Rig::new(0);
        rig.load(&a, false);
        rig.decode();
        rig.last_sample(20);
        rig.shared.is_playing.store(false, Ordering::Release);
        rig.last_sample(5);
        rig.seek(6.0);
        rig.decode();
        rig.block();
        assert!((rig.shared.current_position_secs() - 6.0).abs() < 0.001);
        rig.shared.is_playing.store(true, Ordering::Release);
        assert!((rig.last_sample(100) - 0.5).abs() < 0.01);
        assert!((rig.shared.current_position_secs() - 7.0).abs() < 0.01);
        let _ = std::fs::remove_file(a);
    }

    #[test]
    fn end_of_track_is_announced_once() {
        let a = write_wav("end", 1.0, 0.5);
        let mut rig = Rig::new(0);
        rig.load(&a, false);
        rig.decode();
        rig.block();
        rig.decode();
        let mut announced = 0;
        for _ in 0..150 {
            rig.block();
            announced += u32::from(rig.shared.track_ended.swap(false, Ordering::AcqRel));
        }
        assert_eq!(announced, 1);
        assert_eq!(rig.log.totals().cuts, 0);
        let _ = std::fs::remove_file(a);
    }

    #[test]
    fn missing_file_stops_without_hanging() {
        let mut rig = Rig::new(0);
        rig.load(Path::new("no_existe.wav"), false);
        rig.decode();
        rig.block();
        assert!(!rig.shared.is_playing.load(Ordering::Acquire));
        assert!(!rig.shared.change_in_progress());
    }

    #[test]
    fn output_is_reopened_after_failures_and_keeps_position() {
        let a = write_wav("reopen", 20.0, 0.5);
        let mut rig = Rig::new(0);
        rig.load(&a, false);
        rig.decode();
        rig.last_sample(100);
        let before = rig.shared.current_position_secs();

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let supervisor = OutputSupervisor {
            shared: Arc::clone(&rig.shared),
            render: Arc::new(Mutex::new(RenderState::new(
                Arc::clone(&rig.shared),
                &rig.log,
                std::thread::current(),
            ))),
            cmd_tx,
            cut_log: rig.log.clone(),
        };
        let (tx, rx) = mpsc::channel();
        let mut attempts = 0;
        supervisor.run(&rx, |s| {
            attempts += 1;
            match attempts {
                1 => tx.send(OutputEvent::Lost).unwrap(),
                2 => bail!("dispositivo desconectado"),
                _ => {
                    // Vuelve con otra frecuencia.
                    s.apply_rate(44_100);
                    tx.send(OutputEvent::Quit).unwrap();
                }
            }
            Ok(())
        });
        assert_eq!(attempts, 3);
        assert_eq!(rig.log.totals().cuts, 1, "la caída queda anotada");

        while let Ok(cmd) = cmd_rx.try_recv() {
            rig.decoder.handle(cmd);
        }
        rig.render.set_rate(44_100);
        rig.decode();
        rig.block();
        let after = rig.shared.current_position_secs();
        assert!((after - before).abs() < 0.05, "{before} -> {after}");
        assert!(rig.shared.is_playing.load(Ordering::Acquire));
        let _ = std::fs::remove_file(a);
    }
}
