use std::f64::consts::PI;

/// Frecuencias centrales (Hz) del ecualizador gráfico de 10 bandas.
pub const EQ_BAND_FREQS: [f64; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
/// Por debajo de esto una banda no cambia nada.
const MIN_BAND_DB: f32 = 0.05;

/// Filtro de segundo orden. En `f64`: con 31 Hz a 48 kHz, `f32` agrega ruido propio.
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 3]) -> Self {
        Self { b: b.map(|v| v / a[0]), a: [a[1] / a[0], a[2] / a[0]] }
    }

    fn peaking(rate: f64, freq: f64, gain_db: f64) -> Self {
        let a = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * freq / rate;
        let alpha = w.sin() / (2.0 * 1.41);
        let mid = -2.0 * w.cos();
        Self::new(
            [1.0 + alpha * a, mid, 1.0 - alpha * a],
            [1.0 + alpha / a, mid, 1.0 - alpha / a],
        )
    }

    /// Estante de graves o, espejado, de agudos.
    fn shelf(rate: f64, freq: f64, gain_db: f64, high: bool) -> Self {
        const SLOPE: f64 = 0.707;
        let a = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * freq / rate;
        let side = if high { -1.0 } else { 1.0 };
        let cos = side * w.cos();
        let alpha = w.sin() / 2.0 * ((a + 1.0 / a) * (1.0 / SLOPE - 1.0) + 2.0).sqrt();
        let k = 2.0 * a.sqrt() * alpha;
        let (up, down) = (a + 1.0, a - 1.0);
        Self::new(
            [
                a * (up - down * cos + k),
                side * 2.0 * a * (down - up * cos),
                a * (up - down * cos - k),
            ],
            [up + down * cos + k, side * -2.0 * (down + up * cos), up + down * cos - k],
        )
    }

    /// Cuánto amplifica a la frecuencia `w` (radianes por muestra).
    fn gain_at(&self, w: f64) -> f64 {
        let size = |c0: f64, c1: f64, c2: f64| {
            (c0 + c1 * w.cos() + c2 * (2.0 * w).cos()).hypot(c1 * w.sin() + c2 * (2.0 * w).sin())
        };
        size(self.b[0], self.b[1], self.b[2]) / size(1.0, self.a[0], self.a[1])
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f64, c: &Biquad) -> f64 {
        // Los números diminutos que quedan en los silencios cuestan mucha CPU
        let flush = |v: f64| if v.abs() < 1e-20 { 0.0 } else { v };
        let y = c.b[0] * x + self.z1;
        self.z1 = flush(c.b[1] * x - c.a[0] * y + self.z2);
        self.z2 = flush(c.b[2] * x - c.a[1] * y);
        y
    }
}

/// Ecualizador gráfico de 10 bandas. Antes de ecualizar baja el nivel justo lo que las bandas
/// pueden subir, así el resultado nunca supera al original y no hace falta recortarlo.
pub struct Equalizer {
    rate: f64,
    gains_db: [f32; 10],
    /// Solo las bandas que cambian algo, con el estado de cada canal.
    bands: Vec<(Biquad, [BiquadState; 2])>,
    preamp: f64,
    smooth_preamp: f64,
}

impl Equalizer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            rate: f64::from(sample_rate.max(8000)),
            gains_db: [0.0; 10],
            bands: Vec::with_capacity(10),
            preamp: 1.0,
            smooth_preamp: 1.0,
        }
    }

    pub fn update(&mut self, enabled: bool, gains_db: [f32; 10]) {
        let gains_db = if enabled { gains_db.map(|g| g.clamp(-12.0, 12.0)) } else { [0.0; 10] };
        if gains_db == self.gains_db {
            return;
        }
        self.gains_db = gains_db;
        self.bands.clear();
        for (i, (&freq, &db)) in EQ_BAND_FREQS.iter().zip(&gains_db).enumerate() {
            if db.abs() < MIN_BAND_DB || freq >= self.rate * 0.47 {
                continue;
            }
            let db = f64::from(db);
            let filter = match i {
                0 => Biquad::shelf(self.rate, freq, db, false),
                9 => Biquad::shelf(self.rate, freq, db, true),
                _ => Biquad::peaking(self.rate, freq, db),
            };
            self.bands.push((filter, Default::default()));
        }
        self.preamp = 1.0 / self.max_gain();
    }

    /// Lo máximo que amplifican todas las bandas juntas entre 20 Hz y 20 kHz (nunca menos de 1).
    fn max_gain(&self) -> f64 {
        const STEPS: i32 = 96;
        (0..=STEPS)
            .map(|i| 20.0 * 1000f64.powf(f64::from(i) / f64::from(STEPS)))
            .take_while(|freq| *freq < self.rate / 2.0)
            .map(|freq| {
                let w = 2.0 * PI * freq / self.rate;
                self.bands.iter().map(|(filter, _)| filter.gain_at(w)).product()
            })
            .fold(1.0, f64::max)
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        // De a poco, para que no se note un salto al mover una banda
        self.smooth_preamp += (self.preamp - self.smooth_preamp) * 0.001;
        let mut l = f64::from(l) * self.smooth_preamp;
        let mut r = f64::from(r) * self.smooth_preamp;
        for (filter, [left, right]) in &mut self.bands {
            l = left.process(l, filter);
            r = right.process(r, filter);
        }
        (l as f32, r as f32)
    }
}

/// Redondea solo los picos por encima de 0,94. Va al final de todo, después del volumen:
/// así no toca nada cuando el volumen ya dejó lugar de sobra.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.94;
    const ROOM: f32 = 1.0 - KNEE;
    let excess = x.abs() - KNEE;
    if excess <= 0.0 {
        x
    } else {
        (KNEE + ROOM * (excess / (ROOM + excess))).copysign(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nivel de salida (en veces) de un tono puro, ya estabilizado.
    fn tone_gain(eq: &mut Equalizer, freq: f64) -> f32 {
        let mut peak = 0.0f32;
        for i in 0..96_000 {
            let x = (2.0 * PI * freq * f64::from(i) / 48_000.0).sin() as f32;
            let (l, r) = eq.process(x, x);
            assert_eq!(l, r);
            if i > 48_000 {
                peak = peak.max(l.abs());
            }
        }
        peak
    }

    #[test]
    fn flat_equalizer_does_not_touch_the_audio() {
        let mut eq = Equalizer::new(48_000);
        for bands in [(false, [6.0; 10]), (true, [0.0; 10])] {
            eq.update(bands.0, bands.1);
            assert_eq!(eq.process(0.987_654, -1.2), (0.987_654, -1.2));
        }
    }

    #[test]
    fn boosted_bands_never_exceed_the_original_level() {
        let presets = [
            [6.0, 5.0, 3.5, 1.5, 0.0, 0.0, 0.5, 1.0, 1.5, 2.0],
            [2.5, 2.0, 1.0, 0.0, 0.0, -0.5, -1.0, -1.5, -2.5, -3.5],
            [12.0; 10],
        ];
        for bands in presets {
            let mut eq = Equalizer::new(48_000);
            eq.update(true, bands);
            let loudest = [20.0, 31.0, 45.0, 62.0, 125.0, 700.0, 1000.0, 5600.0, 16_000.0]
                .map(|freq| tone_gain(&mut eq, freq))
                .into_iter()
                .fold(0.0, f32::max);
            assert!((0.9..=1.01).contains(&loudest), "{bands:?}: {loudest}");
        }
    }

    #[test]
    fn bands_keep_their_relative_levels() {
        let mut eq = Equalizer::new(48_000);
        eq.update(true, [0.0, 0.0, 0.0, 0.0, 0.0, 6.0, 0.0, 0.0, 0.0, 0.0]);
        let db = 20.0 * (tone_gain(&mut eq, 1000.0) / tone_gain(&mut eq, 60.0)).log10();
        assert!((db - 6.0).abs() < 0.2, "{db}");
        eq.update(true, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -6.0]);
        let db = 20.0 * (tone_gain(&mut eq, 20_000.0) / tone_gain(&mut eq, 1000.0)).log10();
        assert!((db + 6.0).abs() < 1.0, "{db}");
    }

    #[test]
    fn limiter_only_touches_the_peaks() {
        assert_eq!(soft_limit(0.94), 0.94);
        assert_eq!(soft_limit(-0.5), -0.5);
        assert!(soft_limit(1.6) < 1.0 && soft_limit(1.6) > soft_limit(1.1));
        assert_eq!(soft_limit(-1.3), -soft_limit(1.3));
    }
}
