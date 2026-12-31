//! Conversión de frecuencia por filtro sinc con ventana de Kaiser: exacta en duración, sin
//! retardo y sin las distorsiones (aliasing) de interpolar muestra a muestra.

/// Muestras de entrada que mira cada muestra de salida, sin contar lo que crece al bajar.
const BASE_TAPS: usize = 160;
/// Forma de la ventana: ~110 dB de rechazo.
const KAISER_BETA: f64 = 11.2;
/// El corte queda apenas por debajo del límite, para que el filtro llegue a cero justo ahí.
const CUTOFF: f64 = 0.955;

pub struct Resampler {
    src_rate: u32,
    /// Por cada `up` muestras de salida se avanzan `down` de entrada.
    up: usize,
    down: usize,
    taps: usize,
    /// `up` filtros de `taps` coeficientes, uno por cada posición entre dos muestras.
    bank: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
    phase: usize,
    frames_in: u64,
    frames_out: u64,
}

impl Resampler {
    /// `None` si no hay nada que convertir.
    pub fn new(src_rate: u32, dst_rate: u32) -> Option<Self> {
        if src_rate == dst_rate || src_rate == 0 || dst_rate == 0 {
            return None;
        }
        let common = gcd(src_rate, dst_rate);
        let (up, down) = ((dst_rate / common) as usize, (src_rate / common) as usize);
        let narrowing = (up as f64 / down as f64).min(1.0);
        let half = (BASE_TAPS as f64 / 2.0 / narrowing).ceil() as usize;
        let taps = half * 2;
        let cutoff = narrowing * CUTOFF;

        let mut bank = Vec::with_capacity(up * taps);
        for phase in 0..up {
            let offset = phase as f64 / up as f64;
            let row: Vec<f64> = (0..taps)
                .map(|i| {
                    // Distancia a la muestra de salida, que cae entre `half - 1` y `half`
                    let x = i as f64 - (half - 1) as f64 - offset;
                    let edge = (x / half as f64).clamp(-1.0, 1.0);
                    sinc(x * cutoff) * bessel_i0(KAISER_BETA * (1.0 - edge * edge).sqrt())
                })
                .collect();
            // Cada filtro suma 1: el nivel no cambia
            let sum: f64 = row.iter().sum();
            bank.extend(row.iter().map(|c| (c / sum) as f32));
        }

        let mut resampler = Self {
            src_rate,
            up,
            down,
            taps,
            bank,
            left: Vec::new(),
            right: Vec::new(),
            phase: 0,
            frames_in: 0,
            frames_out: 0,
        };
        resampler.reset();
        Some(resampler)
    }

    pub fn src_rate(&self) -> u32 {
        self.src_rate
    }

    /// Olvida lo anterior, para seguir desde otro punto del tema.
    pub fn reset(&mut self) {
        // Silencio previo: la primera salida cae justo sobre la primera entrada
        for side in [&mut self.left, &mut self.right] {
            side.clear();
            side.resize(self.taps / 2 - 1, 0.0);
        }
        self.phase = 0;
        self.frames_in = 0;
        self.frames_out = 0;
    }

    pub fn push(&mut self, stereo: &[f32], out: &mut Vec<f32>) {
        let frames = stereo.as_chunks::<2>().0;
        self.left.extend(frames.iter().map(|f| f[0]));
        self.right.extend(frames.iter().map(|f| f[1]));
        self.frames_in += frames.len() as u64;
        self.run(u64::MAX, out);
    }

    /// Saca lo que todavía estaba en el filtro al terminar el tema.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let total = (self.frames_in * self.up as u64).div_ceil(self.down as u64);
        for side in [&mut self.left, &mut self.right] {
            side.resize(side.len() + self.taps, 0.0);
        }
        self.run(total, out);
    }

    fn run(&mut self, limit: u64, out: &mut Vec<f32>) {
        let mut at = 0;
        while at + self.taps <= self.left.len() && self.frames_out < limit {
            let filter = &self.bank[self.phase * self.taps..][..self.taps];
            out.push(dot(filter, &self.left[at..at + self.taps]));
            out.push(dot(filter, &self.right[at..at + self.taps]));
            self.frames_out += 1;
            self.phase += self.down;
            at += self.phase / self.up;
            self.phase %= self.up;
        }
        let used = at.min(self.left.len());
        self.left.drain(..used);
        self.right.drain(..used);
    }
}

/// De a 8 para que el compilador use instrucciones vectoriales.
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0.0f32; 8];
    for (x, y) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
        for i in 0..8 {
            sums[i] += x[i] * y[i];
        }
    }
    let rest = a.len() / 8 * 8;
    let tail: f32 = a[rest..].iter().zip(&b[rest..]).map(|(x, y)| x * y).sum();
    sums.iter().sum::<f32>() + tail
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn sinc(x: f64) -> f64 {
    let px = std::f64::consts::PI * x;
    if px.abs() < 1e-9 { 1.0 } else { px.sin() / px }
}

/// Función de Bessel de orden cero, la que define la ventana de Kaiser.
fn bessel_i0(x: f64) -> f64 {
    let quarter = x * x / 4.0;
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= quarter / (k * k);
        sum += term;
        k += 1.0;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn tone(freq: f64, rate: u32, frames: usize) -> Vec<f64> {
        (0..frames).map(|i| 0.5 * (TAU * freq * i as f64 / f64::from(rate)).sin()).collect()
    }

    /// Convierte un tono de un segundo, en bloques desparejos, y devuelve el canal izquierdo.
    fn convert(freq: f64, src: u32, dst: u32) -> Vec<f64> {
        let input: Vec<f32> =
            tone(freq, src, src as usize).iter().flat_map(|&s| [s as f32, -s as f32]).collect();
        let mut resampler = Resampler::new(src, dst).unwrap();
        let mut out = Vec::new();
        for block in input.chunks(2 * 977) {
            resampler.push(block, &mut out);
        }
        resampler.finish(&mut out);
        out.as_chunks::<2>()
            .0
            .iter()
            .inspect(|f| assert_eq!(f[0], -f[1]))
            .map(|f| f64::from(f[0]))
            .collect()
    }

    fn db(signal: &[f64]) -> f64 {
        10.0 * (signal.iter().map(|s| s * s).sum::<f64>() / signal.len() as f64).log10()
    }

    #[test]
    fn keeps_tones_exact_and_in_time() {
        for (src, dst) in [(44_100, 48_000), (96_000, 48_000), (48_000, 44_100), (22_050, 48_000)] {
            for freq in [100.0, 1000.0, 9000.0] {
                let out = convert(freq, src, dst);
                assert_eq!(out.len(), dst as usize, "{src}->{dst}: misma duración");
                let ideal = tone(freq, dst, out.len());
                let middle = 1000..out.len() - 1000;
                let error: Vec<f64> =
                    middle.clone().map(|i| out[i] - ideal[i]).collect();
                let noise = db(&error) - db(&ideal[middle]);
                assert!(noise < -95.0, "{src}->{dst} a {freq} Hz: {noise:.1} dB");
            }
        }
    }

    #[test]
    fn removes_what_does_not_fit_in_the_new_rate() {
        // 30 kHz no existe a 48 kHz: sin filtro aparecería como un tono falso de 18 kHz
        let out = convert(30_000.0, 96_000, 48_000);
        assert!(db(&out[1000..47_000]) < -100.0);
    }

    #[test]
    fn same_rate_needs_no_conversion() {
        assert!(Resampler::new(48_000, 48_000).is_none());
    }
}
