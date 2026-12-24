//! Persisted typed addresses (`persisted`) answer
//! identically to develop's typed request, against an independent copy of
//! develop's rule kept here: the stem reader, the typed bucket widened to both
//! kinds when it holds the name, no alias step for a non-date journal request,
//! and a journals-directory proposal for one.
use super::*;
use tine_config::Config;
use tine_names::{compare_page_claimants, propose, Claims, Day, ProposalOp, Target};

/// Develop's `resolve_lookup` over `claim_lookup`, as the answer's kind and
/// paths: `existing` (claimant first), `alias` (owners) or `absent` (proposal).
fn develop_typed(
    names: &Claims,
    config: &Config,
    format: &JournalFormat,
    name: &str,
    kind: PageKind,
) -> (&'static str, Vec<String>) {
    let (lookup, lookup_kind, day) = match format.parse_written(name) {
        Some(day) => (format.title(day), PageKind::Journal, Some(day)),
        None => (name.to_owned(), kind, None),
    };
    let holds = |entry: &PageEntry| match day {
        Some(day) => entry.date_key == Some(day.ordinal_key()),
        None => lookup_kind == PageKind::Journal || entry.date_key.is_none(),
    };
    let mut entries: Vec<PageEntry> = (names
        .physical()
        .discovered_claimants(&lookup, lookup_kind)
        .into_iter())
    .filter(|entry| holds(entry))
    .collect();
    if !entries.is_empty() && day.is_none() {
        entries = names
            .claimants_named(&lookup)
            .into_iter()
            .filter(holds)
            .collect();
    }
    let paths = |ids: Vec<&PageId>| ids.iter().map(|id| id.as_str().to_owned()).collect();
    let mut ranked: Vec<&PageEntry> = entries.iter().collect();
    ranked.sort_by(|a, b| compare_page_claimants(&config.journals_dir, a, b));
    if let Some(winner) = ranked.first().and_then(|e| e.rel_path.as_ref()) {
        let mut out = vec![winner.as_str().to_owned()];
        for entry in ranked.iter().skip(1) {
            if let Some(path) = &entry.rel_path {
                if !out.iter().any(|p| p == path.as_str()) {
                    out.push(path.as_str().to_owned());
                }
            }
        }
        return ("existing", out);
    }
    if kind != PageKind::Journal || day.is_some() {
        let overlay = names.simulate_owners(name);
        let owners = overlay.declarers();
        if !owners.is_empty() {
            return ("alias", paths(owners.iter().collect()));
        }
    }
    let ext = config.preferred_format.ext();
    let proposal = match (lookup_kind, day) {
        (PageKind::Page, _) => propose(config, format, ProposalOp::Page(&lookup))
            .path()
            .as_str()
            .to_owned(),
        (PageKind::Journal, None) => format!("{}/{lookup}.{ext}", config.journals_dir),
        (PageKind::Journal, Some(day)) => {
            propose(config, format, ProposalOp::Day(Day::from_date(day)))
                .path()
                .as_str()
                .to_owned()
        }
    };
    ("absent", vec![proposal])
}

fn answer(resolved: Target) -> (&'static str, Vec<String>) {
    let paths = |ids: Vec<&PageId>| ids.iter().map(|id| id.as_str().to_owned()).collect();
    if resolved.is_existing() {
        let all = resolved.all_claimants();
        (
            "existing",
            all.iter().map(|id| id.as_str().to_owned()).collect(),
        )
    } else if resolved.is_alias() {
        ("alias", paths(resolved.alias_owners().iter().collect()))
    } else if let Some(proposal) = resolved.proposal() {
        ("absent", vec![proposal.path().as_str().to_owned()])
    } else {
        ("none", Vec::new())
    }
}

const BASE: &[(&str, &str)] = &[
    ("pages/Foo.md", "- Foo body\n"),
    (
        "pages/Owner.md",
        "alias:: Al, [[2026-11-07]]\n\n- Owner body\n",
    ),
    ("pages/Über.md", "- Unicode case body\n"),
    ("pages/Café.md", "- Unicode normalization body\n"),
    ("pages/A.md", "- Namespace parent body\n"),
    ("pages/A%2FB.md", "- Namespace child body\n"),
    (
        "pages/Date title.md",
        "title:: 2026-11-06\n\n- Date title body\n",
    ),
];
const DAY: (&str, &str) = (
    "journals/2026_11_04.md",
    "alias:: Journal Alias\n\n- November 4 body\n",
);

/// The texts the comparison harness writes under default formats, each
/// also in upper and lower case, padded and wrapped in slashes.
fn texts() -> Vec<String> {
    let written = [
        "Foo",
        "Owner",
        "Exports",
        "Missing",
        "Über",
        "Café",
        "Cafe\u{301}",
        "Al",
        "Journal Alias",
        "2026-11-07",
        "A/B",
        "A",
        "Date title",
        "Nov 4th, 2026",
        "2026_11_04",
        "2026-11-04",
        "2026-11-4",
        "2026-11-06",
        "Nov 6th, 2026",
        "2026-11-6",
        "2026_11_06",
        "",
    ];
    let mut out = Vec::new();
    for text in written {
        for spelling in [
            text.to_owned(),
            text.to_lowercase(),
            text.to_uppercase(),
            format!(" {text} "),
            format!("/{text}/"),
        ] {
            if !out.contains(&spelling) {
                out.push(spelling);
            }
        }
    }
    out
}

#[test]
fn the_legacy_request_answers_as_develops_typed_request_on_every_harness_text() {
    let graphs: [(&str, Vec<(&str, &str)>); 6] = [
        ("{}", [BASE, &[DAY]].concat()),
        (
            "{}",
            [
                BASE,
                &[
                    DAY,
                    ("journals/2026_11_04.org", "* November 4 duplicate body\n"),
                ],
            ]
            .concat(),
        ),
        ("{}", BASE.to_vec()),
        (
            "{}",
            [BASE, &[DAY, ("journals/Exports.md", "- Undated\n")]].concat(),
        ),
        (
            "{}",
            [BASE, &[("journals/2026-11-04.md", "- ISO stem\n")]].concat(),
        ),
        (
            "{}",
            [BASE, &[("pages/2026-11-04.md", "- ISO pages stem\n")]].concat(),
        ),
    ];
    let crossed =
        r#"{:journal/page-title-format "yyyy_dd_MM" :journal/file-name-format "yyyy_MM_dd"}"#;
    let mut compared = 0;
    for (config_text, files) in graphs
        .iter()
        .cloned()
        .chain([(crossed, [BASE, &[DAY]].concat())])
    {
        let dir = tempfile::tempdir().unwrap();
        for dir_name in ["pages", "journals", "logseq"] {
            fs::create_dir_all(dir.path().join(dir_name)).unwrap();
        }
        fs::write(dir.path().join("logseq/config.edn"), config_text).unwrap();
        for (rel, text) in &files {
            fs::write(dir.path().join(rel), text).unwrap();
        }
        let store = Store::open(dir.path(), OpenOptions::default()).unwrap().0;
        let view = store.whole_graph().unwrap();
        let names = &view._snapshot.names;
        let config = &view.config.config;
        let format = &view.journal_format;
        for text in texts() {
            for kind in [PageKind::Page, PageKind::Journal] {
                let develop = develop_typed(names, config, format, &text, kind);
                let address = match kind {
                    PageKind::Page => tine_names::persisted(&text, tine_names::PageKind::Page),
                    PageKind::Journal => {
                        tine_names::persisted(&text, tine_names::PageKind::Journal)
                    }
                };
                let legacy = answer(view.resolve(&address));
                assert_eq!(legacy, develop, "{config_text} {text:?} {kind:?}");
                compared += 1;
            }
        }
        store.close();
    }
    assert!(compared > 1000, "{compared}");
}
