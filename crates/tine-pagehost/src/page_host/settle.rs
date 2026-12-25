//! What a start does with a rename or merge a crash cut off. While Tine runs
//! the writing order is new pages, links, old pages. So a start asks one
//! question, once, before anything else touches a page: does every new page
//! hold its text, or is its place as the operation found it? Then they are
//! written and the rest that is unchanged is finished; else nothing more is
//! done and the old pages and their links stand. Either way the operation's
//! record goes.
use super::*;

/// The vehicles holding each page's newest record.
type Newest<'a> = BTreeMap<&'a str, Vec<&'a str>>;

impl<F: HostIo> Host<F> {
    /// Settle each recorded operation, oldest first; the pages whose newest
    /// record has nothing more to do. Every other record is its page's
    /// unsaved text.
    pub(super) fn settle_operations(
        &mut self,
        scan: &drafts::Scan,
        vehicles: &Newest,
    ) -> BTreeSet<PageKey> {
        let mut ops: Vec<_> = scan.pairs.iter().collect();
        ops.sort_by_key(|(name, _)| scan.files[*name][0].wseq);
        let mut settled = BTreeSet::new();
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
            // The running order's own rules: a new page's owner check exempts
            // its old page, whose removal looks at the new page's file.
            let order = moves.iter().map(|(n, o)| (n.page.clone(), o.page.clone()));
            let ends = moves.iter().flat_map(|(n, o)| [&n.page, &o.page]);
            let open = ends.map(|key| (key.clone(), 0)).collect();
            self.order.install(Some(Gates::new(order.collect(), open)));
            let go = !scan.decisions.values().any(|op| op == name)
                && (moves.iter()).all(|(new, _)| self.may_write(new, vehicles))
                && moves.iter().all(|(new, _)| self.write_new(new));
            for (new, old) in &moves {
                // Its text is on the old page, and nothing is to replace it there.
                if go || newest(old) && self.stands(old, &new.bytes) {
                    settled.insert(new.page.clone());
                }
                if newest(old) {
                    settled.insert(old.page.clone());
                    if go && self.unchanged(old, vehicles) == Ok(true) {
                        self.write_now(old);
                    }
                }
            }
            let ends = |key: &PageKey| moves.iter().any(|(n, o)| [&n.page, &o.page].contains(&key));
            for link in records.iter().filter(|r| newest(r) && !ends(&r.page)) {
                if !go || self.unchanged(link, vehicles) == Ok(false) {
                    settled.insert(link.page.clone());
                }
            }
            self.order.end();
            for (_, old) in &moves {
                if !self.pages.contains_key(&old.page) {
                    self.order.released(&old.page);
                }
            }
        }
        settled
    }

    /// The operations' records go: the texts still to save move to one plain
    /// record of this launch, then the old vehicle leaves.
    pub(super) fn drop_operations(
        &mut self,
        scan: &drafts::Scan,
        vehicles: &Newest,
        settled: &BTreeSet<PageKey>,
    ) {
        for name in scan.pairs.keys() {
            // A decision's text is read only beside its operation.
            let held = |v: &&str| *v == name || scan.decisions.get(*v) == Some(name);
            let mut kept = vec![];
            for r in &scan.files[name] {
                let here = vehicles[r.page.as_str()].iter().any(held);
                let page = self.pages.get(&r.page).cloned();
                if let Some(page) = page.filter(|_| here && !settled.contains(&r.page)) {
                    kept.push(self.record(&r.page, &page));
                }
            }
            let copy = Vehicle::write(drafts::op_name(), &kept).copied(name);
            if kept.is_empty() || copy.finish(&mut self.fs) {
                Vehicle::remove(name.clone()).finish(&mut self.fs);
            }
        }
    }

    /// The page still is as `record` found it, by the rule for one page.
    fn unchanged(&mut self, record: &Record, vehicles: &Newest) -> Result<bool, IoFailure> {
        let key = &record.page;
        let base = self.recovered_base(key, record, &vehicles[key.as_str()]);
        Ok(base == Base::Known(self.fs.read_page(key)?))
    }

    /// The old page's file holds `text`. One that cannot be read holds none.
    fn stands(&mut self, old: &Record, text: &Text) -> bool {
        text.is_some() && self.fs.read_page(&old.page).as_ref() == Ok(text)
    }

    /// The new page's file holds its text, or its place is as the operation
    /// found it. A new page removed later: the operation had finished.
    fn may_write(&mut self, new: &Record, vehicles: &Newest) -> bool {
        self.stands(new, &new.bytes)
            || new.bytes.is_some() && self.unchanged(new, vehicles) == Ok(true)
    }

    /// Write a new page over its own text or over what stood there, nothing
    /// else. One that holds its text already is written again: a file only
    /// renamed may still be lost in a power cut.
    fn write_new(&mut self, new: &Record) -> bool {
        let Ok(now) = self.fs.read_page(&new.page) else {
            return false;
        };
        let ours = now == new.bytes;
        let base = Base::Known(now);
        (ours || base == new.base)
            && self.write_now(&Record {
                base,
                ..new.clone()
            })
    }

    /// Save `record` through the guarded save, to its end. True: it is on
    /// the disk. A page that could not be saved is held as its file is.
    fn write_now(&mut self, record: &Record) -> bool {
        let (key, keys) = (&record.page, BTreeSet::from([record.page.clone()]));
        let from = self.events.len();
        self.version = self.next_version();
        let mut page = Self::initial_page(record.bytes.clone(), self.version);
        page.base = record.base.clone();
        page.take(self.version);
        self.with_locks(&keys, |host| host.set_page(key, Some(page)));
        self.start_save(key);
        while self.advance_save() == Disposition::Pending {}
        let saved = self.pages[key].clean();
        if !saved {
            self.with_locks(&keys, |host| {
                host.set_page(key, None);
                host.load_locked(key);
            });
            // What failed is not tried again: no notice, no retry.
            let failed = |e: &Event| matches!(e, Event::SaveOutcome { .. });
            let events = self.events.split_off(from);
            self.events
                .extend(events.into_iter().filter(|e| !failed(e)));
        }
        saved
    }
}
