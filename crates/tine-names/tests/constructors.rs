//! The owner's sealed constructors and resolution rules: which answer each
//! builds from the immutable claims and indexed entries it is given.
use std::path::PathBuf;
use std::sync::Arc;
use tine_config::Config;
use tine_names::{
    ancestors, collision_paths, day, page_key, persisted, propose, written, AliasClaims, Claims,
    Day, Deletion, HighlightName, IndexedEntries, Inventory, Listing, Operation, PageEntry, PageId,
    PageKind, PhysicalClaims, ProposalOp, PublishedSet, RealPageNames, RealPageOwners, Refusal,
};

fn entry(name: &str, path: Option<&str>, date_key: Option<i64>) -> PageEntry {
    PageEntry {
        name: name.into(),
        kind: if date_key.is_some() {
            PageKind::Journal
        } else {
            PageKind::Page
        },
        date_key,
        rel_path: path.map(|p| PageId::from(p.to_owned())),
        path: path.map(PathBuf::from).unwrap_or_default(),
    }
}

fn ids(paths: &[&str]) -> Vec<PageId> {
    paths
        .iter()
        .map(|p| PageId::from((*p).to_owned()))
        .collect()
}

fn claims_for(config: Config, entries: &[PageEntry], aliases: AliasClaims) -> Claims {
    let format = Arc::new(config.journal_format());
    let physical = Arc::new(PhysicalClaims::build(&config.journals_dir, entries));
    let real_names = RealPageOwners::new(Arc::new(RealPageNames::new()), &config.journals_dir);
    Claims::new(
        PathBuf::new(),
        Arc::new(config),
        format,
        physical,
        real_names,
        aliases,
        Arc::default(),
    )
}

#[test]
fn claimed_takes_the_least_claimant_and_drops_every_copy_of_it() {
    let entries = [
        entry("x", Some("pages/b.md"), None),
        entry("x", Some("pages/a.md"), None),
        entry("x", Some("pages/a.md"), None),
        entry("x", Some("pages/c.md"), None),
    ];
    let claims = claims_for(Config::default(), &entries, AliasClaims::default());
    let inventory = Inventory::new(&claims);
    let target = inventory.resolve(&written("x"));
    assert_eq!(target.claimant().unwrap().as_str(), "pages/a.md");
    assert_eq!(
        target.alternates(),
        ids(&["pages/b.md", "pages/c.md"]).as_slice()
    );
}

#[test]
fn claimed_ranks_an_ordinary_claim_then_the_journals_directory_then_the_path() {
    let entries = [
        entry(
            "Nov 2nd, 2026",
            Some("journals/2026_11_02.md"),
            Some(20261102),
        ),
        entry("Nov 2nd, 2026", Some("pages/2026_11_02.md"), Some(20261102)),
    ];
    let claims = claims_for(Config::default(), &entries, AliasClaims::default());
    let inventory = Inventory::new(&claims);
    let target = inventory.resolve(&day(Day::from_ordinal(20261102).unwrap()));
    assert_eq!(target.file().unwrap().as_str(), "journals/2026_11_02.md");

    let entries = [
        entry("x", Some("journals/x.md"), Some(20261102)),
        entry("x", Some("pages/z.md"), None),
    ];
    let claims = claims_for(Config::default(), &entries, AliasClaims::default());
    let inventory = Inventory::new(&claims);
    let target = inventory.resolve(&persisted("x", PageKind::Journal));
    assert_eq!(target.file().unwrap().as_str(), "pages/z.md");
}

#[test]
fn claimed_uses_configured_journal_membership_for_the_winner() {
    let other = "a/2026_11_02.md";
    let ordinal = Some(20261102);
    for (directory, path, winner) in [
        ("x", "x/2026_11_02.md", "x/2026_11_02.md"),
        ("x/", "x/2026_11_02.md", "x/2026_11_02.md"),
        ("x//", "x/2026_11_02.md", "x/2026_11_02.md"),
        ("x/.", "x/2026_11_02.md", "x/2026_11_02.md"),
        ("y", "x/2026_11_02.md", other),
        ("x.md", "x.md", "x.md"),
    ] {
        // As a graph's config arrives: the setting is cleaned when it is read.
        let config = Config::parse(&format!("{{:journals-directory {directory:?}}}"));
        let entries = [
            entry("Nov 2nd, 2026", Some(path), ordinal),
            entry("Nov 2nd, 2026", Some(other), ordinal),
        ];
        let claims = claims_for(config, &entries, AliasClaims::default());
        let inventory = Inventory::new(&claims);
        let target = inventory.resolve(&day(Day::from_ordinal(20261102).unwrap()));
        assert_eq!(target.file().unwrap().as_str(), winner, "{directory:?}");
    }
}

#[test]
fn claimed_is_absent_without_entries_or_when_entries_have_no_path() {
    let config = Config::default();
    let empty = claims_for(config.clone(), &[], AliasClaims::default());
    assert!(Inventory::new(&empty).resolve(&written("x")).is_absent());

    let no_path = claims_for(config, &[entry("x", None, None)], AliasClaims::default());
    assert!(Inventory::new(&no_path).resolve(&written("x")).is_absent());
}

#[test]
fn declared_puts_the_least_path_first_and_is_absent_when_empty() {
    let config = Config::default();
    let empty = claims_for(config.clone(), &[], AliasClaims::default());
    assert!(Inventory::new(&empty)
        .resolve(&written("alias-name"))
        .is_absent());

    let mut aliases = AliasClaims::default();
    aliases.apply_owner(
        "alias-name",
        std::path::Path::new("pages/b.md"),
        "pages/b.md",
        true,
    );
    aliases.apply_owner(
        "alias-name",
        std::path::Path::new("pages/a.md"),
        "pages/a.md",
        true,
    );
    let claims = claims_for(config, &[], aliases);
    let target = Inventory::new(&claims).resolve(&written("alias-name"));
    assert!(target.is_alias());
    assert_eq!(
        target.alias_owners(),
        ids(&["pages/a.md", "pages/b.md"]).as_slice()
    );
}

#[test]
fn absent_proposes_the_day_file_the_journal_file_or_the_page_file() {
    let config = Config::default();
    let format = config.journal_format();
    let d = Day::from_ordinal(20261102).unwrap();
    let stem = format.file_stem(d.date());
    let ext = config.preferred_format.ext();
    let claims = claims_for(config.clone(), &[], AliasClaims::default());
    let inventory = Inventory::new(&claims);
    let day_file = format!("{}/{stem}.{ext}", config.journals_dir);
    assert_eq!(
        propose(&config, &format, ProposalOp::Day(d))
            .path()
            .as_str(),
        day_file
    );
    assert_eq!(
        inventory
            .resolve(&persisted(&format.title(d.date()), PageKind::Page))
            .proposal()
            .unwrap()
            .path()
            .as_str(),
        day_file
    );
    assert_eq!(
        inventory
            .resolve(&persisted("notes", PageKind::Journal))
            .proposal()
            .unwrap()
            .path()
            .as_str(),
        format!("{}/notes.{ext}", config.journals_dir)
    );
    let page_file = format!("{}/notes.{ext}", config.pages_dir);
    assert_eq!(
        inventory
            .resolve(&persisted("notes", PageKind::Page))
            .proposal()
            .unwrap()
            .path()
            .as_str(),
        page_file
    );
    assert_eq!(
        propose(&config, &format, ProposalOp::Page("notes"))
            .path()
            .as_str(),
        page_file
    );
}

#[test]
fn day_uses_one_index_visit_and_keeps_the_borrowed_winner() {
    use std::cell::Cell;

    struct Index {
        day_reads: Cell<usize>,
        winner: PageEntry,
    }

    impl IndexedEntries for Index {
        fn by_day(&self, d: Day) -> Option<&PageEntry> {
            self.day_reads.set(self.day_reads.get() + 1);
            (self.winner.date_key == Some(d.ordinal())).then_some(&self.winner)
        }

        fn by_file(&self, _: &PageId) -> Option<&PageEntry> {
            panic!("day requests never read the file index");
        }
    }

    let d = Day::from_ordinal(20261102).unwrap();
    let rows = Index {
        day_reads: Cell::new(0),
        winner: entry(
            "Nov 2nd, 2026",
            Some("journals/2026_11_02.md"),
            Some(d.ordinal()),
        ),
    };
    let claims = claims_for(Config::default(), &[], AliasClaims::default());
    let inventory = Inventory::with_indexed(&claims, &rows);
    let target = inventory.resolve(&day(d));
    assert_eq!(
        target.claimant().map(PageId::as_str),
        Some("journals/2026_11_02.md")
    );
    assert!(target.proposal().is_none());
    assert_eq!(rows.day_reads.get(), 1);

    let next_day = Day::from_ordinal(20261103).unwrap();
    let absent = inventory.resolve(&day(next_day));
    assert!(absent.claimant().is_none());
    assert_eq!(
        absent.proposal().unwrap().path().as_str(),
        "journals/2026_11_03.md"
    );
    assert_eq!(rows.day_reads.get(), 2);
}

#[test]
fn day_validation_and_sealed_helpers_enforce_invariants() {
    assert!(Day::from_ordinal(20260229).is_err());
    assert!(Day::from_ordinal(0).is_err());
    assert!(Day::from_ordinal(20240229).is_ok());

    let hls = HighlightName::from_asset("paper_1");
    assert_eq!(hls.as_str(), "hls__paper_1");
    assert_eq!(
        HighlightName::parse("hls__paper_1").unwrap().asset(),
        "paper_1"
    );
    assert!(HighlightName::parse("regular").is_none());

    assert_eq!(ancestors("a/b/c").collect::<Vec<_>>(), vec!["a", "a/b"]);
    assert!(ancestors("single").next().is_none());

    let config = Arc::new(Config::default());
    let format = config.journal_format();
    let collisions: Vec<_> = collision_paths(&PageId::from("pages/Alpha.md")).collect();
    assert!(collisions.iter().any(|p| p.as_str() == "pages/Alpha.org"));

    let alpha_entries = vec![entry("Alpha", Some("pages/Alpha.md"), None)];
    let get_config = || Arc::clone(&config);
    let discover = |name: &str, kind: PageKind| {
        if name.eq_ignore_ascii_case("Alpha") && kind == PageKind::Page {
            alpha_entries.clone()
        } else {
            Vec::new()
        }
    };
    let listing = Listing::new(&format, &get_config, &discover);
    let probe = listing.probe(&written("Alpha"));
    assert_eq!(probe.file().unwrap().as_str(), "pages/Alpha.md");

    // Deletion & Operation refusal on ambiguous claimants.
    let dup = [
        entry("Dup", Some("pages/Dup.md"), None),
        entry("Dup", Some("pages/Dup.org"), None),
    ];
    let claims = claims_for((*config).clone(), &dup, AliasClaims::default());
    let inv = Inventory::new(&claims);
    assert!(matches!(
        inv.deletion(&Deletion::ConfirmedPage {
            name: "Dup",
            expected_path: None,
        }),
        Err(Refusal::AmbiguousClaimants(_))
    ));
    assert!(matches!(
        inv.destination(&Operation::RenameSource {
            name: "Dup",
            expected_path: None,
        }),
        Err(Refusal::AmbiguousClaimants(_))
    ));
    assert!(matches!(
        inv.destination(&Operation::CliWrite { name: "Dup" }),
        Err(Refusal::AmbiguousClaimants(_))
    ));

    // PublishedSet enforces closed allow-set by PageKey and file path.
    let published = PublishedSet::from_allowed([(
        page_key("Alpha"),
        PageId::from("pages/Alpha.md"),
        "alpha.html".to_owned(),
    )]);
    assert_eq!(published.slug("alpha"), Some("alpha.html"));
    assert!(published.allows_page("ALPHA"));
    assert!(!published.allows_page("Beta"));
    assert!(published.allows_file("Alpha", "pages/Alpha.md"));
    assert!(!published.allows_file("Alpha", "pages/Beta.md"));
}

#[test]
fn ordinary_trailing_slash_collision_keeps_one_resolve_answer_for_journal_and_rows() {
    let day_ord = 20261109;
    let journal_md = entry(
        "Nov 9th, 2026",
        Some("journals/2026_11_09.md"),
        Some(day_ord),
    );
    let journal_org = entry(
        "Nov 9th, 2026",
        Some("journals/2026_11_09.org"),
        Some(day_ord),
    );
    let collision = entry("Nov 9th, 2026/", Some("pages/Collision.md"), None);
    let child = entry(
        "Nov 9th, 2026/Child",
        Some("pages/Nov 9th, 2026%2FChild.md"),
        None,
    );
    let entries = [
        journal_md.clone(),
        journal_org.clone(),
        collision.clone(),
        child.clone(),
    ];
    let claims = claims_for(Config::default(), &entries, AliasClaims::default());
    let inv = Inventory::new(&claims);

    for spelling in [
        "Nov 9th, 2026",
        "Nov 9th, 2026/",
        "nov 9th, 2026",
        "2026-11-09",
    ] {
        let target = inv.resolve(&written(spelling));
        assert_eq!(
            target.claimant().map(PageId::as_str),
            Some("journals/2026_11_09.md"),
            "{spelling}"
        );
        let dest = inv.link_destination(spelling);
        assert_eq!(dest.name, "Nov 9th, 2026", "{spelling}");
        assert!(dest.is_journal, "{spelling}");
    }

    let journal_row = inv.full_row(tine_names::Subject::ClaimedSpelling {
        spelling: "Nov 9th, 2026",
        entry: &journal_md,
    });
    assert!(journal_row.is_journal);
    assert_eq!(
        journal_row.target.claimant().map(PageId::as_str),
        Some("journals/2026_11_09.md")
    );
    assert_eq!(
        journal_row
            .target
            .alternates()
            .iter()
            .map(PageId::as_str)
            .collect::<Vec<_>>(),
        ["journals/2026_11_09.org"]
    );
    assert!(journal_row.link.is_none());

    let collision_row = inv.full_row(tine_names::Subject::ClaimedSpelling {
        spelling: "Nov 9th, 2026/",
        entry: &collision,
    });
    assert!(!collision_row.is_journal);
    assert_eq!(
        collision_row.target.claimant().map(PageId::as_str),
        Some("pages/Collision.md")
    );
    assert!(collision_row.target.alternates().is_empty());
    let redirect = collision_row
        .link
        .as_ref()
        .expect("written link redirects to day");
    assert_eq!(redirect.name, "Nov 9th, 2026");
    assert!(redirect.is_journal);

    let child_row = inv.full_row(tine_names::Subject::ClaimedSpelling {
        spelling: "Nov 9th, 2026/Child",
        entry: &child,
    });
    let parent = child_row
        .parent
        .as_ref()
        .expect("child attaches under journal");
    assert_eq!(parent.name, "Nov 9th, 2026");
    assert!(parent.is_journal);
}

#[test]
fn rows_name_the_page_a_stored_route_opens_only_when_a_link_opens_another() {
    let date = Some(2026_11_04);
    let entries = [
        entry("Twin", Some("pages/a.md"), None),
        entry("twin", Some("pages/b.md"), None),
        entry("low", Some("pages/c.md"), None),
        entry("Low", Some("pages/d.md"), None),
        entry("2026_11_04", Some("pages/2026_11_04.md"), None),
        entry("Nov 4th, 2026", Some("journals/2026_11_04.md"), date),
    ];
    let claims = claims_for(Config::default(), &entries, AliasClaims::default());
    let inv = Inventory::new(&claims);
    let opens = |entry: &PageEntry| {
        let row = inv.full_row(tine_names::Subject::ClaimedSpelling {
            spelling: &entry.name,
            entry,
        });
        let pair = |to: tine_names::LinkDestination| (to.name, to.is_journal);
        (row.link.map(pair), row.persisted.map(pair))
    };
    let to = |name: &str, is_journal| Some((name.to_owned(), is_journal));

    assert_eq!(opens(&entries[0]), (None, None));
    assert_eq!(opens(&entries[1]), (None, to("Twin", false)));
    assert_eq!(opens(&entries[2]), (None, None));
    assert_eq!(opens(&entries[3]), (None, to("low", false)));
    let dated = (to("Nov 4th, 2026", true), to("2026_11_04", false));
    assert_eq!(opens(&entries[4]), dated);
    assert_eq!(opens(&entries[5]), (None, None));
}

/// A name that reads as a date opens the day under either kind, also when an
/// ordinary page has the same name; a plain name opens as a page only.
#[test]
fn a_persisted_name_is_read_by_its_stated_kind() {
    let entries = [
        entry(
            "Nov 2nd, 2026",
            Some("journals/2026_11_02.md"),
            Some(20261102),
        ),
        entry("Nov 2nd, 2026", Some("pages/Nov 2nd, 2026.md"), None),
        entry("Plain", Some("pages/Plain.md"), None),
    ];
    let claims = claims_for(Config::default(), &entries, AliasClaims::default());
    let inventory = Inventory::new(&claims);
    let file = |name, kind| {
        inventory
            .resolve(&persisted(name, kind))
            .file()
            .map(|id| id.as_str().to_owned())
    };
    assert_eq!(
        file("Nov 2nd, 2026", PageKind::Page).as_deref(),
        Some("journals/2026_11_02.md")
    );
    assert_eq!(
        file("Nov 2nd, 2026", PageKind::Journal).as_deref(),
        Some("journals/2026_11_02.md")
    );
    assert_eq!(
        file("plain", PageKind::Page).as_deref(),
        Some("pages/Plain.md")
    );
    assert_eq!(file("Plain", PageKind::Journal), None);
}
