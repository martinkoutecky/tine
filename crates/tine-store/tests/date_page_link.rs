use tine_names::{PageId, PageKind};
use tine_store::Store;

/// CM-DAYFILE and CM-ORDER (D-20261111-CMR14, D-20261110-CM): a pages file
/// whose effective name is a date is that day's journal where it lies, and a
/// journals-directory file of the same day wins over it, cold and ready
/// alike. (Before CM step 2 the literal pages file opened ahead of the
/// journal; that rule is superseded by those decisions.)
#[test]
fn a_date_named_pages_file_is_the_day_unless_a_journal_holds_it_in_cold_and_ready_reads() {
    let _guard = super::integration_lock();
    for (name, filename, preamble) in [
        ("Oct 26th, 2026", "Oct 26th, 2026.md", ""),
        ("Oct 26th, 2026", "imported.md", "title:: Oct 26th, 2026\n"),
        ("2026-10-26", "2026-10-26.md", ""),
    ] {
        for journal in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            std::fs::create_dir(temp.path().join("pages")).unwrap();
            std::fs::create_dir(temp.path().join("journals")).unwrap();
            std::fs::write(
                temp.path().join("pages/Owner.md"),
                "alias:: [[Oct 27th, 2026]]\n- alias only\n",
            )
            .unwrap();
            std::fs::write(
                temp.path().join("pages").join(filename),
                format!("{preamble}- imported content\n"),
            )
            .unwrap();
            if journal {
                std::fs::write(
                    temp.path().join("journals/2026_10_26.md"),
                    "- journal content\n",
                )
                .unwrap();
            }
            let pause = temp.path().join(".tine-test-pause-load");
            std::fs::write(&pause, "").unwrap();
            let store = Store::open(temp.path(), Default::default()).unwrap().0;
            let expected = if journal {
                "journals/2026_10_26.md".to_owned()
            } else {
                format!("pages/{filename}")
            };
            let early =
                store.page_named(&tine_names::persisted(name, tine_names::PageKind::Journal));
            std::fs::remove_file(pause).unwrap();
            assert_eq!(
                early
                    .unwrap()
                    .unwrap_or_else(|| panic!("cold {name} in {filename}, journal {journal}"))
                    .id,
                PageId::from(expected.clone())
            );
            let view = store.whole_graph().unwrap();
            assert_eq!(
                view.resolve(&tine_names::persisted(name, tine_names::PageKind::Journal))
                    .claimant(),
                Some(&PageId::from(expected.clone()))
            );
            let read = store
                .page_named(&tine_names::persisted(name, tine_names::PageKind::Journal))
                .unwrap()
                .unwrap();
            assert_eq!(read.id, PageId::from(expected.clone()));
            assert_eq!(read.doc.kind, PageKind::Journal);
            // A date names no ordinary page (CM-DATE): a page lookup of it
            // opens the same day.
            assert_eq!(
                view.resolve(&tine_names::persisted(name, tine_names::PageKind::Page))
                    .claimant(),
                Some(&PageId::from(expected.clone()))
            );
            assert!(view
                .resolve(&tine_names::persisted(
                    "Oct 27th, 2026",
                    tine_names::PageKind::Journal
                ))
                .is_alias());
            assert!(view
                .resolve(&tine_names::persisted(
                    "Oct 27th, 2026",
                    tine_names::PageKind::Page
                ))
                .is_alias());
            store.close();
        }
    }
}

/// What `name` opens as a journal lookup, cold (before the first parse,
/// `page_named` from the file listing) and ready (`WholeGraph::resolve`):
/// `(cold, ready)`, each `path` or `path+others` or `absent`/`alias`.
fn day_opens(root: &std::path::Path, names: &[&str]) -> Vec<(String, String, String)> {
    let pause = root.join(".tine-test-pause-load");
    std::fs::write(&pause, "").unwrap();
    let store = Store::open(root, Default::default()).unwrap().0;
    let cold: Vec<String> = names
        .iter()
        .map(|name| {
            match store
                .page_named(&tine_names::persisted(name, tine_names::PageKind::Journal))
                .unwrap()
            {
                Some(read) => read.id.as_str().to_owned(),
                None => "absent".to_owned(),
            }
        })
        .collect();
    std::fs::remove_file(pause).unwrap();
    let view = store.whole_graph().unwrap();
    let out = names
        .iter()
        .zip(cold)
        .map(|(name, cold)| {
            let target = view.resolve(&tine_names::persisted(name, tine_names::PageKind::Journal));
            let ready = if let Some(id) = target.claimant() {
                std::iter::once(id)
                    .chain(target.alternates())
                    .map(|id| id.as_str().to_owned())
                    .collect::<Vec<_>>()
                    .join("+")
            } else if target.is_alias() {
                "alias".to_owned()
            } else {
                "absent".to_owned()
            };
            (name.to_string(), cold, ready)
        })
        .collect();
    store.close();
    out
}

/// A date spelling opens its day's journal, even when the authored title
/// pattern has no year. Two files of one day stay twins in path order.
#[test]
fn a_full_day_spelling_is_held_only_by_that_days_journal() {
    let _guard = super::integration_lock();
    let graph = |config: &str, journals: &[&str]| {
        let temp = tempfile::tempdir().unwrap();
        for dir in ["pages", "journals", "logseq"] {
            std::fs::create_dir(temp.path().join(dir)).unwrap();
        }
        std::fs::write(temp.path().join("logseq/config.edn"), config).unwrap();
        for file in journals {
            std::fs::write(temp.path().join("journals").join(file), "- day\n").unwrap();
        }
        temp
    };
    let row = |name: &str, opens: &str| (name.to_owned(), opens.to_owned(), opens.to_owned());
    let fallback = graph(
        "{:journal/page-title-format \"MM-dd\"}\n",
        &["2025_10_26.md", "2026_10_26.md"],
    );
    assert_eq!(
        day_opens(
            fallback.path(),
            &["Oct 26th, 2026", "2025_10_26", "2027-10-26", "10-26"]
        ),
        [
            row("Oct 26th, 2026", "journals/2026_10_26.md"),
            row("2025_10_26", "journals/2025_10_26.md"),
            row("2027-10-26", "absent"),
            row("10-26", "absent"),
        ]
    );
    let with_year = graph(
        "{:journal/page-title-format \"yyyy-MM-dd\"}\n",
        &["2025_10_26.md", "2026_10_26.md", "2026-10-26.md"],
    );
    assert_eq!(
        day_opens(
            with_year.path(),
            &["2026-10-26", "Oct 26th, 2026", "2025-10-26"]
        ),
        [
            (
                "2026-10-26".to_owned(),
                "journals/2026-10-26.md".to_owned(),
                "journals/2026-10-26.md+journals/2026_10_26.md".to_owned()
            ),
            (
                "Oct 26th, 2026".to_owned(),
                "journals/2026-10-26.md".to_owned(),
                "journals/2026-10-26.md+journals/2026_10_26.md".to_owned()
            ),
            row("2025-10-26", "journals/2025_10_26.md"),
        ]
    );
}
