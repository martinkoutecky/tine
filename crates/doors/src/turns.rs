//! Parts of files that windows wait for (N15): only so many are on their way to one window at a time, as what they hold is held in
//! our own memory. The others wait without a thread.
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

const AT_A_TIME: usize = 6;

/// By the names of the windows. `W`: what is to be done for one.
pub struct Turns<W>(Mutex<HashMap<String, Turn<W>>>);

struct Turn<W> {
    under_way: usize,
    waiting: VecDeque<W>,
}

impl<W> Default for Turns<W> {
    fn default() -> Self {
        Turns(Mutex::default())
    }
}

impl<W> Turns<W> {
    fn all(&self) -> MutexGuard<'_, HashMap<String, Turn<W>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives it back if it is its turn: whoever gets it does it, then asks for the `next`, until there is none.
    pub fn take(&self, window: &str, work: W) -> Option<W> {
        let mut all = self.all();
        let turn = all.entry(window.to_owned()).or_insert(Turn { under_way: 0, waiting: VecDeque::new() });
        if turn.under_way == AT_A_TIME {
            turn.waiting.push_back(work);
            return None;
        }
        turn.under_way += 1;
        Some(work)
    }

    /// One is done.
    pub fn next(&self, window: &str) -> Option<W> {
        let mut all = self.all();
        let turn = all.get_mut(window)?;
        let next = turn.waiting.pop_front();
        if next.is_none() {
            turn.under_way -= 1;
            if turn.under_way == 0 {
                all.remove(window);
            }
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_at_a_time() {
        let turns = Turns::default();
        let begun: Vec<usize> = (0..AT_A_TIME + 2).filter_map(|n| turns.take("a", n)).collect();
        assert_eq!(begun, (0..AT_A_TIME).collect::<Vec<_>>());
        assert_eq!(turns.take("b", 9), Some(9)); // another window waits for none of these
        assert_eq!((turns.next("a"), turns.next("a"), turns.next("a")), (Some(AT_A_TIME), Some(AT_A_TIME + 1), None));
        assert_eq!((turns.take("a", 10), turns.take("a", 11)), (Some(10), None)); // one place was free
        assert_eq!(turns.next("a"), Some(11));
        for window in ["a"; AT_A_TIME].into_iter().chain(["b"]) {
            assert_eq!(turns.next(window), None);
        }
        assert!(turns.all().is_empty());
    }
}
