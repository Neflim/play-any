//! Espectro en vivo para el visualizador. El hilo de audio solo deja las últimas muestras;
//! la cuenta se hace acá, y únicamente cuando una ventana la pide.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const WINDOW: usize = 2048;
pub const BANDS: usize = 48;
const LOW_HZ: f32 = 40.0;
const HIGH_HZ: f32 = 16_000.0;
/// Lo más bajo que se dibuja, en dB por debajo del máximo.
const FLOOR_DB: f32 = 62.0;

/// Últimas muestras que sonaron, en mono.
pub(crate) struct Scope {
    samples: Box<[AtomicU32]>,
    next: AtomicUsize,
}

impl Scope {
    pub fn new() -> Self {
        Self {
            samples: (0..WINDOW).map(|_| AtomicU32::new(0)).collect(),
            next: AtomicUsize::new(0),
        }
    }

    /// Solo la llama el hilo de audio.
    #[inline]
    pub fn write(&self, sample: f32) {
        let at = self.next.load(Ordering::Relaxed);
        self.samples[at].store(sample.to_bits(), Ordering::Relaxed);
        self.next.store((at + 1) % WINDOW, Ordering::Release);
    }

    /// Nivel de cada banda, de graves a agudos, entre 0 y 255.
    pub fn bands(&self, rate: u32) -> Vec<u8> {
        let start = self.next.load(Ordering::Acquire);
        let mut buf: Vec<Complex<f32>> = (0..WINDOW)
            .map(|i| {
                let sample = f32::from_bits(
                    self.samples[(start + i) % WINDOW].load(Ordering::Relaxed),
                );
                let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos();
                Complex::new(sample * hann, 0.0)
            })
            .collect();
        FftPlanner::new().plan_fft_forward(WINDOW).process(&mut buf);

        let bin_of = |hz: f32| hz * WINDOW as f32 / rate.max(1) as f32;
        let edge = |i: usize| LOW_HZ * (HIGH_HZ / LOW_HZ).powf(i as f32 / BANDS as f32);
        (0..BANDS)
            .map(|i| {
                let from = (bin_of(edge(i)) as usize).clamp(1, WINDOW / 2 - 1);
                let to = (bin_of(edge(i + 1)) as usize).clamp(from + 1, WINDOW / 2);
                let peak = buf[from..to].iter().map(|c| c.norm()).fold(0.0, f32::max);
                // Un tono a máximo nivel da WINDOW / 4 con esta ventana. Los agudos llevan
                // mucha menos energía en la música: +3 dB por octava los hace visibles.
                let tilt = 3.0 * (edge(i) / 1000.0).log2();
                let db = 20.0 * (peak / (WINDOW as f32 / 4.0)).max(1e-9).log10() + tilt;
                ((db + FLOOR_DB) / FLOOR_DB * 255.0).clamp(0.0, 255.0) as u8
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_up_its_own_band() {
        let scope = Scope::new();
        assert!(scope.bands(48_000).iter().all(|b| *b == 0), "en silencio no se ve nada");
        for i in 0..WINDOW + 300 {
            scope.write((std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin());
        }
        let bands = scope.bands(48_000);
        let loudest = (0..BANDS).max_by_key(|i| bands[*i]).unwrap();
        let expected = ((1000.0f32 / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln() * BANDS as f32) as usize;
        assert!(loudest.abs_diff(expected) <= 1, "{loudest} en vez de {expected}");
        assert!(bands[loudest] > 230 && bands[2] < 40 && bands[45] < 60, "{bands:?}");
    }
}
