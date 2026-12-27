//! What a start does with an operation a crash cut off: it decides, and writes
//! no page. It asks one question of a new page, before anything else touches
//! it: does its file hold its text, or is its place as the operation found it
//! (`may_write`)? A page without an old one is asked for itself: it is still
//! to be written, or its text waits for the user. A rename or merge goes whole
//! or not at all, since its old pages go: it is running again, in the one
//! writing order there is (`Gates`), which meets what was changed meanwhile, or
//! it is over and the old pages and their links stand.
use super::*;

/// The vehicles holding each page's newest record.
type Newest<'a> = BTreeMap<&'a str, Vec<&'a str>>;

/// A start's answers about the recorded operations.
#[derive(Default)]
pub(super) struct Decided {
    /// Pages whose newest record has nothing more to do. Every other record
    /// is its page's unsaved text.
    pub done: BTreeSet<PageKey>,
    /// Pages an operation makes that are still to be written.
    made: BTreeSet<PageKey>,
    /// The renames that go on, each with its pages' versions.
    running: Vec<(Vec<(PageKey, PageKey)>, BTreeMap<PageKey, u64>)>,
    /// The vehicles of operations that are over.
    pub over: BTreeSet<String>,
    /// Old pages whose files stay.
    pub left: BTreeSet<PageKey>,
}

impl<F: HostIo> Host<F> {
    /// Ask about each recorded operation, oldest first, over the pages as
    /// their newest records hold them.
    pub(super) fn decide_operations(&mut self, scan: &drafts::Scan, vehicles: &Newest) -> Decided {
        let mut made = scan.made.clone();
        made.retain(|page| self.may_write(&scan.logical[page], vehicles));
        let mut decided = Decided {
            made,
            over: drafts::taken_over(&scan.files),
            ..Decided::default()
        };
        // An older Tine's answer ended its operation, and is read beside it.
        for (name, op) in &scan.decisions {
            decided.over.extend([name.clone(), op.clone()]);
        }
        let mut ops: Vec<_> = scan.pairs.iter().collect();
        ops.sort_by_key(|(name, _)| scan.files[*name][0].wseq);
        for (name, pairs) in ops {
            let records = &scan.files[name];
            let versions = records.iter().map(|r| (r.page.clone(), r.version));
            let versions: BTreeMap<_, _> = versions.collect();
            let page = |n: u32| records[n as usize].page.clone();
            let moves: Vec<_> = (pairs.iter())
                .map(|&(new, old)| (page(new), page(old)))
                .collect();
            let go = !decided.over.contains(name)
                && (moves.iter()).all(|(new, _)| self.may_write(&scan.logical[new], vehicles));
            for (new, old) in &moves {
                if go {
                    decided.made.insert(new.clone());
                } else if self.as_made(new, &versions) && self.keeps(old, &versions) == Ok(true) {
                    decided.done.insert(new.clone());
                }
                if (!go || self.pages[old].buf.is_some())
                    && matches!(self.fs.read_page(old), Ok(Some(_)))
                {
                    decided.left.insert(old.clone());
                }
            }
            for r in records {
                let new = r.base.makes_page(&r.bytes) || moves.iter().any(|(n, _)| *n == r.page);
                if !new
                    && self.as_made(&r.page, &versions)
                    && (!go || self.fs.read_page(&r.page).as_ref() == Ok(&r.bytes))
                {
                    decided.done.insert(r.page.clone());
                }
            }
            if go {
                decided.running.push((moves, versions));
            } else {
                decided.over.insert(name.clone());
            }
        }
        decided
    }

    /// The renames that go on run again, over the pages now held: a page that
    /// is done or was typed on under its old name holds nothing up.
    pub(super) fn run_again(&mut self, decided: Decided) {
        for (moves, versions) in decided.running {
            let old = |key: &PageKey| moves.iter().any(|(_, old)| old == key);
            let owed = |key: &PageKey| {
                (self.pages.get(key)).is_some_and(|p| !(old(key) && p.buf.is_some()))
            };
            let open: BTreeSet<_> = versions.keys().filter(|k| owed(k)).cloned().collect();
            // As when its caller applied it, its saves skip the debounce.
            self.changed.extend(open.iter().map(|k| (k.clone(), true)));
            let gone = moves.iter().map(|(_, old)| old.clone());
            let gone: Vec<_> = gone.filter(|k| !self.pages.contains_key(k)).collect();
            self.order
                .install(Some(Gates::resumed(moves, versions, open)));
            for old in gone {
                self.order.released(&old);
            }
        }
    }

    /// The base `record`'s page starts with. A page an operation still makes
    /// is as the operation found it, or its save finds out. Any other text
    /// whose page has no file is the user's (never written, or deleted
    /// elsewhere: a start cannot tell), so it waits.
    pub(super) fn start_base(
        &mut self,
        record: &Record,
        vehicles: &Newest,
        decided: &Decided,
    ) -> Base {
        if decided.made.contains(&record.page) {
            record.base.clone()
        } else if record.base.makes_page(&record.bytes) {
            Base::Unknown
        } else {
            self.recovered_base(record, vehicles)
        }
    }

    /// `key` is as the operation that gave its pages `versions` made it:
    /// no newer text was given to it, whatever another program wrote.
    pub(super) fn as_made(&self, key: &str, versions: &BTreeMap<PageKey, u64>) -> bool {
        let page = self.pages.get(key);
        page.is_some_and(|page| versions.get(key) == Some(&page.given))
    }

    /// The old page of a rename that gave its pages `versions` still has its
    /// text: its file holds what was recorded for it, and nothing newer waits
    /// there. A file that is not there holds none.
    pub(super) fn keeps(
        &mut self,
        old: &str,
        versions: &BTreeMap<PageKey, u64>,
    ) -> Result<bool, IoFailure> {
        if !self.as_made(old, versions) {
            return Ok(false);
        }
        let text = self.fs.read_page(old)?;
        Ok(text.is_some() && self.pages[old].base == Base::Known(text))
    }

    /// The new page's file holds its text, or its place is as the operation
    /// found it. One that cannot be read now counts as that: its guarded save
    /// finds out.
    fn may_write(&mut self, new: &Record, vehicles: &Newest) -> bool {
        new.bytes.is_some()
            && self.fs.read_page(&new.page).map_or(true, |now| {
                now == new.bytes || self.recovered_base(new, vehicles) == Base::Known(now)
            })
    }
}
