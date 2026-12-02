//! The owner's constructors: which answer each builds from the lists it is given.
use std::path::PathBuf;
use tine_config::date::JournalDate;
use tine_config::Config;
use tine_names::{
    claims::ClaimLookup, resolve_name, NameRead, PageEntry, PageId, PageKind, Resolved,
};

struct EmptyNames;

impl NameRead for EmptyNames {
    fn name_bucket(&self, _: &ClaimLookup<'_>) -> Vec<PageEntry> {
        Vec::new()
    }

    fn both_name_buckets(&self, _: &str) -> Vec<PageEntry> {
        Vec::new()
    }
}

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
    let resolve = |name: &str, journal| resolve_name(&EmptyNames, &config, &format, name, journal);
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
