use std::f32::consts::PI;

/// Standard 10-band ISO graphic equalizer center frequencies (Hz).
pub const EQ_BAND_FREQS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Debug, Clone, Copy)]
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f32, c: &BiquadCoeffs) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        // Flush denormals to zero so CPU stays icy cool during silence
        if self.z1.abs() < 1e-20 {
            self.z1 = 0.0;
        }
        if self.z2.abs() < 1e-20 {
            self.z2 = 0.0;
        }
        y
    }
}

/// Pure-Rust real-time stereo 10-band graphic EQ + optional loudness normalizer + soft limiter.
pub struct AudioDsp {
    sample_rate: f32,
    enabled: bool,
    gains_db: [f32; 10],
    coeffs: [BiquadCoeffs; 10],
    state_l: [BiquadState; 10],
    state_r: [BiquadState; 10],
    normalize_enabled: bool,
    rms_env: f32,
    norm_gain: f32,
}

impl AudioDsp {
    pub fn new(sample_rate: u32) -> Self {
        let mut dsp = Self {
            sample_rate: (sample_rate.max(8000)) as f32,
            enabled: false,
            gains_db: [0.0; 10],
            coeffs: [BiquadCoeffs::default(); 10],
            state_l: [BiquadState::default(); 10],
            state_r: [BiquadState::default(); 10],
            normalize_enabled: false,
            rms_env: 0.18,
            norm_gain: 1.0,
        };
        dsp.recompute_coeffs();
        dsp
    }

    pub fn update_eq(&mut self, enabled: bool, gains_db: [f32; 10]) {
        let changed = self.gains_db != gains_db;
        self.enabled = enabled;
        if changed {
            for i in 0..10 {
                self.gains_db[i] = gains_db[i].clamp(-12.0, 12.0);
            }
            self.recompute_coeffs();
        }
    }

    pub fn set_normalize(&mut self, enabled: bool) {
        self.normalize_enabled = enabled;
    }

    pub fn reset_for_new_track(&mut self) {
        self.rms_env = 0.18;
        self.norm_gain = 1.0;
    }

    fn recompute_coeffs(&mut self) {
        let sr = self.sample_rate;
        let nyquist = sr * 0.47;
        for (i, &freq) in EQ_BAND_FREQS.iter().enumerate() {
            let db = self.gains_db[i];
            if db.abs() < 0.05 || freq >= nyquist {
                self.coeffs[i] = BiquadCoeffs::default();
                continue;
            }
            if i == 0 {
                self.coeffs[i] = low_shelf(sr, freq, db, 0.707);
            } else if i == 9 {
                self.coeffs[i] = high_shelf(sr, freq, db, 0.707);
            } else {
                self.coeffs[i] = peaking_eq(sr, freq, db, 1.41);
            }
        }
    }

    /// Processes a single stereo frame in-place (zero heap allocations).
    #[inline]
    pub fn process_frame(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        if self.enabled {
            for i in 0..10 {
                if self.gains_db[i].abs() >= 0.05 {
                    let c = &self.coeffs[i];
                    l = self.state_l[i].process(l, c);
                    r = self.state_r[i].process(r, c);
                }
            }
        }

        if self.normalize_enabled {
            // Smooth perceptual loudness leveling (~ -14 LUFS target, gentle attack/release)
            let power = 0.5 * (l * l + r * r);
            if power > 0.0001 {
                let coeff = if power > self.rms_env * self.rms_env {
                    0.00035 // ~60ms faster downward pull on loud masters
                } else {
                    0.00004 // ~500ms gentle recovery on quiet passages
                };
                let cur_rms = power.sqrt();
                self.rms_env += (cur_rms - self.rms_env) * coeff;
                let target_rms = 0.16; // Balanced YouTube Music / Spotify Normal loudness
                let desired = (target_rms / self.rms_env.max(0.035)).clamp(0.35, 2.2);
                self.norm_gain += (desired - self.norm_gain) * 0.0005;
            }
            l *= self.norm_gain;
            r *= self.norm_gain;
        }

        // Transparent soft-clipper above 0.94 to protect headphones when boosting bass/EQ
        (soft_limit(l), soft_limit(r))
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= 0.94 {
        x
    } else {
        let sign = x.signum();
        let excess = ax - 0.94;
        sign * (0.94 + 0.06 * (excess / (0.06 + excess)))
    }
}

fn peaking_eq(sr: f32, freq: f32, gain_db: f32, q: f32) -> BiquadCoeffs {
    let a = 10.0f32.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * freq / sr;
    let cos_w0 = w0.cos();
    let alpha = w0.sin() / (2.0 * q);

    let b0 = 1.0 + alpha * a;
    let b1 = -2.0 * cos_w0;
    let b2 = 1.0 - alpha * a;
    let a0 = 1.0 + alpha / a;
    let a1 = -2.0 * cos_w0;
    let a2 = 1.0 - alpha / a;

    BiquadCoeffs {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    }
}

fn low_shelf(sr: f32, freq: f32, gain_db: f32, s: f32) -> BiquadCoeffs {
    let a = 10.0f32.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * freq / sr;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = (sin_w0 / 2.0) * ((a + 1.0 / a) * (1.0 / s - 1.0) + 2.0).max(0.0).sqrt();
    let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

    let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
    let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
    let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
    let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
    let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
    let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

    BiquadCoeffs {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    }
}

fn high_shelf(sr: f32, freq: f32, gain_db: f32, s: f32) -> BiquadCoeffs {
    let a = 10.0f32.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * freq / sr;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = (sin_w0 / 2.0) * ((a + 1.0 / a) * (1.0 / s - 1.0) + 2.0).max(0.0).sqrt();
    let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

    let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
    let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
    let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
    let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
    let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
    let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

    BiquadCoeffs {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    }
}
