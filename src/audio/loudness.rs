//! Mide una vez cada canción: qué tan fuerte suena (EBU R128) y dónde empieza y termina el sonido.

use super::source::AudioFile;
use anyhow::{Context, Result, bail};
use ebur128::{EbuR128, Mode};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Volumen al que se llevan todas las canciones, el mismo que usan Spotify y YouTube.
const TARGET_LUFS: f64 = -14.0;
/// Lo que se supone de una canción todavía sin medir: la música actual ronda este nivel.
const TYPICAL_LUFS: f64 = -9.0;
/// Por debajo de esto (-60 dB) se considera silencio.
const SILENCE: f32 = 0.001;
/// Margen que se deja antes y después del sonido al saltear silencios.
const MARGIN_SECS: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Loudness {
    pub lufs: f64,
    /// Pico más alto; puede pasar de 1.
    pub peak: f64,
    /// Dónde empieza y dónde termina lo que se escucha, en segundos.
    pub start_secs: f64,
    pub end_secs: f64,
}

impl Loudness {
    /// Escucha el archivo entero. Tarda uno o dos segundos por canción.
    pub fn measure(path: &Path) -> Result<Self> {
        let mut file = AudioFile::open(path)?;
        let mut meter: Option<(u32, EbuR128)> = None;
        let mut frames = 0u64;
        let mut heard: Option<(u64, u64)> = None;
        while let Some((rate, stereo)) = file.next_block() {
            let (_, meter) = match &mut meter {
                Some(m) if m.0 == rate => m,
                Some(_) => bail!("La frecuencia cambia en medio del archivo"),
                None => meter.insert((rate, EbuR128::new(2, rate, Mode::I | Mode::SAMPLE_PEAK)?)),
            };
            meter.add_frames_f32(stereo)?;
            for f in stereo.as_chunks::<2>().0 {
                if f[0].abs().max(f[1].abs()) > SILENCE {
                    heard = Some((heard.map_or(frames, |h| h.0), frames));
                }
                frames += 1;
            }
        }
        let (rate, meter) = meter.context("El archivo no tiene audio")?;
        let (first, last) = heard.context("El archivo es puro silencio")?;
        let secs = |frame: u64| frame as f64 / f64::from(rate);
        Ok(Self {
            // Menos de 0,4 s de sonido no alcanza para medir
            lufs: Some(meter.loudness_global()?).filter(|l| l.is_finite()).unwrap_or(TARGET_LUFS),
            peak: meter.sample_peak(0)?.max(meter.sample_peak(1)?),
            start_secs: (secs(first) - MARGIN_SECS).max(0.0),
            end_secs: (secs(last) + MARGIN_SECS).min(secs(frames)),
        })
    }

    /// Por cuánto multiplicar la canción para que suene al nivel de las demás. Es fija durante
    /// todo el tema, y si hay que subirlo no pasa del pico máximo.
    pub fn gain(measured: Option<&Self>) -> f32 {
        let gain_for = |lufs: f64| 10f64.powf((TARGET_LUFS - lufs) / 20.0);
        let gain = match measured {
            Some(m) => gain_for(m.lufs).min((0.94 / m.peak).max(1.0)),
            None => gain_for(TYPICAL_LUFS),
        };
        gain as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_levels_songs_without_clipping() {
        let song = |lufs, peak| Loudness { lufs, peak, start_secs: 0.0, end_secs: 1.0 };
        let db = |m: Option<&Loudness>| 20.0 * Loudness::gain(m).log10();
        assert!((db(Some(&song(-8.0, 1.1))) + 6.0).abs() < 0.01);
        assert!((db(Some(&song(-17.0, 0.5))) - 3.0).abs() < 0.01);
        assert_eq!(Loudness::gain(Some(&song(-20.0, 0.94))), 1.0, "no sube si va a saturar");
        assert!((db(None) + 5.0).abs() < 0.01);
    }
}
