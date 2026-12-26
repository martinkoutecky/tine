//! What another program takes out of a page within a minute of its save, most
//! likely because it read the page before: the page and the file are as it
//! wrote them, and the page names the words that went. In memory only.
use super::page::strings;
use super::*;
use tine_text::page_join::{join_files, words_that_went};

const MINUTE_MS: u64 = 60_000;

/// The words a page names, until the user answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Taken {
    /// The blocks that lost words, as they were saved.
    pub blocks: Vec<String>,
    /// The file after those saves, without and with these words: putting them
    /// back is making that change again.
    pub from: Text,
    pub saved: Text,
    /// The file before those saves.
    first: Text,
}

/// A page file's texts around Tine's saves of the last minute.
struct Saves {
    /// The file at `since`, and one from a minute before that if Tine saved
    /// all along: a program that read it in the last minute read a later one.
    first: Text,
    newer: Text,
    since: u64,
    saved: Text,
    last: u64,
}

impl Saves {
    /// The change from `was` to `now` was there before Tine's saves.
    fn carry(&mut self, page: &str, was: &Text, now: &Text) {
        for text in [&mut self.first, &mut self.newer] {
            if let Some([was, now, old]) = strings([was, now, text]) {
                let both = join_files(Format::from_path(page.as_ref()), was, old, now).0;
                *text = Some(both.into_bytes().into());
            }
        }
    }
}

/// The words Tine put in the page `from` that are in `saved` and not `now`.
fn lost(page: &str, [from, saved, now]: [&Text; 3], read: bool) -> Option<Taken> {
    let empty = || Some(Arc::from(&b""[..]));
    let now = now.clone().or_else(empty);
    let [was, text, now] = strings([from, saved, &now])?;
    let lost = words_that_went(Format::from_path(page.as_ref()), was, text, now, read)?;
    Some(Taken {
        blocks: lost.blocks,
        from: Some(lost.before.into_bytes().into()),
        saved: saved.clone(),
        first: from.clone(),
    })
}

#[derive(Default)]
pub(super) struct Written {
    saves: BTreeMap<PageKey, Saves>,
    /// Answered one after another.
    pub(super) taken: BTreeMap<PageKey, Vec<Taken>>,
}

impl Written {
    pub fn taken(&self, page: &str) -> Option<Taken> {
        self.taken.get(page)?.first().cloned()
    }

    /// The user answered. Words left out are no longer Tine's to ask about.
    pub fn answered(&mut self, page: &str, put_back: bool) {
        let all = self.taken.get_mut(page).filter(|all| !all.is_empty());
        let Some(taken) = all.map(|all| all.remove(0)) else {
            return;
        };
        if let Some(saves) = self.saves.get_mut(page).filter(|_| !put_back) {
            saves.carry(page, &taken.from, &taken.saved);
        }
    }

    /// The file has words again that a program took out.
    fn are_back(&mut self, page: &PageKey, file: &Text) {
        let Some(all) = self.taken.get_mut(page) else {
            return;
        };
        all.retain_mut(|taken| {
            let left = lost(page, [&taken.first, &taken.saved, file], false);
            left.map(|left| *taken = left).is_some()
        });
    }

    /// Up to three texts are kept for each page saved in the last minute; two
    /// texts are compared only for a file that another program wrote then.
    pub fn follow(&mut self, events: &[Event], now: u64) {
        for event in events {
            match event {
                Event::Saved { page, was, now: to } => {
                    self.saves.retain(|_, saves| now <= saves.last + MINUTE_MS);
                    let saves = self.saves.entry(page.clone()).or_insert_with(|| Saves {
                        first: was.clone(),
                        newer: was.clone(),
                        since: now,
                        saved: was.clone(),
                        last: now,
                    });
                    if saves.saved != *was {
                        // What another program wrote in between is not Tine's.
                        let saved = std::mem::take(&mut saves.saved);
                        saves.carry(page, &saved, was);
                    }
                    if now > saves.since + MINUTE_MS {
                        saves.first = std::mem::replace(&mut saves.newer, was.clone());
                        saves.since = now;
                    }
                    (saves.saved, saves.last) = (to.clone(), now);
                    self.are_back(page, to);
                }
                Event::Observed { page, bytes } => {
                    self.are_back(page, bytes);
                    let saves = self.saves.get(page);
                    let saves = saves.filter(|s| now <= s.last + MINUTE_MS && s.saved != *bytes);
                    let new = saves
                        .and_then(|saves| lost(page, [&saves.first, &saves.saved, bytes], true));
                    if let Some(new) = new {
                        let all = self.taken.entry(page.clone()).or_default();
                        all.retain_mut(|old| {
                            old.blocks.retain(|block| !new.blocks.contains(block));
                            !old.blocks.is_empty()
                        });
                        all.push(new);
                    }
                }
                _ => {}
            }
        }
    }
}
