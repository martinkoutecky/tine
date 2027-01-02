//! What was deleted, and its way back (chapter 12). A file that comes back is to the core like any that another program
//! brings: it is read, and its page has it. So nothing here changes a page.
use crate::authority::{Authority, Writer};
use acts::{InTrash, News, Sender};
use page::{Kind, Settings};
use std::cmp::{Ordering, Reverse};
use store::{FilePath, Ticket, Was, Why};

#[derive(Default)]
pub(crate) struct Trash {
    /// Who has asked, and by which ticket the store answers.
    pub(crate) lists: Vec<(Ticket, Sender)>,
    /// The name there, and where it goes.
    backs: Vec<(Ticket, Sender, String, FilePath)>,
}

fn taken<T>(all: &mut Vec<T>, is_it: impl Fn(&T) -> bool) -> Option<T> {
    all.iter().position(is_it).map(|i| all.swap_remove(i))
}

impl<W: Writer> Authority<W> {
    pub(crate) fn hear_trash(&mut self, ticket: Ticket, listed: Result<Vec<store::InTrash>, Why>) {
        let Some((_, sender)) = taken(&mut self.trash.lists, |(t, _)| *t == ticket) else { return };
        let listed = listed.map(|mut files| {
            files.sort_by(last_first);
            files
        });
        let told = |file: store::InTrash| {
            let path = path_of(file.was, &self.settings).map(|path| path.as_str().to_owned());
            InTrash {
                page: path.as_ref().filter(|p| self.settings.is_page(p)).map(|p| self.directory.name_of_file(p)),
                path,
                name: file.name,
                bytes: file.len,
                seconds: file.age.as_secs(),
            }
        };
        let listed = listed.map(|files| files.into_iter().map(told).collect());
        self.out.news.push((sender, News::Trash(listed.map_err(|why| why.detail))));
    }

    pub(crate) fn puts_back_file(&mut self, sender: Sender, name: String) {
        match store::was_of(&name).and_then(|was| path_of(was, &self.settings)) {
            Some(path) => self.trash.backs.push((self.store.put_back(&name, path.clone()), sender, name, path)),
            None => self
                .out
                .news
                .push((sender, News::FromTrash { name, back: Err(String::new()), page: None, is_beside: false })),
        }
    }

    pub(crate) fn hear_from_trash(&mut self, ticket: Ticket, back: Result<FilePath, Why>) {
        let Some((_, sender, name, was)) = taken(&mut self.trash.backs, |(t, ..)| *t == ticket) else { return };
        let is_beside = back.as_ref().is_ok_and(|path| *path != was);
        if let Some(page) = back.as_ref().ok().filter(|_| !is_beside).and_then(|p| self.paths.get(p)) {
            self.steps.forget_deletion(*page);
        }
        if back.is_ok() {
            self.is_out_of_trash(&name);
        }
        let there = back.as_ref().ok().map(FilePath::as_str).filter(|path| self.settings.is_page(path));
        let page = there.map(|path| self.directory.name_of_file(path));
        let back = back.map(|path| path.as_str().to_owned()).map_err(|why| why.detail);
        self.out.news.push((sender, News::FromTrash { name, back, page, is_beside }));
    }
}

/// What this device has deleted last is what one mostly looks for; of the rest only the time of its text is known.
pub(crate) fn last_first(a: &store::InTrash, b: &store::InTrash) -> Ordering {
    (Reverse(a.ours), a.age, &a.name).cmp(&(Reverse(b.ours), b.age, &b.name))
}

fn path_of(was: Was, settings: &Settings) -> Option<FilePath> {
    match was {
        Was::At(path) => Some(path),
        Was::Like(was) => likely_path(&was, settings),
    }
}

/// The path that has become this name, by the folders in which Tine and Logseq keep files. A note from anywhere else, or
/// one whose name was so long that its beginning is gone, comes to the pages; of another file nobody can say.
fn likely_path(was: &str, settings: &Settings) -> Option<FilePath> {
    let mut folders = [&*settings.pages_folder, &*settings.journals_folder, "assets", "draws", "logseq", "whiteboards"];
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.len()));
    let within = |folder: &&str| {
        let rest = was.strip_prefix(&folder.replace('/', "_"))?.strip_prefix('_')?;
        (!rest.is_empty()).then(|| format!("{folder}/{rest}"))
    };
    let known = folders.iter().find_map(within);
    FilePath::new(&known.or_else(|| Kind::of(was).map(|_| format!("{}/{was}", settings.pages_folder)))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_file_was() {
        let usual = Settings::default();
        let nested = Settings { pages_folder: "notes/pages".into(), ..Settings::default() };
        let cases = [
            (&usual, "pages_a.md", Some("pages/a.md")),
            (&usual, "pages_my_page.org", Some("pages/my_page.org")),
            (&usual, "pages_a___b.md", Some("pages/a___b.md")),
            (&usual, "journals_2026_03_02.md", Some("journals/2026_03_02.md")),
            (&usual, "assets_x_1.png", Some("assets/x_1.png")),
            (&usual, "logseq_custom.css", Some("logseq/custom.css")),
            (&usual, "g and long.md", Some("pages/g and long.md")),
            (&usual, "x.png", None),
            (&usual, "pages_", None),
            (&nested, "notes_pages_a.md", Some("notes/pages/a.md")),
        ];
        for (settings, was, path) in cases {
            assert_eq!(likely_path(was, settings).as_ref().map(FilePath::as_str), path, "{was}");
        }
    }
}
