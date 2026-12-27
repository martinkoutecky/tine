//! One page the host holds: its text, what that was made from, and how it
//! meets a window's text or its file's.
use super::*;
use tine_text::page_texts::Texts;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Base {
    Known(Text),
    Unknown,
}

impl Base {
    /// `text` on this base is for a page that has no file.
    pub(super) fn makes_page(&self, text: &Text) -> bool {
        *self == Base::Known(None) && text.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Page {
    pub(super) buf: Text,
    pub(super) base: Base,
    pub(super) version: u64,
    /// The version at which it was last given a text. A join gives it none:
    /// what that version gave is still in the page, or the page asks.
    pub(super) given: u64,
    pub(super) typed: bool,
    pub(super) risk: bool,
    /// It asks: both changed one place of it. `base` is then the file's text
    /// with only those places as they were.
    pub(super) conflict: bool,
    /// Its file holds another program's text, not yet joined with `buf`: the
    /// next save does ([`Host::join_outside`]).
    pub(super) unjoined: bool,
    /// What the page held when a late text clashed with it: it is saved first,
    /// for the user to be asked about.
    pub(super) first: Option<First>,
    /// Outer None means no observation; inner None means observed no file.
    pub(super) obs: Option<Text>,
    /// It was typed on again before its deletion had taken the file away: what
    /// is still there was deleted, and only the user brings it back.
    pub(super) unremoved: bool,
    /// "Keep mine" was said when it had no file: one that comes before the page
    /// is saved is asked about, whoever wrote it.
    pub(super) kept: bool,
    /// A clash came while it asked already: what gave way stands beside its own
    /// blocks, and only the user says which stay.
    pub(super) beside: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct First {
    pub(super) text: Text,
    pub(super) version: u64,
    /// `text` with only the places of the clash as they were.
    was: Text,
    /// Its blocks that the page no longer has, as a page's text.
    lost: Text,
}

impl Page {
    pub(super) fn clean(&self) -> bool {
        !self.typed && !self.risk && self.base == Base::Known(self.buf.clone())
    }

    /// The page was given `bytes`; `carried`: a move of its text waits, so its
    /// file still has to go.
    pub(super) fn submit(&mut self, bytes: Text, version: u64, carried: bool) {
        self.typed_over(carried);
        self.take_text(bytes, version);
    }

    fn typed_over(&mut self, carried: bool) {
        if !carried && self.buf.is_none() && matches!(self.base, Base::Known(Some(_))) {
            self.unremoved = !self.conflict;
            let deleted = std::mem::replace(&mut self.base, Base::Known(None));
            if let (Base::Known(deleted), Some(obs)) = (deleted, &mut self.obs) {
                // Its file still has it, unless another text was seen there.
                if !self.conflict && !self.unjoined {
                    *obs = deleted;
                }
            }
            // The deleted text was seen in the file: ask now, also while the
            // save that would find it cannot even start.
            self.conflict |= matches!(self.obs, Some(Some(_)));
            self.risk |= self.conflict;
        }
    }

    fn take_text(&mut self, bytes: Text, version: u64) {
        if bytes.is_none() {
            (self.first, self.beside) = (None, false);
        }
        self.buf = bytes;
        self.typed = true;
        (self.version, self.given) = (version, version);
    }

    /// A text `sent` typed on `from`, an older one than the page's. Its save
    /// joins it with the file; with text only Tine has it is joined at once.
    /// A clash asks either way: text that is in no file is saved first.
    pub(super) fn submit_behind(
        &mut self,
        texts: &mut Texts,
        from: &Text,
        sent: Text,
        version: u64,
        asks: bool,
        carried: bool,
    ) {
        // A page without a text shows as an empty one: it was typed on as it is.
        let blank = |text: &[u8]| text.trim_ascii().is_empty();
        if self.buf.is_none() && from.as_deref().is_some_and(blank) {
            return self.submit(sent, version, carried);
        }
        // With a file that has it already it is still a change of `from`: more
        // of the write that brought it may follow.
        if self.buf == sent && !self.clean() {
            return self.take_text(sent, version);
        }
        self.typed_over(carried);
        if self.clean() {
            self.unjoined = self.buf != *from;
            self.risk |= self.unjoined;
            self.obs = Some(self.buf.clone());
            self.base = Base::Known(from.clone());
            return self.take_text(sent, version);
        }
        // A text the file had: `from` too, once the page's own is in it.
        let filed = match &self.base {
            Base::Known(base) if *base != self.buf => base,
            _ => from,
        };
        let joined = match asks && self.buf != *from {
            true if filed == from => Some((sent.clone(), Some(from.clone()))),
            true => Some((sent.clone(), Some(Some(Arc::from(&b""[..]))))),
            false => texts.join([from, &sent, &self.buf], filed),
        };
        let Some((mut page, left)) = joined.filter(|_| self.buf.is_some()) else {
            (self.conflict, self.risk) = (true, true);
            return self.take_text(sent, version);
        };
        if let Some(left) = left {
            let held = self.buf.clone();
            let lost = texts.lost(from, &held, &page);
            if !self.conflict && self.first.is_none() {
                self.first = Some(First {
                    text: held,
                    version: self.version,
                    was: left,
                    lost,
                });
            } else if lost.is_some() {
                // It asks already: the words that give way here stand beside
                // the page's.
                page = texts.beside(&page, &lost);
                self.beside = true;
            }
        }
        self.take_text(page, version);
    }

    /// Join `buf`, made from `before`, with `theirs`, the text its file has;
    /// `asks`: the user wants to do that.
    pub(super) fn join(&mut self, texts: &mut Texts, before: &Text, theirs: &Text, asks: bool) {
        if let Some(first) = self.first.take() {
            let version = std::mem::replace(&mut self.version, first.version);
            let mine = std::mem::replace(&mut self.buf, first.text);
            self.join(texts, before, theirs, asks);
            return self.submit_behind(texts, &first.was, mine, version, asks, false);
        }
        self.unjoined = false;
        // Asking from no file: about all its file has, which the user deleted.
        let deleted = self.unremoved || before.is_none() && (self.conflict || self.kept);
        let whole = deleted || self.beside || self.buf.is_none() || asks && self.buf != *before;
        let joined = match whole {
            true => None,
            false => texts.join([before, &self.buf, theirs], before),
        };
        let Some((page, left)) = joined else {
            (self.conflict, self.risk) = (true, true);
            return;
        };
        self.conflict = left.is_some();
        self.risk |= self.conflict;
        self.base = Base::Known(left.unwrap_or_else(|| theirs.clone()));
        self.buf = page;
        if self.buf == *theirs {
            // Nothing in it is unsaved; while it asks, what comes is recorded.
            (self.typed, self.risk) = (false, self.conflict);
        }
    }

    /// The texts it is made of.
    pub(super) fn texts(&self) -> impl Iterator<Item = &Text> {
        let base = match &self.base {
            Base::Known(base) => Some(base),
            Base::Unknown => None,
        };
        let first = self
            .first
            .iter()
            .flat_map(|first| [&first.text, &first.was]);
        base.into_iter().chain([&self.buf]).chain(first)
    }

    /// What its recovery record holds. Of a clash not yet saved both sides, for
    /// the user to choose: which one the file has is not known any more.
    pub(super) fn recorded(&self) -> (Base, Text) {
        match &self.first {
            Some(first) if first.lost.is_some() => {
                (Base::Unknown, Texts::and(&self.buf, &first.lost))
            }
            _ if self.beside => (Base::Unknown, self.buf.clone()),
            _ => (self.base.clone(), self.buf.clone()),
        }
    }

    /// Keep mine, over the file as `base`, which the user saw. One written
    /// since is joined with it; where there was none, its save asks about it.
    pub(super) fn resolve(&mut self, bytes: Text, base: Text, version: u64) {
        self.take_text(bytes, version);
        (self.conflict, self.first) = (false, None);
        self.unjoined = self.obs != Some(base.clone());
        self.kept = base.is_none();
        self.base = Base::Known(base);
        self.risk |= self.unjoined;
        (self.unremoved, self.beside) = (false, false);
    }

    /// Take the page's buffer at `version` and mark it at risk.
    pub(super) fn take(&mut self, version: u64) {
        (self.version, self.given) = (version, version);
        self.typed = true;
        self.risk = true;
    }

    /// The page holds text that is not safely on disk: it keeps a draft.
    pub(super) fn hold(&mut self) {
        self.risk = true;
    }

    /// Its save put `bytes` in the file: what is typed from here on is typed
    /// on them. With them the clash is in the file, and the page asks.
    pub(super) fn renamed(&mut self, bytes: &Text) {
        self.base = Base::Known(bytes.clone());
        (self.unremoved, self.kept) = (false, false);
        if let Some(first) = self.first.take_if(|first| first.text == *bytes) {
            self.base = Base::Known(first.was);
            self.obs = Some(first.text);
            (self.conflict, self.risk) = (true, true);
        }
    }

    /// Its save of `bytes` published: nothing is owed, unless it asks about them.
    pub(super) fn published(&mut self, bytes: Text) {
        if self.conflict && self.obs.as_ref() == Some(&bytes) {
            return;
        }
        self.base = Base::Known(bytes);
        self.typed = false;
        self.risk = false;
    }

    /// SPEC read table: compare base, cleanliness, then buffer, in that order.
    /// Nothing is joined when a write is only seen: more of it may follow.
    pub(super) fn observe(&mut self, bytes: Text, version: u64) {
        let again = self.obs.as_ref() == Some(&bytes);
        self.obs = Some(bytes.clone());
        if again && self.conflict && self.buf != bytes {
            return;
        }
        self.unjoined = false;
        if self.base == Base::Known(bytes.clone()) {
            self.conflict = self.beside;
        } else if self.clean() {
            self.buf = bytes.clone();
            self.base = Base::Known(bytes);
            (self.version, self.given) = (version, version);
            self.conflict = false;
            self.typed = false;
        } else if self.buf == bytes {
            self.base = Base::Known(bytes);
            (self.conflict, self.beside, self.kept) = (false, false, false);
        } else {
            self.unjoined = self.base != Base::Unknown;
            self.conflict |= !self.unjoined;
            self.risk = true;
        }
        self.unremoved &= self.conflict || self.unjoined;
    }

    /// Its file holds another text than it was made from, joined or not.
    #[cfg(test)]
    pub(super) fn apart(&self) -> bool {
        self.conflict || self.unjoined
    }

    /// No save runs until the user answers.
    pub(super) fn waits_for_user(&self) -> bool {
        self.conflict && !self.unjoined
    }
}
