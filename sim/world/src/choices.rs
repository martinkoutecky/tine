//! Every freedom the world has is one call of `choose`: which of so many things happens now. 0 is always the
//! ordinary thing (go on with the same program, nothing fails, everything is kept), so the picks that are not 0 are
//! the oddities of a run, and the list of picks is the run: given again, it runs again exactly.

pub struct Choices {
    source: Source,
    /// (picked, of how many)
    pub taken: Vec<(u32, u32)>,
}

enum Source {
    /// These, and then always 0.
    Given(Vec<u32>),
    Chance {
        state: u64,
        disaster: f64,
        turn: f64,
        oddity: f64,
    },
}

/// How often chance picks something other than 0.
#[derive(Clone, Copy, Debug)]
pub enum Sort {
    Disaster,
    Turn,
    Oddity,
    /// All alike.
    Even,
}

impl Choices {
    pub fn given(picks: Vec<u32>) -> Choices {
        Choices { source: Source::Given(picks), taken: Vec::new() }
    }

    /// Each seed has its own rates: some runs are nearly quiet, some wild, because different faults show in each.
    pub fn by_chance(seed: u64) -> Choices {
        let mut state = seed;
        let mut one_of = |rates: [f64; 4]| rates[(next(&mut state) >> 32) as usize % 4];
        let (disaster, turn, oddity) =
            (one_of([0.005, 0.02, 0.05, 0.2]), one_of([0.02, 0.1, 0.3, 0.7]), one_of([0.0, 0.01, 0.05, 0.2]));
        Choices { source: Source::Chance { state, disaster, turn, oddity }, taken: Vec::new() }
    }

    pub fn choose(&mut self, sort: Sort, of: usize) -> usize {
        if of <= 1 {
            return 0;
        }
        let picked = match &mut self.source {
            Source::Given(picks) => (picks.get(self.taken.len()).copied().unwrap_or(0) as usize).min(of - 1),
            Source::Chance { state, disaster, turn, oddity } => {
                let rate = match sort {
                    Sort::Disaster => *disaster,
                    Sort::Turn => *turn,
                    Sort::Oddity => *oddity,
                    Sort::Even => 1.0 - 1.0 / of as f64,
                };
                let odd = ((next(state) >> 11) as f64 / (1u64 << 53) as f64) < rate;
                if odd { 1 + (next(state) >> 32) as usize % (of - 1) } else { 0 }
            }
        };
        self.taken.push((picked as u32, of as u32));
        picked
    }

    /// Without the zeros at the end, which say nothing.
    pub fn picks(&self) -> Vec<u32> {
        let mut picks: Vec<u32> = self.taken.iter().map(|t| t.0).collect();
        while picks.last() == Some(&0) {
            picks.pop();
        }
        picks
    }
}

/// SplitMix64.
pub(crate) fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
