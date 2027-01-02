//! A picture that is removed with its file, and files that were called off when some of them had come already (chapter 03): each
//! goes to the trash as soon as no page says anything that its file doesn't, and stays if some file of the graph names it. It
//! comes back when a page names it again: by an Undo, a paste, an older text, or what another program writes. If Tine ends before
//! it goes, it stays where it is, and nobody uses it.
use crate::authority::{Authority, Writer};
use acts::{News, Sender, WhyThere};
use page::{Directory, Settings};
use rules::{Page, Pages};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use store::{Discarded, FilePath, Named, Ticket, Why};

#[derive(Default)]
pub(crate) struct Unused {
    /// By the way of the file.
    all: BTreeMap<FilePath, Going>,
    /// Files that were put into the graph since the start: of those that were called off no others go.
    pub(crate) added: BTreeSet<String>,
    /// What these windows bring by these numbers is linked nowhere, should it still come.
    called_off: BTreeSet<(Sender, u64)>,
    /// The pages in which those that have gone were looked for last.
    seen: Pages,
}

struct Going {
    /// Who hears if it can't go.
    sender: Sender,
    stands: Stands,
    /// Its name in the trash, if it went there before.
    went_as: Option<String>,
    /// A page names it again.
    is_wanted: bool,
}

enum Stands {
    /// Where it was.
    There,
    Asked(Ticket),
    /// In the trash, by this name.
    Gone(String),
    ComesBack(Ticket),
}

impl<W: Writer> Authority<W> {
    /// Nothing that I wrote links to it any more.
    pub(crate) fn may_go(&mut self, sender: Sender, file: &str) {
        let Some(path) = FilePath::new(file) else { return };
        let new = || Going { sender, stands: Stands::There, went_as: None, is_wanted: false };
        let going = self.unused.all.entry(path).or_insert_with(new);
        (going.sender, going.is_wanted) = (sender, false);
        if let Stands::Gone(name) = &going.stands {
            (going.went_as, going.stands) = (Some(name.clone()), Stands::There); // it may have come back otherwise
        }
    }

    /// What linked to it is there again.
    pub(crate) fn is_wanted(&mut self, file: &str) {
        let going = FilePath::new(file).and_then(|path| self.unused.all.get_mut(&path));
        if let Some(going) = going {
            going.is_wanted = true;
        }
    }

    /// It is in the trash, or on its way there, and comes back when a page names it.
    pub(crate) fn has_gone(&self, file: &str) -> bool {
        let going = self.unused.all.iter().find(|(path, _)| path.as_str().to_lowercase() == file.to_lowercase());
        going.is_some_and(|(_, going)| !matches!(going.stands, Stands::There))
    }

    /// Those that have come of what was called off.
    pub(crate) fn came_for_nothing(&mut self, sender: Sender, numbers: &[u64]) {
        for number in numbers {
            self.unused.called_off.insert((sender, *number));
            let file = self.brought.remove(&(sender, *number)).flatten();
            if let Some(file) = file.filter(|file| self.unused.added.contains(file)) {
                self.may_go(sender, &file);
            }
        }
    }

    pub(crate) fn comes_for_nothing(&self, sender: Sender, number: u64) -> bool {
        self.unused.called_off.contains(&(sender, number))
    }

    /// He has brought it back himself.
    pub(crate) fn is_out_of_trash(&mut self, name: &str) {
        self.unused.all.retain(|_, going| !matches!(&going.stands, Stands::Gone(gone) if gone == name));
    }

    pub(crate) fn lets_unused_go(&mut self) {
        let has_gone = |going: &Going| matches!(going.stands, Stands::Gone(_) | Stands::Asked(_));
        if self.unused.all.values().any(has_gone) {
            // only what is new, for this is asked at every message
            let new = self.pages.differing(&self.unused.seen);
            let new: Vec<_> = new.into_iter().filter_map(|page| self.pages.get(page)).collect();
            for (path, going) in self.unused.all.iter_mut().filter(|(_, going)| has_gone(going)) {
                going.is_wanted |= !new.is_empty() && is_named(path, new.iter().copied());
            }
        }
        let is_saved = self.owing.is_empty() && !self.is_reading();
        for (path, going) in &mut self.unused.all {
            match &going.stands {
                Stands::There if !going.is_wanted && is_saved => {
                    going.stands = Stands::Asked(self.store.discard(path.clone()));
                }
                Stands::Gone(name) if going.is_wanted => {
                    going.stands = Stands::ComesBack(self.store.put_back(name, path.clone()));
                }
                _ => {}
            }
        }
        self.unused.all.retain(|_, going| !(going.is_wanted && matches!(going.stands, Stands::There)));
        if !self.unused.all.is_empty() {
            self.unused.seen = self.pages.clone(); // the store looks at what these say, as it is in their files
        }
    }

    pub(crate) fn hear_discarded(&mut self, ticket: Ticket, discarded: Result<Discarded, Why>) {
        let is_it = |going: &Going| matches!(going.stands, Stands::Asked(t) if t == ticket);
        let found = self.unused.all.iter_mut().find(|(_, going)| is_it(going));
        let Some((path, going)) = found.map(|(path, going)| (path.clone(), going)) else { return };
        let why = match discarded {
            Ok(Discarded::InTrash(name)) => {
                going.stands = Stands::Gone(name);
                return;
            }
            Ok(Discarded::Missing) => {
                match going.went_as.take() {
                    Some(name) => going.stands = Stands::Gone(name),
                    None => _ = self.unused.all.remove(&path),
                }
                return;
            }
            _ if going.is_wanted => {
                self.unused.all.remove(&path); // it was to stay by now
                return;
            }
            Ok(Discarded::Outside) => WhyThere::Outside,
            Ok(Discarded::NamedIn(by)) => WhyThere::NamedIn(called(&by, &self.settings, &self.directory)),
            Err(why) => WhyThere::Failed(why.detail),
        };
        self.stays(&path, why);
    }

    /// `false`: it wasn't for one of these.
    pub(crate) fn hear_wanted_back(&mut self, ticket: Ticket, back: &Result<FilePath, Why>) -> bool {
        let is_it = |going: &Going| matches!(going.stands, Stands::ComesBack(t) if t == ticket);
        let Some(path) = self.unused.all.iter().find(|(_, going)| is_it(going)).map(|(path, _)| path.clone()) else {
            return false;
        };
        match back {
            Ok(there) if *there == path => {
                let going = self.unused.all.get_mut(&path).expect("just found");
                going.stands = Stands::There; // it goes again if the Undo was undone meanwhile
            }
            Ok(there) => self.stays(&path, WhyThere::BackAs(there.as_str().into())),
            Err(why) => self.stays(&path, WhyThere::NotBack(why.detail.clone())),
        }
        true
    }

    fn stays(&mut self, path: &FilePath, why: WhyThere) {
        if let Some(Going { sender, .. }) = self.unused.all.remove(path) {
            self.out.news.push((sender, News::FileStays { file: path.as_str().into(), why }));
        }
    }
}

fn is_named<'a>(file: &FilePath, mut pages: impl Iterator<Item = &'a Arc<Page>>) -> bool {
    let named = Named::of(file);
    pages.any(|page| page.with_head().any(|block| named.is_in(block.whole_text().as_bytes())))
}

fn called(file: &str, settings: &Settings, directory: &Directory) -> String {
    if settings.is_page(file) { directory.name_of_file(file) } else { file.into() }
}
