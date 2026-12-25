//! Which text of a page is the newest: the one order between a recovery
//! record and the page's file, asked once per record at a start, and what
//! becomes of a text that cannot be put in that order while Tine runs.
//!
//! | The page's file at a start | Then |
//! |---|---|
//! | holds the record's text | it is saved again as it is, and the record goes |
//! | is the very file the text was typed over | the record is saved |
//! | is another file | both stay and the user is asked |
//! | is not there | the text is kept (`kept.rs`), the page does not come back |
use super::*;

/// The text of a page's window that was put among the kept texts: typed on
/// version `version`, as stretch `id`. What the window types on from it
/// replaces it there: only that text is sent on the same version, since a
/// text set aside gets a version of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Aside {
    pub(super) version: u64,
    pub(super) id: String,
}

impl<F: HostIo> Host<F> {
    /// Whether the page's file is still the very one `record` was made over.
    fn stands(&self, record: &Record) -> bool {
        record.over != Over::Unmarked && self.fs.over(&record.page) == record.over
    }

    /// Whether `record` is known to be newer than its page's file: that is
    /// still the very file it was made over, and blocks moved into it have
    /// left the page they came from.
    fn newer(&mut self, record: &Record, scan: &drafts::Scan) -> bool {
        let Over::Move {
            receiver,
            source,
            left,
        } = &record.over
        else {
            return self.stands(record);
        };
        let without = |text: &Text| (text.as_ref()).is_some_and(|t| drafts::text_id(t) == *left);
        **receiver != Over::Unmarked
            && self.fs.over(&record.page) == **receiver
            && ((scan.logical.get(source))
                .is_some_and(|r| r.wseq > record.wseq && without(&r.bytes))
                || self.fs.read_page(source).is_ok_and(|text| without(&text)))
    }

    /// `key` is a new page of a rename that a crash cut off: it was never
    /// saved, and the old page is still the file the rename saw (for a new
    /// page that replaces no old one, any old page of that rename).
    fn unfinished(&self, key: &str, record: &Record, scan: &drafts::Scan) -> bool {
        let over = |over: &Over| *over == Over::NoFile;
        over(&record.over)
            && (scan.pairs.iter()).any(|(name, pairs)| {
                let records = &scan.files[name];
                let of = |&&(receiver, _): &&(u32, u32)| records[receiver as usize].page == key;
                let own = pairs.iter().any(|pair| of(&pair));
                records.iter().any(|r| r.page == key)
                    && (pairs.iter().filter(|pair| !own || of(pair)))
                        .any(|&(_, source)| self.stands(&records[source as usize]))
            })
    }

    /// Whether the page of `record` has no file and nothing says that it
    /// never had one: it may have been deleted elsewhere.
    fn gone(&self, record: &Record, scan: &drafts::Scan) -> bool {
        record.bytes.is_some()
            && self.fs.over(&record.page) == Over::NoFile
            && !self.unfinished(&record.page, record, scan)
    }

    /// The renames whose old page is not removed after all, as (operation,
    /// old page's record index): it holds another text than the rename saw,
    /// it is gone with newer text of its own, or the new page is gone though
    /// it had been saved.
    pub(super) fn lapsed(&mut self, scan: &drafts::Scan) -> Vec<(String, u32)> {
        let mut lapsed = vec![];
        for (name, pairs) in &scan.pairs {
            for &(receiver, source) in pairs {
                let records = &scan.files[name];
                let (new, old) = (&records[receiver as usize], &records[source as usize]);
                let new = scan.logical.get(&new.page).unwrap_or(new);
                let changed = !self.stands(old)
                    && (self.fs.read_page(&old.page))
                        .is_ok_and(|text| text.is_some() && old.base != Base::Known(text));
                let typed = scan.logical.get(&old.page).unwrap_or(old);
                if changed || self.gone(typed, scan) || self.gone(new, scan) {
                    lapsed.push((name.clone(), source));
                }
            }
        }
        lapsed
    }

    /// A start's texts: each is held on its base, or kept.
    pub(super) fn recover(&mut self, scan: &drafts::Scan, skipped: &BTreeSet<PageKey>) {
        let kept = self.keep_gone(scan, skipped);
        let stranded = self.stranded(scan);
        for (key, record) in &scan.logical {
            if skipped.contains(key) || kept.contains(key) {
                continue;
            }
            (self.storage_diag.drafts_recovered).fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.version = self.next_version();
            let base = self.recovered_base(record, scan, stranded.contains(key));
            let page = Page {
                buf: record.bytes.clone(),
                base,
                version: self.version,
                typed: true,
                risk: true,
                conflict: false,
                obs: None,
            };
            self.set_page(key, Some(page));
        }
    }

    /// Whether a recovery record still holds `text` of the page at `path`: a start would
    /// offer it again.
    pub(super) fn recorded(&self, path: &str, text: &str) -> bool {
        let holds = |record: &Record| {
            self.fs.spelling(&record.page) == path
                && (record.bytes.as_deref())
                    .is_some_and(|bytes| String::from_utf8_lossy(bytes) == text)
        };
        (self.vehicle_debt.iter()).any(|key| self.fs.spelling(key) == path)
            || self.drafts.values().flatten().any(holds)
    }

    /// A start takes the records of pages without a file as kept texts, and
    /// answers those pages. None when the texts could not be kept: then the
    /// records stay, and the pages are held and asked about.
    fn keep_gone(&mut self, scan: &drafts::Scan, skipped: &BTreeSet<PageKey>) -> BTreeSet<PageKey> {
        let gone: Vec<(PageKey, Arc<[u8]>)> = (scan.logical.iter())
            .filter(|(key, record)| !skipped.contains(*key) && self.gone(record, scan))
            .filter_map(|(key, record)| Some((key.clone(), record.bytes.clone()?)))
            .collect();
        if gone.is_empty() || !self.fs.keep_all(&gone) {
            return BTreeSet::new();
        }
        for (key, _) in &gone {
            self.order.proved(key);
        }
        gone.into_iter().map(|(key, _)| key).collect()
    }

    /// The pages that a rename which is not made would still change besides
    /// its own: a new page of it is gone, or was never saved and is not to be.
    /// A page's own later record counts while it stands on the same text as
    /// the rename's: the change has not reached the file.
    pub(super) fn stranded(&self, scan: &drafts::Scan) -> BTreeSet<PageKey> {
        let mut stranded = BTreeSet::new();
        for (name, pairs) in &scan.pairs {
            let records = &scan.files[name];
            let gone = |&(new, _): &(u32, u32)| {
                let new = &records[new as usize];
                self.gone(scan.logical.get(&new.page).unwrap_or(new), scan)
            };
            if pairs.iter().any(gone) {
                let ends: BTreeSet<u32> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
                let others = (0..).zip(records).filter(|(at, _)| !ends.contains(at));
                let waits = others.filter(|(_, r)| scan.logical[&r.page].base == r.base);
                stranded.extend(waits.map(|(_, record)| record.page.clone()));
            }
        }
        stranded
    }

    /// Whether a start knows `record`'s text to be the newest of its page.
    pub(super) fn known(&mut self, record: &Record, scan: &drafts::Scan) -> bool {
        !self.gone(record, scan) && self.newer(record, scan)
    }

    /// The base a start holds `record`'s text on. Nobody knows whether it is
    /// newer than another file, or than a deletion: then the base is unknown,
    /// so the text is offered as a conflict and never replaces a file by
    /// itself, whatever that file holds later.
    fn recovered_base(&mut self, record: &Record, scan: &drafts::Scan, stranded: bool) -> Base {
        if !stranded && self.known(record, scan) {
            return record.base.clone();
        }
        // A file of another length is told by a look; it is not opened.
        let length = record.bytes.as_ref().map(|text| text.len() as u64);
        match self.fs.over(&record.page) {
            Over::File { len, .. } if Some(len) != length => Base::Unknown,
            _ => match self.fs.read_page(&record.page) {
                Ok(disk) if disk == record.bytes => record.base.clone(),
                _ => Base::Unknown,
            },
        }
    }

    /// `key`'s file was deleted elsewhere while its page held text of its
    /// own: that text is kept, the page has no file any more, and no
    /// operation waits for it. False when there is no such text, or it could
    /// not be kept, or a rename still moves text into or out of the page and
    /// the answer decides that too: then both stay in conflict.
    pub(super) fn deleted_elsewhere(&mut self, key: &str) -> bool {
        let page = &self.pages[key];
        let Some(text) = page.buf.clone().filter(|_| !page.clean()) else {
            return false;
        };
        if page.base == Base::Known(None) || self.order.moving(key) {
            return false;
        }
        #[cfg(test)]
        if self.test.no_kept_texts {
            return false;
        }
        let version = page.version;
        let Some(id) = self.fs.keep(None, key, &text) else {
            return false;
        };
        self.aside.insert(key.into(), Aside { version, id });
        self.version = self.next_version();
        self.set_page(key, Some(Self::initial_page(None, self.version)));
        self.order.discarded(key);
        true
    }

    /// Whether `request`'s text was set aside: it is answered with the version
    /// that text has now, or refused when it could not be kept.
    pub(super) fn answers_aside(
        &mut self,
        request: &Request,
        bytes: &Text,
        version: u64,
        reviewed: bool,
    ) -> bool {
        let key = &request.page;
        match self.set_aside(key, bytes, version, reviewed) {
            None => return false,
            Some(Some(version)) => self.answer_at(request, key, false, version),
            Some(None) => self.refused(request, key, Refusal::DraftFailed),
        }
        true
    }

    /// A text typed on an older version of `key` never replaces a text the
    /// host holds and the file does not have, nor that text's record: it is
    /// kept beside it, and the user is asked about the page. None when
    /// nothing is replaced; else the version of the text kept, on which the
    /// window types on, or None when it could not be kept. A `reviewed` text
    /// is typed on from none.
    fn set_aside(
        &mut self,
        key: &str,
        bytes: &Text,
        version: u64,
        reviewed: bool,
    ) -> Option<Option<u64>> {
        #[cfg(test)]
        if self.test.no_kept_texts {
            return None;
        }
        let mut page = self
            .pages
            .get(key)
            .filter(|p| p.version != version)?
            .clone();
        let text = bytes.as_ref().filter(|_| page.buf != *bytes)?;
        let from = (self.aside.get(key))
            .filter(|aside| aside.version == version && !reviewed)
            .cloned();
        let holds = !page.clean() && page.buf.is_some();
        if from.is_none() && !holds {
            return None;
        }
        let of = from.as_ref().map(|aside| aside.id.as_str());
        let Some(id) = self.fs.keep(of, key, text) else {
            return Some(None);
        };
        let version = from.map_or_else(|| self.next_version(), |aside| aside.version);
        self.version = self.version.max(version);
        self.aside.insert(key.into(), Aside { version, id });
        if holds {
            page.base = Base::Unknown;
            page.conflict = true;
            page.hold();
            self.set_page(key, Some(page));
        }
        Some(Some(version))
    }
}
