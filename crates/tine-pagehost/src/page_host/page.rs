//! One page the host holds: its text, what that was made from, and how it
//! meets a window's text or its file's.
use super::*;
use tine_text::page_join::join_files;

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct First {
    pub(super) text: Text,
    pub(super) version: u64,
    /// `text` with only the places of the clash as they were.
    was: Text,
}

impl Page {
    pub(super) fn clean(&self) -> bool {
        !self.typed && !self.risk && self.base == Base::Known(self.buf.clone())
    }

    pub(super) fn submit(&mut self, bytes: Text, version: u64) {
        if bytes.is_none() {
            self.first = None;
        }
        self.buf = bytes;
        self.typed = true;
        self.version = version;
    }

    /// A text `sent` typed on `from`, an older one than the page's. Its save
    /// joins it with the file; with text only Tine has it is joined at once.
    /// A clash asks either way: text that is in no file is saved first.
    pub(super) fn submit_behind(
        &mut self,
        format: Format,
        from: &Text,
        sent: Text,
        version: u64,
        asks: bool,
    ) {
        if self.buf == sent {
            return self.submit(sent, version);
        }
        if self.clean() {
            // A page without a file is an empty text to its window.
            let none = self.buf.is_none() && from.as_deref() == Some(b"");
            self.unjoined = self.buf != *from && !none;
            self.risk |= self.unjoined;
            self.obs = Some(self.buf.clone());
            self.base = Base::Known(if none { None } else { from.clone() });
            return self.submit(sent, version);
        }
        let Some([was, mine, held]) = strings([from, &sent, &self.buf]) else {
            (self.conflict, self.risk) = (true, true);
            return self.submit(sent, version);
        };
        let (page, left) = match asks && self.buf != *from {
            true => (mine.to_owned(), Some(was.to_owned())),
            false => join_files(format, was, mine, held),
        };
        if let Some(left) = left {
            // Asked about already: these places too.
            let with = |old: &Text| {
                let old = strings([&self.buf, &self.buf, old]).map(|[.., old]| old);
                let all = old.map(|old| join_files(format, held, &left, old).0);
                Some(all.unwrap_or_else(|| left.clone()).into_bytes().into())
            };
            match (&self.base, &self.first) {
                (Base::Known(base), _) if self.conflict => self.base = Base::Known(with(base)),
                (_, Some(first)) => {
                    let was = with(&first.was);
                    self.first.as_mut().unwrap().was = was;
                }
                _ if self.conflict => {}
                _ => {
                    self.first = Some(First {
                        text: self.buf.clone(),
                        version: self.version,
                        was: Some(left.into_bytes().into()),
                    })
                }
            }
        }
        self.submit(Some(page.into_bytes().into()), version);
    }

    /// Join `buf`, made from `before`, with `theirs`, the text its file has;
    /// `asks`: the user wants to do that.
    pub(super) fn join(&mut self, format: Format, before: &Text, theirs: &Text, asks: bool) {
        if let Some(first) = self.first.take() {
            let version = std::mem::replace(&mut self.version, first.version);
            let mine = std::mem::replace(&mut self.buf, first.text);
            self.join(format, before, theirs, asks);
            return self.submit_behind(format, &first.was, mine, version, asks);
        }
        self.unjoined = false;
        let texts = strings([before, &self.buf, theirs]).filter(|_| !asks || self.buf == *before);
        let Some([was, mine, their]) = texts else {
            (self.conflict, self.risk) = (true, true);
            return;
        };
        let (page, left) = join_files(format, was, mine, their);
        self.conflict = left.is_some();
        self.risk |= self.conflict;
        let left = left.map(|left| Some(left.into_bytes().into()));
        self.base = Base::Known(left.unwrap_or_else(|| theirs.clone()));
        self.buf = Some(page.into_bytes().into());
        if self.buf == *theirs {
            // Nothing in it is unsaved.
            (self.typed, self.risk) = (false, false);
        }
    }

    /// Keep mine, over the file as `base`, which the user saw. One written
    /// since is joined with it.
    pub(super) fn resolve(&mut self, bytes: Text, base: Text, version: u64) {
        self.buf = bytes;
        self.typed = true;
        self.version = version;
        self.conflict = false;
        self.first = None;
        self.unjoined = self.obs != Some(base.clone());
        self.base = Base::Known(base);
        self.risk |= self.unjoined;
    }

    /// Take the page's buffer at `version` and mark it at risk.
    pub(super) fn take(&mut self, version: u64) {
        self.version = version;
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
            self.conflict = false;
        } else if self.clean() {
            self.buf = bytes.clone();
            self.base = Base::Known(bytes);
            self.version = version;
            self.conflict = false;
            self.typed = false;
        } else if self.buf == bytes {
            self.base = Base::Known(bytes);
            self.conflict = false;
        } else {
            self.unjoined = self.base != Base::Unknown;
            self.conflict |= !self.unjoined;
            self.risk = true;
        }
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

/// What was, and two texts made from it, when they can be joined: to two texts
/// for a page that had no file all is new, but a page one side took away is
/// a question.
pub(super) fn strings([was, a, b]: [&Text; 3]) -> Option<[&str; 3]> {
    let read = |text| std::str::from_utf8(text).ok();
    let was = read(was.as_deref().unwrap_or_default())?;
    Some([was, read(a.as_deref()?)?, read(b.as_deref()?)?])
}
