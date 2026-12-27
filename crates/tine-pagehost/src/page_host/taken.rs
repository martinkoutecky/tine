//! What another program takes out of a page within a minute of its save, most
//! likely because it read the page before: the page and the file are as it
//! wrote them, and the page names the words that went. In memory only.
use super::known::{and, Documents};
use super::page::strings;
use super::*;
use tine_text::page_join::{words_that_went, Lost, Which};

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
    /// The change from `was` to `now` was there before Tine's saves. Where both
    /// changed the same, its words are too: what another program wrote is never
    /// Tine's.
    fn carry(&mut self, page: &str, was: &Text, now: &Text) {
        let format = Format::from_path(page.as_ref());
        for text in [&mut self.first, &mut self.newer] {
            let mut none_known = Documents::default();
            let joined = none_known.of(page, format).join(was, text, now);
            let Some((both, asks)) = joined else { continue };
            let theirs = strings([was, now, &both]).filter(|_| asks.is_some());
            let theirs = theirs
                .and_then(|[was, now, both]| words_that_went(format, was, now, both, Which::All));
            *text = theirs.map_or(both.clone(), |theirs| {
                let bullet = ["- ", "* "][usize::from(format == Format::Org)];
                let blocks = theirs
                    .words
                    .iter()
                    .map(|words| format!("{bullet}{words}\n"));
                and(
                    &both,
                    &Some(Arc::from(blocks.collect::<String>().as_bytes())),
                )
            });
        }
    }
}

/// No file is a page with no words.
fn words(text: &Text) -> Text {
    Some(text.clone().unwrap_or_else(|| Arc::from(&b""[..])))
}

/// The words Tine put in the page `from` that are in `saved` and not `now`.
fn lost(page: &str, [from, saved, now]: [&Text; 3], which: Which) -> Option<Taken> {
    let [was, text, now] = strings([from, saved, now])?;
    let format = Format::from_path(page.as_ref());
    let Lost { blocks, before, .. } = words_that_went(format, was, text, now, which)?;
    Some(Taken {
        blocks,
        from: Some(Arc::from(before.as_bytes())),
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
            let named = Which::Named(&taken.blocks);
            let left = lost(page, [&taken.first, &taken.saved, file], named);
            left.map(|left| *taken = left).is_some()
        });
    }

    /// Up to three texts are kept for each page saved in the last minute; two
    /// texts are compared only for a file that another program wrote then.
    pub fn follow(&mut self, events: &[Event], now: u64) {
        for event in events {
            match event {
                Event::Saved { page, was, now: to } => {
                    let (was, to) = (&words(was), &words(to));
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
                    let bytes = &words(bytes);
                    self.are_back(page, bytes);
                    let saves = self.saves.get(page);
                    let saves = saves.filter(|s| now <= s.last + MINUTE_MS && s.saved != *bytes);
                    let new = saves.and_then(|saves| {
                        lost(page, [&saves.first, &saves.saved, bytes], Which::NotRead)
                    });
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
