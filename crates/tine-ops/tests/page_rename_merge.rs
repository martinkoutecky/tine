//! Family 16: rename onto an existing page merges (master 7160c501cb88, GH #327;
//! OG `merge-pages!`), and namespaced `title::` pages rebind on rename (GH #451).
use std::fs;
use std::path::{Path, PathBuf};
use tine_names::PageKind;
use tine_ops::pages;
use tine_store::Store;

/// Renames are the page host's (STEP3 §7): each runs through a host started
/// for it under its own app data, as the app's graph binding runs one.
fn hosted<T>(
    store: &std::sync::Arc<tine_store::Store>,
    run: impl FnOnce(&tine_pagehost::PageHost) -> T,
) -> T {
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_pagehost::PageHost::start_for_tests(store, app_data.path()).unwrap();
    run(&host)
}

fn fixture(label: &str, files: &[(&str, &str)]) -> (PathBuf, std::sync::Arc<Store>) {
    let root = crate::test_support::fresh_dir(&format!("tine-rename-merge-{label}-"));
    for dir in ["pages", "journals", "assets"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for (rel, body) in files {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    (root, store)
}

const LOWBAR: &str = "{:file/name-format :triple-lowbar}\n";

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

fn trashed(root: &Path, bytes: &str) -> bool {
    fn walk(dir: &Path, bytes: &str) -> bool {
        fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, bytes)
                } else {
                    fs::read_to_string(path).is_ok_and(|found| found == bytes)
                }
            })
        })
    }
    walk(&root.join("logseq/.recycle"), bytes)
}

/// Master `rename_collision_merges_content_and_rewrites_graph_refs`, in meaning.
#[test]
fn rename_collision_merges_content_and_rewrites_graph_refs() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "master",
        &[
            ("logseq/config.edn", LOWBAR),
            (
                "pages/Old.md",
                "- old body links [[Old]] and [[Old/Child]]\n",
            ),
            ("pages/New.md", "- new body links [[Old]]\n"),
            ("pages/Old___Child.md", "- child of [[Old]]\n"),
            ("pages/Referrer.md", "- see [[Old]] and #Old\n"),
        ],
    );
    let plain = hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "Old", "New", Some("pages/Old.md"))
    });
    assert_eq!(
        plain.unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists,
        "an unconfirmed rename onto an existing page still refuses"
    );
    assert_eq!(read(&root, "pages/New.md"), "- new body links [[Old]]\n");

    hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Old",
            "New",
            Some("pages/Old.md"),
            Some("pages/New.md"),
            &[],
            None,
        )
    })
    .unwrap();

    let merged = read(&root, "pages/New.md");
    assert!(merged.contains("new body links [[New]]"), "{merged}");
    assert!(
        merged.contains("old body links [[New]] and [[New/Child]]"),
        "{merged}"
    );
    assert_eq!(read(&root, "pages/Referrer.md"), "- see [[New]] and #New\n");
    assert_eq!(read(&root, "pages/New___Child.md"), "- child of [[New]]\n");
    assert!(!root.join("pages/Old.md").exists());
    assert!(!root.join("pages/Old___Child.md").exists());
    assert!(
        trashed(&root, "- old body links [[Old]] and [[Old/Child]]\n"),
        "the merged source stays recoverable in graph trash"
    );
    let graph = store.whole_graph().unwrap();
    assert!((graph.resolve(&tine_names::persisted("Old", PageKind::Page))).is_absent());
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// The merge rewrites links in the page that stays, appends to it, and may turn its text before the first bullet into a
/// block, or its first bullet into page properties: a block it had keeps its key or has none, and no other block gets it.
#[test]
fn a_merge_gives_no_block_the_key_of_its_neighbour() {
    let _integration_guard = crate::integration_lock();
    // The page that stays, and which of its blocks (by their first word) keep their key.
    for (there, kept) in [
        ("- a\n- b\n", "a b"),
        ("intro\n\n- a\n- b\n", "a b"),
        ("- alias:: x\n- a\n- b\n", "a b"),
        ("- a [[Old]]\n- b\n- c [[Old]]\n- d\n", "a b c d"),
        ("intro [[Old]]\n\n- a [[Old]]\n- b [[Old]]\n", ""),
        ("- alias:: x\n- a [[Old]]\n- b [[Old]]\n", ""),
        // Nothing says that the last line is `b` rewritten and not the line that came.
        ("- a\n- b [[Old]]\n", "a"),
    ] {
        let files = [("pages/Old.md", "- old [[Old]]\n"), ("pages/New.md", there)];
        let (root, store) = fixture("keys", &files);
        let keys = || -> Vec<(String, String)> {
            let page = store.page(&tine_names::PageId::from("pages/New.md"));
            let word = |raw: &str| raw.split([' ', '\n']).next().unwrap().to_owned();
            let blocks = page.unwrap().doc.blocks.into_iter();
            blocks.map(|b| (word(&b.raw), b.id)).collect()
        };
        store.whole_graph().unwrap();
        let was = keys();
        hosted(&store, |host| {
            let into = Some("pages/New.md");
            pages::rename_or_merge_page(&store, host, "Old", "New", None, into, &[], None)
        })
        .unwrap();
        let now = keys();
        assert_eq!(now.last().unwrap().0, "old", "{there:?}");
        for (word, key) in &was {
            let holder = now.iter().find(|(_, now)| now == key).map(|(word, _)| word);
            assert!(
                holder.is_none_or(|holder| holder == word),
                "{there:?}: {word} is {holder:?}"
            );
            let keeps = kept.split(' ').any(|kept| kept == word);
            assert!(!keeps || holder.is_some(), "{there:?}: {word} lost its key");
        }
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }
}

/// OG `merge-pages!` moves the source's property block with its blocks; the
/// source's identity (`title::`) never renames the survivor, and aliases join.
#[test]
fn rename_merge_keeps_survivor_identity_and_joins_aliases() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "aliases",
        &[
            (
                "pages/Old.md",
                "title:: Old\nalias:: Former, Shared\nicon:: star\n\n- source block\n",
            ),
            ("pages/New.md", "alias:: Shared, Kept\n\n- survivor block\n"),
            ("pages/Ref.md", "- [[Former]] and [[Kept]] and [[Old]]\n"),
        ],
    );
    hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Old",
            "New",
            None,
            Some("pages/New.md"),
            &[],
            None,
        )
    })
    .unwrap();
    let merged = read(&root, "pages/New.md");
    assert!(
        merged.starts_with("alias:: Shared, Kept, Former\nicon:: star\n"),
        "{merged}"
    );
    assert!(merged.contains("- survivor block\n"), "{merged}");
    assert!(merged.contains("- source block\n"), "{merged}");
    // O1 maps the title before O6 demotes it (`mapAtom`, `leftoverPayload`):
    // the leftover line names the destination.
    assert!(
        merged.contains("-\n  title:: New\n"),
        "the source title survives as ordinary block text: {merged}"
    );
    let graph = store.whole_graph().unwrap();
    for name in ["New", "Former", "Kept", "Shared"] {
        let target = graph.resolve(&tine_names::persisted(name, PageKind::Page));
        let owner = target
            .file()
            .unwrap_or_else(|| panic!("{name} lost its page"));
        assert_eq!(owner.as_str(), "pages/New.md", "{name}");
    }
    assert_eq!(
        read(&root, "pages/Ref.md"),
        "- [[Former]] and [[Kept]] and [[New]]\n"
    );
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rename_merge_refuses_before_writing_when_its_confirmation_is_stale() {
    let _integration_guard = crate::integration_lock();
    let files = [
        ("logseq/config.edn", LOWBAR),
        ("pages/Old.md", "- old\n"),
        ("pages/New.md", "- new\n"),
        ("pages/Other.md", "- other\n"),
        ("pages/Old___Kid.md", "- kid\n"),
        ("pages/New___Kid.md", "- existing kid\n"),
        ("pages/Ref.md", "- [[Old]]\n"),
    ];
    let (root, store) = fixture("stale", &files);
    // The confirmed survivor is not the page that now owns the name.
    let wrong = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Old",
            "New",
            None,
            Some("pages/Other.md"),
            &[],
            None,
        )
    });
    assert!(wrong.is_err());
    // A namespace child whose target exists refuses the whole operation.
    let child = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Old",
            "New",
            None,
            Some("pages/New.md"),
            &[],
            None,
        )
    });
    assert_eq!(child.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    for (rel, body) in files {
        assert_eq!(read(&root, rel), body, "{rel} must be untouched");
    }
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rename_merge_refuses_mixed_formats() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "formats",
        &[("pages/Old.org", "* old\n"), ("pages/New.md", "- new\n")],
    );
    let result = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Old",
            "New",
            None,
            Some("pages/New.md"),
            &[],
            None,
        )
    });
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
    assert_eq!(read(&root, "pages/Old.org"), "* old\n");
    assert_eq!(read(&root, "pages/New.md"), "- new\n");
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// GH #451: a namespaced page whose own `title::` names it keeps its identity
/// through a parent rename, for the page and its descendants.
#[test]
fn namespaced_title_pages_rebind_their_own_title_on_rename() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "ns-title",
        &[
            ("pages/proj.md", "title:: Proj\n\n- parent\n"),
            (
                "pages/proj___sub.md",
                "title:: Proj/Sub\n\n- child [[Proj]]\n",
            ),
            ("pages/Loose.md", "title:: Proj/Loose\n\n- elsewhere\n"),
            ("pages/Ref.md", "- [[Proj/Sub]] [[Proj/Loose]]\n"),
        ],
    );
    hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "Proj", "Arch", Some("pages/proj.md"))
    })
    .unwrap();
    assert_eq!(read(&root, "pages/Arch.md"), "title:: Arch\n\n- parent\n");
    assert_eq!(
        read(&root, "pages/Arch%2FSub.md"),
        "title:: Arch/Sub\n\n- child [[Arch]]\n"
    );
    assert_eq!(
        read(&root, "pages/Arch%2FLoose.md"),
        "title:: Arch/Loose\n\n- elsewhere\n"
    );
    assert_eq!(
        read(&root, "pages/Ref.md"),
        "- [[Arch/Sub]] [[Arch/Loose]]\n"
    );
    let graph = store.whole_graph().unwrap();
    for name in ["Arch", "Arch/Sub", "Arch/Loose"] {
        assert!(
            (graph.resolve(&tine_names::persisted(name, PageKind::Page))).is_existing(),
            "{name}"
        );
    }
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// A plain merge never lets the source's `title::` rename the survivor: with
/// no `title::` of its own, the survivor used to take it and change identity.
#[test]
fn plain_merge_never_carries_the_source_title_into_the_survivor_header() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "plain-title",
        &[
            ("pages/src.md", "title:: Source\nnote:: kept\n\n- moved\n"),
            ("pages/dst.md", "- kept\n"),
        ],
    );
    let host = crate::test_host(&store);
    pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
    let merged = read(&root, "pages/dst.md");
    assert!(merged.starts_with("note:: kept\n"), "{merged}");
    assert!(merged.contains("-\n  title:: Source"), "{merged}");
    let graph = store.whole_graph().unwrap();
    assert!((graph.resolve(&tine_names::persisted("dst", PageKind::Page))).is_existing());
    drop(host);
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// Model r6 O3: "No holder, and a page other than the source declares B as
/// an alias: refused, naming the page B opens." Neither the plain rename nor
/// a merge into the declaring page is an answer, and nothing is written.
/// (Before r6 this asked to merge into the alias owner.)
#[test]
fn renaming_onto_another_pages_alias_is_refused_naming_it() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "alias-target",
        &[
            ("pages/Old.md", "- old body\n"),
            ("pages/Owner.md", "alias:: New\n\n- owner body\n"),
            ("pages/Ref.md", "- [[Old]]\n"),
        ],
    );
    let held = pages::RenameBlocked::AliasHeld {
        alias: "New".to_owned(),
        page: "Owner".to_owned(),
        path: "pages/Owner.md".to_owned(),
    };
    for into in [None, Some("pages/Owner.md")] {
        let refusal = hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, "Old", "New", None, into, &[], None)
        })
        .unwrap_err();
        assert_eq!(pages::RenameBlocked::of(&refusal), Some(&held), "{into:?}");
        assert_eq!(read(&root, "pages/Old.md"), "- old body\n");
        assert_eq!(
            read(&root, "pages/Owner.md"),
            "alias:: New\n\n- owner body\n"
        );
        assert_eq!(read(&root, "pages/Ref.md"), "- [[Old]]\n");
        assert!(!root.join("pages/New.md").exists());
    }
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// Rule 2 B1: a reference-only name renamed onto an existing page repoints its
/// references there (OG `merge-pages!` of a page with no blocks), so it also
/// needs the confirmation instead of silently merging.
#[test]
fn reference_only_rename_onto_an_existing_page_needs_the_confirmation() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "ref-only",
        &[
            ("pages/New.md", "- new body\n"),
            ("pages/Ref.md", "- [[Ghost]] and [[New]]\n"),
        ],
    );
    let plain = hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "Ghost", "New", None)
    });
    assert_eq!(plain.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(read(&root, "pages/Ref.md"), "- [[Ghost]] and [[New]]\n");
    let stale = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Ghost",
            "New",
            None,
            Some("pages/Other.md"),
            &[],
            None,
        )
    });
    assert_eq!(stale.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    let outcome = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Ghost",
            "New",
            None,
            Some("pages/New.md"),
            &[],
            None,
        )
    })
    .unwrap();
    assert_eq!(outcome.outcome, pages::RenameOutcome::Merged);
    assert_eq!(read(&root, "pages/Ref.md"), "- [[New]] and [[New]]\n");
    assert_eq!(read(&root, "pages/New.md"), "- new body\n");
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// GH #609: a case-only rename changes spelling and reports the move.
#[test]
fn case_only_rename_reports_renamed() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("case-only", &[("pages/Old.md", "- body\n")]);
    let outcome = hosted(&store, |host| {
        pages::rename_or_merge_page(&store, host, "Old", "old", None, None, &[], None)
    })
    .unwrap();
    assert_eq!(outcome.outcome, pages::RenameOutcome::Renamed);
    assert_eq!(read(&root, "pages/old.md"), "- body\n");
    // The listing, not `exists()`/`read`, which fold case on Windows/macOS:
    // a folding volume must respell the entry too (Q4 alias respell).
    let listed: Vec<String> = fs::read_dir(root.join("pages"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.eq_ignore_ascii_case("old.md"))
        .collect();
    assert_eq!(listed, ["old.md"]);
    let renamed = hosted(&store, |host| {
        pages::rename_or_merge_page(&store, host, "Old", "Fresh", None, None, &[], None)
    })
    .unwrap();
    assert_eq!(renamed.outcome, pages::RenameOutcome::Renamed);
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// Rule 2 B3: an Org merge keeps the source's pre-headline directives:
/// `#+ALIAS:` is united, `#+TITLE:` never renames the survivor, and other
/// directives join the header or move as a block like Markdown properties.
#[test]
fn org_merge_keeps_the_source_directives() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "org-directives",
        &[
            (
                "pages/Old.org",
                "#+TITLE: Old\n#+ALIAS: Former\n#+CATEGORY: work\nfree text\n* source block\n",
            ),
            (
                "pages/New.org",
                "#+ALIAS: Kept\n#+CATEGORY: home\n* survivor block\n",
            ),
        ],
    );
    hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Old",
            "New",
            None,
            Some("pages/New.org"),
            &[],
            None,
        )
    })
    .unwrap();
    let merged = read(&root, "pages/New.org");
    // O6: the united `#+ALIAS:` leaves no remnant; the title and the clashing
    // `#+CATEGORY: work` are leftover lines, which Tine still reads in the
    // quote (references kept, so `leftoverReference` does not refuse). O1
    // maps the title before O6 demotes it: it names the destination.
    assert_eq!(
        merged,
        "#+ALIAS: Kept, Former\n#+CATEGORY: home\n* survivor block\n\
         *\n#+BEGIN_QUOTE\n#+TITLE: New\n#+CATEGORY: work\n#+END_QUOTE\n* free text\n* source block\n"
    );
    let graph = store.whole_graph().unwrap();
    for name in ["New", "Former", "Kept"] {
        let target = graph.resolve(&tine_names::persisted(name, PageKind::Page));
        let owner = target
            .file()
            .unwrap_or_else(|| panic!("{name} lost its page"));
        assert_eq!(owner.as_str(), "pages/New.org", "{name}");
    }
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// Rule 2 B4: a plain merge unites aliases exactly as a rename-merge does.
#[test]
fn plain_merge_unites_aliases_like_the_rename_merge() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "plain-alias",
        &[
            ("pages/src.md", "alias:: Former, Shared\n\n- moved\n"),
            ("pages/dst.md", "alias:: Shared, Kept\n\n- kept\n"),
        ],
    );
    let host = crate::test_host(&store);
    pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
    assert_eq!(
        read(&root, "pages/dst.md"),
        // O6: the blank source header line makes no leftover block.
        "alias:: Shared, Kept, Former\n\n- kept\n- moved\n"
    );
    drop(host);
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// A-V4b: a merge parses both pages from the bytes whose revisions guard its
/// write. While a page host holds a page, reading it answers the host's
/// indexed bytes, which can be older than disk: an edit the host has not yet
/// observed must survive the merge, in the survivor and in the source.
#[test]
fn merge_keeps_edits_held_pages_have_not_indexed() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(
        "held",
        &[("pages/src.md", "- moved\n"), ("pages/dst.md", "- kept\n")],
    );
    let host = crate::test_host(&store);
    store.whole_graph().unwrap();
    for rel in ["pages/src.md", "pages/dst.md"] {
        store.hold_page(&tine_names::PageId::from(rel)).unwrap();
    }
    fs::write(root.join("pages/src.md"), "- moved\n- source edit\n").unwrap();
    fs::write(root.join("pages/dst.md"), "- kept\n- survivor edit\n").unwrap();
    pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
    let merged = read(&root, "pages/dst.md");
    for line in ["- kept", "- survivor edit", "- moved", "- source edit"] {
        assert!(
            merged.contains(line),
            "A-V4b: the merge lost {line:?}:\n{merged}"
        );
    }
    drop(host);
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// A merge answered for a name no file holds is refused, but only after the
/// moves' own refusals: the user must act on an occupied file first.
#[test]
fn a_merge_into_a_free_name_reports_an_occupied_move_first() {
    let _integration_guard = crate::integration_lock();
    let files = [("pages/Old.md", "- old\n"), ("pages/Other.md", "- other\n")];
    for (into, want) in [
        ("pages/Other.md", "belongs to the page"),
        ("pages/Gone.md", "no longer holds the name you chose"),
    ] {
        let (root, store) = fixture("free-merge", &files);
        let choice = pages::RenameChoice::MergeInto(into);
        let error = hosted(&store, |host| {
            pages::rename_page_as(&store, host, "Old", "Free", None, choice, &[], &[])
        })
        .err()
        .unwrap();
        assert!(error.to_string().contains(want), "{into}: {error}");
        for (rel, body) in files {
            assert_eq!(read(&root, rel), body);
        }
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }
}

/// A journal file no date names has no page file to move: its own name again
/// changes nothing, whatever case its file is spelled in.
#[test]
fn renaming_an_undated_journal_file_to_the_same_name_changes_nothing() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("undated-journal", &[("journals/alpha.md", "- a\n")]);
    let result = hosted(&store, |host| {
        pages::rename_page_as(
            &store,
            host,
            "Alpha",
            "Alpha",
            None,
            pages::RenameChoice::Rename,
            &[],
            &[],
        )
    })
    .unwrap();
    assert_eq!(format!("{:?}", result.outcome), "Unchanged");
    assert_eq!(read(&root, "journals/alpha.md"), "- a\n");
    drop(store);
    fs::remove_dir_all(root).unwrap();
}
