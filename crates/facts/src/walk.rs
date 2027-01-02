//! Many pages at once; what is found comes in the order of the pages (F3).
use rules::{Page, counts};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::thread;

/// One flag for each question of a walk; it stops when nobody waits for any of them.
pub(crate) struct Stop(Vec<Arc<AtomicBool>>);

impl Stop {
    pub(crate) fn when_all(gone: impl Iterator<Item = Arc<AtomicBool>>) -> Self {
        Stop(gone.collect())
    }
    pub(crate) fn is_set(&self) -> bool {
        !self.0.is_empty() && self.0.iter().all(|gone| gone.load(Relaxed))
    }
}

/// So many blocks make a piece: some 0.3 ms.
const PIECE: usize = 400;

/// `on_page` puts what it finds into the piece's collection; `take` gets these in the order of the pages. `meanwhile` comes
/// with each piece that is done, also if one before it is still to come. `false`: it was stopped.
pub(crate) fn walk<T: Default + Send>(
    pages: &[&Arc<Page>],
    stop: &Stop,
    meanwhile: &mut dyn FnMut(),
    on_page: impl Fn(&Arc<Page>, &mut T) + Sync,
    mut take: impl FnMut(T),
) -> bool {
    counts(|l| l.pages += pages.len());
    let pieces = pieces(pages);
    let of_piece = |piece: &Range<usize>| {
        let mut found = T::default();
        for page in &pages[piece.clone()] {
            if stop.is_set() {
                return None;
            }
            on_page(page, &mut found);
        }
        Some(found)
    };
    if let [piece] = &pieces[..] {
        let found = of_piece(piece).map(take);
        meanwhile();
        return found.is_some() && !stop.is_set();
    }
    // a worker of the browser has no threads
    if threads() == 1 {
        return pieces.iter().all(|piece| of_piece(piece).map(&mut take).is_some()) && !stop.is_set();
    }
    let next = AtomicUsize::new(0);
    let (tell, come) = mpsc::channel();
    let work = |tell: mpsc::Sender<(usize, T)>| {
        loop {
            let i = next.fetch_add(1, Relaxed);
            let Some(found) = pieces.get(i).and_then(of_piece) else { return };
            if tell.send((i, found)).is_err() {
                return;
            }
        }
    };
    thread::scope(|scope| {
        for _ in 0..threads().min(pieces.len()) {
            let tell = tell.clone();
            scope.spawn(|| work(tell));
        }
        drop(tell);
        let (mut early, mut at) = (BTreeMap::new(), 0);
        for (i, found) in come {
            early.insert(i, found);
            while let Some(found) = early.remove(&at) {
                take(found);
                at += 1;
            }
            meanwhile();
        }
        at == pieces.len() && !stop.is_set()
    })
}

/// Three of four cores, and no more than three: the window and the queue go on beside.
fn threads() -> usize {
    thread::available_parallelism().map_or(1, |n| (n.get() * 3 / 4).clamp(1, 3))
}

fn pieces(pages: &[&Arc<Page>]) -> Vec<Range<usize>> {
    let (mut pieces, mut from, mut size) = (Vec::new(), 0, 0);
    for (i, page) in pages.iter().enumerate() {
        size += page.row().len() + 4; // to begin a page costs something, too
        if size > PIECE {
            pieces.push(from..i + 1);
            (from, size) = (i + 1, 0);
        }
    }
    if from < pages.len() {
        pieces.push(from..pages.len());
    }
    pieces
}

#[cfg(test)]
/// A piece that takes long, or whose thread gets no core on a busy computer, keeps nobody waiting who asks meanwhile.
#[test]
fn meanwhile_comes_before_the_first_piece_is_done() {
    use rules::{Block, BlockId, PageId, Stamps};
    use std::time::{Duration, Instant};
    if threads() == 1 {
        return;
    }
    let stamps = &mut Stamps::of(1);
    let mut page = |name: &str| {
        let row =
            (0..=PIECE).map(|_| Arc::new(Block::new(BlockId(stamps.one()), 0, String::new(), stamps.one()))).collect();
        Arc::new(Page::of(PageId(stamps.one()), name.to_owned(), name, row))
    };
    let (first, second) = (page("a.md"), page("b.md"));
    let (has_come, begun) = (AtomicBool::new(false), Instant::now());
    let on_page = |page: &Arc<Page>, found: &mut Vec<bool>| {
        while page.id == first.id && !has_come.load(Relaxed) && begun.elapsed() < Duration::from_secs(20) {
            thread::yield_now();
        }
        found.push(has_come.load(Relaxed));
    };
    let mut before_first = None;
    let stop = Stop::when_all(std::iter::empty());
    walk(&[&first, &second], &stop, &mut || has_come.store(true, Relaxed), on_page, |found| {
        before_first.get_or_insert(found[0]);
    });
    assert_eq!(before_first, Some(true));
}
