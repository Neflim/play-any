//! Cola de audio sin bloqueos: escribe solo el decodificador y lee solo el hilo de audio.
//! Ninguno de los dos espera nunca al otro.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Cada casillero guarda un cuadro estéreo (dos `f32`) en un solo valor atómico.
pub(crate) struct Deck {
    slots: Box<[AtomicU64]>,
    /// Posiciones absolutas en cuadros: solo crecen.
    write: AtomicU64,
    read: AtomicU64,
    /// Todo lo escrito antes de esta posición está descartado.
    discard: AtomicU64,
    eof: AtomicBool,
}

impl Deck {
    pub fn new(capacity_frames: usize) -> Self {
        Self {
            slots: (0..capacity_frames.max(1)).map(|_| AtomicU64::new(0)).collect(),
            write: AtomicU64::new(0),
            read: AtomicU64::new(0),
            discard: AtomicU64::new(0),
            eof: AtomicBool::new(false),
        }
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub fn len(&self) -> usize {
        let start = self
            .read
            .load(Ordering::Acquire)
            .max(self.discard.load(Ordering::Acquire));
        self.write.load(Ordering::Acquire).saturating_sub(start) as usize
    }

    pub fn is_eof(&self) -> bool {
        self.eof.load(Ordering::Acquire)
    }

    // --- Lado del decodificador ---

    pub fn set_eof(&self) {
        self.eof.store(true, Ordering::Release);
    }

    pub fn clear(&self) {
        self.eof.store(false, Ordering::Release);
        self.discard
            .store(self.write.load(Ordering::Relaxed), Ordering::Release);
    }

    /// Escribe lo que entre y devuelve cuántas muestras (no cuadros) tomó.
    pub fn push(&self, interleaved: &[f32]) -> usize {
        let write = self.write.load(Ordering::Relaxed);
        // Se usa la lectura confirmada, no `discard`: el lector puede estar a mitad de un bloque.
        let used = write - self.read.load(Ordering::Acquire);
        let frames = (interleaved.len() / 2).min(self.slots.len() - used as usize);
        let mut idx = (write % self.slots.len() as u64) as usize;
        for f in interleaved.as_chunks::<2>().0.iter().take(frames) {
            let packed = (u64::from(f[0].to_bits()) << 32) | u64::from(f[1].to_bits());
            self.slots[idx].store(packed, Ordering::Relaxed);
            idx += 1;
            if idx == self.slots.len() {
                idx = 0;
            }
        }
        self.write.store(write + frames as u64, Ordering::Release);
        frames * 2
    }

    // --- Lado del hilo de audio ---

    pub fn write_position(&self) -> u64 {
        self.write.load(Ordering::Acquire)
    }

    /// Lee hasta `limit` (posición absoluta). Lo leído se confirma al soltar el lector.
    pub fn reader(&self, limit: u64) -> DeckReader<'_> {
        // `write` antes que `discard`: si vemos datos nuevos, también vemos el descarte previo.
        let write = self.write.load(Ordering::Acquire);
        let pos = self
            .read
            .load(Ordering::Relaxed)
            .max(self.discard.load(Ordering::Acquire));
        DeckReader {
            deck: self,
            pos,
            end: write.min(limit).max(pos),
            idx: (pos % self.slots.len() as u64) as usize,
        }
    }
}

pub(crate) struct DeckReader<'a> {
    deck: &'a Deck,
    pos: u64,
    end: u64,
    idx: usize,
}

impl DeckReader<'_> {
    #[inline]
    pub fn next(&mut self) -> Option<(f32, f32)> {
        if self.pos >= self.end {
            return None;
        }
        let packed = self.deck.slots[self.idx].load(Ordering::Relaxed);
        self.pos += 1;
        self.idx += 1;
        if self.idx == self.deck.slots.len() {
            self.idx = 0;
        }
        Some((
            f32::from_bits((packed >> 32) as u32),
            f32::from_bits(packed as u32),
        ))
    }

    pub fn remaining(&self) -> usize {
        (self.end - self.pos) as usize
    }
}

impl Drop for DeckReader<'_> {
    fn drop(&mut self) {
        self.deck.read.store(self.pos, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_order_across_wraparound_with_two_threads() {
        const TOTAL: u32 = 200_000;
        let deck = Deck::new(997);
        std::thread::scope(|s| {
            s.spawn(|| {
                let mut next = 0u32;
                while next < TOTAL {
                    let end = (next + 113).min(TOTAL);
                    let chunk: Vec<f32> =
                        (next..end).flat_map(|v| [v as f32, -(v as f32)]).collect();
                    let mut sent = 0;
                    while sent < chunk.len() {
                        sent += deck.push(&chunk[sent..]);
                        std::thread::yield_now();
                    }
                    next = end;
                }
            });
            let mut expected = 0u32;
            while expected < TOTAL {
                let mut r = deck.reader(u64::MAX);
                while let Some((l, rr)) = r.next() {
                    assert_eq!((l, rr), (expected as f32, -(expected as f32)));
                    expected += 1;
                }
                drop(r);
                std::thread::yield_now();
            }
        });
    }

    #[test]
    fn clear_discards_old_audio_but_never_overwrites_unread_slots() {
        let deck = Deck::new(4);
        assert_eq!(deck.push(&[1.0; 8]), 8);
        deck.clear();
        assert_eq!(deck.len(), 0);
        // El lector todavía no confirmó: no hay lugar para pisar.
        assert_eq!(deck.push(&[2.0; 2]), 0);
        drop(deck.reader(u64::MAX));
        assert_eq!(deck.push(&[2.0; 2]), 2);
        assert_eq!(deck.reader(u64::MAX).next(), Some((2.0, 2.0)));
    }
}
