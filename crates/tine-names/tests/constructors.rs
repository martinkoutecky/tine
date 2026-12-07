//! The owner's constructors: which answer each builds from the lists it is given.
use std::path::PathBuf;
use tine_config::date::JournalDate;
use tine_config::Config;
use tine_names::{
    IndexedEntries, Inventory, NameClaims, PageEntry, PageId, PageKind, Request, Resolved,
};

fn entry(path: Option<&str>, date_key: Option<i64>) -> PageEntry {
    PageEntry {
        name: "x".into(),
        kind: if date_key.is_some() {
            PageKind::Journal
        } else {
            PageKind::Page
        },
        date_key,
        rel_path: path.map(|p| PageId::from(p.to_owned())),
        path: PathBuf::new(),
    }
}

fn ids(paths: &[&str]) -> Vec<PageId> {
    paths
        .iter()
        .map(|p| PageId::from((*p).to_owned()))
        .collect()
}

#[test]
fn claimed_takes_the_least_claimant_and_drops_every_copy_of_it() {
    let entries = [
        entry(Some("pages/b.md"), None),
        entry(Some("pages/a.md"), None),
        entry(Some("pages/a.md"), None),
        entry(Some("pages/c.md"), None),
    ];
    let Some(Resolved::Existing { id, others, .. }) = Resolved::claimed("journals", &entries)
    else {
        panic!("a claimant with a path claims the name");
    };
    assert_eq!(id.as_str(), "pages/a.md");
    assert_eq!(others, ids(&["pages/b.md", "pages/c.md"]));
}

#[test]
fn claimed_ranks_an_ordinary_claim_then_the_journals_directory_then_the_path() {
    let entries = [
        entry(Some("journals/2026_11_02.md"), Some(20261102)),
        entry(Some("pages/2026_11_02.md"), Some(20261102)),
    ];
    let found = Resolved::claimed("journals", &entries).unwrap();
    assert_eq!(
        found.page_owner().unwrap().as_str(),
        "journals/2026_11_02.md"
    );
    let entries = [
        entry(Some("journals/x.md"), Some(20261102)),
        entry(Some("pages/z.md"), None),
    ];
    let found = Resolved::claimed("journals", &entries).unwrap();
    assert_eq!(found.page_owner().unwrap().as_str(), "pages/z.md");
}

#[test]
fn claimed_uses_configured_journal_membership_for_the_winner() {
    let other = "a/2026_11_02.md";
    let day = Some(20261102);
    for (directory, path, winner) in [
        ("x", "x/2026_11_02.md", "x/2026_11_02.md"),
        ("x/", "x/2026_11_02.md", "x/2026_11_02.md"),
        ("x//", "x/2026_11_02.md", other),
        ("x//", "x///2026_11_02.md", "x///2026_11_02.md"),
        ("x/.", "x/2026_11_02.md", other),
        ("x.md", "x.md", "x.md"),
    ] {
        let entries = [entry(Some(path), day), entry(Some(other), day)];
        let found = Resolved::claimed(directory, &entries).unwrap();
        assert_eq!(
            found.page_owner().unwrap().as_str(),
            winner,
            "{directory:?}"
        );
    }
}

#[test]
fn claimed_is_none_without_entries_or_when_the_least_has_no_path() {
    assert_eq!(Resolved::claimed("journals", &[]), None);
    let entries = [entry(None, None), entry(Some("pages/a.md"), None)];
    assert_eq!(Resolved::claimed("journals", &entries), None);
}

#[test]
fn declared_puts_the_least_path_first_and_is_none_when_empty() {
    assert_eq!(Resolved::declared(Vec::new()), None);
    let Some(Resolved::Alias { owners, .. }) =
        Resolved::declared(ids(&["pages/b.md", "pages/a.md"]))
    else {
        panic!("a declarer declares the name");
    };
    assert_eq!(owners, ids(&["pages/a.md", "pages/b.md"]));
}

#[test]
fn absent_proposes_the_day_file_the_journal_file_or_the_page_file() {
    let config = Config::default();
    let format = config.journal_format();
    let day = JournalDate::from_ordinal(20261102);
    let stem = format.file_stem(day);
    let ext = config.preferred_format.ext();
    let claims = NameClaims::empty(config.clone());
    let inventory = Inventory::Captured(&claims, None);
    let resolve = |name: &str, journal| {
        let kind = if journal {
            PageKind::Journal
        } else {
            PageKind::Page
        };
        inventory
            .resolve(Request::legacy(name, kind))
            .into_named()
            .unwrap()
            .0
    };
    let absent = |r: Resolved| match r {
        Resolved::Absent { id, .. } => id.as_str().to_owned(),
        other => panic!("not absent: {other:?}"),
    };
    let day_file = format!("{}/{stem}.{ext}", config.journals_dir);
    assert_eq!(
        absent(Resolved::absent_day(&config, &format, day)),
        day_file
    );
    assert_eq!(absent(resolve(&format.title(day), false)), day_file);
    assert_eq!(
        absent(resolve("notes", true)),
        format!("{}/notes.{ext}", config.journals_dir)
    );
    let page_file = format!("{}/notes.{ext}", config.pages_dir);
    assert_eq!(absent(resolve("notes", false)), page_file);
    assert_eq!(absent(Resolved::absent_page(&config, "notes")), page_file);
}

#[test]
fn day_uses_one_index_visit_and_keeps_the_borrowed_winner() {
    use std::cell::Cell;

    struct Index {
        day_reads: Cell<usize>,
        winner: PageEntry,
    }

    impl IndexedEntries for Index {
        fn by_day(&self, day: i64) -> Option<&PageEntry> {
            self.day_reads.set(self.day_reads.get() + 1);
            (self.winner.date_key == Some(day)).then_some(&self.winner)
        }

        fn by_file(&self, _: &PageId) -> Option<&PageEntry> {
            panic!("day requests never read the file index");
        }
    }

    let day = 20261102;
    let rows = Index {
        day_reads: Cell::new(0),
        winner: entry(Some("journals/2026_11_02.md"), Some(day)),
    };
    let claims = NameClaims::empty(Config::default());
    let inventory = Inventory::Captured(&claims, Some(&rows));
    let target = inventory.resolve(Request::Day(day));
    assert!(std::ptr::eq(target.entry().unwrap(), &rows.winner,));
    assert!(target.day_proposal().is_none());
    assert_eq!(rows.day_reads.get(), 1);

    let absent = inventory.resolve(Request::Day(day + 1));
    assert!(absent.entry().is_none());
    assert_eq!(
        absent.day_proposal().unwrap().as_str(),
        "journals/2026_11_03.md"
    );
    assert_eq!(rows.day_reads.get(), 2);
}
