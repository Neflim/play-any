use crate::models::RepeatMode;
use std::hash::{BuildHasher, Hasher, RandomState};

/// Cola de reproducción. `track_ids` está siempre en el orden en que va a sonar: con el aleatorio
/// se mezcla la lista una sola vez, así no se repite nada hasta pasar por todas y "A continuación"
/// muestra lo que de verdad sigue.
#[derive(Debug, Default)]
pub struct PlayQueue {
    pub track_ids: Vec<String>,
    pub current_index: Option<usize>,
    pub repeat_mode: RepeatMode,
    shuffle: bool,
    /// Orden de la lista sin mezclar, para volver a él al apagar el aleatorio.
    ordered: Vec<String>,
}

impl PlayQueue {
    pub fn new(ids: Vec<String>, shuffle: bool, repeat_mode: RepeatMode) -> Self {
        let mut queue = Self { repeat_mode, shuffle, ..Default::default() };
        queue.fill(ids);
        queue
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn current_id(&self) -> Option<&String> {
        self.track_ids.get(self.current_index?)
    }

    /// Carga una lista desde cero.
    pub fn fill(&mut self, ids: Vec<String>) {
        self.current_index = None;
        self.ordered = ids.clone();
        self.track_ids = ids;
        if self.shuffle {
            shuffle_ids(&mut self.track_ids);
        }
    }

    /// Ubica la canción elegida y devuelve su posición. `list` es la lista desde donde se eligió;
    /// si es la misma que ya sonaba, el aleatorio sigue donde estaba en vez de empezar de nuevo.
    pub fn select(&mut self, track_id: &str, list: Option<Vec<String>>) -> usize {
        if let Some(list) = list.filter(|l| !l.is_empty())
            && (!self.shuffle || list != self.ordered)
        {
            self.fill(list);
        }
        let found = self.track_ids.iter().position(|id| id == track_id);
        let index = found.unwrap_or_else(|| {
            self.push(track_id.to_string());
            self.track_ids.len() - 1
        });
        if self.shuffle { self.bring_next(index) } else { index }
    }

    /// Con el aleatorio, saltar a una canción no puede dejar sin sonar a las del medio:
    /// se trae al lado de la actual.
    fn bring_next(&mut self, index: usize) -> usize {
        let Some(current) = self.current_index.filter(|c| *c != index) else {
            if self.current_index.is_none() {
                self.track_ids.swap(0, index);
                return 0;
            }
            return index;
        };
        let id = self.track_ids.remove(index);
        let target = if index < current { current } else { current + 1 };
        self.track_ids.insert(target, id);
        target
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.shuffle = !self.shuffle;
        let current = self.current_id().cloned();
        if self.shuffle {
            self.ordered = self.track_ids.clone();
            if let Some(index) = self.current_index {
                self.track_ids.swap(0, index);
                self.current_index = Some(0);
                shuffle_ids(&mut self.track_ids[1..]);
            } else {
                shuffle_ids(&mut self.track_ids);
            }
        } else {
            self.track_ids = self.ordered.clone();
            self.current_index =
                current.and_then(|c| self.track_ids.iter().position(|id| *id == c));
        }
        self.shuffle
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat_mode = match self.repeat_mode {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        self.repeat_mode
    }

    /// Posición de la canción que sigue, o `None` si se terminó la lista.
    pub fn next_index(&mut self, from_auto_end: bool) -> Option<usize> {
        if self.track_ids.is_empty() {
            return None;
        }
        let Some(current) = self.current_index else {
            return Some(0);
        };
        if from_auto_end && self.repeat_mode == RepeatMode::One {
            return Some(current);
        }
        if current + 1 < self.track_ids.len() {
            return Some(current + 1);
        }
        if self.shuffle {
            // Ya sonaron todas: se mezcla de nuevo, sin arrancar por la que acaba de terminar
            let last = self.current_id().cloned();
            shuffle_ids(&mut self.track_ids);
            if self.track_ids.first() == last.as_ref() {
                let end = self.track_ids.len() - 1;
                self.track_ids.swap(0, end);
            }
            return Some(0);
        }
        (self.repeat_mode == RepeatMode::All || !from_auto_end).then_some(0)
    }

    pub fn previous_index(&self) -> Option<usize> {
        let last = self.track_ids.len().checked_sub(1)?;
        match self.current_index.unwrap_or(0) {
            // Con el aleatorio, lo último de la lista todavía no sonó: no es "la anterior"
            0 if self.shuffle => Some(0),
            0 => Some(last),
            current => Some(current - 1),
        }
    }

    pub fn push(&mut self, track_id: String) {
        self.ordered.push(track_id.clone());
        self.track_ids.push(track_id);
    }

    pub fn insert_next(&mut self, track_id: String) {
        let after_current = |ids: &[String], index: Option<usize>| {
            index.map_or(0, |i| i + 1).min(ids.len())
        };
        let in_order = self
            .current_id()
            .and_then(|c| self.ordered.iter().position(|id| id == c));
        let at = after_current(&self.ordered, in_order);
        self.ordered.insert(at, track_id.clone());
        let at = after_current(&self.track_ids, self.current_index);
        self.track_ids.insert(at, track_id);
    }

    pub fn remove(&mut self, index: usize) {
        if index >= self.track_ids.len() {
            return;
        }
        let id = self.track_ids.remove(index);
        if let Some(at) = self.ordered.iter().position(|o| *o == id) {
            self.ordered.remove(at);
        }
        if let Some(current) = self.current_index {
            if index < current {
                self.current_index = Some(current - 1);
            } else if index == current && current >= self.track_ids.len() {
                self.current_index = self.track_ids.len().checked_sub(1);
            }
        }
    }

    pub fn reorder(&mut self, from: usize, to: usize) {
        let len = self.track_ids.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let id = self.track_ids.remove(from);
        self.track_ids.insert(to, id);
        if let Some(current) = self.current_index {
            self.current_index = Some(if current == from {
                to
            } else if from < current && current <= to {
                current - 1
            } else if to <= current && current < from {
                current + 1
            } else {
                current
            });
        }
        if !self.shuffle {
            self.ordered = self.track_ids.clone();
        }
    }
}

/// Mezcla pareja (Fisher-Yates). El azar sale del sistema y no del reloj, que en Windows avanza
/// de a 100 ns y hacía que salieran siempre las mismas canciones.
fn shuffle_ids(ids: &mut [String]) {
    for i in (1..ids.len()).rev() {
        let random = RandomState::new().build_hasher().finish();
        ids.swap(i, (random % (i as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn ids(n: usize) -> Vec<String> {
        (0..n).map(|i| i.to_string()).collect()
    }

    /// Avanza como el reproductor y devuelve lo que fue sonando.
    fn play(queue: &mut PlayQueue, times: usize) -> Vec<String> {
        (0..times)
            .map(|_| {
                queue.current_index = queue.next_index(true);
                queue.current_id().unwrap().clone()
            })
            .collect()
    }

    #[test]
    fn shuffle_plays_every_song_before_repeating() {
        for n in [2, 55, 60, 100, 200] {
            let mut queue = PlayQueue::new(ids(n), true, RepeatMode::Off);
            for _ in 0..3 {
                let round: HashSet<String> = play(&mut queue, n).into_iter().collect();
                assert_eq!(round.len(), n);
            }
        }
    }

    #[test]
    fn a_new_round_does_not_start_with_the_last_song() {
        let mut queue = PlayQueue::new(ids(3), true, RepeatMode::All);
        let heard = play(&mut queue, 300);
        assert!(heard.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn shuffle_changes_the_order_each_time() {
        let orders: HashSet<Vec<String>> =
            (0..20).map(|_| PlayQueue::new(ids(100), true, RepeatMode::Off).track_ids).collect();
        assert_eq!(orders.len(), 20);
        let first: HashSet<String> = (0..400)
            .map(|_| PlayQueue::new(ids(100), true, RepeatMode::Off).track_ids[0].clone())
            .collect();
        assert!(first.len() > 80, "solo salieron {} canciones distintas", first.len());
    }

    #[test]
    fn choosing_a_song_keeps_the_round_going() {
        let mut queue = PlayQueue::new(ids(50), true, RepeatMode::Off);
        queue.current_index = Some(queue.select("7", Some(ids(50))));
        let mut heard = vec!["7".to_string()];
        heard.extend(play(&mut queue, 9));
        // Elegir otra desde la misma lista no reinicia la vuelta
        let pick = queue.track_ids[30].clone();
        queue.current_index = Some(queue.select(&pick, Some(ids(50))));
        assert_eq!(queue.current_id(), Some(&pick));
        heard.push(pick);
        heard.extend(play(&mut queue, 39));
        assert_eq!(heard.iter().collect::<HashSet<_>>().len(), 50);
        // Una ya escuchada también se puede volver a elegir
        let old = heard[3].clone();
        queue.current_index = Some(queue.select(&old, None));
        assert_eq!(queue.current_id(), Some(&old));
        assert_eq!(queue.track_ids.len(), 50);
    }

    #[test]
    fn previous_goes_back_to_what_was_playing() {
        let mut queue = PlayQueue::new(ids(20), true, RepeatMode::Off);
        let heard = play(&mut queue, 5);
        queue.current_index = queue.previous_index();
        assert_eq!(queue.current_id(), Some(&heard[3]));
    }

    #[test]
    fn turning_shuffle_off_restores_the_order() {
        let mut queue = PlayQueue::new(ids(30), false, RepeatMode::Off);
        queue.current_index = Some(queue.select("12", Some(ids(30))));
        assert!(queue.toggle_shuffle());
        assert_eq!(queue.current_id().unwrap(), "12");
        assert_eq!(play(&mut queue, 29).iter().collect::<HashSet<_>>().len(), 29);
        let current = queue.current_id().cloned();
        assert!(!queue.toggle_shuffle());
        assert_eq!(queue.track_ids, ids(30));
        assert_eq!(queue.current_id().cloned(), current);
    }

    #[test]
    fn play_next_is_respected() {
        for shuffle in [false, true] {
            let mut queue = PlayQueue::new(ids(10), shuffle, RepeatMode::Off);
            play(&mut queue, 3);
            queue.insert_next("nueva".into());
            assert_eq!(play(&mut queue, 1), ["nueva"]);
        }
    }

    #[test]
    fn without_shuffle_it_plays_in_order_and_ends() {
        let mut queue = PlayQueue::new(ids(3), false, RepeatMode::Off);
        assert_eq!(play(&mut queue, 3), ids(3));
        assert_eq!(queue.next_index(true), None);
        assert_eq!(queue.next_index(false), Some(0));
        queue.repeat_mode = RepeatMode::All;
        assert_eq!(queue.next_index(true), Some(0));
        queue.repeat_mode = RepeatMode::One;
        assert_eq!(queue.next_index(true), Some(2));
    }

    #[test]
    fn removing_and_moving_keep_the_current_song() {
        let mut queue = PlayQueue::new(ids(6), false, RepeatMode::Off);
        queue.current_index = Some(3);
        queue.remove(0);
        assert_eq!(queue.current_id().unwrap(), "3");
        queue.reorder(4, 0);
        assert_eq!(queue.current_id().unwrap(), "3");
        assert_eq!(queue.track_ids, ["5", "1", "2", "3", "4"]);
    }
}
