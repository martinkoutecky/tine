use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use ts_rs::TS;

/// Who made a letter or a block, and the how-manieth of his it is, in 52 bits, so that it fits a number of JavaScript.
/// Valid while the graph is open.
///
/// The first writer, of whom all is that comes from files, has half of them: a file of a megabyte that another program writes
/// anew each second would use up in an hour the 2^32 that each of the others has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct Stamp(u64);

/// The first half is the first writer's.
const OTHERS: u64 = 1 << 51;

impl Stamp {
    pub const fn new(writer: u32, count: u32) -> Self {
        assert!(writer < 1 << 19, "a graph is opened anew long before there are half a million writers");
        Stamp(first_of(writer) + count as u64)
    }
    pub fn writer(self) -> u32 {
        if self.0 < OTHERS { 0 } else { ((self.0 - OTHERS) >> 32) as u32 + 1 }
    }
    /// The how-manieth of his it is.
    pub fn count(self) -> u64 {
        self.0 - first_of(self.writer())
    }
    /// The stamp of the letter `n` further on in the same run.
    pub fn plus(self, n: u32) -> Self {
        Stamp(self.0 + u64::from(n))
    }
    /// So many come from `from` on before this one; none if it stands before it.
    pub fn since(self, from: Stamp) -> u32 {
        u32::try_from(self.0.saturating_sub(from.0)).expect("a text is shorter than 4 GB")
    }
}

const fn first_of(writer: u32) -> u64 {
    if writer == 0 { 0 } else { OTHERS + ((writer as u64 - 1) << 32) }
}

/// A page; it has one from its first mention on, file or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[ts(type = "number & { readonly \"a page\": never }")] // closed there, so that none is taken for the other
pub struct PageId(pub Stamp);

/// A block, also one that never was: an empty row on the screen has one, and the first letter makes the block (R5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[ts(type = "number & { readonly \"a block\": never }")] // closed there, so that none is taken for the other
pub struct BlockId(pub Stamp);

/// `len` stamps in a row, the first of them `first`. Letters are bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Run {
    pub first: Stamp,
    pub len: u32,
}

impl Run {
    /// It says only whose wish it is.
    pub fn none_of(writer: u32) -> Self {
        Run::new(Stamp::new(writer, 0), 0)
    }
    pub fn new(first: Stamp, len: u32) -> Self {
        Run { first, len }
    }
    pub fn last(self) -> Stamp {
        self.first.plus(self.len - 1)
    }
    pub fn holds(self, stamp: Stamp) -> bool {
        self.first <= stamp && stamp < self.end()
    }
    /// The stamp behind the last.
    pub(crate) fn end(self) -> Stamp {
        self.first.plus(self.len)
    }
    /// Those that are in both.
    pub(crate) fn common(self, other: Run) -> Option<Run> {
        let (from, to) = (self.first.max(other.first), self.end().min(other.end()));
        (from < to).then(|| Run::new(from, to.since(from)))
    }
}

/// Whoever makes letters and blocks takes their stamps from here, each once: what is cloned takes from the same row.
#[derive(Clone, Debug)]
pub struct Stamps {
    next: Arc<AtomicU64>,
    /// The first that is no longer his.
    end: u64,
    beyond: Beyond,
}

#[derive(Clone, Debug)]
enum Beyond {
    /// Nobody counts on more, so whoever takes more is at fault.
    Nothing,
    /// It goes on with these.
    These(Box<Stamps>),
    /// What is made with more of them is thrown away (`are_out`).
    Waste,
}

/// The second writer: who typed before the graph was opened, as the log tells.
pub const TYPED_BEFORE: u32 = 1;
/// The third: the core itself, for acts that no window has done before it. The windows come behind.
pub const TYPED_NOW: u32 = 2;

impl Stamps {
    pub fn of(writer: u32) -> Self {
        Stamps::from(first_of(writer), first_of(writer + 1), Beyond::Nothing)
    }
    pub fn given(run: Run) -> Self {
        Stamps::from(run.first.0, run.first.0 + u64::from(run.len), Beyond::Nothing)
    }
    /// Those an act was given with its wish. If they don't suffice it goes on with those of the core; a window has none, and
    /// `are_out` says then that the core has to do it.
    pub fn of_wish(run: Run, of_core: Option<&Stamps>) -> Self {
        let beyond = of_core.map_or(Beyond::Waste, |stamps| Beyond::These(Box::new(stamps.clone())));
        Stamps { beyond, ..Stamps::given(run) }
    }
    fn from(next: u64, end: u64, beyond: Beyond) -> Self {
        Stamps { next: Arc::new(AtomicU64::new(next)), end, beyond }
    }

    pub fn take(&mut self, len: usize) -> Run {
        let len = u32::try_from(len).expect("a text is shorter than 4 GB");
        let first = self.next.fetch_add(u64::from(len), Relaxed);
        let is_his = first + u64::from(len) <= self.end;
        match &mut self.beyond {
            Beyond::These(stamps) if !is_his => stamps.take(len as usize),
            Beyond::Nothing if !is_his => panic!("more stamps than there are"),
            _ => Run::new(Stamp(first), len),
        }
    }
    /// All that are left: for a wish, to see how many it takes. Then those are taken.
    pub fn rest(&self) -> Run {
        let next = self.next.load(Relaxed);
        Run::new(Stamp(next), u32::try_from(self.end - next).unwrap_or(u32::MAX))
    }
    pub fn taken_since(&self, first: Stamp) -> u32 {
        Stamp(self.next.load(Relaxed).min(self.end)).since(first)
    }
    /// More were taken than there were.
    pub fn are_out(&self) -> bool {
        matches!(self.beyond, Beyond::Waste) && self.next.load(Relaxed) > self.end
    }
    pub fn one(&mut self) -> Stamp {
        self.take(1).first
    }
    pub fn block(&mut self) -> BlockId {
        BlockId(self.one())
    }
}
