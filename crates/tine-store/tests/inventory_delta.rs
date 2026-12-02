//! Cost-model audit 2026-11-02 rows 1 and 2 (lane og-perf-names): a link edit
//! changes the window's name answers only by what moved graph-wide, carried
//! as a delta; `[[` completion answers from the resident name table.
use crate::{EditKind, InventoryEntry, InventoryScope, SaveBase, Store};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tine_names::PageId;

fn graph(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for dir_name in ["pages", "journals", "logseq"] {
        fs::create_dir_all(dir.path().join(dir_name)).unwrap();
    }
    for (path, body) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    dir
}

/// Open and make the window's first inventory read, as at every graph bind.
fn open(root: &Path, options: crate::OpenOptions) -> Arc<Store> {
    let store = Arc::new(Store::open(root, options).unwrap().0);
    store.whole_graph().unwrap().inventory(InventoryScope::All);
    store
}

fn fixture(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Store>) {
    let dir = graph(files);
    let store = open(dir.path(), Default::default());
    (dir, store)
}

type Rows = Vec<(String, String, Vec<usize>)>;

/// The live generation's table: inherited by patch (`None` when this
/// generation has none), and the rows of a fresh build from its pages.
fn table_rows(store: &Store) -> (Option<Rows>, Rows) {
    let view = store.whole_graph().unwrap();
    let rows = crate::model::ReadSnapshot::referenced_name_rows;
    (
        view.graph.referenced_name_table_built().map(rows),
        rows(&view.graph.referenced_name_table_fresh()),
    )
}

type Image = BTreeMap<(bool, String, String), String>;

/// What every listed name resolves to, by key. A reference-only or alias
/// name is listed in the spelling of the least page slot referring to it;
/// slots follow the order pages entered this session, and a restart
/// re-slots them, so that spelling (and the absent page id derived from it)
/// is left out here and checked against the old walk instead.
fn resolution(image: &Image) -> Vec<(bool, String, String, String)> {
    let mut rows: Vec<_> = image
        .iter()
        .map(|((journal, key, name), target)| {
            if target.starts_with("Existing") {
                (*journal, key.clone(), name.clone(), target.clone())
            } else if target.starts_with("Absent") {
                (*journal, key.clone(), String::new(), "Absent".to_owned())
            } else {
                (*journal, key.clone(), String::new(), target.clone())
            }
        })
        .collect();
    rows.sort();
    rows
}

/// After `what`: the live table was patched (not rebuilt) and equals a fresh
/// build of the same generation; the reference-only names are the pre-table
/// page walk's (`referenced_page_names_for_editor_walk`, the old code), in
/// its spelling; and, with `restart`, every name resolves as in a store
/// opened afresh on the same files (continuing with that store).
fn assert_fresh(root: &Path, store: Arc<Store>, what: &str, restart: bool) -> Arc<Store> {
    let (patched, fresh) = table_rows(&store);
    let patched = patched.unwrap_or_else(|| panic!("{what}: the table was dropped, not patched"));
    assert_eq!(patched, fresh, "patched table after {what}");
    store
        .whole_graph()
        .unwrap()
        .graph
        .assert_day_support_fresh();
    let live = inventory(&store);
    let walk: BTreeMap<String, String> = store
        .whole_graph()
        .unwrap()
        .graph
        .referenced_page_names_for_editor_walk(None)
        .into_iter()
        .map(|name| (tine_names::page_key(&name), name))
        .collect();
    for ((_, key, name), target) in &live {
        if !target.starts_with("Existing") {
            if let Some(spelling) = walk.get(key) {
                assert_eq!(name, spelling, "spelling of {key:?} after {what}");
            }
        }
    }
    let listed: Vec<&String> = live
        .iter()
        .filter(|(_, target)| !target.starts_with("Absent"))
        .map(|((_, key, _), _)| key)
        .collect();
    // Namespace parents are absent too, but come from no reference.
    let absent: Vec<&String> = live
        .iter()
        .filter(|(_, target)| target.starts_with("Absent") && !target.ends_with(" parent"))
        .map(|((_, key, _), _)| key)
        .collect();
    let expected: Vec<&String> = walk.keys().filter(|key| !listed.contains(key)).collect();
    assert_eq!(absent, expected, "reference-only names after {what}");
    if !restart {
        return store;
    }
    store.close();
    drop(store);
    let reopened = open(root, Default::default());
    assert_eq!(
        resolution(&live),
        resolution(&inventory(&reopened)),
        "live inventory after {what}"
    );
    reopened
}

/// Re-scan until `done` holds (an outside edit may publish in parts).
fn settle(store: &Store, what: &str, done: impl Fn(&Store) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        store.refresh(crate::Depth::Stamps).unwrap();
        if done(store) {
            return;
        }
        assert!(Instant::now() < deadline, "{what}: never converged");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn names(store: &Store) -> Vec<String> {
    inventory(store)
        .into_keys()
        .map(|(_, _, name)| name)
        .collect()
}

fn unreadable(store: &Store, rel: &str) -> bool {
    store
        .whole_graph()
        .unwrap()
        .unreadable_files()
        .iter()
        .any(|(id, _)| id.as_str() == rel)
}

/// The inventory as the window keys it: (journal?, key, name) -> entry text.
fn image(entries: &[InventoryEntry]) -> BTreeMap<(bool, String, String), String> {
    entries
        .iter()
        .map(|entry| {
            (
                (
                    entry.is_journal,
                    tine_names::page_key(&entry.name),
                    entry.name.clone(),
                ),
                // `link` is part of the answer the window holds: a delta that
                // left it stale would route a link to the wrong page; so is
                // why a fileless entry exists (a namespace parent), and
                // whether an empty file yields its name (EMPTY-ALIAS), and its
                // namespace tree parent (absence is an answer).
                format!(
                    "{:?} {:?} {:?} up {:?}{}{}{}",
                    entry.target,
                    entry.day,
                    entry.link,
                    entry.parent,
                    if entry.namespace_day { " day" } else { "" },
                    if entry.namespace_parent {
                        " parent"
                    } else {
                        ""
                    },
                    if entry.empty_alias {
                        " empty-alias"
                    } else {
                        ""
                    }
                ),
            )
        })
        .collect()
}

fn inventory(store: &Store) -> Image {
    image(
        &store
            .whole_graph()
            .unwrap()
            .inventory(InventoryScope::All)
            .0,
    )
}

/// One publication's delta as the window receives it.
#[derive(Clone)]
struct Delta {
    keys: Vec<String>,
    entries: Vec<InventoryEntry>,
}

/// What one save published: (inventory changed in any publication, every
/// publication's delta, or `None` once one changed without a delta).
fn save(
    store: &Arc<Store>,
    id: &str,
    edit: impl FnOnce(&mut tine_core::model::PageDto),
) -> (bool, Option<Vec<Delta>>) {
    let id = PageId::from(id);
    let sub = store.subscribe();
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    edit(&mut doc);
    let mut tx = store.page_plan(Some(EditKind::ReplacePage));
    tx.save_page(
        &[EditKind::ReplacePage],
        &id,
        SaveBase::Existing(read.rev),
        &doc,
    );
    crate::test_host_writer::HostWriter::for_store(store)
        .apply(tx.plan().expect("planned"))
        .expect("applied");
    let (mut changed, mut deltas) = (false, Some(Vec::new()));
    while let Some(change) = sub.try_recv().unwrap() {
        let wire = serde_json::to_value(&change).unwrap();
        if wire["inventoryChanged"] != true {
            assert!(change.inventory_delta().1.is_none());
            continue;
        }
        changed = true;
        match (change.inventory_delta().1, deltas.as_mut()) {
            (Some((keys, entries)), Some(all)) => all.push(Delta {
                keys: keys.to_vec(),
                entries: entries.0.clone(),
            }),
            _ => deltas = None,
        }
    }
    (changed, deltas)
}

/// The window's patch: drop the listed keys' alias and reference-only
/// entries, add the delta's (`src/pageIndex.ts` `applyInventoryDelta`).
fn apply(held: &mut BTreeMap<(bool, String, String), String>, delta: &Delta) {
    held.retain(|(_, key, _), target| {
        !(delta.keys.contains(key) && !target.starts_with("Existing"))
    });
    held.extend(image(&delta.entries));
}

fn set_block(raw: &str) -> impl FnOnce(&mut tine_core::model::PageDto) + '_ {
    move |doc| doc.blocks[0].raw = raw.to_owned()
}

/// S7/O3: unwritten days are journals in the store itself, once per day.
#[test]
fn fileless_dates_are_one_journal_in_full_and_incremental_inventory() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("logseq/config.edn", "{:journal/page-title-format \"X yyyy_dd_MM\" :journal/file-name-format \"dd.MM.yyyy\"}\n"),
        ("pages/Notes.md", "- [[22.10.2026]] [[Oct 22nd, 2026]] [[2026-10-22]] [[Ordinary]]\n"),
        ("pages/Child.md", "title:: 23.10.2026/child\n\n- child\n"),
        ("pages/Real.md", "title:: 24.10.2026\n\n- real ordinary date page\n"),
        ("pages/Owner.md", "alias:: 25.10.2026\n\n- owner\n"),
    ]);
    let check = |store: &Store, title: &str, parent: bool| {
        let view = store.whole_graph().unwrap();
        let inventory = view.inventory(InventoryScope::All);
        let rows: Vec<_> = inventory
            .0
            .iter()
            .filter(|entry| entry.name == title)
            .collect();
        assert_eq!(
            rows.len(),
            1,
            "one store entity for {title}: {:?}",
            inventory.0
        );
        assert!(rows[0].is_journal, "{title} is a journal");
        assert!(rows[0].day.is_some());
        assert_eq!(rows[0].namespace_parent, parent);
        assert!(matches!(
            rows[0].target,
            tine_names::Resolved::Absent { .. }
        ));
        assert!(rows[0].link.is_none(), "the journal opens itself");
        // Exercise both narrowed and whole-universe page candidates, and
        // their actual journal/day facts rather than just a displayed name.
        for source in [
            format!("@page and name = '{title}'"),
            "@page and journal = true and not (name = 'Ordinary')".to_owned(),
        ] {
            let (query, settings) = tine_query::parse_query_text(
                &source,
                tine_query::QueryDialect::Tql,
                tine_config::date::JournalDate::today(),
            );
            let answer = view
                .query_ir(
                    crate::IrRequest::Run {
                        query: &query,
                        view: &settings,
                        context: &Default::default(),
                    },
                    &crate::Cancel::default(),
                )
                .unwrap()
                .unwrap();
            let crate::IrAnswer::Result(result) = answer else {
                panic!("page result")
            };
            let tine_core::query::QueryRows::Page { pages } = result.rows else {
                panic!("page rows")
            };
            let page = pages
                .iter()
                .find(|page| page.name == title)
                .expect("query lists the day");
            assert_eq!(page.kind, tine_names::PageKind::Journal);
            assert_eq!(page.journal_day, rows[0].day.map(|day| day.0));
            assert!(page.path.is_empty());
        }
    };
    check(&store, "X 2026_22_10", false);
    check(&store, "X 2026_23_10", true);
    let view = store.whole_graph().unwrap();
    let rows = view.inventory(InventoryScope::All);
    assert!(!rows.0.iter().any(|entry| [
        "22.10.2026",
        "2026-10-22",
        "Oct 22nd, 2026",
        "23.10.2026"
    ]
    .contains(&entry.name.as_str())));
    // A pages file titled by a date is that day (CM-DAYFILE, D-20261111-
    // CMR14), named by the day's title. (Superseded: an ordinary page named
    // `24.10.2026`.)
    assert!(rows.0.iter().any(|entry| entry.name == "X 2026_24_10"
        && entry.is_journal
        && matches!(&entry.target, tine_names::Resolved::Existing { id, .. } if id.as_str() == "pages/Real.md")));
    assert!(!rows.0.iter().any(|entry| entry.name == "24.10.2026"));
    assert!(rows
        .0
        .iter()
        .any(|entry| entry.name == "Ordinary" && !entry.is_journal));
    assert!(rows.0.iter().any(|entry| entry.name == "X 2026_25_10"
        && entry.is_journal
        && matches!(entry.target, tine_names::Resolved::Alias { .. })));
    drop(view);
    assert_patch(&store, "pages/Notes.md", "[[2026-10-22]] [[Ordinary]]");
    check(&store, "X 2026_22_10", false);
    assert_patch(&store, "pages/Notes.md", "[[Ordinary]]");
    assert!(!store
        .whole_graph()
        .unwrap()
        .inventory(InventoryScope::All)
        .0
        .iter()
        .any(|entry| entry.name == "X 2026_22_10"));
    assert_patch(&store, "pages/Notes.md", "[[22.10.2026]]");
    check(&store, "X 2026_22_10", false);
    // An unedited page keeps a second spelling alive after the edit removes
    // its last spelling. The delta and a freshly built relation must agree.
    assert_patch(&store, "pages/Child.md", "[[Oct 22nd, 2026]]");
    assert_patch(&store, "pages/Notes.md", "[[Ordinary]]");
    check(&store, "X 2026_22_10", false);
    store
        .whole_graph()
        .unwrap()
        .graph
        .assert_day_support_fresh();
    assert_patch(&store, "pages/Notes.md", "[[22.10.2026]]");
    assert_patch(&store, "pages/Notes.md", "[[22.10.2026]] [[23.10.2026]]");
    check(&store, "X 2026_23_10", false);
    assert_patch(&store, "pages/Notes.md", "[[22.10.2026]]");
    check(&store, "X 2026_23_10", true);
    // A journal's file claim flips the existing entity, and deleting it
    // restores the reference-only journal. These publications refetch by
    // the established file-claim contract, never leave a second entity.
    let journal = PageId::from("journals/22.10.2026.md");
    let dto = store.page(&PageId::from("pages/Notes.md")).unwrap().doc;
    let sub = store.subscribe();
    let mut tx = store.page_plan(Some(EditKind::CreatePage));
    tx.save_page(&[EditKind::CreatePage], &journal, SaveBase::CreateNew, &dto);
    apply_plan(&store, tx);
    assert!(
        std::iter::from_fn(|| sub.try_recv().unwrap()).any(|change| {
            serde_json::to_value(&change).unwrap()["inventoryChanged"] == true
                && change.inventory_delta().1.is_none()
        })
    );
    let view = store.whole_graph().unwrap();
    let rows = view.inventory(InventoryScope::All);
    let day: Vec<_> = rows
        .0
        .iter()
        .filter(|entry| entry.day == Some(crate::Day(20261022)))
        .collect();
    assert_eq!(day.len(), 1);
    assert!(matches!(
        day[0].target,
        tine_names::Resolved::Existing { .. }
    ));
    drop(view);
    let mut tx = store.page_plan(Some(EditKind::DeletePage));
    tx.trash(
        &journal.file(),
        store.page(&journal).unwrap().rev,
        crate::TrashIf::Any,
    );
    apply_plan(&store, tx);
    check(&store, "X 2026_22_10", false);
    store.close();
}

/// A date-named pages file is its day (CM-DAYFILE, D-20261111-CMR14), and a
/// later alias of that day keeps the patched inventory equal to a fresh one.
/// (Superseded: before CM step 2 the file was an ordinary literal page beside
/// a separate typed day, D-20261107-KD.)
#[test]
fn a_date_named_pages_file_is_the_day_and_its_alias_delta_patches() {
    let _guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy_MM_dd\"}\n",
        ),
        (
            "pages/2026_10_23.md",
            "- literal ordinary page [[2026-10-23]]\n",
        ),
        ("pages/Owner.md", "- owner\n"),
        ("pages/Notes.md", "- [[2026-10-23]]\n"),
        ("pages/2026-10-23%2Fchild.md", "- child\n"),
    ]);
    let check = |aliased: bool| {
        let view = store.whole_graph().unwrap();
        let all = view.inventory(InventoryScope::All);
        let rows: Vec<_> = all
            .0
            .iter()
            .filter(|entry| entry.name == "2026_10_23")
            .collect();
        // CM-DAYFILE: the date-named pages file is the day itself, one
        // row, and an alias declared for the day does not take it over.
        assert_eq!(rows.len(), 1, "the day: {all:?}");
        let day = rows[0];
        assert!(day.is_journal);
        assert_eq!(day.day, Some(crate::Day(20261023)));
        assert!(
            matches!(&day.target, tine_names::Resolved::Existing { id, .. } if id.as_str() == "pages/2026_10_23.md")
        );
        assert!(matches!(
            view.resolve("2026_10_23", false),
            tine_names::Resolved::Existing { .. }
        ));
        assert_eq!(view.link_target("2026-10-23").name, "2026_10_23");
        assert!(view.link_target("2026-10-23").is_journal);
        // Linked References leave out the day's own block; Owner's alias
        // property block names the day once Owner aliases it.
        let mut sources: Vec<_> = view
            .backlinks("2026-10-23")
            .unwrap()
            .iter()
            .flat_map(|group| group.blocks.iter().map(|_| group.page.clone()))
            .collect();
        sources.sort();
        assert_eq!(
            sources,
            if aliased {
                vec!["Notes", "Owner"]
            } else {
                vec!["Notes"]
            }
        );
        let crate::QueryResult::Simple(groups) = view
            .query("[[2026-10-23]]", crate::QueryDialect::Simple)
            .unwrap()
        else {
            panic!("block query")
        };
        for source in ["Notes", "2026_10_23"] {
            assert_eq!(
                groups
                    .iter()
                    .find(|group| group.page == source)
                    .unwrap()
                    .blocks
                    .len(),
                1,
                "date reference in {source}"
            );
        }
        // Every spelling of the day is the same day.
        let crate::QueryResult::Simple(literal) = view
            .query("[[2026_10_23]]", crate::QueryDialect::Simple)
            .unwrap()
        else {
            panic!("title reference query")
        };
        let shape = |groups: &[tine_core::model::RefGroup]| {
            groups
                .iter()
                .map(|group| (group.page.clone(), group.blocks.len()))
                .collect::<Vec<_>>()
        };
        assert_eq!(shape(&literal), shape(&groups));
        // One block in Notes and one in the day. Once Owner aliases the day,
        // Owner is in the day's group, so both its blocks match: its alias
        // property block and `- owner`, whose page is a member.
        let mut counts = shape(&literal);
        counts.sort();
        let mut expected = vec![("2026_10_23".to_owned(), 1), ("Notes".to_owned(), 1)];
        if aliased {
            expected.push(("Owner".to_owned(), 2));
        }
        expected.sort();
        assert_eq!(counts, expected);
        assert_eq!(
            view.inventory(InventoryScope::AliasGroup("2026_10_23"))
                .0
                .iter()
                .any(|entry| entry.name == "Owner"),
            aliased
        );
    };
    check(false);
    let held = inventory(&store);
    let (changed, _) = save(&store, "pages/Owner.md", |doc| {
        doc.pre_block = Some("alias:: 2026-10-23".into())
    });
    // The day is a real identity and opens itself (CM SPEC §2.3): Owner's
    // date alias joins the day's group and changes no inventory row.
    assert!(!changed);
    assert_eq!(held, inventory(&store));
    check(true);
    store.close();
}

#[test]
fn a_masked_journal_cannot_extend_an_ordinary_files_literal_date_claim() {
    let _guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy_MM_dd\"}\n",
        ),
        ("pages/2026_10_23.md", "- ordinary\n"),
        ("journals/2026_10_23.md", "- masked journal\n"),
        ("pages/Notes.md", "- [[2026-10-23]]\n"),
    ]);
    // CM-ORDER: both files claim the day; the journals file wins it in every
    // spelling and the pages file stays a losing twin, never exposed.
    // (Superseded: before CM step 2 the pages file was an ordinary literal
    // page that masked the journal.)
    let journal = "journals/2026_10_23.md";
    assert_eq!(
        store
            .page_named("2026-10-23", tine_names::PageKind::Journal)
            .unwrap()
            .unwrap()
            .id
            .as_str(),
        journal
    );
    let view = store.whole_graph().unwrap();
    for spelling in ["2026-10-23", "2026_10_23"] {
        for is_journal in [false, true] {
            let tine_names::Resolved::Existing { id, others, .. } =
                view.resolve(spelling, is_journal)
            else {
                panic!("{spelling}: the day's files")
            };
            assert_eq!(id.as_str(), journal);
            assert_eq!(others, [PageId::from("pages/2026_10_23.md")]);
        }
    }
    let all = view.inventory(InventoryScope::All);
    let rows: Vec<_> = all
        .0
        .iter()
        .filter(|entry| entry.name == "2026_10_23")
        .collect();
    assert_eq!(rows.len(), 1, "{all:?}");
    assert!(rows[0].is_journal);
    assert_eq!(view.link_target("2026-10-23").name, "2026_10_23");
    assert!(view.link_target("2026-10-23").is_journal);
    store.close();
}

/// Every save keeps the window's patched inventory equal to a fresh read, and
/// signals exactly when the inventory changed (the old code signalled every
/// change of the saved page's own name set, and always as a refetch).
fn assert_patch(store: &Arc<Store>, id: &str, raw: &str) -> usize {
    assert_patch_edit(store, id, raw, set_block(raw))
}

/// [`assert_patch`] for any edit, named `raw` in messages.
fn assert_patch_edit(
    store: &Arc<Store>,
    id: &str,
    raw: &str,
    edit: impl FnOnce(&mut tine_core::model::PageDto),
) -> usize {
    let before = inventory(store);
    let mut held = before.clone();
    let (changed, deltas) = save(store, id, edit);
    let deltas = deltas.unwrap_or_else(|| panic!("{raw:?}: a refetch instead of a delta"));
    let mut entries = 0;
    for delta in &deltas {
        entries += delta.keys.len() + delta.entries.len();
        apply(&mut held, delta);
    }
    // The new generation inherited the table by patch (no rebuild), and the
    // patch equals a fresh build.
    let view = store.whole_graph().unwrap();
    view.graph.assert_day_support_fresh();
    let patched = view
        .graph
        .referenced_name_table_built()
        .expect("inherited, not rebuilt");
    assert_eq!(
        crate::model::ReadSnapshot::referenced_name_rows(patched),
        crate::model::ReadSnapshot::referenced_name_rows(&view.graph.referenced_name_table_fresh()),
        "patched table after {raw:?}"
    );
    let after = inventory(store);
    assert_eq!(held, after, "patched inventory after {raw:?}");
    assert_eq!(
        changed,
        before != after,
        "signal iff the inventory moved, {raw:?}"
    );
    entries
}

#[test]
fn typing_a_link_to_an_existing_page_signals_only_names_that_moved() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/A.md", "- start\n"),
        ("pages/Existing Page.md", "- here\n"),
        ("pages/B.md", "- [[Ex]] and [[shared ref]]\n"),
        ("pages/C.md", "- c\n"),
    ]);
    // Autopaired typing: each intermediate `[[prefix]]` is a reference, so
    // a save may add the new prefix and drop the previous one; the window
    // patches those few entries and never refetches the inventory.
    let name = "Existing Page";
    let mut payload = 0;
    for k in 1..=name.len() {
        let entries = assert_patch(&store, "pages/A.md", &format!("start [[{}]]", &name[..k]));
        assert!(entries <= 4, "{k}: {entries} delta entries");
        payload += entries;
    }
    assert!(payload <= 4 * name.len());
    // Text around the finished link, or the same name linked again in
    // another spelling, changes nothing graph-wide: no signal at all.
    let entries = assert_patch(
        &store,
        "pages/A.md",
        "edited [[Existing Page]] [[existing page]]",
    );
    assert_eq!(entries, 0, "linking an existing page again signals nothing");
    assert_patch(&store, "pages/C.md", "[[Ex]]");
    store.close();
}

#[test]
fn deltas_track_aliases_spellings_journals_and_namespaces() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/A.md", "- start\n"),
        (
            "pages/B.md",
            "alias:: Nick\n- [[Mixed Case]] [[Team/Child]]\n",
        ),
        ("pages/C.md", "- [[mixed case]]\n"),
        ("journals/2026_06_26.md", "- day\n"),
        ("pages/Owner.md", "alias:: Jun 26th, 2026\n- owner\n"),
    ]);
    let id = "pages/A.md";
    // A new reference-only name, then its removal.
    assert_patch(&store, id, "[[Brand New]]");
    assert_patch(&store, id, "plain");
    // Another spelling of a name B already spells: the least slot keeps its
    // spelling, whichever that is.
    assert_patch(&store, id, "[[MIXED CASE]]");
    assert_patch(&store, id, "plain");
    // A reference to an alias, and to a namespaced name.
    assert_patch(&store, id, "[[nick]] [[Team/Child]] [[Team/Other]]");
    // A journal-claimed name referenced and aliased.
    assert_patch(&store, id, "[[Jun 26th, 2026]]");
    // Own alias edits: a new alias, a second owner of an existing alias,
    // then removal.
    let alias = |pre: Option<&'static str>| {
        move |doc: &mut tine_core::model::PageDto| doc.pre_block = pre.map(str::to_owned)
    };
    for pre in [Some("alias:: Fresh Alias"), Some("alias:: Nick"), None] {
        let mut held = inventory(&store);
        let (changed, deltas) = save(&store, id, alias(pre));
        assert!(changed, "{pre:?}");
        for delta in deltas.expect("an alias edit is a delta") {
            apply(&mut held, &delta);
        }
        assert_eq!(held, inventory(&store), "after {pre:?}");
    }
    // Removing B's references leaves C's spelling.
    assert_patch(&store, "pages/B.md", "nothing");
    store.close();
}

/// The namespace parents `inventory(All)` lists (model rule 1, SPEC §3.2,
/// CM3-3; conformance S8): (name, flag) of every fileless, non-alias entry.
fn fileless(store: &Store) -> Vec<(String, bool)> {
    store
        .whole_graph()
        .unwrap()
        .inventory(InventoryScope::All)
        .0
        .iter()
        .filter(|entry| matches!(entry.target, tine_names::Resolved::Absent { .. }))
        .map(|entry| (entry.name.clone(), entry.namespace_parent))
        .collect()
}

/// CM step 2 batch 10 (S8): `n/y` makes `n` a page, from a page file's name
/// (title or file name, journals too) and from a reference, at every level;
/// a blank file supplies its own page only (OG `extract` skips blank
/// content); a parent some file claims, some page declares as an alias or
/// some reference names is listed as that, not as a parent.
#[test]
fn namespace_parents_are_listed_pages() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/x.md", "title:: Work/Plan\n- body\n"),
        ("pages/Notes.md", "- [[Area/Sub/Leaf]] [[topic]]\n"),
        ("pages/Empty%2FChild.md", ""),
        ("pages/Owned%2FChild.md", "- c\n"),
        ("pages/Owned.md", "- the parent has its own file\n"),
        (
            "pages/Holder.md",
            "alias:: Nick\n- [[nick/sub]] [[Topic/Sub]]\n",
        ),
    ]);
    let mut listed = fileless(&store);
    listed.sort();
    assert_eq!(
        listed,
        [
            ("Area".to_owned(), true),
            ("Area/Sub".to_owned(), true),
            ("Area/Sub/Leaf".to_owned(), false),
            ("Topic/Sub".to_owned(), false),
            ("Work".to_owned(), true),
            ("nick/sub".to_owned(), false),
            ("topic".to_owned(), false),
        ]
    );
    // The answer page queries and All Pages' counts read lists them too.
    let view = store.whole_graph().unwrap();
    let mut names = view.graph.reference_only_page_names();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "Area",
            "Area/Sub",
            "Area/Sub/Leaf",
            "Topic/Sub",
            "Work",
            "nick/sub",
            "topic"
        ]
    );
    // `[[Work]]` opens the parent page itself.
    assert_eq!(
        view.link_target("work"),
        crate::LinkTarget {
            name: "work".to_owned(),
            is_journal: false,
            path: None,
        }
    );
    store.close();
}

/// A live edit that names the first child of a namespace lists its parents,
/// one that removes the last child drops them, and a parent's spelling
/// follows its children: all as a delta, equal to a fresh read.
#[test]
fn deltas_track_namespace_parents() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/A.md", "- start\n"),
        ("pages/B.md", "- [[team/child]]\n"),
        ("pages/Docs%2FGuide.md", "- guide\n"),
    ]);
    let parents = |store: &Store| -> Vec<String> {
        let mut names: Vec<String> = fileless(store)
            .into_iter()
            .filter(|(_, parent)| *parent)
            .map(|(name, _)| name)
            .collect();
        names.sort();
        names
    };
    assert_eq!(parents(&store), ["Docs", "team"]);
    let id = "pages/A.md";
    assert_patch(&store, id, "[[Proj/Sub/Leaf]]");
    assert_eq!(parents(&store), ["Docs", "Proj", "Proj/Sub", "team"]);
    // A second spelling: the least one names the parent.
    assert_patch(&store, id, "[[Proj/Sub/Leaf]] [[TEAM/other]]");
    assert_eq!(parents(&store), ["Docs", "Proj", "Proj/Sub", "TEAM"]);
    // Naming a parent directly makes it an ordinary reference-only page.
    assert_patch(&store, id, "[[Proj/Sub/Leaf]] [[Proj]]");
    assert_eq!(parents(&store), ["Docs", "Proj/Sub", "team"]);
    // A child under a file-supplied parent, then the last reference child
    // goes: the file still supplies its parent.
    assert_patch(&store, id, "[[docs/faq]]");
    assert_patch(&store, id, "plain");
    assert_eq!(parents(&store), ["Docs", "team"]);
    assert_patch(&store, "pages/B.md", "plain");
    assert_eq!(parents(&store), ["Docs"]);
    store.close();
}

/// Card hehIo: a namespaced edit compares a parent's entry per side by one
/// read of the resident parents support, not by visiting every name under the
/// parent. One namespace holds `n` children (referenced names plus files,
/// cases mixed, one blank file); a namespaced link added and removed, and the
/// blank child gaining and losing its first text (each publication compares
/// the parent's key `hehio`), visit the same few names at n = 10 and n = 1,000.
#[test]
fn a_namespaced_edit_reads_the_parent_entry_without_walking_its_children() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let visits = |n: usize| -> Vec<usize> {
        let hub: String = (0..n)
            .map(|i| {
                format!(
                    "- [[{}/Ref{i}]]\n",
                    if i % 2 == 0 { "Hehio" } else { "HEHIO" }
                )
            })
            .collect();
        let mut files: Vec<(String, String)> = vec![
            ("pages/A.md".into(), "- start\n".into()),
            ("pages/Hub.md".into(), hub),
            ("pages/Hehio%2FBlank.md".into(), String::new()),
        ];
        files.extend((0..n / 10).map(|i| (format!("pages/hehio%2FFile{i}.md"), "- body\n".into())));
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_str()))
            .collect();
        let (_dir, store) = fixture(&files);
        let block = store.page(&PageId::from("pages/A.md")).unwrap().doc.blocks[0].clone();
        let measured = |edit: &dyn Fn(&Arc<Store>)| {
            crate::model::namespace_parents::take_seed_visits("hehio");
            edit(&store);
            crate::model::namespace_parents::take_seed_visits("hehio")
        };
        let counts = vec![
            measured(&|store| {
                assert_patch(store, "pages/A.md", "[[Hehio/New]]");
            }),
            measured(&|store| {
                assert_patch(store, "pages/A.md", "plain");
            }),
            measured(&|store| {
                let block = block.clone();
                let (changed, deltas) = save(store, "pages/Hehio%2FBlank.md", move |doc| {
                    doc.pre_block = None;
                    doc.blocks = vec![block];
                    doc.blocks[0].raw = "first text".into();
                    doc.blocks[0].children.clear();
                });
                assert!(deltas.is_some(), "a precise delta, not a refetch");
                assert!(!changed, "Hehio already exists through its other children");
            }),
        ];
        assert_eq!(
            fileless(&store)
                .into_iter()
                .filter(|(_, parent)| *parent)
                .map(|(name, _)| name)
                .collect::<Vec<_>>(),
            ["HEHIO"],
            "the least spelling of the parent"
        );
        store.close();
        counts
    };
    let few = visits(10);
    let many = visits(1_000);
    println!("namespace seed visits per publication: n=10 {few:?}, n=1000 {many:?}");
    assert_eq!(few, many, "visits must not grow with the namespace");
    // One read of the parent's key per side of each publication.
    assert!(many.iter().all(|&count| count <= 2), "{many:?}");
}

/// Card hehIo: the resident parents support answers every key exactly as the
/// walk over names under it (`namespace_seed`) does, at open and in every
/// carried generation after: random small graphs of namespaced references and
/// files in mixed case, blank files, title-named files, files only and
/// references only, each then edited by external writes.
#[test]
fn the_resident_parent_answer_equals_the_walk_over_random_graphs() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    const PARENTS: [&str; 6] = ["Ns", "NS", "ns", "Ns/Sub", "nS/SUB", "Other/x"];
    const LEAVES: [&str; 3] = ["a", "B", "c"];
    for round in 0..12 {
        // 0: both kinds, 1: references only, 2: files only.
        let mode = round % 3;
        let mut name = |next: &mut dyn FnMut(usize) -> usize| {
            format!(
                "{}/{}",
                PARENTS[next(PARENTS.len())],
                LEAVES[next(LEAVES.len())]
            )
        };
        let mut refs = |next: &mut dyn FnMut(usize) -> usize| -> String {
            let n = next(4);
            let links: Vec<String> = (0..n).map(|_| format!("[[{}]]", name(next))).collect();
            format!("- {}\n", links.join(" "))
        };
        let body =
            |next: &mut dyn FnMut(usize) -> usize,
             refs: &mut dyn FnMut(&mut dyn FnMut(usize) -> usize) -> String| {
                match next(3) {
                    0 => String::new(),
                    1 => "- body\n".to_owned(),
                    _ if mode == 2 => "- body\n".to_owned(),
                    _ => refs(next),
                }
            };
        let mut files: Vec<(String, String)> = Vec::new();
        if mode != 2 {
            for i in 0..3 {
                files.push((format!("pages/Hub{i}.md"), refs(&mut next)));
            }
        }
        if mode != 1 {
            for i in 0..4 {
                let content = body(&mut next, &mut refs);
                if next(4) == 0 {
                    let title = name(&mut next);
                    files.push((
                        format!("pages/t{i}.md"),
                        format!("title:: {title}\n{content}"),
                    ));
                } else {
                    let stem = format!("{}{i}", name(&mut next)).replace('/', "%2F");
                    files.push((format!("pages/{stem}.md"), content));
                }
            }
        }
        files.push(("pages/A.md".into(), "- start\n".into()));
        let borrowed: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_str()))
            .collect();
        let (dir, store) = fixture(&borrowed);
        for step in 0..6 {
            let view = store.whole_graph().unwrap();
            let graph = &view.graph;
            let table = graph.referenced_name_table();
            let mut keys: std::collections::BTreeSet<String> =
                graph.namespace_seeds(table).into_keys().collect();
            for parent in PARENTS {
                for (_, key) in
                    crate::model::namespace_parents::parent_prefixes(&format!("{parent}/a"))
                {
                    keys.insert(key);
                }
            }
            keys.insert("missing".into());
            for key in &keys {
                assert_eq!(
                    graph.resident_namespace_seed(key),
                    Some(graph.namespace_seed(table, key)),
                    "round {round} step {step} key {key:?}: {files:?}"
                );
            }
            drop(view);
            // An external edit to a random file: blank, text, or new references.
            let pick = next(files.len());
            let content = body(&mut next, &mut refs);
            let content = match files[pick].1.strip_prefix("title:: ") {
                Some(rest) => format!("title:: {}\n{content}", rest.lines().next().unwrap()),
                None if files[pick].0.contains("Hub") || files[pick].0.ends_with("A.md") => {
                    if mode == 2 {
                        "- plain\n".to_owned()
                    } else {
                        refs(&mut next)
                    }
                }
                None => content,
            };
            files[pick].1 = content;
            fs::write(dir.path().join(&files[pick].0), &files[pick].1).unwrap();
            store.refresh(crate::Depth::Stamps).unwrap();
            crate::test_host_writer::HostWriter::for_store(&store).settle();
        }
        store.close();
    }
}

/// The `link` answer (what `[[name]]` opens, `WholeGraph::link_target`)
/// travels in the delta and equals a fresh read after every alias edit: a
/// journal's alias opens the journal (D-F2), and an alias spelled as a day with
/// no journal file opens its owner page (S6).
#[test]
fn a_delta_keeps_the_link_answer_fresh() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/A.md", "- [[Launch]] [[Jun 28th, 2026]]\n"),
        ("pages/Owner.md", "- owner\n"),
        ("journals/2026_06_27.md", "- day\n"),
    ]);
    // What the window routes by: the entry's `link`, else the entry itself.
    let link = |store: &Store, name: &str| {
        let key = tine_names::page_key(name);
        let inventory = store.whole_graph().unwrap().inventory(InventoryScope::All);
        let entry = inventory
            .0
            .iter()
            .find(|entry| tine_names::page_key(&entry.name) == key)
            .unwrap_or_else(|| panic!("{name} listed"))
            .clone();
        entry.link.unwrap_or(crate::LinkTarget {
            name: entry.name,
            is_journal: entry.is_journal,
            path: entry.target.page_owner().cloned(),
        })
    };
    let pre = |text: Option<&'static str>| {
        move |doc: &mut tine_core::model::PageDto| doc.pre_block = text.map(str::to_owned)
    };
    let steps: [(&str, Option<&'static str>); 4] = [
        ("journals/2026_06_27.md", Some("alias:: Launch")),
        ("pages/Owner.md", Some("alias:: [[Jun 28th, 2026]]")),
        ("journals/2026_06_27.md", None),
        ("pages/Owner.md", None),
    ];
    for (step, (id, text)) in steps.into_iter().enumerate() {
        let mut held = inventory(&store);
        let (changed, deltas) = save(&store, id, pre(text));
        assert!(changed, "step {step}: an alias edit moves the inventory");
        for delta in deltas.expect("an alias edit is a delta") {
            apply(&mut held, &delta);
        }
        assert_eq!(held, inventory(&store), "step {step}: patched equals fresh");
        let (launch, day) = (link(&store, "Launch"), link(&store, "Jun 28th, 2026"));
        match step {
            0 => assert!(
                launch.is_journal && launch.name == "Jun 27th, 2026",
                "{launch:?}"
            ),
            1 => assert!(!day.is_journal && day.name == "Owner", "{day:?}"),
            2 => assert!(!launch.is_journal && launch.name == "Launch", "{launch:?}"),
            _ => assert!(day.is_journal && day.name == "Jun 28th, 2026", "{day:?}"),
        }
    }
    store.close();
}

#[test]
fn written_links_use_exact_days_and_the_ordinary_name_resolver() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"MM-dd\"}",
        ),
        (
            "journals/2026_11_02.md",
            "alias:: First year\n- first year\n",
        ),
        ("journals/2027_11_02.md", "- second year\n"),
        ("journals/notes.md", "- stray file\n"),
    ]);
    let view = store.whole_graph_reconciled().unwrap();
    assert!(!view.link_target("notes").is_journal);
    assert!(!view.link_target("11-02").is_journal);
    for (name, path) in [
        ("2026-11-02", "journals/2026_11_02.md"),
        ("2027-11-02", "journals/2027_11_02.md"),
        ("First year", "journals/2026_11_02.md"),
    ] {
        let link = view.link_target(name);
        let owner = link.path.unwrap();
        assert_eq!(owner.as_str(), path, "link {name}");
        assert_eq!(store.page(&owner).unwrap().id, owner);
    }
}

#[test]
fn a_page_created_or_renamed_still_refetches() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[("pages/A.md", "- start\n")]);
    let sub = store.subscribe();
    let new = PageId::from("pages/New.md");
    let mut dto = store.page(&PageId::from("pages/A.md")).unwrap().doc;
    dto.blocks[0].raw = "[[Elsewhere]]".into();
    let mut tx = store.page_plan(Some(EditKind::CreatePage));
    tx.save_page(&[EditKind::CreatePage], &new, SaveBase::CreateNew, &dto);
    crate::test_host_writer::HostWriter::for_store(&store)
        .apply(tx.plan().unwrap())
        .unwrap();
    let mut refetch = false;
    while let Some(change) = sub.try_recv().unwrap() {
        let wire = serde_json::to_value(&change).unwrap();
        refetch |= wire["inventoryChanged"] == true && change.inventory_delta().1.is_none();
    }
    assert!(refetch, "a claim change is a refetch, never a delta");
    store.close();
}

fn apply_plan(store: &Arc<Store>, tx: crate::transaction::PagePlan<'_>) {
    crate::test_host_writer::HostWriter::for_store(store)
        .apply(tx.plan().expect("planned"))
        .expect("applied");
}

/// Review of og-perf-names (required neighbour): the table is index-driven,
/// so a page that leaves the graph must leave it too, or a ghost reference
/// name stays listed. After every way a page leaves, moves or comes back,
/// the patched table equals a fresh build and the inventory equals a fresh
/// store's.
#[test]
fn the_table_stays_fresh_when_pages_leave_move_or_turn_unreadable() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let dir = graph(&[
        ("pages/A.md", "- [[Shared]] [[Only A]]\n"),
        (
            "pages/B.md",
            "alias:: Bee\n\n- [[shared]] [[Only B]] [[Bee]]\n",
        ),
        ("pages/C.md", "- [[SHARED]] [[Only C]]\n"),
        ("pages/D.md", "- [[Only D]] [[Shared]]\n"),
        ("journals/2026_06_26.md", "- [[Only J]] [[Shared]]\n"),
    ]);
    let root = dir.path();
    let store = open(root, Default::default());
    // Own delete of the page whose slot spells "Shared".
    let a = PageId::from("pages/A.md");
    let mut tx = store.page_plan(Some(EditKind::DeletePage));
    tx.trash(&a.file(), store.page(&a).unwrap().rev, crate::TrashIf::Any);
    apply_plan(&store, tx);
    assert!(!names(&store).contains(&"Only A".to_owned()));
    let store = assert_fresh(root, store, "own delete", true);
    // Own rename: the page's names move to another slot.
    let b = PageId::from("pages/B.md");
    let dest = store.file_id(crate::Area::Pages, "Renamed B.md").unwrap();
    let mut tx = store.page_plan(Some(EditKind::RenamePage));
    tx.move_file(&b.file(), store.page(&b).unwrap().rev, &dest, None);
    apply_plan(&store, tx);
    let store = assert_fresh(root, store, "own rename", true);
    // External rename.
    fs::rename(root.join("pages/C.md"), root.join("pages/C moved.md")).unwrap();
    settle(&store, "external rename", |s| {
        names(s).contains(&"C moved".to_owned()) && !names(s).contains(&"C".to_owned())
    });
    let store = assert_fresh(root, store, "external rename", true);
    // External modify: a reference dropped, another added, a spelling moved.
    fs::write(
        root.join("pages/D.md"),
        "- [[Only D2]] [[sHaReD]] [[Bee]]\n",
    )
    .unwrap();
    settle(&store, "external modify", |s| {
        names(s).contains(&"Only D2".to_owned())
    });
    let store = assert_fresh(root, store, "external modify", true);
    // The page turns unreadable (undecodable preamble): its names leave.
    fs::write(
        root.join("pages/D.md"),
        b"tags:: caf\xe9\n\n- [[Only D3]] [[Shared]]\n".as_slice(),
    )
    .unwrap();
    settle(&store, "turned unreadable", |s| unreadable(s, "pages/D.md"));
    // A running store keeps the page's last readable parse (so its names
    // stay listed, as the old page walk listed them); a store launched on
    // these files never read it, so there is no restart comparison here.
    let store = assert_fresh(root, store, "turned unreadable", false);
    // ... and readable again.
    fs::write(root.join("pages/D.md"), "- [[Only D4]] [[Shared]]\n").unwrap();
    settle(&store, "readable again", |s| {
        !unreadable(s, "pages/D.md") && names(s).contains(&"Only D4".to_owned())
    });
    let store = assert_fresh(root, store, "readable again", true);
    // The journal's reference is the last one standing for its key.
    let j = "journals/2026_06_26.md";
    fs::write(root.join(j), "- day\n").unwrap();
    settle(&store, "journal modify", |s| {
        !names(s).contains(&"Only J".to_owned())
    });
    assert_fresh(root, store, "journal modify", true).close();
}

/// A launch from the checkpoint holds no table; the first inventory read
/// builds it from the checkpointed per-page names (no parse), equal to the
/// table before the restart, and the next publication patches it.
#[test]
fn the_table_after_a_checkpoint_launch_equals_the_one_before() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let dir = graph(&[
        ("pages/A.md", "- [[Shared]] [[Only A]]\n"),
        ("pages/B.md", "alias:: Bee\n\n- [[shared]] [[Only B]]\n"),
        ("journals/2026_06_26.md", "- [[Only J]]\n"),
    ]);
    // Outside the checkpoint's racy-stamp window, so the launch reuses it.
    let past = std::time::SystemTime::now() - Duration::from_secs(3600);
    for rel in ["pages/A.md", "pages/B.md", "journals/2026_06_26.md"] {
        fs::File::options()
            .write(true)
            .open(dir.path().join(rel))
            .unwrap()
            .set_modified(past)
            .unwrap();
    }
    let cp = dir.path().join("launch.bin");
    let options = || crate::OpenOptions {
        watch: crate::WatchMode::Poll,
        launch_checkpoint: Some(cp.clone()),
        ..Default::default()
    };
    let store = open(dir.path(), options());
    store.whole_graph_reconciled().unwrap();
    let (before, _) = table_rows(&store);
    let before = before.expect("built by the inventory read");
    let names_before = inventory(&store);
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(crate::CheckpointWrite::Written { .. })
    ));
    store.close();
    drop(store);
    let store = Arc::new(Store::open(dir.path(), options()).unwrap().0);
    let launched = store.whole_graph_reconciled().unwrap();
    assert_eq!(
        store.diagnostics()["checkpoint"]["load"]["outcome"],
        "loaded"
    );
    assert!(
        launched.graph.referenced_name_table_built().is_some(),
        "availability publication holds the shared spelling table"
    );
    assert!(
        launched.graph.alias_list_built(),
        "the launch generation holds the alias relation"
    );
    drop(launched);
    assert_eq!(inventory(&store), names_before);
    let (built, fresh) = table_rows(&store);
    assert_eq!(built.as_ref(), Some(&before), "table after the launch");
    assert_eq!(fresh, before);
    save(&store, "pages/A.md", set_block("[[Only A2]]"));
    let (patched, fresh) = table_rows(&store);
    assert_eq!(patched.expect("patched"), fresh, "after the first save");
    store.close();
}

/// Review of og-perf-names (perf follow-up): the delta asks the OLD
/// generation's alias relation for a key's owners. `[[` completion builds the
/// name table without the relation, so a generation holding the table but
/// not the relation would make the next publication walk every page. Such a
/// generation is never published: each publication builds its generation's
/// relation (`change_summary.rs`, at the first publication and after a
/// rebuild; inherited per page otherwise) before a later publication reads
/// it. (`answer_changes` would refetch rather than build it.)
#[test]
fn every_published_generation_already_holds_the_alias_relation() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let dir = graph(&[
        ("pages/A.md", "- start\n"),
        ("pages/B.md", "alias:: Bee\n\n- [[Shared]]\n"),
    ]);
    // No inventory read: the editor's `[[` completion is the first reader.
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    let held = |what: &str| {
        let view = store.whole_graph().unwrap();
        assert!(view.graph.alias_list_built(), "{what}: no alias relation");
        view
    };
    let view = held("open");
    view.complete_page_names("Sh", 20, None, false, None);
    assert!(view.graph.referenced_name_table_built().is_some());
    drop(view);
    // The table rides on, and every later generation has the relation
    // before a delta reads it: the saves are deltas, not refetches.
    for raw in ["[[Brand New]]", "[[Bee]] [[Second]]", "plain"] {
        let (changed, deltas) = save(&store, "pages/A.md", set_block(raw));
        assert!(changed, "{raw}");
        assert!(deltas.is_some(), "{raw}: a delta, not a refetch");
        held(raw);
    }
    fs::write(dir.path().join("pages/B.md"), "alias:: Bee, Wasp\n\n- x\n").unwrap();
    settle(&store, "external alias edit", |s| {
        names(s).contains(&"Wasp".to_owned())
    });
    held("external alias edit");
    store.close();
}

/// `[[` completion visits only the editing page per keystroke (the old union
/// re-read every page's names on every call), with the same answers as the
/// page-by-page union (`referenced_page_names_for_editor_walk`).
#[test]
fn bracket_completion_reads_the_resident_table_not_every_page() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let mut files = vec![
        (
            "pages/Editing.md".to_owned(),
            "- [[Typed Na]] [[Kept]]\n- [[Other Block]]\n".to_owned(),
        ),
        (
            "pages/Twin.md".to_owned(),
            "- [[kept]] [[Only Twin]]\n".to_owned(),
        ),
    ];
    for i in 0..200 {
        files.push((
            format!("pages/P{i}.md"),
            format!("- [[Hub]] [[Name {i}]]\n"),
        ));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let (_dir, store) = fixture(&files);
    let view = store.whole_graph().unwrap();
    let id = view
        .graph
        .pages
        .iter()
        .find(|(entry, _)| entry.name == "Editing")
        .unwrap()
        .1
        .roots[0]
        .uuid
        .to_string();
    crate::model::referenced_names::take_page_probes();
    for (k, typed) in ["Ty", "Typ", "Type"].into_iter().enumerate() {
        let hits = view.complete_page_names(
            typed,
            20,
            Some(("Editing", &id, "[[Kept]] [[Baseline Only]]")),
            false,
            None,
        );
        assert!(
            hits.iter().all(|(entry, _)| entry.name != "Typed Na"),
            "baseline hides the live typed name"
        );
        if k == 0 {
            assert!(view
                .complete_page_names(
                    "Baseline",
                    20,
                    Some(("Editing", &id, "[[Kept]] [[Baseline Only]]")),
                    false,
                    None
                )
                .iter()
                .any(|(entry, _)| entry.name == "Baseline Only"));
        }
    }
    let probes = crate::model::referenced_names::take_page_probes();
    assert!(
        probes <= 4,
        "pages visited by 4 completions: {probes} (old code: every page per call)"
    );
    for baseline in [
        None,
        Some(("Editing", id.as_str(), "[[Kept]] [[Baseline Only]]")),
        Some(("Editing", id.as_str(), "")),
        Some(("Editing", id.as_str(), "[[KEPT]] [[hub]]")),
        Some(("Twin", "no-such-block", "")),
        Some(("Missing Page", id.as_str(), "[[x]]")),
    ] {
        let mut table: Vec<String> = view
            .graph
            .referenced_names_for_completion(baseline)
            .into_iter()
            .map(|name| name.into_owned())
            .collect();
        let mut walk = view.graph.referenced_page_names_for_editor_walk(baseline);
        table.sort();
        walk.sort();
        assert_eq!(table, walk, "{baseline:?}");
    }
    store.close();
}

/// Property-name completion is one keys-only walk per session; values come
/// for the chosen key only.
#[test]
fn property_completion_splits_keys_from_one_keys_values() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "pages/A.md",
            "type:: [[Book]], [[Paper]]\n- status:: done\n  rating:: 5\n",
        ),
        (
            "pages/B.md",
            "- status:: todo\n- id:: 00000000-0000-4000-8000-000000000001\n",
        ),
    ]);
    let view = store.whole_graph().unwrap();
    let full = [
        ("rating", vec!["5"]),
        ("status", vec!["done", "todo"]),
        ("type", vec!["[[Book]]", "[[Paper]]"]),
    ]
    .map(|(key, values)| {
        (
            key.to_string(),
            values.into_iter().map(String::from).collect::<Vec<_>>(),
        )
    });
    let walks = || crate::query::PROPERTY_FACET_PAGE_WALKS.with(|walks| walks.replace(0));
    walks();
    let facets = |policy| view.property_facets(policy);
    let keys = facets(crate::FacetPolicy::CompletionKeys);
    assert_eq!(
        keys,
        full.iter()
            .map(|(key, _)| (key.clone(), Vec::new()))
            .collect::<Vec<_>>()
    );
    assert_eq!(walks(), 2, "one walk over the two pages");
    for row in &full {
        assert_eq!(
            facets(crate::FacetPolicy::CompletionValues(row.0.clone())),
            [row.clone()]
        );
    }
    assert!(facets(crate::FacetPolicy::CompletionValues("no-such-key".into())).is_empty());
    store.close();
}

/// Resident cost of the name table on a real-sized graph (og-perf-names
/// receipt), not a gate: `TINE_NAMES_PROBE=<copy of a generated graph> cargo
/// test -p tine-store --lib names_table_resident_probe -- --ignored --nocapture`.
/// Per key and per referring slot: persistent tree node and entry allocations,
/// plus the key and spelling bytes; each heap block rounded to 16 B.
#[test]
#[ignore]
fn names_table_resident_probe() {
    let Ok(dir) = std::env::var("TINE_NAMES_PROBE") else {
        return;
    };
    let store = Store::open(std::path::Path::new(&dir), Default::default())
        .unwrap()
        .0;
    let view = store.whole_graph().unwrap();
    let table = view.graph.referenced_name_table();
    let round = |bytes: usize| bytes.div_ceil(16) * 16;
    let (mut keys, mut slots, mut bytes) = (0usize, 0usize, 0usize);
    for (key, referrers) in table.iter() {
        keys += 1;
        let members = referrers.slots().count();
        slots += members;
        bytes += round(16 + 40)
            + round(
                16 + std::mem::size_of::<(String, crate::model::referenced_names::KeyReferrers)>(),
            )
            + round(key.len())
            + round(referrers.spelling.len())
            + members * (round(16 + 40) + round(16 + 8));
    }
    let pages = view.graph.pages.len();
    println!(
        "names table: pages={pages} keys={keys} referrer_slots={slots} bytes={bytes} bytes_per_page={:.1}",
        bytes as f64 / pages as f64
    );
    store.close();
}

/// What `[[name]]` opens, as the window reads it: the `All` entry's `link`,
/// else the entry itself; with the entry's `empty_alias` bit.
fn window_link(store: &Store, name: &str) -> (String, bool, bool) {
    let key = tine_names::page_key(name);
    let view = store.whole_graph().unwrap();
    let inventory = view.inventory(InventoryScope::All);
    let entry = inventory
        .0
        .iter()
        .find(|entry| !entry.is_journal && tine_names::page_key(&entry.name) == key)
        .unwrap_or_else(|| panic!("{name} listed"))
        .clone();
    let link = entry.link.clone().unwrap_or(crate::LinkTarget {
        name: entry.name.clone(),
        is_journal: entry.is_journal,
        path: entry.target.page_owner().cloned(),
    });
    // The per-name oracle is the same answer.
    assert_eq!(
        view.link_target(name),
        link,
        "link_target({name}) vs inventory"
    );
    (link.name, link.is_journal, entry.empty_alias)
}

/// R13-C4: Machine Learning's `alias:: ML` never redirects the real ML file,
/// across empty/blank/property-only/populated content shapes.
#[test]
fn real_file_opens_itself_even_when_empty_and_aliased() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let owner = ("pages/Machine Learning.md", "alias:: ML\n\n- ml\n");
    let notes = ("pages/Notes.md", "- [[ML]]\n");
    let cases = [
        ("no blocks", ""),
        ("a blank line", "\n"),
        ("one empty block", "- \n"),
        ("one block with a space", "-  \n"),
        ("two empty blocks", "- \n- \n"),
        ("page properties only", "tags:: x\n"),
        ("a title only", "title:: ML\n"),
        ("content", "- my own ML notes\n"),
    ];
    for (what, text) in cases {
        let (_dir, store) = fixture(&[owner, notes, ("pages/ML.md", text)]);
        let (name, journal, empty_alias) = window_link(&store, "ML");
        assert_eq!(
            (name.as_str(), journal),
            ("ML", false),
            "{what}: [[ML]] opens"
        );
        assert!(!empty_alias, "{what}: retired empty_alias flag");
        // Still a real page: listed with its own file.
        let view = store.whole_graph().unwrap();
        assert!(
            matches!(view.resolve("ML", false), tine_names::Resolved::Existing { ref id, .. } if id.as_str() == "pages/ML.md"),
            "{what}: ML.md is still the page named ML"
        );
        store.close();
    }
    // No page declares the name: the empty file opens itself.
    let (_dir, store) = fixture(&[notes, ("pages/ML.md", "")]);
    assert_eq!(window_link(&store, "ML"), ("ML".into(), false, false));
    store.close();
    // A journal declarer cannot displace an empty ordinary file either.
    let (_dir, store) = fixture(&[
        ("journals/2026_10_27.md", "alias:: n/y\n\n- see [[A]]\n"),
        ("pages/N%2Fy.md", ""),
    ]);
    assert_eq!(window_link(&store, "N/y"), ("N/y".into(), false, false));
    store.close();
}

/// Typing, clearing, adding or dropping the colliding alias changes no live
/// opening and signals no inventory refresh. The held inventory equals a fresh read.
#[test]
fn real_file_opening_is_independent_of_content_and_alias_edits() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/Machine Learning.md", "alias:: ML\n\n- ml\n"),
        ("pages/Notes.md", "- [[ML]]\n"),
        ("pages/ML.md", ""),
    ]);
    let step = |store: &Arc<Store>, id: &str, edit: &dyn Fn(&mut tine_core::model::PageDto)| {
        let mut held = inventory(store);
        let (changed, deltas) = save(store, id, |doc| edit(doc));
        match deltas {
            Some(deltas) => deltas.iter().for_each(|delta| apply(&mut held, delta)),
            None => held = inventory(store),
        }
        let fresh = inventory(store);
        assert_eq!(held, fresh, "the window's inventory after saving {id}");
        changed
    };
    assert_eq!(window_link(&store, "ML").0, "ML");
    let typed = |text: &'static str| {
        move |doc: &mut tine_core::model::PageDto| {
            doc.blocks = vec![tine_core::model::BlockDto {
                raw: text.to_owned(),
                ..Default::default()
            }];
        }
    };
    assert!(
        !step(&store, "pages/ML.md", &typed("m")),
        "first character does not change the inventory"
    );
    assert_eq!(window_link(&store, "ML"), ("ML".into(), false, false));
    assert!(
        !step(&store, "pages/ML.md", &typed("")),
        "clearing does not change the inventory"
    );
    assert_eq!(window_link(&store, "ML"), ("ML".into(), false, false));
    let pre = |text: Option<&'static str>| {
        move |doc: &mut tine_core::model::PageDto| doc.pre_block = text.map(str::to_owned)
    };
    assert!(!step(&store, "pages/Machine Learning.md", &pre(None)));
    assert_eq!(window_link(&store, "ML"), ("ML".into(), false, false));
    assert!(!step(
        &store,
        "pages/Machine Learning.md",
        &pre(Some("alias:: ML"))
    ));
    assert_eq!(window_link(&store, "ML"), ("ML".into(), false, false));
    store.close();
}

/// CM step 2 batch 14 (S8 follow-up, OG `text.cljs namespace-page?`): a
/// relative path or a URL is not a namespace, so `[[./x]]`, `[[../x/y]]` and
/// `[[https://a.b/c]]` make no parent page (`.`, `..`, `https:`, `../x`, ...)
/// and are no reference to one; an ordinary `[[a/b]]` still does both.
#[test]
fn relative_and_url_names_make_no_namespace_parents() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/Dot.md", "title:: .\n\n- the page named dot\n"),
        (
            "pages/Notes.md",
            "- [[./x]] [[../x/y]] [[https://a.b/c]] [[a/b]]\n",
        ),
    ]);
    let mut listed = fileless(&store);
    listed.sort();
    assert_eq!(
        listed,
        [
            ("../x/y".to_owned(), false),
            ("./x".to_owned(), false),
            ("a".to_owned(), true),
            ("a/b".to_owned(), false),
            ("https://a.b/c".to_owned(), false),
        ]
    );
    let view = store.whole_graph().unwrap();
    let mut names = view.graph.reference_only_page_names();
    names.sort_unstable();
    assert_eq!(names, ["../x/y", "./x", "a", "a/b", "https://a.b/c"]);
    // Linked References: `[[./x]]` is no reference to the page named `.`,
    // `[[a/b]]` still is one to `a`.
    assert!(view.backlinks(".").unwrap().is_empty());
    assert!(view.backlinks("..").unwrap().is_empty());
    assert!(view.backlinks("https:").unwrap().is_empty());
    assert_eq!(view.backlinks("a").unwrap().len(), 1);
    // The live path agrees: naming a relative name adds no parent; removing
    // an ordinary child removes its parent.
    let parents = |store: &Store| -> Vec<String> {
        let mut names: Vec<String> = fileless(store)
            .into_iter()
            .filter(|(_, parent)| *parent)
            .map(|(name, _)| name)
            .collect();
        names.sort();
        names
    };
    assert_eq!(parents(&store), ["a"]);
    assert_patch(&store, "pages/Notes.md", "[[./y/z]] [[http://h/p/q]]");
    assert_eq!(parents(&store), Vec::<String>::new());
    assert_patch(&store, "pages/Notes.md", "[[b/c]] [[./y/z]]");
    assert_eq!(parents(&store), ["b"]);
    store.close();
}

/// CM step 2 batch 14 (S8 follow-up, OG `search/db.cljs
/// make-pages-title-indice!`: page search indexes every page entity): `[[`
/// completion (and quick switch) offers a namespace parent as a page, once,
/// from the same answer the inventory lists; a parent some file claims, some
/// reference names or the editing block's own unsaved draft alone supplies is
/// not offered as a second row.
#[test]
fn bracket_completion_offers_namespace_parents() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        ("pages/x.md", "title:: Work/Plan\n- body\n"),
        (
            "pages/Notes.md",
            "- [[Area/Sub/Leaf]] [[./rel/x]] [[Named]] [[Named/Kid]]\n",
        ),
        ("pages/Owned%2FChild.md", "- c\n"),
        ("pages/Owned.md", "- the parent has its own file\n"),
        ("pages/Editing.md", "- [[Draft/Chapter]]\n"),
    ]);
    let view = store.whole_graph().unwrap();
    let rows = |query: &str, editor: Option<(&str, &str, &str)>| -> Vec<String> {
        view.complete_page_names(query, 50, editor, false, None)
            .into_iter()
            .map(|(entry, _)| entry.name)
            .collect()
    };
    let once = |rows: &[String], name: &str| rows.iter().filter(|row| row.as_str() == name).count();
    // Parents of a file name and of referenced names, each once.
    assert_eq!(once(&rows("Work", None), "Work"), 1);
    assert_eq!(once(&rows("Area", None), "Area"), 1);
    assert_eq!(once(&rows("Area/Sub", None), "Area/Sub"), 1);
    // A parent a reference names, or a file claims, is the ordinary row only.
    assert_eq!(once(&rows("Named", None), "Named"), 1);
    assert_eq!(once(&rows("Owned", None), "Owned"), 1);
    // Relative and URL names make no parent.
    assert!(rows(".", None).iter().all(|row| row != "." && row != ".."));
    assert_eq!(once(&rows("rel", None), "./rel"), 0);
    // Every parent the inventory lists is offered, and only those.
    let inventory = view.inventory(InventoryScope::All);
    for entry in &inventory.0 {
        if entry.namespace_parent {
            assert_eq!(
                once(&rows(&entry.name, None), &entry.name),
                1,
                "{}",
                entry.name
            );
        }
    }
    // The editor baseline: `Draft` exists only because the editing block's
    // autosaved draft names `Draft/Chapter`; its baseline lacks the name,
    // so the draft supplies no parent there.
    let id = view
        .graph
        .pages
        .iter()
        .find(|(entry, _)| entry.name == "Editing")
        .unwrap()
        .1
        .roots[0]
        .uuid
        .to_string();
    assert_eq!(once(&rows("Draft", None), "Draft"), 1);
    assert_eq!(once(&rows("Draft", Some(("Editing", &id, ""))), "Draft"), 0);
    assert_eq!(
        once(
            &rows("Draft", Some(("Editing", &id, "[[Draft/Chapter]]"))),
            "Draft"
        ),
        1
    );
    store.close();
}

/// Each listed row's namespace tree parent candidate, keyed
/// `(journal?, name)`: `Some((journal?, name))` or `None`.
fn tree_parents(store: &Store) -> BTreeMap<(bool, String), Option<(bool, String)>> {
    store
        .whole_graph()
        .unwrap()
        .inventory(InventoryScope::All)
        .0
        .iter()
        .map(|entry| {
            (
                (entry.is_journal, entry.name.clone()),
                entry
                    .parent
                    .as_ref()
                    .map(|parent| (parent.is_journal, parent.name.clone())),
            )
        })
        .collect()
}

fn page(name: &str) -> Option<(bool, String)> {
    Some((false, name.to_owned()))
}

/// A day's tree parent candidate is a page whose page key has fewer
/// `/`-separated parts, and every other typed candidate obeys the same check.
/// Each row: (case, config, files, expected candidates of the named rows; an
/// unlisted name is asserted absent).
#[test]
fn slash_day_parents_need_a_parent_with_fewer_parts() {
    let _guard = crate::test_transactions::integration_lock();
    type Expect<'a> = &'a [((bool, &'a str), Option<Option<(bool, String)>>)];
    let cases: &[(&str, &str, &[(&str, &str)], Expect)] = &[
        (
            // Each title's ISO prefix names the other day. Neither
            // accepts the other (equal depth); both stay listed.
            "swapped slash",
            "yyyy-dd-MM/0",
            &[
                ("journals/2026_11_02.md", "- notes\n"),
                ("journals/2026_02_11.md", "- notes\n"),
            ],
            &[
                ((true, "2026-02-11/0"), Some(None)),
                ((true, "2026-11-02/0"), Some(None)),
                ((false, "2026-02-11"), None),
                ((false, "2026-11-02"), None),
            ],
        ),
        (
            // The prefix names the same day: never its own parent.
            "same-day prefix",
            "yyyy-MM-dd/0",
            &[("journals/2026_11_02.md", "- notes\n")],
            &[((true, "2026-11-02/0"), Some(None))],
        ),
        (
            // The day's ordinary prefix page is accepted; that page's ISO
            // prefix names the deeper day again and is refused.
            "mixed cycle",
            "yyyy-MM-dd/0/0",
            &[("journals/2026_11_02.md", "- notes\n")],
            &[
                ((true, "2026-11-02/0/0"), Some(page("2026-11-02/0"))),
                ((false, "2026-11-02/0"), Some(None)),
            ],
        ),
        (
            "ys3",
            "dd/MM/yyyy",
            &[
                ("journals/2026_11_02.md", "- 2026\n"),
                ("journals/2027_11_02.md", "title:: 2026-11-02\n- target\n"),
                ("pages/physical.md", "title:: 2026-11-02\n- target\n"),
                (
                    "pages/Notes.md",
                    "- year-less [[11-02]]\n- alternate 2027 [[02/11/2027]]\n- default 2026 [[Nov 2nd, 2026]]\n",
                ),
            ],
            &[
                ((true, "02/11/2026"), Some(page("02/11"))),
                ((true, "02/11/2027"), Some(page("02/11"))),
                ((false, "02/11"), Some(page("02"))),
            ],
        ),
        (
            // Nonblank title-derived seed: the journal supplies its month
            // and year without any reference; a blank journal lists its own
            // day but no month, so its candidate names no listed row.
            "nonblank seed",
            "yyyy/MM/dd",
            &[
                ("journals/2026_11_02.md", "- notes\n"),
                ("journals/2026_12_01.md", ""),
            ],
            &[
                ((true, "2026/11/02"), Some(page("2026/11"))),
                ((false, "2026/11"), Some(page("2026"))),
                ((false, "2026"), Some(None)),
                ((true, "2026/12/01"), Some(page("2026/12"))),
                ((false, "2026/12"), None),
            ],
        ),
        (
            // Fileless mentioned day and an ordinary name beside it.
            "fileless mentioned day",
            "yyyy/MM/dd",
            &[("pages/R.md", "- [[2026/11/02]] [[2026/11/Notes]]\n")],
            &[
                ((true, "2026/11/02"), Some(page("2026/11"))),
                ((false, "2026/11/Notes"), Some(page("2026/11"))),
                ((false, "2026/11"), Some(page("2026"))),
            ],
        ),
    ];
    for (case, title, files, expect) in cases {
        let config = format!("{{:journal/page-title-format \"{title}\"}}\n");
        let mut all = vec![("logseq/config.edn", config.as_str())];
        all.extend_from_slice(files);
        let (_dir, store) = fixture(&all);
        let parents = tree_parents(&store);
        for ((journal, name), want) in *expect {
            assert_eq!(
                parents.get(&(*journal, (*name).to_owned())),
                want.as_ref(),
                "{case}: parent of {name:?} in {parents:#?}"
            );
        }
        store.close();
    }
}

/// ys5 (a pages file claims a day by `title::`; its displayed title supplies
/// the namespace), an alias-only month (its row is an alias, so the day's
/// candidate parent is not a namespace page), and a populated month whose
/// file goes away: the day supplies the month again as a fileless page.
#[test]
fn slash_day_parents_follow_the_displayed_title_and_month_rename() {
    let _guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"dd/MM/yyyy\" :journal/file-name-format \"yyyy/MM/dd\" :file/name-format :legacy}\n",
        ),
        ("pages/2026.md", "- notes\n"),
        ("pages/dayphysical.md", "title:: 2026/10/26\n- day\n"),
        ("pages/R.md", "- [[2026/10/26]] [[2026/x]]\n"),
    ]);
    let parents = tree_parents(&store);
    assert_eq!(parents[&(true, "26/10/2026".to_owned())], page("26/10"));
    assert_eq!(parents[&(false, "26/10".to_owned())], page("26"));
    assert_eq!(parents[&(false, "2026/x".to_owned())], page("2026"));
    store.close();

    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy/MM/dd\"}\n",
        ),
        ("journals/2026_11_02.md", "- notes\n"),
        ("pages/Owner.md", "alias:: 2026/11\n\n- owner\n"),
    ]);
    let view = store.whole_graph().unwrap();
    let inventory = view.inventory(InventoryScope::All);
    let month: Vec<_> = inventory
        .0
        .iter()
        .filter(|entry| entry.name == "2026/11")
        .collect();
    assert!(
        month.len() == 1 && matches!(month[0].target, tine_names::Resolved::Alias { .. }),
        "the month is only an alias: {month:?}"
    );
    drop(view);
    assert_eq!(
        tree_place(&store, true, "2026/11/02"),
        (page("2026/11"), true),
        "the candidate is the month before alias opening"
    );
    assert!(
        !node(&store, false, "2026/11"),
        "an alias is no tree node, so the day has no edge"
    );
    store.close();

    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy/MM/dd\"}\n",
        ),
        ("journals/2026_11_02.md", "- notes\n"),
        ("pages/Month.md", "title:: 2026/11\n\n- November review\n"),
    ]);
    assert_eq!(
        tree_parents(&store)[&(true, "2026/11/02".to_owned())],
        page("2026/11")
    );
    let month = PageId::from("pages/Month.md");
    let mut tx = store.page_plan(Some(EditKind::DeletePage));
    tx.trash(
        &month.file(),
        store.page(&month).unwrap().rev,
        crate::TrashIf::Any,
    );
    apply_plan(&store, tx);
    let view = store.whole_graph().unwrap();
    let inventory = view.inventory(InventoryScope::All);
    let month: Vec<_> = inventory
        .0
        .iter()
        .filter(|entry| entry.name == "2026/11")
        .collect();
    assert!(
        month.len() == 1
            && month[0].namespace_parent
            && matches!(month[0].target, tine_names::Resolved::Absent { .. }),
        "the day supplies the month again: {month:?}"
    );
    drop(view);
    let parents = tree_parents(&store);
    assert_eq!(parents[&(true, "2026/11/02".to_owned())], page("2026/11"));
    assert_eq!(parents[&(false, "2026/11".to_owned())], page("2026"));
    store.close();
}

/// The publication delta carries the same tree parent as a fresh read for a
/// fileless day whose mention is added to and removed from a resident graph
/// (`assert_patch` compares every row's parent), and a blank journal's
/// month appears and goes as a reference-only page in a delta while the day
/// keeps its one candidate.
#[test]
fn fileless_slash_day_parent_travels_in_the_delta() {
    let _guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy/MM/dd\"}\n",
        ),
        ("pages/R.md", "- start\n"),
        ("journals/2026_12_01.md", ""),
    ]);
    assert_patch(&store, "pages/R.md", "[[2026/11/02]]");
    assert_eq!(
        tree_parents(&store)[&(true, "2026/11/02".to_owned())],
        page("2026/11")
    );
    assert_patch(&store, "pages/R.md", "[[2026/11/02]] [[2026/11/Notes]]");
    assert_patch(&store, "pages/R.md", "[[2026/11/Notes]]");
    // The blank journal does not list its month: the month's row comes and
    // goes in a delta, and the day's own row, which no delta carries, keeps
    // its candidate.
    let day = (page("2026/12"), true);
    assert_eq!(tree_place(&store, true, "2026/12/01"), day);
    assert!(!node(&store, false, "2026/12"));
    assert_patch(&store, "pages/R.md", "[[2026/12]]");
    assert_eq!(tree_place(&store, true, "2026/12/01"), day);
    assert!(node(&store, false, "2026/12"));
    assert_patch(&store, "pages/R.md", "start");
    assert_eq!(tree_place(&store, true, "2026/12/01"), day);
    assert!(!node(&store, false, "2026/12"));
    assert!(!tree_parents(&store).contains_key(&(true, "2026/11/02".to_owned())));
    store.close();
}

/// Declaring the month as an alias takes its tree node away from a day file
/// the delta does not carry, and dropping the alias gives it back: both
/// travel as the month's own row in a delta equal to a fresh read, and the
/// day's candidate never changes.
#[test]
fn an_alias_month_travels_in_the_delta() {
    let _guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy/MM/dd\"}\n",
        ),
        ("journals/2026_11_02.md", "- notes\n"),
        ("pages/Owner.md", "- owner\n"),
    ]);
    let pre = |text: Option<&'static str>| {
        move |doc: &mut tine_core::model::PageDto| doc.pre_block = text.map(str::to_owned)
    };
    let day = (page("2026/11"), true);
    assert_eq!(tree_place(&store, true, "2026/11/02"), day);
    assert!(node(&store, false, "2026/11"));
    assert_patch_edit(
        &store,
        "pages/Owner.md",
        "alias:: 2026/11",
        pre(Some("alias:: 2026/11")),
    );
    assert_eq!(tree_place(&store, true, "2026/11/02"), day);
    assert!(!node(&store, false, "2026/11"), "the month's node went");
    assert_patch_edit(&store, "pages/Owner.md", "no alias", pre(None));
    assert_eq!(tree_place(&store, true, "2026/11/02"), day);
    assert!(node(&store, false, "2026/11"), "the month's node came back");
    store.close();
}

/// Whether the inventory lists a tree node of this kind and page key: a row
/// that is no alias (what the tree attaches a candidate to).
fn node(store: &Store, journal: bool, name: &str) -> bool {
    let key = tine_names::page_key(name);
    store
        .whole_graph()
        .unwrap()
        .inventory(InventoryScope::All)
        .0
        .iter()
        .any(|entry| {
            entry.is_journal == journal
                && tine_names::page_key(&entry.name) == key
                && !matches!(entry.target, tine_names::Resolved::Alias { .. })
        })
}

/// The row's tree answers: (parent candidate, namespace day).
fn tree_place(store: &Store, journal: bool, name: &str) -> (Option<(bool, String)>, bool) {
    let view = store.whole_graph().unwrap();
    let inventory = view.inventory(InventoryScope::All);
    let entry = inventory
        .0
        .iter()
        .find(|entry| entry.is_journal == journal && entry.name == name)
        .unwrap_or_else(|| panic!("{name:?} is listed"));
    (
        entry
            .parent
            .as_ref()
            .map(|parent| (parent.is_journal, parent.name.clone())),
        entry.namespace_day,
    )
}

/// The candidate's page key, for candidates whose spelling is a reference's.
fn candidate_key(store: &Store, journal: bool, name: &str) -> Option<(bool, String)> {
    tree_place(store, journal, name)
        .0
        .map(|(journal, name)| (journal, tine_names::page_key(&name)))
}

/// Parent part counts and days read folded keys: a month spelled with a
/// boundary slash still counts two parts, so the day nests under it, and the
/// month itself nests under the year (a prefix that folds to the row's own
/// key is skipped, as `a/b/` lies below `a`); an absent month is no node; a
/// title whose every prefix folds to an empty key is no namespace day.
#[test]
fn slash_day_places_read_folded_keys() {
    let _guard = crate::test_transactions::integration_lock();
    for month in ["2026/11/", "/2026/11", "/2026/11/"] {
        let refs = format!("- [[{month}]]\n");
        let (_dir, store) = fixture(&[
            (
                "logseq/config.edn",
                "{:journal/page-title-format \"yyyy/MM/dd\"}\n",
            ),
            ("journals/2026_11_02.md", ""),
            ("pages/R.md", refs.as_str()),
        ]);
        assert_eq!(
            tree_place(&store, true, "2026/11/02"),
            (page("2026/11"), true),
            "{month:?}"
        );
        assert!(node(&store, false, "2026/11"), "{month:?}");
        assert_eq!(
            candidate_key(&store, false, month),
            Some((false, "2026".to_owned())),
            "{month:?}"
        );
        assert!(node(&store, false, "2026"), "{month:?}");
        store.close();
    }
    let (_dir, store) = fixture(&[("pages/R.md", "- [[a/b/]]\n"), ("pages/a%2Fc.md", "- c\n")]);
    assert_eq!(tree_place(&store, false, "a/b/"), (page("a"), false));
    assert!(node(&store, false, "a"));
    store.close();
    // Absent month: a blank journal seeds nothing and nothing names it.
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy/MM/dd\"}\n",
        ),
        ("journals/2026_11_02.md", ""),
    ]);
    assert_eq!(
        tree_place(&store, true, "2026/11/02"),
        (page("2026/11"), true)
    );
    assert!(!node(&store, false, "2026/11"));
    store.close();
    for (title, name, root) in [
        ("/yyyy-MM-dd", "/2026-11-02", false),
        ("//yyyy-MM-dd", "//2026-11-02", false),
        ("///yyyy-MM-dd", "///2026-11-02", false),
        ("yyyy-MM-dd/0", "2026-11-02/0", true),
    ] {
        let config = format!("{{:journal/page-title-format \"{title}\"}}\n");
        let (_dir, store) = fixture(&[
            ("logseq/config.edn", config.as_str()),
            ("journals/2026_11_02.md", "- notes\n"),
        ]);
        assert_eq!(tree_place(&store, true, name), (None, root), "{title:?}");
        store.close();
    }
}

/// A blank day titled with whitespace before a `/` (`2026/11 /02`): its
/// candidate is the folded month `2026/11`, which is not a literal prefix of
/// the day's key. Adding the month's first reference and removing it again
/// travel as deltas equal to a fresh read (no refetch), and the day's row
/// keeps its candidate throughout, so the tree attaches it exactly while the
/// month is listed.
#[test]
fn a_spaced_slash_day_keeps_its_folded_month_through_deltas() {
    let _guard = crate::test_transactions::integration_lock();
    for space in [" ", "  ", "\u{a0}"] {
        let config = format!("{{:journal/page-title-format \"yyyy/MM{space}/dd\"}}\n");
        let (_dir, store) = fixture(&[
            ("logseq/config.edn", config.as_str()),
            ("journals/2026_11_02.md", ""),
            ("pages/R.md", "- start\n"),
        ]);
        let day = format!("2026/11{space}/02");
        let month = Some((false, "2026/11".to_owned()));
        assert_eq!(candidate_key(&store, true, &day), month, "{space:?}");
        assert!(!node(&store, false, "2026/11"), "{space:?}");
        assert_patch(&store, "pages/R.md", "[[2026/11]]");
        assert_eq!(candidate_key(&store, true, &day), month, "{space:?}");
        assert!(node(&store, false, "2026/11"), "{space:?}");
        assert_patch(&store, "pages/R.md", "start");
        assert_eq!(candidate_key(&store, true, &day), month, "{space:?}");
        assert!(!node(&store, false, "2026/11"), "{space:?}");
        store.close();
    }
}

/// Blank pages under a date-normalised prefix (`2026/11/2/Notes` names the
/// day `2026/11/02`): each one's candidate is that day, whether or not it is
/// listed, and a link to the day comes and goes in a delta equal to a fresh
/// read.
#[test]
fn a_date_normalised_prefix_names_its_day_through_deltas() {
    let _guard = crate::test_transactions::integration_lock();
    let (_dir, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy/MM/dd\"}\n",
        ),
        ("pages/2026%2F11%2F2%2FNotes.md", ""),
        ("pages/2026%2F1%2F02%2FNotes.md", ""),
        ("pages/2026%2F1%2F2%2FNotes.md", ""),
        ("pages/R.md", "- start\n"),
    ]);
    let pages = [
        ("2026/11/2/Notes", "2026/11/02"),
        ("2026/1/02/Notes", "2026/01/02"),
        ("2026/1/2/Notes", "2026/01/02"),
    ];
    let check = |store: &Store, listed: bool| {
        for (name, day) in pages {
            assert_eq!(
                candidate_key(store, false, name),
                Some((true, day.to_owned())),
                "{name:?}"
            );
            assert_eq!(node(store, true, day), listed, "{day:?}");
        }
    };
    check(&store, false);
    assert_patch(&store, "pages/R.md", "[[2026/11/02]] [[2026/01/02]]");
    check(&store, true);
    assert_patch(&store, "pages/R.md", "start");
    check(&store, false);
    store.close();
}

/// A page that blank files lie two levels below (`A/<n>/Leaf`) starting to
/// be referenced moves no row: `A/<n>` is not listed, since blank files
/// supply no prefixes. The publication is a delta of `a`'s own row only.
#[test]
fn a_new_page_above_blank_leaves_is_a_one_key_delta() {
    let _guard = crate::test_transactions::integration_lock();
    let mut files: Vec<(String, String)> = (0..200)
        .map(|n| (format!("pages/A%2F{n}%2FLeaf.md"), String::new()))
        .collect();
    files.push(("pages/R.md".into(), "- start\n".into()));
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let (_dir, store) = fixture(&files);
    for raw in ["[[A]]", "start"] {
        let (changed, deltas) = save(&store, "pages/R.md", set_block(raw));
        let deltas = deltas.unwrap_or_else(|| panic!("{raw:?}: a refetch"));
        let keys: Vec<_> = deltas.iter().flat_map(|delta| delta.keys.clone()).collect();
        assert!(changed && keys == ["a"], "{raw:?}: {keys:?}");
    }
    store.close();
}
