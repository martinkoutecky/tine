//! What a window's request was typed on, and what it says it shows.
use super::*;

/// What a request's text was typed on (`PageHost::source`).
pub(super) struct Found {
    /// The page's current spelling.
    pub(super) spelling: String,
    /// What it is serialized against: none for a version that names no text.
    pub(super) source: Option<Source>,
    /// The bytes "Keep mine" replaces.
    pub(super) base: Option<Text>,
    /// The text of the version it names.
    pub(super) text: Option<Text>,
}

impl PageHost {
    /// The comparison source for a page DTO typed on `version` (§3.2, Q1),
    /// and the resolve base. An ordinary submit compares with the text its
    /// version names: the host buffer, or an older one the window still types
    /// on. A resolve compares with exactly the bytes its token names,
    /// which become its base: one snapshot, so the bytes checked are the
    /// bytes the resolve installs and replaces, whatever is observed later.
    /// What the text was typed on is the page's answer (`Page::base`): typed on
    /// no file, it was not edited from those bytes.
    /// A resolve whose token no longer names the observed disk state is an
    /// ordinary submit on its version: the host no longer holds the bytes the
    /// user chose to overwrite, and a page in conflict stays so, so the window
    /// is shown the newer disk to resolve again.
    pub(super) fn source(&self, key: &str, version: u64, resolve: Option<&DiskToken>) -> Found {
        let (key, resolve) = (key.to_owned(), resolve.cloned());
        let found = |spelling| Found {
            spelling,
            source: None,
            base: None,
            text: None,
        };
        let unknown = found(key.clone());
        let read = move |state: &State<ProductionIo, SystemClock>| {
            let host = &state.progress.host;
            let mut found = found(if host.keys.contains(&key) {
                host.fs.spelling(&key)
            } else {
                key.clone()
            });
            let Some(page) = host.pages.get(&key) else {
                return found;
            };
            let current = (page.version == version).then_some(&page.buf);
            let named = || host.named.get(&key)?.text(version);
            found.text = current.or_else(named).cloned();
            let names =
                |obs: &&Text| (resolve.as_ref()).is_some_and(|token| *token == DiskToken::of(obs));
            if let Some(obs) = page.obs.as_ref().filter(names) {
                found.source = Some(match page.base {
                    Base::Known(None) => Source::Replaced(obs.clone()),
                    _ => Source::EditedFrom(obs.clone(), None),
                });
                found.base = Some(obs.clone());
            } else if let Some(text) = &found.text {
                let sent = state.book.versions.get(&key).and_then(|v| v.get(&version));
                let sent = sent.filter(|h| h.bytes == *text);
                let sent = sent.map(|h| h.document.clone());
                found.source = Some(Source::EditedFrom(text.clone(), sent));
            }
            found
        };
        // A host that ended admits nothing.
        self.driver.shared.read(read).unwrap_or(unknown)
    }

    /// `page_shown`: the window shows `version` of the page, so it types on
    /// that text from now on, or it cannot (`shown` false: the file is in
    /// another encoding). Either way it can be sent the next.
    pub fn shown(&self, session: u64, key: &str, version: u64, shown: bool) {
        let key = key.to_owned();
        // A host that ended sends nothing.
        let _ = self.driver.shared.call(move |state| {
            if state.book.session == session {
                let host = &mut state.progress.host;
                match shown {
                    true => host.shown(&key, version),
                    false => host.not_shown(&key, version),
                }
            }
        });
    }
}
