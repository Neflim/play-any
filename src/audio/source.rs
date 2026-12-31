//! Lectura de un archivo de audio como bloques estéreo. La usan el reproductor y el análisis.

use anyhow::{Context, Result};
use std::fs::File;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::LazyLock;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia_opus::OpusDecoder;

static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
    registry
});

pub struct AudioFile {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    /// Lo que dice el archivo; 0 si no lo dice.
    pub duration_secs: f64,
    raw: Vec<f32>,
    stereo: Vec<f32>,
}

impl AudioFile {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)
            .with_context(|| format!("No se pudo abrir el archivo de audio: {}", path.display()))?;
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(&ext.to_ascii_lowercase());
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                MediaSourceStream::new(Box::new(file), Default::default()),
                FormatOptions::default().seek_index_fill_period_ms(500),
                MetadataOptions::default(),
            )
            .with_context(|| format!("No se pudo reconocer el formato de: {}", path.display()))?;

        let track = format
            .default_track(TrackType::Audio)
            .or_else(|| format.first_track(TrackType::Audio))
            .context("El archivo no contiene pista de audio")?;
        let track_id = track.id;
        let duration_secs = match (track.time_base, track.duration) {
            (Some(tb), Some(dur)) => tb.calc_duration_saturating(dur).as_secs_f64(),
            _ => 0.0,
        };
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .context("No se encontraron parámetros de códec de audio")?;
        let decoder = CODECS
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .context("No se pudo inicializar el decodificador para este formato de audio")?;

        Ok(Self { format, decoder, track_id, duration_secs, raw: Vec::new(), stereo: Vec::new() })
    }

    /// El próximo bloque: su frecuencia y las muestras estéreo intercaladas. `None` al terminar.
    pub fn next_block(&mut self) -> Option<(u32, &[f32])> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet?,
                Err(SymphoniaError::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => {
                    return None;
                }
                Err(e) => {
                    eprintln!("[play-any audio] Error leyendo el archivo: {e}");
                    return None;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let rate = decoded.spec().rate();
                    let channels = decoded.num_planes().max(1);
                    self.raw.clear();
                    decoded.copy_to_vec_interleaved::<f32>(&mut self.raw);
                    self.stereo.clear();
                    self.stereo.extend(
                        self.raw
                            .chunks_exact(channels)
                            .flat_map(|frame| [frame[0], frame[usize::from(channels > 1)]]),
                    );
                    return Some((rate, &self.stereo));
                }
                // Un paquete dañado se saltea
                Err(SymphoniaError::DecodeError(_)) => {}
                Err(SymphoniaError::ResetRequired) => self.decoder.reset(),
                Err(e) => {
                    eprintln!("[play-any audio] Error decodificando: {e}");
                    return None;
                }
            }
        }
    }

    pub fn seek(&mut self, secs: f64) -> Result<()> {
        let to = SeekTo::Time {
            time: Time::try_from_secs_f64(secs).unwrap_or_default(),
            track_id: Some(self.track_id),
        };
        self.format.seek(SeekMode::Accurate, to)?;
        self.decoder.reset();
        Ok(())
    }
}
