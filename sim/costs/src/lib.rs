//! That an operation costs what it changes, not the length of the page nor the number of pages (12, C18): counted, never
//! timed, so it needs no quiet computer. Each group has a test of its own that lists its operations, does each at the
//! sizes asked for, and says what it has counted:
//! - the acts: `crates/acts/tests/each/cost.rs` (blocks and pages looked at);
//! - the core: `crates/authority/tests/cost.rs` (answers worked out and sent, pages looked at);
//! - each act through the whole core, until its files are saved, its Undo and Redo, what a letter elsewhere costs after it, and
//!   ten times as much done at once: `crates/authority/tests/whole_take.rs` (blocks and pages looked at);
//! - the window: `crates/near/tests/cost.rs` (rows made, and how often it goes through a page).
//!
//! A count that grows is a fault, unless the file of the operation says why; and so is a reason that is no longer true.
pub use rules::By;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// On the page on which it is done.
    pub blocks: usize,
    /// In the graph.
    pub pages: usize,
}

#[derive(Clone, Debug)]
pub struct Count {
    pub of: &'static str,
    pub is: usize,
    /// So many more are none: one looks a little further where what one looks for is not there.
    pub slack: usize,
}

/// An operation that was done once.
pub struct Tried {
    pub counts: Vec<Count>,
    /// What it costs more than what it changes, and why, as its own file says it.
    pub reasons: &'static [(By, &'static str)],
}

const SMALL: Size = Size { blocks: 40, pages: 50 };
const LARGE: [(By, Size); 2] = [(By::Page, Size { blocks: 1000, ..SMALL }), (By::Graph, Size { pages: 500, ..SMALL })];
/// So often each is done, if that is possible in so many rounds.
const TIMES: usize = 8;
const ROUNDS: u64 = 200;

/// Does each of these operations at a small size and at large ones, in some rounds. `tried` does the very same in the same
/// round whatever the size; `None`: in this round there is nothing for it to do.
pub fn cost_what_they_change<'a>(
    names: impl IntoIterator<Item = &'a str>,
    tried: impl Fn(&str, u64, Size) -> Option<Tried>,
) {
    let mut faults: BTreeMap<String, String> = BTreeMap::new();
    for name in names {
        let mut reasons: BTreeMap<By, bool> = BTreeMap::new();
        let mut done = 0;
        for round in 1..ROUNDS {
            let Some(small) = tried(name, round, SMALL) else { continue };
            for (by, _) in small.reasons {
                reasons.entry(*by).or_default();
            }
            for (by, size) in LARGE {
                let large = tried(name, round, size).expect("it was done at the small size");
                let grows = small.counts.iter().zip(&large.counts).any(|(s, l)| l.is > s.is + l.slack);
                if !grows {
                    continue;
                }
                match reasons.get_mut(&by) {
                    Some(is_needed) => *is_needed = true,
                    None => {
                        let said =
                            |t: &Tried| t.counts.iter().map(|c| format!("{} {}", c.is, c.of)).collect::<Vec<_>>();
                        let text =
                            format!("round {round}: {} became {}", said(&small).join(", "), said(&large).join(", "));
                        faults.entry(format!("{name} grows with the {by:?}")).or_insert(text);
                    }
                }
            }
            done += 1;
            if done == TIMES {
                break;
            }
        }
        assert!(done > 0, "{name} is never done");
        for (by, _) in reasons.iter().filter(|r| !r.1) {
            faults.insert(format!("{name} is said to grow with the {by:?}"), "it does not".to_owned());
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}
