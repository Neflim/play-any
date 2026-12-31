use crate::audio::cut_log::{
    BlockReport, CutCause, CutEvent, CutLog, CutTotals, CutTracker, unix_ms_now,
};
use crate::audio::deck::Deck;
use crate::audio::dsp::{Equalizer, soft_limit};
use crate::audio::priority::{AudioRole, raise_current_thread};
use crate::audio::resample::Resampler;
use crate::audio::source::AudioFile;
use crate::audio::spectrum::Scope;
use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Segundos de música preparada por encima de lo que pide el crossfade.
const READ_AHEAD_SECS: f64 = 4.0;
/// Al bajar de esto se vuelve a llenar; así el decodificador duerme de a ratos largos.
const REFILL_BELOW_SECS: f64 = 3.0;
pub const MAX_CROSSFADE_SECS: u8 = 8;
/// Lo mínimo que se prepara de un tema antes de pasar a él.
const PRIME_SECS: f64 = 0.06;
/// Cuánto antes del final se pide el tema siguiente cuando no hay crossfade.
const JOIN_LEAD_SECS: f64 = 0.5;
const FALLBACK_RATE: u32 = 48_000;
const OUTPUT_RETRY: Duration = Duration::from_millis(700);
const OUTPUT_CHECK: Duration = Duration::from_secs(2);

/// Snapshot of live engine playback metrics.
#[derive(Debug, Clone, Default)]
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

/// Una canción para reproducir, con lo que ya se sabe de ella.
#[derive(Debug, Clone)]
pub struct TrackSource {
    pub path: PathBuf,
    pub label: String,
    pub duration_secs: f64,
    /// Ganancia fija que la lleva al nivel de las demás; se usa solo con la normalización activa.
    pub gain: f32,
    /// Parte que se reproduce, para saltear silencios.
    pub start_secs: f64,
    pub end_secs: Option<f64>,
}

impl TrackSource {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            label: String::new(),
            duration_secs: 0.0,
            gain: 1.0,
            start_secs: 0.0,
            end_secs: None,
        }
    }
}

/// Cómo se pasa de la canción que suena a la nueva.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    /// Enseguida: la eligió el usuario.
    Cut,
    /// Botón Siguiente: con crossfade si está activado.
    Skip,
    /// Terminó la anterior: con crossfade o, si no, pegada a su último sonido.
    Natural,
}

/// Avisos del motor. Se atienden de a uno, fuera del hilo de audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineEvent {
    /// Falta poco para que termine: es momento de pedir la siguiente.
    NearEnd,
    /// Terminó y no había nada después.
    Finished,
}

enum EngineCommand {
    LoadAndPlay {
        track: TrackSource,
        fade_secs: u8,
        after_current: bool,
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
    /// Esperar a que suene hasta la última muestra de la cola actual.
    after_current: bool,
    fade_frames: u32,
    anchor_ms: u32,
}

impl DeckSwitch {
    const FADE_BITS: u32 = 21;

    fn pack(self) -> u64 {
        let fade = self.fade_frames.min((1 << Self::FADE_BITS) - 1);
        (1 << 63)
            | ((self.deck as u64 & 1) << 62)
            | (u64::from(self.after_current) << 61)
            | (u64::from(fade) << 32)
            | u64::from(self.anchor_ms)
    }

    fn unpack(v: u64) -> Option<Self> {
        (v != 0).then_some(Self {
            deck: ((v >> 62) & 1) as usize,
            after_current: (v >> 61) & 1 == 1,
            fade_frames: (v >> 32) as u32 & ((1 << Self::FADE_BITS) - 1),
            anchor_ms: v as u32,
        })
    }
}

struct SharedAudio {
    /// Mientras una cola suena, la otra se prepara con el tema siguiente o el punto buscado.
    decks: [Deck; 2],
    /// Ganancia de normalización del tema que hay en cada cola.
    deck_gain_bits: [AtomicU32; 2],
    scope: Scope,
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
    near_end: AtomicBool,
    finished: AtomicBool,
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
            deck_gain_bits: [1.0f32, 1.0].map(|g| AtomicU32::new(g.to_bits())),
            scope: Scope::new(),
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
            near_end: AtomicBool::new(false),
            finished: AtomicBool::new(false),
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

/// Motor de audio: decodifica por adelantado, ecualiza, nivela y enlaza los temas.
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
    pub fn new<F>(opts: EngineInitOptions, on_event: F) -> Result<Self>
    where
        F: Fn(EngineEvent) + Send + Sync + 'static,
    {
        let rate = default_output_rate().unwrap_or(FALLBACK_RATE);
        let shared = Arc::new(SharedAudio::new(&opts, rate));
        let cut_log = CutLog::start(opts.cut_log_path);
        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCommand>();
        let (output_tx, output_rx) = mpsc::channel::<OutputEvent>();

        // El hilo de audio solo levanta una bandera; el aviso corre acá.
        let ended_shared = Arc::clone(&shared);
        let ended_thread = std::thread::Builder::new()
            .name("play-any-events".to_string())
            .spawn(move || {
                // De acá sale el pedido del tema siguiente: si llega tarde, se corta el crossfade.
                raise_current_thread(AudioRole::Decoder);
                while !ended_shared.shutting_down.load(Ordering::Acquire) {
                    if ended_shared.near_end.swap(false, Ordering::AcqRel) {
                        on_event(EngineEvent::NearEnd);
                    } else if ended_shared.finished.swap(false, Ordering::AcqRel) {
                        // Si entretanto empezó otro tema, no terminó nada
                        if !ended_shared.is_playing.load(Ordering::Acquire) {
                            on_event(EngineEvent::Finished);
                        }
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

    pub fn load_and_play(&self, track: TrackSource, transition: Transition) -> Result<()> {
        if !track.path.is_file() {
            bail!("El archivo de audio no existe: {}", track.path.display());
        }
        let joins = transition != Transition::Cut
            && self.shared.has_active_track.load(Ordering::Acquire);
        let fade_secs = if joins { self.shared.crossfade_secs.load(Ordering::Relaxed) } else { 0 };
        let after_current = joins && fade_secs == 0 && transition == Transition::Natural;

        let seq = self
            .shared
            .new_request(if fade_secs > 0 { KIND_CROSSFADE } else { KIND_TRACK });
        self.shared.has_active_track.store(true, Ordering::Release);
        self.shared
            .duration_ms
            .store((track.duration_secs.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
        self.shared.set_anchor(track.start_secs);
        self.shared.is_playing.store(true, Ordering::Release);

        self.cmd_tx
            .send(EngineCommand::LoadAndPlay {
                track,
                fade_secs,
                after_current,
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

    /// Nivel de cada banda de lo que está sonando (0 a 255), para el visualizador.
    pub fn spectrum(&self) -> Vec<u8> {
        self.shared.scope.bands(self.shared.device_sample_rate.load(Ordering::Relaxed))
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
    eq: Equalizer,
    dsp_revision: u64,
    normalize: bool,
    /// 0 = sin normalizar, 1 = normalizado; pasa de uno a otro sin saltos.
    normalize_mix: f32,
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
            eq: Equalizer::new(rate),
            dsp_revision: 0,
            normalize: false,
            normalize_mix: 0.0,
            tracker: CutTracker::new(cut_log.clone(), rate),
            shared,
        }
    }

    fn set_rate(&mut self, rate: u32) {
        self.eq = Equalizer::new(rate);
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
            self.eq.update(cfg.eq_enabled, cfg.eq_bands);
            self.normalize = cfg.loudness_normalize;
            if self.dsp_revision == 0 {
                self.normalize_mix = f32::from(u8::from(self.normalize));
            }
            self.dsp_revision = cfg.revision;
        }
    }

    /// Pasa a la cola nueva si hay una lista. Devuelve `true` si cambió.
    fn take_switch(&mut self) -> bool {
        let packed = self.shared.pending_switch.load(Ordering::Acquire);
        let Some(sw) = DeckSwitch::unpack(packed) else {
            return false;
        };
        let old = &self.shared.decks[self.deck];
        if sw.after_current && old.len() > 0 {
            return false;
        }
        // El decodificador pudo retirarla justo ahora
        let taken = self.shared.pending_switch.compare_exchange(
            packed,
            0,
            Ordering::AcqRel,
            Ordering::Relaxed,
        );
        if taken.is_err() {
            return false;
        }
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
        true
    }

    /// Ganancia del tema de esa cola antes de ecualizar.
    fn deck_gain(&self, deck: usize) -> f32 {
        f32::from_bits(self.shared.deck_gain_bits[deck].load(Ordering::Relaxed))
    }

    fn render(&mut self, out: &mut [f32], ch: usize) -> BlockReport {
        self.sync_dsp();
        self.take_switch();

        let shared = Arc::clone(&self.shared);
        let frames_requested = out.len() / ch;
        let target_gain = shared.effective_gain();
        let ramp_step = 1.0 / 384.0;
        // Se mira antes de leer: si ya terminó, lo que hay en la cola es todo lo que queda.
        let mut eof = shared.decks[self.deck].is_eof();
        let mut reader = shared.decks[self.deck].reader(u64::MAX);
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
        let mut gain = self.deck_gain(self.deck);
        let tail_gain = self.fade.as_ref().map_or(1.0, |f| self.deck_gain(f.deck));
        let normalize_target = f32::from(u8::from(self.normalize));
        let mut frames_rendered = 0usize;
        // Cuadros que ya son del tema nuevo, si se empalma en medio del bloque.
        let mut frames_of_track = 0usize;
        let mut sum_sq_l = 0.0f32;
        let mut sum_sq_r = 0.0f32;

        for frame_idx in 0..frames_requested {
            self.smooth_gain += (target_gain - self.smooth_gain) * 0.012;
            self.play_ramp = (self.play_ramp + ramp_step).min(1.0);
            self.normalize_mix += (normalize_target - self.normalize_mix) * 0.0005;
            let mix = self.normalize_mix;
            let level = |gain: f32| 1.0 + (gain - 1.0) * mix;

            let mut frame = reader.next();
            if frame.is_none() {
                // Se confirma lo leído: el empalme espera a que la cola quede vacía
                drop(reader);
                if self.take_switch() {
                    eof = shared.decks[self.deck].is_eof();
                    gain = self.deck_gain(self.deck);
                    frames_of_track = 0;
                }
                reader = shared.decks[self.deck].reader(u64::MAX);
                frame = reader.next();
            }
            let Some((mut raw_l, mut raw_r)) = frame else {
                write_frame(out, frame_idx, ch, 0.0, 0.0);
                continue;
            };
            raw_l *= level(gain);
            raw_r *= level(gain);

            // Equal-power crossfade blend when transitioning between tracks
            if let Some(ref mut fade) = self.fade
                && fade.remaining > 0
            {
                let progress = 1.0 - (fade.remaining as f32 / fade.total as f32);
                let angle = progress * std::f32::consts::FRAC_PI_2;
                let (in_gain, out_gain) = angle.sin_cos();
                let (ol, or) = tail.as_mut().and_then(|t| t.next()).unwrap_or((0.0, 0.0));
                let out_gain = out_gain * level(tail_gain);
                raw_l = raw_l * in_gain + ol * out_gain;
                raw_r = raw_r * in_gain + or * out_gain;
                fade.remaining -= 1;
            }

            let (proc_l, proc_r) = self.eq.process(raw_l, raw_r);
            shared.scope.write((proc_l + proc_r) * 0.5);
            self.last_l = soft_limit(proc_l * self.smooth_gain);
            self.last_r = soft_limit(proc_r * self.smooth_gain);
            let l = self.last_l * self.play_ramp;
            let r = self.last_r * self.play_ramp;
            frames_rendered += 1;
            frames_of_track += 1;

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
                .fetch_add(frames_of_track as u64, Ordering::Release);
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
        let lead_secs =
            f64::from(shared.crossfade_secs.load(Ordering::Relaxed)).max(JOIN_LEAD_SECS);
        let lead = lead_secs * f64::from(shared.device_sample_rate.load(Ordering::Relaxed));

        if eof && !change_in_progress {
            if remaining as f64 <= lead && !self.end_notified {
                self.end_notified = true;
                shared.near_end.store(true, Ordering::Release);
                self.ended_thread.unpark();
            }
            if remaining == 0 {
                (self.last_l, self.last_r) = (0.0, 0.0);
                shared.is_playing.store(false, Ordering::Release);
                shared.finished.store(true, Ordering::Release);
                self.ended_thread.unpark();
            }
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
    file: AudioFile,
    /// `None` si el archivo ya está a la frecuencia de la salida.
    resampler: Option<Resampler>,
    gain: f32,
    start_secs: f64,
    end_secs: Option<f64>,
    /// Cuadros que faltan saltear al principio.
    skip: u64,
    /// Cuadros que faltan hasta el final elegido (`None` = hasta que termine el archivo).
    left: Option<u64>,
}

impl ActiveStream {
    /// Cuenta lo que falta desde `from_secs`. Pasado el final elegido, sigue hasta el del archivo.
    fn set_position(&mut self, from_secs: f64, rate: u32) {
        self.left = self
            .end_secs
            .filter(|end| *end > from_secs)
            .map(|end| ((end - from_secs) * f64::from(rate)) as u64);
    }

    /// Agrega un poco más de música a `out`, a la frecuencia `rate`. `false` si ya no queda.
    fn read(&mut self, rate: u32, out: &mut Vec<f32>) -> bool {
        let more = if let Some((src_rate, block)) = self.file.next_block() {
            if self.resampler.as_ref().map_or(rate, Resampler::src_rate) != src_rate {
                self.resampler = Resampler::new(src_rate, rate);
            }
            match &mut self.resampler {
                Some(resampler) => resampler.push(block, out),
                None => out.extend_from_slice(block),
            }
            true
        } else {
            if let Some(resampler) = &mut self.resampler {
                resampler.finish(out);
            }
            false
        };

        let skipped = self.skip.min(out.len() as u64 / 2);
        out.drain(..skipped as usize * 2);
        self.skip -= skipped;
        if let Some(left) = &mut self.left {
            out.truncate((*left as usize).saturating_mul(2));
            *left -= out.len() as u64 / 2;
            return more && *left > 0;
        }
        more
    }
}

/// Tema o punto nuevo que se está preparando y todavía no suena.
struct PendingChange {
    fade_frames: u32,
    anchor_ms: u32,
    after_current: bool,
}

struct Decoder {
    shared: Arc<SharedAudio>,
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
    /// Lo que hay en `chunk` es lo último del tema.
    finishing: bool,
}

impl Decoder {
    fn new(shared: Arc<SharedAudio>, rate: u32) -> Self {
        Self {
            shared,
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
            finishing: false,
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
        if std::mem::take(&mut self.finishing) {
            deck.set_eof();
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
        self.decode_block();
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
                after_current: p.after_current,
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
        if let Some(stream) = &self.active {
            self.shared.deck_gain_bits[self.writing].store(stream.gain.to_bits(), Ordering::Relaxed);
        }
        self.drop_chunk();
        self.refilling = true;
        self.pending = Some(change);
    }

    fn drop_chunk(&mut self) {
        self.chunk.clear();
        self.chunk_sent = 0;
        self.finishing = false;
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
        self.drop_chunk();
        for deck in &self.shared.decks {
            deck.clear();
        }
        self.writing = self.front;
    }

    fn handle(&mut self, cmd: EngineCommand) -> bool {
        match cmd {
            EngineCommand::LoadAndPlay { track, fade_secs, after_current, seq } => {
                self.handled_seq = seq;
                match AudioFile::open(&track.path) {
                    Ok(file) => {
                        if file.duration_secs > 0.1 {
                            self.shared
                                .duration_ms
                                .store((file.duration_secs * 1000.0) as u64, Ordering::Relaxed);
                        }
                        *self.shared.active_codec.lock() = Some(track.label);
                        let mut stream = ActiveStream {
                            file,
                            resampler: None,
                            gain: track.gain,
                            start_secs: track.start_secs,
                            end_secs: track.end_secs,
                            skip: (track.start_secs * f64::from(self.rate)) as u64,
                            left: None,
                        };
                        stream.set_position(track.start_secs, self.rate);
                        self.active = Some(stream);
                        self.begin_change(PendingChange {
                            fade_frames: u32::from(fade_secs) * self.rate,
                            anchor_ms: (track.start_secs * 1000.0) as u32,
                            after_current,
                        });
                    }
                    Err(e) => {
                        eprintln!("[play-any audio] Error al abrir {:?}: {e:#}", track.path);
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
                if let Some(stream) = &mut self.active {
                    stream.resampler = None;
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
        let last = if dur > 0.0 { (dur - 0.05).max(0.0) } else { f64::MAX };
        let clamped = target_secs.min(last).max(stream.start_secs);
        if let Err(e) = stream.file.seek(clamped) {
            eprintln!("[play-any audio] Error al buscar a {clamped:.2}s: {e:#}");
            return;
        }
        if let Some(resampler) = &mut stream.resampler {
            resampler.reset();
        }
        stream.skip = 0;
        stream.set_position(clamped, self.rate);
        self.begin_change(PendingChange {
            fade_frames: 0,
            anchor_ms: (clamped * 1000.0) as u32,
            after_current: false,
        });
    }

    fn decode_block(&mut self) {
        let Some(stream) = &mut self.active else {
            return;
        };
        self.chunk.clear();
        self.finishing = !stream.read(self.rate, &mut self.chunk);
        self.chunk_sent = self.shared.decks[self.writing].push(&self.chunk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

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
            let fade = if crossfade { self.shared.crossfade_secs.load(Ordering::Relaxed) } else { 0 };
            self.load_track(TrackSource::new(path), fade, false);
        }

        fn load_track(&mut self, track: TrackSource, fade_secs: u8, after_current: bool) {
            let kind = if fade_secs > 0 { KIND_CROSSFADE } else { KIND_TRACK };
            let seq = self.shared.new_request(kind);
            self.shared.has_active_track.store(true, Ordering::Release);
            self.shared.is_playing.store(true, Ordering::Release);
            self.shared.set_anchor(0.0);
            self.decoder.handle(EngineCommand::LoadAndPlay { track, fade_secs, after_current, seq });
        }

        /// Todo lo que sale hasta que se pide el tema siguiente.
        fn play_until_near_end(&mut self) -> Vec<f32> {
            let mut out = Vec::new();
            for _ in 0..3000 {
                self.decode();
                out.extend(self.block());
                if self.shared.near_end.swap(false, Ordering::AcqRel) {
                    return out;
                }
            }
            panic!("nunca avisó que terminaba");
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
        let sw = DeckSwitch { deck: 1, after_current: true, fade_frames: 384_000, anchor_ms: 7_654_321 };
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
            announced += u32::from(rig.shared.near_end.swap(false, Ordering::AcqRel));
        }
        assert_eq!(announced, 1);
        assert!(rig.shared.finished.load(Ordering::Acquire));
        assert!(!rig.shared.is_playing.load(Ordering::Acquire));
        assert_eq!(rig.log.totals().cuts, 0);
        let _ = std::fs::remove_file(a);
    }

    #[test]
    fn songs_join_without_losing_or_adding_a_single_sample() {
        let (a, b) = (write_wav("join_a", 1.0, 0.5), write_wav("join_b", 1.0, 0.25));
        let mut rig = Rig::new(0);
        rig.load(&a, false);
        let mut heard = rig.play_until_near_end();
        rig.load_track(TrackSource::new(&b), 0, true);
        heard.extend(rig.play_until_near_end());
        for _ in 0..60 {
            heard.extend(rig.block());
        }
        let left: Vec<f32> = heard.as_chunks::<2>().0.iter().map(|f| f[0]).collect();
        // Los primeros milisegundos son la subida suave al empezar a reproducir
        let near = |x: f32, level: f32| (x - level).abs() < 0.001;
        assert!(left[1000..48_000].iter().all(|x| near(*x, 0.5)));
        assert!(left[48_000..96_000].iter().all(|x| near(*x, 0.25)));
        assert!(left[96_000..].iter().all(|x| *x == 0.0));
        assert_eq!(rig.log.totals().cuts, 0);
        for p in [a, b] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn position_restarts_when_the_next_song_starts_sounding() {
        let (a, b) = (write_wav("pos_a", 1.0, 0.5), write_wav("pos_b", 5.0, 0.25));
        let mut rig = Rig::new(0);
        rig.load(&a, false);
        rig.play_until_near_end();
        rig.load_track(TrackSource::new(&b), 0, true);
        rig.decode();
        // Falta medio segundo del primero y suena uno del segundo
        rig.last_sample(150);
        let pos = rig.shared.current_position_secs();
        assert!((pos - 1.0).abs() < 0.03, "{pos}");
        for p in [a, b] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn plays_only_the_chosen_part() {
        let a = write_wav("part", 4.0, 0.5);
        let mut rig = Rig::new(0);
        let part = |start_secs, end_secs| TrackSource {
            start_secs,
            end_secs: Some(end_secs),
            ..TrackSource::new(&a)
        };
        rig.load_track(part(1.0, 2.0), 0, false);
        let mut heard = rig.play_until_near_end();
        for _ in 0..80 {
            heard.extend(rig.block());
        }
        let sounding = heard.as_chunks::<2>().0.iter().filter(|f| f[0] != 0.0).count();
        assert!(sounding.abs_diff(RATE as usize) < 5, "{sounding}");
        assert!((rig.shared.current_position_secs() - 2.0).abs() < 0.001);

        // Adelantar más allá del final elegido sigue hasta el del archivo
        rig.load_track(part(0.0, 2.0), 0, false);
        rig.seek(3.0);
        rig.decode();
        assert!((rig.last_sample(80) - 0.5).abs() < 0.01);
        let _ = std::fs::remove_file(a);
    }

    #[test]
    fn normalization_uses_the_gain_of_each_song() {
        let (a, b) = (write_wav("gain_a", 1.0, 0.8), write_wav("gain_b", 2.0, 0.2));
        let with_gain = |path: &Path, gain| TrackSource { gain, ..TrackSource::new(path) };
        let mut rig = Rig::new(0);
        rig.shared.dsp_config.lock().loudness_normalize = true;
        rig.load_track(with_gain(&a, 0.5), 0, false);
        let heard = rig.play_until_near_end();
        assert!((heard.last().unwrap() - 0.4).abs() < 0.001);
        rig.load_track(with_gain(&b, 2.0), 0, true);
        rig.decode();
        assert!((rig.last_sample(80) - 0.4).abs() < 0.001);

        // Al apagarla vuelve al nivel original sin un salto
        {
            let mut cfg = rig.shared.dsp_config.lock();
            cfg.loudness_normalize = false;
            cfg.revision += 1;
        }
        let block = rig.block();
        let step = block.as_chunks::<2>().0.windows(2).map(|w| (w[0][0] - w[1][0]).abs());
        assert!(step.fold(0.0, f32::max) < 0.001);
        assert!((rig.last_sample(40) - 0.2).abs() < 0.001);
        for p in [a, b] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn peaks_are_limited_only_when_the_volume_leaves_no_room() {
        let a = write_wav("peaks", 3.0, 0.98);
        let mut rig = Rig::new(0);
        rig.load(&a, false);
        rig.decode();
        assert!(rig.last_sample(50) < 0.97, "a volumen máximo se redondea");
        rig.shared.volume_bits.store(0.7f32.to_bits(), Ordering::Relaxed);
        let exact = 0.98 * 0.7f32.powf(1.85);
        assert!((rig.last_sample(50) - exact).abs() < 0.0005, "con menos volumen, intacto");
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
