use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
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

enum EngineCommand {
    LoadAndPlay {
        path: PathBuf,
        codec_label: String,
        known_duration: f64,
        auto_play: bool,
    },
    Stop,
    Seek(f64),
    Shutdown,
}

struct SharedAudioBuffer {
    /// Interleaved stereo `f32` frames at `device_sample_rate`.
    samples: Mutex<VecDeque<f32>>,
    has_active_track: AtomicBool,
    is_playing: AtomicBool,
    decoder_eof: AtomicBool,
    volume_bits: AtomicU32,
    muted: AtomicBool,
    duration_ms: AtomicU64,
    rms_left_bits: AtomicU32,
    rms_right_bits: AtomicU32,
    /// Tracks how many output frames have been played since the last position anchor.
    played_frames_since_anchor: AtomicU64,
    anchor_position_ms: AtomicU64,
    device_sample_rate: AtomicU32,
    active_codec: Mutex<Option<String>>,
    /// Signals that the active track has finished draining to speakers.
    track_finished_notified: AtomicBool,
}

impl SharedAudioBuffer {
    fn new(device_sample_rate: u32, volume: f32, muted: bool) -> Self {
        Self {
            samples: Mutex::new(VecDeque::with_capacity(device_sample_rate as usize * 2)),
            has_active_track: AtomicBool::new(false),
            is_playing: AtomicBool::new(false),
            decoder_eof: AtomicBool::new(false),
            volume_bits: AtomicU32::new(volume.clamp(0.0, 1.0).to_bits()),
            muted: AtomicBool::new(muted),
            duration_ms: AtomicU64::new(0),
            rms_left_bits: AtomicU32::new(0.0f32.to_bits()),
            rms_right_bits: AtomicU32::new(0.0f32.to_bits()),
            played_frames_since_anchor: AtomicU64::new(0),
            anchor_position_ms: AtomicU64::new(0),
            device_sample_rate: AtomicU32::new(device_sample_rate),
            active_codec: Mutex::new(None),
            track_finished_notified: AtomicBool::new(true),
        }
    }

    fn effective_gain(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) {
            return 0.0;
        }
        let v = f32::from_bits(self.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        // Perceptual volume curve (feels natural like Spotify)
        v.powf(1.85)
    }

    fn set_anchor(&self, pos_secs: f64) {
        let ms = (pos_secs.max(0.0) * 1000.0) as u64;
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

/// Holds the pure-Rust audio playback engine (Symphonia 0.6 + `symphonia-opus` + CPAL).
pub struct AudioEngine {
    cmd_tx: Sender<EngineCommand>,
    shared: Arc<SharedAudioBuffer>,
    _stream: Option<Stream>,
}

// `cpal::Stream` is kept alive inside the audio engine owner (wrapped behind Mutex in Tauri state).
unsafe impl Send for AudioEngine {}
unsafe impl Sync for AudioEngine {}

impl AudioEngine {
    pub fn new<F>(initial_volume: f32, initial_muted: bool, on_track_ended: F) -> Result<Self>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .context("No se encontró ningún dispositivo de salida de audio")?;
        let supported = device
            .default_output_config()
            .context("No se pudo obtener la configuración de audio del sistema")?;

        let sample_format = supported.sample_format();
        let stream_config: StreamConfig = supported.into();
        let device_rate = stream_config.sample_rate;
        let device_channels = stream_config.channels as usize;

        let shared = Arc::new(SharedAudioBuffer::new(
            device_rate,
            initial_volume,
            initial_muted,
        ));
        let on_ended: Arc<dyn Fn() + Send + Sync> = Arc::new(on_track_ended);

        let stream = build_cpal_stream(
            &device,
            stream_config,
            sample_format,
            device_channels,
            Arc::clone(&shared),
            Arc::clone(&on_ended),
        )?;
        stream.play().context("No se pudo iniciar el stream de audio")?;

        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCommand>();
        let decoder_shared = Arc::clone(&shared);

        std::thread::Builder::new()
            .name("play-any-decoder".to_string())
            .spawn(move || {
                decoder_loop(cmd_rx, decoder_shared, device_rate);
            })
            .context("No se pudo lanzar el hilo decodificador de audio")?;

        Ok(Self {
            cmd_tx,
            shared,
            _stream: Some(stream),
        })
    }

    pub fn load_and_play(
        &self,
        path: &Path,
        codec_label: String,
        known_duration: f64,
        auto_play: bool,
    ) -> Result<()> {
        if !path.is_file() {
            bail!("El archivo de audio no existe: {}", path.display());
        }
        // Immediately reflect active intent so UI never flickers while decoder opens the file
        self.shared.has_active_track.store(true, Ordering::Release);
        self.shared.is_playing.store(auto_play, Ordering::Release);
        self.shared
            .duration_ms
            .store((known_duration.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
        self.shared.set_anchor(0.0);

        self.cmd_tx
            .send(EngineCommand::LoadAndPlay {
                path: path.to_path_buf(),
                codec_label,
                known_duration,
                auto_play,
            })
            .map_err(|_| anyhow::anyhow!("El hilo de audio se detuvo inesperadamente"))?;
        Ok(())
    }

    /// Synchronous, zero-latency play (no mpsc roundtrip race!).
    pub fn play(&self) -> bool {
        if self.shared.has_active_track.load(Ordering::Acquire) {
            self.shared.is_playing.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    /// Synchronous, zero-latency pause (CPAL callback fades out smoothly immediately).
    pub fn pause(&self) {
        self.shared.is_playing.store(false, Ordering::Release);
    }

    /// Atomically toggles play/pause and returns `(now_playing, position_secs)`.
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
        let _ = self.cmd_tx.send(EngineCommand::Stop);
    }

    pub fn seek(&self, secs: f64) {
        let clamped = secs.max(0.0);
        // Optimistically update anchor right away so UI scrubber doesn't jump back for 1 frame
        self.shared.set_anchor(clamped);
        let _ = self.cmd_tx.send(EngineCommand::Seek(clamped));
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
        let _ = self.cmd_tx.send(EngineCommand::Shutdown);
    }
}

struct RenderState {
    smooth_gain: f32,
    play_ramp: f32,
    last_l: f32,
    last_r: f32,
}

fn build_cpal_stream(
    device: &cpal::Device,
    config: StreamConfig,
    format: SampleFormat,
    channels: usize,
    shared: Arc<SharedAudioBuffer>,
    on_ended: Arc<dyn Fn() + Send + Sync>,
) -> Result<Stream> {
    let err_fn = |err| {
        eprintln!("[play-any audio stream error] {err}");
    };

    let init_gain = shared.effective_gain();
    let stream = match format {
        SampleFormat::F32 => {
            let mut rstate = RenderState {
                smooth_gain: init_gain,
                play_ramp: 0.0,
                last_l: 0.0,
                last_r: 0.0,
            };
            device.build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    fill_output_f32(data, channels, &shared, &on_ended, &mut rstate);
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::I16 => {
            let mut rstate = RenderState {
                smooth_gain: init_gain,
                play_ramp: 0.0,
                last_l: 0.0,
                last_r: 0.0,
            };
            let mut scratch = Vec::new();
            device.build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    scratch.resize(data.len(), 0.0);
                    fill_output_f32(&mut scratch, channels, &shared, &on_ended, &mut rstate);
                    for (dst, &s) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    }
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let mut rstate = RenderState {
                smooth_gain: init_gain,
                play_ramp: 0.0,
                last_l: 0.0,
                last_r: 0.0,
            };
            let mut scratch = Vec::new();
            device.build_output_stream(
                config,
                move |data: &mut [u16], _| {
                    scratch.resize(data.len(), 0.0);
                    fill_output_f32(&mut scratch, channels, &shared, &on_ended, &mut rstate);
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

fn fill_output_f32(
    out: &mut [f32],
    device_channels: usize,
    shared: &Arc<SharedAudioBuffer>,
    on_ended: &Arc<dyn Fn() + Send + Sync>,
    rstate: &mut RenderState,
) {
    let ch = device_channels.max(1);
    let playing = shared.is_playing.load(Ordering::Acquire);
    let target_gain = shared.effective_gain();
    // ~8ms ramp at 48kHz (~384 frames) prevents clicks on pause/resume
    let ramp_step = 1.0 / 384.0;

    if !playing && rstate.play_ramp <= 0.0001 {
        rstate.play_ramp = 0.0;
        rstate.last_l = 0.0;
        rstate.last_r = 0.0;
        out.fill(0.0);
        decay_rms(shared);
        return;
    }

    if !playing {
        // Gentle click-free fade-out on pause without consuming queued frames
        let frames_requested = out.len() / ch;
        for frame_idx in 0..frames_requested {
            rstate.play_ramp = (rstate.play_ramp - ramp_step).max(0.0);
            let l = rstate.last_l * rstate.play_ramp;
            let r = rstate.last_r * rstate.play_ramp;
            write_frame(out, frame_idx, ch, l, r);
        }
        decay_rms(shared);
        return;
    }

    let Some(mut queue) = shared.samples.try_lock() else {
        out.fill(0.0);
        return;
    };

    let frames_requested = out.len() / ch;
    let mut frames_rendered = 0u64;
    let mut sum_sq_l = 0.0f32;
    let mut sum_sq_r = 0.0f32;

    for frame_idx in 0..frames_requested {
        rstate.smooth_gain += (target_gain - rstate.smooth_gain) * 0.012;
        rstate.play_ramp = (rstate.play_ramp + ramp_step).min(1.0);
        let g = rstate.smooth_gain * rstate.play_ramp;

        if queue.len() >= 2 {
            let raw_l = queue.pop_front().unwrap_or(0.0);
            let raw_r = queue.pop_front().unwrap_or(0.0);
            let l = raw_l * g;
            let r = raw_r * g;
            rstate.last_l = raw_l * rstate.smooth_gain;
            rstate.last_r = raw_r * rstate.smooth_gain;
            frames_rendered += 1;

            sum_sq_l += l * l;
            sum_sq_r += r * r;

            write_frame(out, frame_idx, ch, l, r);
        } else {
            write_frame(out, frame_idx, ch, 0.0, 0.0);
        }
    }

    let queue_empty = queue.len() < 2;
    drop(queue);

    if frames_rendered > 0 {
        shared
            .played_frames_since_anchor
            .fetch_add(frames_rendered, Ordering::Release);
        let rms_l = (sum_sq_l / frames_rendered as f32).sqrt().min(1.0);
        let rms_r = (sum_sq_r / frames_rendered as f32).sqrt().min(1.0);
        shared
            .rms_left_bits
            .store(rms_l.to_bits(), Ordering::Relaxed);
        shared
            .rms_right_bits
            .store(rms_r.to_bits(), Ordering::Relaxed);
    } else {
        decay_rms(shared);
    }

    if queue_empty
        && shared.decoder_eof.load(Ordering::Acquire)
        && !shared.track_finished_notified.swap(true, Ordering::AcqRel)
    {
        shared.is_playing.store(false, Ordering::Release);
        let cb = Arc::clone(on_ended);
        std::thread::spawn(move || {
            cb();
        });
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

fn decay_rms(shared: &SharedAudioBuffer) {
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

/// High-quality lightweight stereo resampler:
/// - Bit-exact direct pass-through when `src_rate == dst_rate` (e.g. Opus 48 kHz on 48 kHz WASAPI!).
/// - Smooth Catmull-Rom cubic interpolation when resampling (e.g. 44.1 kHz or 96 kHz FLAC to 48 kHz).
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

        // Fast bit-exact pass-through path (Opus 48 kHz -> 48 kHz output, or 44.1 -> 44.1!)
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
    // Register pure-Rust RFC 6716 / RFC 7845 / RFC 8251 Opus decoder!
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

fn decoder_loop(
    cmd_rx: Receiver<EngineCommand>,
    shared: Arc<SharedAudioBuffer>,
    device_rate: u32,
) {
    let codecs = build_codec_registry();
    let mut active: Option<ActiveStream> = None;
    let mut resampled_chunk: Vec<f32> = Vec::with_capacity(8192);
    // Keep ~0.6 seconds of stereo audio buffered ahead of the output callback
    let max_buffer_samples = (device_rate as usize) * 2 * 3 / 5;

    loop {
        let mut should_break = false;
        let handle_cmd = |cmd: EngineCommand, active: &mut Option<ActiveStream>| -> bool {
            match cmd {
                EngineCommand::LoadAndPlay {
                    path,
                    codec_label,
                    known_duration,
                    auto_play,
                } => {
                    shared.samples.lock().clear();
                    shared.decoder_eof.store(false, Ordering::Release);
                    shared.track_finished_notified.store(false, Ordering::Release);
                    shared.set_anchor(0.0);

                    match open_audio_stream(&path, &codecs, device_rate) {
                        Ok((stream, probed_dur)) => {
                            let dur = if probed_dur > 0.1 {
                                probed_dur
                            } else {
                                known_duration.max(0.0)
                            };
                            shared
                                .duration_ms
                                .store((dur * 1000.0) as u64, Ordering::Relaxed);
                            *shared.active_codec.lock() = Some(codec_label);
                            *active = Some(stream);
                            shared.has_active_track.store(true, Ordering::Release);
                            if !auto_play {
                                shared.is_playing.store(false, Ordering::Release);
                            }
                        }
                        Err(e) => {
                            eprintln!("[play-any decoder] Error al abrir {:?}: {e:#}", path);
                            *active = None;
                            *shared.active_codec.lock() = None;
                            shared.has_active_track.store(false, Ordering::Release);
                            shared.is_playing.store(false, Ordering::Release);
                            shared.track_finished_notified.store(true, Ordering::Release);
                        }
                    }
                }
                EngineCommand::Stop => {
                    shared.is_playing.store(false, Ordering::Release);
                    shared.has_active_track.store(false, Ordering::Release);
                    shared.samples.lock().clear();
                    shared.decoder_eof.store(false, Ordering::Release);
                    shared.track_finished_notified.store(true, Ordering::Release);
                    shared.set_anchor(0.0);
                    *active = None;
                }
                EngineCommand::Seek(target_secs) => {
                    if let Some(stream) = active.as_mut() {
                        let dur = shared.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0;
                        let clamped = if dur > 0.0 {
                            target_secs.clamp(0.0, (dur - 0.05).max(0.0))
                        } else {
                            target_secs.max(0.0)
                        };
                        let time = Time::try_from_secs_f64(clamped).unwrap_or_default();
                        let seek_to = SeekTo::Time {
                            time,
                            track_id: Some(stream.track_id),
                        };
                        match stream.format.seek(SeekMode::Accurate, seek_to) {
                            Ok(_) => {
                                stream.decoder.reset();
                                stream.resampler.reset();
                                shared.samples.lock().clear();
                                shared.decoder_eof.store(false, Ordering::Release);
                                shared.track_finished_notified.store(false, Ordering::Release);
                                shared.set_anchor(clamped);
                            }
                            Err(e) => {
                                eprintln!("[play-any seek] Error al buscar a {clamped:.2}s: {e}");
                            }
                        }
                    }
                }
                EngineCommand::Shutdown => {
                    shared.is_playing.store(false, Ordering::Release);
                    shared.has_active_track.store(false, Ordering::Release);
                    *active = None;
                    return true;
                }
            }
            false
        };

        let need_more_audio = active.is_some()
            && !shared.decoder_eof.load(Ordering::Acquire)
            && shared.samples.lock().len() < max_buffer_samples;

        if !need_more_audio {
            match cmd_rx.recv_timeout(Duration::from_millis(12)) {
                Ok(cmd) => should_break = handle_cmd(cmd, &mut active),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            while let Ok(cmd) = cmd_rx.try_recv() {
                if handle_cmd(cmd, &mut active) {
                    should_break = true;
                    break;
                }
            }
        }

        if should_break {
            break;
        }

        let Some(stream) = active.as_mut() else {
            continue;
        };
        if shared.decoder_eof.load(Ordering::Acquire) {
            continue;
        }
        if shared.samples.lock().len() >= max_buffer_samples {
            continue;
        }

        match stream.format.next_packet() {
            Ok(Some(packet)) => {
                if packet.track_id != stream.track_id {
                    continue;
                }
                match stream.decoder.decode(&packet) {
                    Ok(decoded) => {
                        let actual_rate = decoded.spec().rate();
                        let actual_channels = decoded.num_planes().max(1);
                        if actual_rate != stream.src_rate && actual_rate > 0 {
                            stream.src_rate = actual_rate;
                            stream.resampler = StereoResampler::new(actual_rate, device_rate);
                        }
                        if actual_channels != stream.src_channels {
                            stream.src_channels = actual_channels;
                        }

                        stream.decode_scratch.clear();
                        decoded.copy_to_vec_interleaved::<f32>(&mut stream.decode_scratch);

                        resampled_chunk.clear();
                        stream.resampler.push_interleaved(
                            &stream.decode_scratch,
                            stream.src_channels,
                            &mut resampled_chunk,
                        );

                        if !resampled_chunk.is_empty() {
                            let mut q = shared.samples.lock();
                            q.extend(resampled_chunk.iter().copied());
                        }
                    }
                    Err(SymphoniaError::DecodeError(_)) => continue,
                    Err(SymphoniaError::ResetRequired) => {
                        stream.decoder.reset();
                        stream.resampler.reset();
                        continue;
                    }
                    Err(e) => {
                        eprintln!("[play-any decoder] Error decodificando paquete: {e}");
                        shared.decoder_eof.store(true, Ordering::Release);
                    }
                }
            }
            Ok(None) => {
                shared.decoder_eof.store(true, Ordering::Release);
            }
            Err(SymphoniaError::IoError(ref io_err))
                if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                shared.decoder_eof.store(true, Ordering::Release);
            }
            Err(e) => {
                eprintln!("[play-any demuxer] Error leyendo paquete: {e}");
                shared.decoder_eof.store(true, Ordering::Release);
            }
        }
    }
}
