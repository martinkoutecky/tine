//! What a text says once a page has another name (chapter 04, "Renaming").
use crate::names::names_in;
use page::{
    How, Kind, Language, Link, Patch, PropertyLinks, PropertyName, QueryText, Refined, SearchFor, from_url, links_in,
    name_key, queries_in, search_pieces,
};
use rules::{Block, BlockId, Stamp};
use std::collections::HashSet;
use std::ops::Range;

/// A page gets another name, and with it all under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    old: String,
    new: String,
    key: String,
    /// The files that go along: the path each had, and the new one.
    files: Vec<(String, String)>,
    properties: PropertyLinks,
    /// Only the name goes, and no page under it or that has it in its name.
    is_alias: bool,
}

/// What makes a text use the new name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Renamed {
    pub patches: Vec<Patch>,
    /// So many places keep the old name, as their writing cannot hold the new one.
    pub stay: u32,
}

impl Rename {
    pub fn new(old: &str, new: &str, properties: &PropertyLinks) -> Self {
        let (old, new, properties) = (old.trim().to_owned(), new.trim().to_owned(), properties.clone());
        Rename { key: name_key(&old), old, new, files: vec![], properties, is_alias: false }
    }

    /// Another name of a page changes, which keeps its own.
    pub fn of_alias(old: &str, new: &str, properties: &PropertyLinks) -> Self {
        Rename { is_alias: true, ..Rename::new(old, new, properties) }
    }

    /// `files`: the paths of those that get another one, in the graph, and the new ones.
    pub fn with_files(self, files: Vec<(String, String)>) -> Self {
        Rename { files, ..self }
    }

    /// What a text says that changes by this: the name, and those of the files.
    pub fn said_before(&self) -> impl Iterator<Item = &str> {
        let file = |path: &'_ str| path.rfind('/').map_or(0, |i| i + 1);
        std::iter::once(self.old.as_str()).chain(self.files.iter().map(move |(old, _)| &old[file(old)..]))
    }

    pub fn back(&self) -> Self {
        let files = self.files.iter().map(|(old, new)| (new.clone(), old.clone())).collect();
        Rename { is_alias: self.is_alias, files, ..Rename::new(&self.new, &self.old, &self.properties) }
    }

    /// What this name is now: that of the page, of one under it, or one that holds a link to one of these (`Notes on
    /// [[Ada]]`). `None`: it stays.
    pub fn name(&self, name: &str) -> Option<String> {
        let name = name.trim();
        if name_key(name) == self.key {
            return Some(self.new.clone());
        }
        if self.is_alias {
            return None;
        }
        match self.rest(name) {
            Some(rest) => Some(format!("{}/{}", self.new, self.inside(rest).as_deref().unwrap_or(rest))),
            None => self.inside(name),
        }
    }

    /// What stands behind the page's name and a `/`.
    fn rest<'n>(&self, name: &'n str) -> Option<&'n str> {
        let steps = self.key.matches('/').count() + 2;
        let rest = name.splitn(steps, '/').nth(steps - 1)?;
        let first = &name[..name.len() - rest.len() - 1];
        (name_key(first) == self.key && !rest.is_empty()).then_some(rest)
    }

    /// The links in a name.
    fn inside(&self, name: &str) -> Option<String> {
        let from = name.find("[[")? + 2;
        let to = closing(name, from)?;
        let (link, behind) = (self.name(&name[from..to]), self.inside(&name[to + 2..]));
        if link.is_none() && behind.is_none() {
            return None;
        }
        let (old_link, old_behind) = (&name[from..to], &name[to + 2..]);
        let (link, behind) = (link.as_deref().unwrap_or(old_link), behind.as_deref().unwrap_or(old_behind));
        Some(format!("{}{link}]]{behind}", &name[..from]))
    }

    /// The links of the text and the names in its queries, in order.
    fn links(&self, block: &Block, kind: Kind) -> Vec<Link> {
        let text = block.text();
        let mut all = links_in(block, kind, &self.properties);
        for QueryText { part, text: asks, language, .. } in queries_in(text, kind) {
            all.retain(|link| link.at.end <= part.start || part.end <= link.at.start);
            let begin = part.start + text[part].rfind(&asks).expect("it stands there");
            all.extend(names_in(&asks, language, &self.properties).into_iter().map(|link| {
                let at = begin + link.at.start..begin + link.at.end;
                Link { at, ..link }
            }));
        }
        all.sort_by_key(|l| (l.at.start, l.at.end));
        all
    }

    /// Does this block use the name, or lead to one of these (`targets`: `name_key`s)?
    pub fn uses(&self, block: &Block, kind: Kind, targets: &HashSet<String>) -> (bool, u32) {
        let links = self.links(block, kind);
        let leads = links.iter().filter(|l| l.how.is_link() && targets.contains(&name_key(&l.name))).count();
        (links.iter().any(|l| self.of(l, kind).is_some()), leads as u32)
    }

    /// The new name of what is linked to. The name of a property that programs understand is no name of a page, and an alias
    /// that is the same name belongs to another page.
    fn of(&self, link: &Link, kind: Kind) -> Option<String> {
        match link.how {
            How::Key | How::QueryKey => {
                let key = PropertyName::of(&self.old);
                let is_it = PropertyName::of(&link.name) == key && self.properties.leads_by_its_name(&key);
                is_it.then(|| PropertyName::of(&self.new).as_page().to_owned())
            }
            How::Alias if name_key(&link.name) == self.key => None,
            How::QueryAlias if name_key(&link.name) == self.key && !self.is_alias => None,
            How::QueryInSmallLetters => self.name(&link.name).map(|name| name.to_lowercase()),
            How::File => self.path(&link.name, kind),
            _ => self.name(&link.name),
        }
    }

    /// A path to one of the files, as it is written, with the new name of the file.
    fn path(&self, written: &str, kind: Kind) -> Option<String> {
        let as_url = from_url(written);
        // some write the name of the file as it is, also in Markdown
        let (new, is_url) = match (self.moved(&as_url), self.moved(written)) {
            (Some(new), _) => (new, as_url != written || kind != Kind::Org),
            (None, new) => (new?, false),
        };
        let new = if is_url { new.replace('%', "%25") } else { new.to_owned() };
        let new = if kind == Kind::Org { new } else { new.replace(' ', "%20") };
        let folder = written.rfind('/').map_or(0, |i| i + 1);
        Some(format!("{}{new}", &written[..folder]))
    }

    /// The new name of the file to which this path leads, from wherever it is written.
    fn moved(&self, path: &str) -> Option<&str> {
        let path = path.strip_prefix("file:").unwrap_or(path);
        let steps: Vec<&str> = path.split('/').filter(|step| !matches!(*step, "" | "." | "..")).collect();
        let is_it = |old: &str| old.split('/').collect::<Vec<_>>().ends_with(&steps);
        let (_, new) = self.files.iter().find(|(old, _)| !steps.is_empty() && is_it(old))?;
        new.rsplit('/').next()
    }

    /// What is sought, with the new name in its links, as a page that keeps this search has it.
    pub fn search(&self, asks: &SearchFor) -> SearchFor {
        let named = |words: &String| self.inside(words).unwrap_or_else(|| words.clone());
        // here each word stands for itself, so a name of several stays together only between quotes
        let each_named = |words: &String| {
            let one = |(piece, is_bare): (&str, bool)| match self.inside(piece) {
                Some(new) if is_bare && new.contains(char::is_whitespace) => format!("\"{new}\""),
                Some(new) => new,
                None => piece.to_owned(),
            };
            search_pieces(words).into_iter().map(one).collect::<Vec<_>>().join(" ")
        };
        match asks {
            SearchFor::Words(Refined { all, any, phrase, none }) => SearchFor::Words(Refined {
                all: named(all),
                any: each_named(any),
                phrase: named(phrase),
                none: each_named(none),
            }),
            SearchFor::Query { .. } => {
                let Some(mut written) = asks.as_text() else { return asks.clone() };
                let nobody = Stamp::new(0, 0);
                let query = Block::new(BlockId(nobody), 0, written.clone(), nobody);
                for Patch { part, text } in self.text(&query, Kind::Markdown).patches.iter().rev() {
                    written.replace_range(part.clone(), text);
                }
                let QueryText { text, language, .. } = QueryText::alone(&written, Language::Tine);
                SearchFor::Query { text, language }
            }
        }
    }

    pub fn text(&self, block: &Block, kind: Kind) -> Renamed {
        let (text, links) = (block.text(), self.links(block, kind));
        let mut renamed = Renamed::default();
        let mut end = 0;
        // of links in one another the outer one is written anew
        let mut outer: Vec<&Link> = links.iter().filter(|l| self.of(l, kind).is_some()).collect();
        outer.sort_by_key(|l| (l.at.start, std::cmp::Reverse(l.at.end)));
        outer.retain(|l| {
            let is_outer = l.at.start >= end;
            end = end.max(l.at.end);
            is_outer
        });
        let plain = |l: &&Link| Patch { part: self.place(text, l), text: self.of(l, kind).expect("just seen") };
        let all: Vec<Patch> = outer.iter().map(plain).collect();
        if self.are_read(block, kind, &links, &all) {
            renamed.patches = all;
        } else {
            for link in outer {
                match self.written(block, kind, &links, link) {
                    Some(patch) => renamed.patches.push(patch),
                    None => renamed.stay += 1,
                }
            }
        }
        renamed.patches.retain(|p| text[p.part.clone()] != p.text);
        renamed
    }

    /// The name in its place, without the blanks around it.
    fn place(&self, text: &str, link: &Link) -> Range<usize> {
        let there = &text[link.at.clone()];
        let from = link.at.start + there.len() - there.trim_start().len();
        from..from + there.trim().len()
    }

    /// The first writing of the new name that is read as such, with all else in the text as it was.
    fn written(&self, block: &Block, kind: Kind, links: &[Link], link: &Link) -> Option<Patch> {
        let text = block.text();
        let (part, name) = (self.place(text, link), self.of(link, kind)?);
        let whole = if text[part.clone()] == link.name { "" } else { "#" };
        // Tine's language writes a quote in a text twice, Logseq's puts a sign before it
        let [once, twice, slashed] = [name.replace('\'', "''"), name.replace('"', "\"\""), name.replace('"', "\\\"")];
        let ways = [
            name.clone(),
            once,
            twice,
            slashed,
            format!("\"{name}\""),
            format!("[[{name}]]"),
            format!("{whole}[[{name}]]"),
        ];
        let patches = ways.into_iter().map(|text| Patch { part: part.clone(), text });
        patches.into_iter().find(|patch| self.are_read(block, kind, links, std::slice::from_ref(patch)))
    }

    /// Do these make the text say the new names in their places, and nothing else otherwise?
    fn are_read(&self, block: &Block, kind: Kind, links: &[Link], patches: &[Patch]) -> bool {
        let mut new = block.text().to_owned();
        for patch in patches.iter().rev() {
            new.replace_range(patch.part.clone(), &patch.text);
        }
        let is_key = |l: &&Link| matches!(l.how, How::Key | How::QueryKey);
        let is_changed = |l: &Link| patches.iter().any(|p| p.part.start < l.at.end && l.at.start < p.part.end);
        let wanted = links.iter().map(|l| {
            let name = if is_changed(l) { self.of(l, kind) } else { None };
            (l.how, name.unwrap_or_else(|| l.name.clone()))
        });
        // no property begins to do something by its new name
        let leads = self.properties.leads_by_its_name(&PropertyName::of(&self.new));
        if !leads && links.iter().filter(is_key).any(is_changed) {
            return false;
        }
        self.links(&block.saying(new), kind).into_iter().map(|l| (l.how, l.name)).eq(wanted)
    }
}

/// Where the link closes whose name begins at `from`.
fn closing(name: &str, from: usize) -> Option<usize> {
    let (mut at, mut depth) = (from, 0);
    loop {
        match name.as_bytes().get(at..)? {
            [b'[', b'[', ..] => (at, depth) = (at + 2, depth + 1),
            [b']', b']', ..] if depth == 0 => return Some(at),
            [b']', b']', ..] => (at, depth) = (at + 2, depth - 1),
            [] => return None,
            _ => at += 1,
        }
    }
}
