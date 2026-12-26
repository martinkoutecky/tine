//! What a start does with an operation a crash cut off: it decides, and writes
//! no page. It asks one question of a new page, before anything else touches
//! it: does its file hold its text, or is its place as the operation found it
//! (`may_write`)? A page without an old one is asked for itself: it is still
//! to be written, or its text waits for the user. A rename or merge goes whole
//! or not at all, since its old pages go: it is running again, in the one
//! writing order there is (`Gates`), or it is over and the old pages and their
//! links stand.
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
    /// Ask about each recorded operation, oldest first.
    pub(super) fn decide_operations(&mut self, scan: &drafts::Scan, vehicles: &Newest) -> Decided {
        let mut decided = Decided {
            made: scan.made.clone(),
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
            let newest = |r: &Record| scan.logical[&r.page].wseq == r.wseq;
            // The newest text of a new page, and what became of the old one.
            let moves: Vec<(&Record, &Record)> = (pairs.iter())
                .map(|&(new, old)| {
                    let new = &records[new as usize].page;
                    (&scan.logical[new], &records[old as usize])
                })
                .collect();
            let go = !decided.over.contains(name)
                && (moves.iter()).all(|(new, _)| self.may_write(new, vehicles));
            for (new, old) in &moves {
                if go {
                    decided.made.insert(new.page.clone());
                } else if self.keeps(&old.page, newest(old), &new.bytes) == Ok(true) {
                    decided.done.insert(new.page.clone());
                }
            }
            let new = |key: &PageKey| moves.iter().any(|(n, _)| n.page == *key);
            let rest = |r: &&Record| newest(r) && !new(&r.page) && !r.makes_page();
            for r in records.iter().filter(rest) {
                if !go || self.unchanged(r, vehicles) == Ok(false) {
                    decided.done.insert(r.page.clone());
                }
            }
            for (_, old) in &moves {
                let typed = scan.logical[&old.page].bytes.is_some();
                if (!go || typed || decided.done.contains(&old.page))
                    && matches!(self.fs.read_page(&old.page), Ok(Some(_)))
                {
                    decided.left.insert(old.page.clone());
                }
            }
            if go {
                let moves = moves.iter().map(|(n, o)| (n.page.clone(), o.page.clone()));
                let versions = records.iter().map(|r| (r.page.clone(), r.version));
                let running = (moves.collect(), versions.collect());
                decided.running.push(running);
            } else {
                decided.over.insert(name.clone());
            }
        }
        decided
    }

    /// The renames that go on run again, over the pages now held: a page
    /// that is done, waits for the user or was typed on under its old name
    /// holds nothing up. A new page always does.
    pub(super) fn run_again(&mut self, decided: Decided) {
        for (moves, versions) in decided.running {
            let new = |key: &PageKey| moves.iter().any(|(new, _)| new == key);
            let old = |key: &PageKey| moves.iter().any(|(_, old)| old == key);
            let owed = |key: &PageKey| {
                self.pages.get(key).is_some_and(|p| {
                    new(key) || p.base != Base::Unknown && !(old(key) && p.buf.is_some())
                })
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

    /// The base `record`'s page starts with. A text whose page has no file is
    /// the user's (never written, or deleted elsewhere: a start cannot tell),
    /// so it waits; but a page an operation makes is still to be written while
    /// its place is as the operation found it.
    pub(super) fn start_base(
        &mut self,
        record: &Record,
        vehicles: &Newest,
        decided: &Decided,
    ) -> Base {
        let made = decided.made.contains(&record.page);
        if record.makes_page() && !(made && self.may_write(record, vehicles)) {
            return Base::Unknown;
        }
        self.recovered_base(&record.page, record, &vehicles[record.page.as_str()])
    }

    /// The page still is as `record` found it, by the rule for one page.
    fn unchanged(&mut self, record: &Record, vehicles: &Newest) -> Result<bool, IoFailure> {
        let key = &record.page;
        let base = self.recovered_base(key, record, &vehicles[key.as_str()]);
        Ok(base == Base::Known(self.fs.read_page(key)?))
    }

    /// The old page still has `text`: its file holds it, and the page is as the
    /// rename `made` it, so no text typed there replaces it.
    pub(super) fn keeps(&mut self, old: &str, made: bool, text: &Text) -> Result<bool, IoFailure> {
        Ok(made && self.stands(old, text)?)
    }

    /// The page's file holds `text`. One that is not there holds none.
    fn stands(&mut self, page: &str, text: &Text) -> Result<bool, IoFailure> {
        Ok(text.is_some() && self.fs.read_page(page)? == *text)
    }

    /// The new page's file holds its text, or its place is as the operation
    /// found it. One that cannot be read now counts as that: its guarded save
    /// finds out.
    fn may_write(&mut self, new: &Record, vehicles: &Newest) -> bool {
        new.bytes.is_some()
            && (self.stands(&new.page, &new.bytes) == Ok(true)
                || self.unchanged(new, vehicles) != Ok(false))
    }
}
