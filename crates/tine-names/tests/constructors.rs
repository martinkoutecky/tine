//! The owner's constructors: which answer each builds from the lists it is given.
use std::{path::PathBuf, sync::Arc};
use tine_config::date::JournalDate;
use tine_config::Config;
use tine_names::{
    page_key, Inventory, NameIndex, PageEntry, PageId, PageKind, RealPageOwners, Request,
    Resolved, ResolvedWire,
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
fn absent_proposes_the_day_file_or_the_page_file() {
    let config = Config::default();
    let format = config.journal_format();
    let day = JournalDate::from_ordinal(20261102);
    let stem = format.file_stem(day);
    let ext = config.preferred_format.ext();
    let claims = Inventory::empty(config.clone());
    let resolve = |request| claims.resolve(request).unwrap().into_answer();
    let absent = |r: Resolved| match r {
        Resolved::Absent { id, .. } => id.as_str().to_owned(),
        other => panic!("not absent: {other:?}"),
    };
    let day_file = format!("{}/{stem}.{ext}", config.journals_dir);
    assert_eq!(
        absent(Resolved::absent_day(&config, &format, day)),
        day_file
    );
    let title = format.title(day);
    assert_eq!(absent(resolve(Request::Name(&title))), day_file);
    assert_eq!(absent(resolve(Request::Day(day))), day_file);
    let page_file = format!("{}/notes.{ext}", config.pages_dir);
    assert_eq!(absent(resolve(Request::Name("notes"))), page_file);
    assert_eq!(absent(resolve(Request::Link("notes"))), page_file);
    assert_eq!(absent(Resolved::absent_page(&config, "notes")), page_file);
}

#[test]
fn held_journal_titles_keep_the_typed_day_or_non_date_claimant() {
    for (title_format, title, days, ordinary_collision, winner, expected) in [
        (
            "yyyy_dd_MM",
            "2026_09_11",
            [20260911, 20261109],
            true,
            Some(20260911),
            "journals/2026_09_11.md",
        ),
        (
            "yyyy_dd_MM",
            "2026-09-11",
            [20260911, 20261109],
            false,
            Some(20260911),
            "journals/2026_09_11.md",
        ),
        (
            "yyyy-MM",
            "2026-11",
            [20261109, 20261103],
            false,
            Some(20261103),
            "journals/2026_11_03.md",
        ),
        (
            "yyyy-MM",
            "2026-11",
            [20261109, 20261103],
            true,
            None,
            "pages/collision.md",
        ),
        (
            "yy-MM-dd",
            "26-11-02",
            [20261102, 19261102],
            false,
            Some(20261102),
            "journals/2026_11_02.md",
        ),
    ] {
        let mut config = Config::default();
        config.journal_file_name_format = Some("yyyy_MM_dd".into());
        config.journal_page_title_format = Some(title_format.into());
        let config = Arc::new(config);
        let format = Arc::new(config.journal_format());
        let mut buckets = tine_names::ClaimantMap::new();
        let mut paths = tine_names::ClaimantPaths::new();
        let mut claims = Vec::new();
        if ordinary_collision {
            let mut claim = entry(Some("pages/collision.md"), None);
            claim.name = title.into();
            claims.push(claim);
        }
        for day in days {
            let date = JournalDate::from_ordinal(day);
            let path = format!("journals/{}.md", format.file_stem(date));
            let mut claim = entry(Some(&path), Some(day));
            claim.name = format.title(date);
            claims.push(claim);
        }
        for mut claim in claims {
            claim.path = PathBuf::from(claim.rel_path_str());
            paths.insert(claim.path.clone(), (claim.kind, claim.name.clone()));
            let key = (claim.kind == PageKind::Journal, page_key(&claim.name));
            let mut bucket = buckets.get(&key).cloned().unwrap_or_default();
            bucket.push(claim);
            buckets.insert(key, bucket);
        }
        let inventory = Inventory::new(
            PathBuf::new(),
            config.clone(),
            format.clone(),
            Arc::new(buckets),
            Arc::new(paths),
            RealPageOwners::new(Arc::default(), &config.journals_dir),
            Default::default(),
            Arc::default(),
        );
        let held = inventory.resolve(Request::LegacyJournal(title)).unwrap();
        assert_eq!(
            held.opens().unwrap().as_str(),
            expected,
            "{title_format}: {title}"
        );
        assert_eq!(held.identity().day(), winner);

        let mut window = NameIndex::new(1);
        assert_eq!(
            window.load(inventory.snapshot(1, 0)),
            tine_names::Install::Applied
        );
        let ResolvedWire::Existing { id, day, .. } = window.resolve_legacy_journal(title) else {
            panic!("expected a claimant for {title}");
        };
        assert_eq!((id.as_str(), day), (expected, winner));
        assert_eq!(window.resolve(title), inventory.resolve_wire(title));

        if title_format == "yyyy_dd_MM" {
            let missing = inventory.resolve(Request::LegacyJournal("2026_11_09")).unwrap();
            assert_eq!(missing.identity().day(), Some(20261109));
            let missing = inventory.resolve(Request::LegacyJournal("2026_11_10")).unwrap();
            assert_eq!(missing.identity().day(), Some(20261110));
        }

        let held = inventory
            .resolve(Request::LegacyJournal("2026-11-10"))
            .unwrap();
        assert_eq!(held.identity().day(), Some(20261110));
        assert_eq!(held.proposal().unwrap().as_str(), "journals/2026_11_10.md");
    }
}
