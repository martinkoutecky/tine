//! Pure rename decision owner: what a rename makes of a name or link (T12), single-site spelling
//! and tag emission (T12, Q35), K33 header member union & alias release,
//! source selection (T1/K33), and rename/merge effect preview (T13).

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use tine_base::key_fold::page_key;
use tine_base::property_key::fold_property_key;
use tine_config::date::JournalFormat;

use crate::identity::{ancestors, persisted_page, PageId};
use crate::link::FileLink;
use crate::target::Inventory;

mod members;
mod query;
mod spelling;

pub use members::{merge_members, release_alias_line, AliasLineEdit, TagUnion};
#[cfg(test)]
pub(crate) use query::test_query_macros::TestQueryMacros;
pub use query::{QueryMacroPages, QueryMacros};
pub use spelling::{
    bracket_name, emit_tag, headline_tag_ok, markdown_page_link, member_spelling, propose,
    reads_reference, reference_spelling, retained_inner, FileLabel, ProposedEdit, QueryTokenEdit,
    SiteKind, SiteRefusal, SiteSpec, TagForm,
};
pub(crate) use spelling::{key_spelling, propose_query_macro};

/// What one rename makes of a written page name and of a link to a file: the
/// one answer the plan, the page writer, the read-back check and the settings
/// step ask. A name under the renamed one follows by its prefix and keeps the
/// rest as it is written; a day keeps its name (O1, O2); a link follows when
/// it leads to a file the rename moves.
#[derive(Clone, Debug, Default)]
pub struct RenameMap {
    /// `page_key(old)` to the new display name.
    pages: HashMap<String, String>,
    /// The same names as property keys.
    keys: HashMap<String, String>,
    /// Folded old graph path to new graph path.
    files: HashMap<String, String>,
    /// The last parts of those old paths, and the bytes each has before and
    /// from its last dot (a page file has an extension).
    leaves: HashSet<String>,
    dots: BTreeSet<(usize, usize)>,
    /// The graph paths of the files that stay beside one that moves, as they
    /// are spelled.
    staying: HashSet<String>,
    /// Names that stay with everything under them, as page and as property
    /// keys ([`Self::settle`]); empty for a rename that is being planned.
    settled: HashSet<String>,
    settled_keys: HashSet<String>,
    days: Option<JournalFormat>,
}

impl RenameMap {
    /// The map of `pairs` (old name, new name); no name that reads as a day
    /// under `days` is renamed.
    pub fn new<A: AsRef<str>, B: Into<String>>(
        pairs: impl IntoIterator<Item = (A, B)>,
        days: Option<&JournalFormat>,
    ) -> Self {
        let pages: HashMap<_, _> = pairs
            .into_iter()
            .map(|(old, new)| (page_key(old.as_ref()).into_string(), new.into()))
            .collect();
        let keys = (pages.iter())
            .map(|(old, to)| (fold_property_key(old), to.clone()))
            .collect();
        Self {
            pages,
            keys,
            files: HashMap::new(),
            leaves: HashSet::new(),
            dots: BTreeSet::new(),
            staying: HashSet::new(),
            settled: HashSet::new(),
            settled_keys: HashSet::new(),
            days: days.cloned(),
        }
    }

    /// The files that stay (graph paths), once every move is known. Each keeps
    /// the links that are exactly its path; only a file that spells the name
    /// of one that moves can be read for it too, so only those are held.
    pub fn list_files<'a>(&mut self, files: impl Iterator<Item = &'a str>) {
        let near = files.filter(|file| self.spells_file(file));
        self.staying = near.map(str::to_owned).collect();
    }

    /// For a text the rename's plan did not read, once the rename is done:
    /// `now` are the pages that exist (name, graph path). A link to one of
    /// them, or to a name the rename itself gave, means that page and stays,
    /// and so does every name under it. O(pages).
    pub fn settle(&mut self, now: &[(String, String)]) {
        self.list_files(now.iter().map(|(_, file)| file.as_str()));
        let names = now.iter().map(|(name, _)| name);
        let settled: HashSet<_> = (names.filter(|name| self.map_name(name).is_some()))
            .chain(self.pages.values())
            .map(|name| page_key(name).into_string())
            .collect();
        self.settled_keys = settled.iter().map(|name| fold_property_key(name)).collect();
        self.settled = settled;
    }

    /// Links to `from` lead to `to` after the rename (graph paths).
    pub fn move_file(&mut self, from: &str, to: &str) {
        let old = page_key(from).into_string();
        let leaf = old.rsplit('/').next().unwrap_or(&old);
        let dot = leaf.rfind('.').unwrap_or(0);
        self.dots.insert((dot, leaf.len() - dot));
        self.leaves.insert(leaf.to_owned());
        self.files.insert(old, to.to_owned());
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// The folded names the map renames.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.pages.keys().map(String::as_str)
    }

    /// Links to the file `name` would have, while no file claims it and no
    /// listed file already holds that path, lead to `to`, or else to the file
    /// `image` would have.
    pub fn move_unwritten(
        &mut self,
        name: &str,
        image: &str,
        to: Option<&PageId>,
        config: &tine_config::Config,
        listed: impl Fn(&str) -> bool,
    ) {
        for ext in ["md", "org"] {
            let file = |name| {
                let stem = crate::encode_page_name(name, config.file_name_format);
                format!("{}/{stem}.{ext}", config.pages_dir)
            };
            let old = file(name);
            // Another page's file at that path stays, and links to it with it.
            if listed(&old) {
                continue;
            }
            let new = to.map_or_else(|| file(image), |to| to.as_str().to_owned());
            self.move_file(&old, &new);
        }
    }

    /// Whether `raw` spells the name of a file links to which follow, as it is
    /// or percent-encoded. No parse; per dot of the text one lookup for each
    /// length the files' names have, however many files move.
    pub fn spells_file(&self, raw: &str) -> bool {
        let spells = |raw: &str| {
            let folded = page_key(raw);
            let text = folded.as_str();
            memchr::memchr_iter(b'.', text.as_bytes()).any(|dot| {
                self.dots.iter().any(|&(before, after)| {
                    (text.get(dot.wrapping_sub(before)..dot + after))
                        .is_some_and(|leaf| self.leaves.contains(leaf))
                })
            })
        };
        spells(raw) || raw.contains('%') && spells(&crate::link::percent_decode(raw))
    }

    pub fn days(&self) -> Option<&JournalFormat> {
        self.days.as_ref()
    }

    /// Map `name` (exact or namespace prefix) without the day pin.
    pub fn map_name(&self, name: &str) -> Option<Cow<'_, str>> {
        map_page_name(name, &self.pages, &self.settled)
    }

    /// Map one site `name`, keeping any day spelling pinned (O2).
    pub fn map_site(&self, name: &str) -> Option<Cow<'_, str>> {
        self.pin(name, || self.map_name(name))
    }

    /// What replaces the start of `name`, and how many of its bytes; `None`
    /// when `name` is unmapped or a day (titles and retained inner sites).
    pub fn map_prefix(&self, name: &str) -> Option<(&str, usize)> {
        self.pin(name, || map_destination(name, &self.pages, &self.settled))
    }

    /// Map a property key site (property-key fold boundary, day-pinned).
    pub fn map_property_key(&self, name: &str) -> Option<Cow<'_, str>> {
        self.pin(name, || {
            let key = fold_property_key(page_key(name).as_str());
            map_page_name(&key, &self.keys, &self.settled_keys)
        })
    }

    /// The new destination of a link to a file the rename moves; `None` for
    /// any other link.
    pub fn map_link(&self, link: &FileLink) -> Option<Result<String, SiteRefusal>> {
        link.follow(&self.files, &self.staying)
            .map(|to| to.ok_or(SiteRefusal::NativeSpelling))
    }

    fn pin<T>(&self, name: &str, rename: impl FnOnce() -> Option<T>) -> Option<T> {
        rename().filter(|_| {
            self.days
                .as_ref()
                .is_none_or(|days| days.parse_written(name).is_none())
        })
    }
}

fn map_page_name<'a>(
    name: &str,
    pages: &'a HashMap<String, String>,
    settled: &HashSet<String>,
) -> Option<Cow<'a, str>> {
    map_destination(name, pages, settled).map(|(to, prefix)| {
        if prefix == name.len() {
            Cow::Borrowed(to)
        } else {
            Cow::Owned(format!("{to}{}", &name[prefix..]))
        }
    })
}

fn map_destination<'a>(
    name: &str,
    pages: &'a HashMap<String, String>,
    settled: &HashSet<String>,
) -> Option<(&'a str, usize)> {
    let stays = |name: &str| settled.contains(page_key(name).as_str());
    if !settled.is_empty() && (stays(name) || ancestors(name).any(stays)) {
        return None;
    }
    if let Some(to) = pages.get(page_key(name).as_str()) {
        return Some((to.as_str(), name.len()));
    }
    ancestors(name)
        .filter(|prefix| prefix.len() < name.len())
        .filter_map(|prefix| pages.get(page_key(prefix).as_str()).map(|to| (prefix, to)))
        .last()
        .map(|(prefix, to)| (to.as_str(), prefix.len()))
}

/// Single owner for selecting a rename or offer's physical source file from
/// [`Inventory`] and validating it against `expected_path` (T1, K33).
pub fn select_source(
    inventory: &Inventory<'_>,
    old: &str,
    expected_path: Option<&str>,
) -> Result<Option<PageId>, crate::target::Refusal> {
    let ids = inventory.resolve(&persisted_page(old)).all_claimants();
    crate::target::validate_claimants(&ids, expected_path)?;
    Ok(ids.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rename asks every text with a link; the work of one ask must not
    /// grow with the files that move, and the answer is that of a search of
    /// the text for each name.
    #[test]
    fn a_text_is_asked_once_for_all_moved_files() {
        let mut map = RenameMap::new([("Old", "New")], None);
        for n in 1000..3000 {
            map.move_file(&format!("pages/Old%2FPage {n}.md"), "pages/New.md");
        }
        assert_eq!((map.leaves.len(), map.dots.len()), (2000, 1));
        for name in ["Žluť.org", "a.b.md", "x.markdown", "İ ß.md"] {
            map.move_file(&format!("pages/{name}"), "pages/New.md");
        }
        assert_eq!(map.dots.len(), 5);
        let files: Vec<_> = (0..9000)
            .map(|n| format!("pages/Old%2FPage {n}.md"))
            .collect();
        map.list_files(files.iter().map(String::as_str));
        assert_eq!(
            map.staying.len(),
            2000,
            "a plan holds the paths beside a moved one"
        );
        let mut map = RenameMap::new([("Old", "New")], None);
        for name in [
            "Old%2FPage 1000.md",
            "Old%2FPage 1500.md",
            "Old%2FPage 2999.md",
            "Žluť.org",
            "a.b.md",
            "x.markdown",
            "İ ß.md",
        ] {
            map.move_file(&format!("pages/{name}"), "pages/New.md");
        }
        let search = |raw: &str| {
            let folded = page_key(raw);
            map.leaves
                .iter()
                .any(|leaf| folded.as_str().contains(leaf.as_str()))
        };
        let parts = [
            "old%2fpage 1500.md",
            "Old%2FPage 2999.MD",
            "Old/Page 1000.md",
            "page 1500.md",
            ".md",
            ".",
            "..",
            "ž",
            "%2F",
            "ŽLUŤ.org",
            "%C5%BDlu%C5%A5.org",
            "žluť",
            ".org",
            "a.b.md",
            "a.b",
            "a.",
            "b.md",
            "x.markdown",
            "x.mark",
            "İ ß.md",
            "i\u{307} ß.md",
            "](",
            ")",
            " ",
            "\n",
            "Old%252FPage 1500.md",
            "%",
            "{{",
            "|",
        ];
        let (mut seed, mut found) = (20261222u64, 0);
        for _ in 0..4_000 {
            let mut raw = String::new();
            for _ in 0..seed % 7 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                raw.push_str(parts[(seed >> 33) as usize % parts.len()]);
            }
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed ^= seed >> 29;
            let want = search(&raw) || search(&crate::link::percent_decode(&raw));
            assert_eq!(map.spells_file(&raw), want, "{raw:?}");
            found += usize::from(want);
        }
        assert!((800..3_600).contains(&found), "{found}");
    }

    /// A text the plan did not read, after Old became Old/B and Old/C D was
    /// made again: names and files that are pages now, or the rename's own
    /// result, stay with all under them; the rest still follows.
    #[test]
    fn a_settled_rename_keeps_links_to_pages_that_exist_now() {
        let mut map = RenameMap::new([("Old", "Old/B")], None);
        map.move_file("pages/Old.md", "pages/Old%2FB.md");
        map.move_file("pages/Old%2FC D.md", "pages/Old%2FB%2FC D.md");
        let page = |name: &str, file: &str| (name.to_owned(), file.to_owned());
        map.settle(&[
            page("Old/B", "pages/Old%2FB.md"),
            page("old/c d", "pages/Old%2FC D.md"),
            page("Else", "pages/Else.md"),
        ]);
        for stays in ["Old/B", "old/b", "Old/B/X", "Old/C D", "Old/C D/X", "Else"] {
            assert_eq!(map.map_site(stays), None, "{stays}");
            assert_eq!(map.map_prefix(stays), None, "{stays}");
            assert_eq!(map.map_property_key(stays), None, "{stays}");
        }
        assert_eq!(map.map_property_key("old/c-d"), None);
        assert_eq!(map.map_site("Old").as_deref(), Some("Old/B"));
        assert_eq!(map.map_site("Old/C").as_deref(), Some("Old/B/C"));
        assert_eq!(map.map_property_key("old").as_deref(), Some("Old/B"));
        assert!(map.staying.contains("pages/Old%2FC D.md"));
        assert!(!map.staying.contains("pages/Old.md"));
    }

    /// D-20261220-QA6 IM4: a rename writes a property key only where Logseq's
    /// parser reads it back as one, as adding a property row already requires.
    #[test]
    fn a_property_key_rename_writes_only_keys_logseq_reads_back() {
        for (to, org, want) in [
            ("New Name", false, Some("new-name")),
            ("End", false, Some("end")),
            ("End", true, None),
            ("a(b", false, None),
            ("x,y", true, None),
            ("#x", false, None),
            ("a:b", false, None),
        ] {
            let site = SiteSpec::new(
                SiteKind::PropertyKey,
                "old",
                0..3,
                org,
                "explicit_property_key",
            );
            let got = propose(&site, to).map(|edit| edit.replacement);
            assert_eq!(got.ok().as_deref(), want, "{to:?} org={org}");
        }
    }

    #[test]
    fn substitution_maps_exact_namespace_and_pins_days() {
        let days = JournalFormat::default();
        let subst = RenameMap::new([("Old", "New")], Some(&days));
        assert_eq!(subst.map_site("Old").as_deref(), Some("New"));
        assert_eq!(subst.map_site("old/Child").as_deref(), Some("New/Child"));
        assert_eq!(subst.map_prefix("old/Child"), Some(("New", 3)));

        // Day spelling stays pinned even when a page key folds to it.
        let day_subst = RenameMap::new([("2026 10 26", "New")], Some(&days));
        assert_eq!(day_subst.map_site("2026 10 26").as_deref(), Some("New"));
        assert_eq!(day_subst.map_property_key("2026-10-26"), None);
    }

    #[test]
    fn a_renamed_tag_is_bare_when_the_parser_reads_it_whole() {
        use tine_text::tags::tag_for;
        for name in [
            "c++",
            "C&C",
            "a@b",
            "\u{1f4da}Books",
            "a/b_c.d-e",
            "\u{10d}e\u{161}tina",
        ] {
            assert_eq!(tag_for(name), format!("#{name}"));
            assert_eq!(emit_tag(name, TagForm::Bare, false), Some(tag_for(name)));
        }
        for name in [
            "",
            "a b",
            "a\u{3000}b",
            "a[b",
            "a]",
            "+TITLE",
            "a,b",
            "c#",
            "why?",
            "v1.",
            "v1;",
            "a\u{1a}b",
        ] {
            assert_eq!(tag_for(name), format!("#[[{name}]]"));
        }
    }

    #[test]
    fn emit_tag_preserves_bracketed_and_promotes_when_needed() {
        assert_eq!(
            emit_tag("Simple", TagForm::Bare, false).as_deref(),
            Some("#Simple")
        );
        assert_eq!(
            emit_tag("Simple", TagForm::Bracketed, false).as_deref(),
            Some("#[[Simple]]")
        );
        assert_eq!(
            emit_tag("Two Words", TagForm::Bare, false).as_deref(),
            Some("#[[Two Words]]")
        );
        assert_eq!(TagForm::of_native("#[[Old]]"), TagForm::Bracketed);
        assert_eq!(TagForm::of_native("#Old"), TagForm::Bare);
        assert_eq!(TagForm::of_native("Old"), TagForm::OrgHeadline);
    }
}
