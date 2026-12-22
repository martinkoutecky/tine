//! C3W W3 (L03): rename rewrites every reference to the old name that OG's
//! rename rewrites. A nested `[[a [[Target]] c]]` used to lose its inner
//! reference, and a `tags::` value split with the full-width `，` (which the
//! reference evidence counts) was never rewritten.
//!
//! Conceptual model step 2 (batch 6) corrected what the test first claimed
//! about an unmatched `[[`: the parser, not a text scan, says what is a
//! reference, and mldoc 1.5.9 (checked through the lsdoc harness) reads
//! `use [[ to link, then [[Target]] here` as ONE page link named
//! ` to link, then [[Target`, `#[[ opener then #[[Target]]` as ONE tag named
//! ` opener then #[[Target`, and the Org `[[ x and [[file:./Target.org][Target]]`
//! as one labelled link whose target is ` x and [[file:./Target.org`. OG's
//! `rename-update-refs!` (`frontend/handler/page.cljs:393` at `6e7afa8eb`)
//! rewrites only blocks in the renamed page's `:block/_refs`; that link does
//! not reference Target, so OG leaves those spans alone, and Tine renders
//! them as that one link or tag too.
use std::fs;
use std::path::PathBuf;
use tine_ops::pages;
use tine_store::Store;

#[test]
fn rn_c_rename_keeps_org_inline_literals_and_updates_file_links() {
    let _integration_guard = crate::integration_lock();
    for (ext, held, namespace) in [
        ("org", false, false),
        ("ORG", false, false),
        ("Org", false, false),
        ("ORG", true, false),
        ("Org", true, false),
        ("ORG", false, true),
    ] {
        let rel = format!("pages/Notes.{ext}");
        let (root, store) = fixture(&[
            ("pages/Target.org", "* target\n"),
            (&rel, "* [[Target]] and =[[Target]]= and ~[[Target]]~\n* [[file:./Target.org][target file]]\n"),
        ]);
        if namespace {
            fs::write(root.join("pages/Target___child.md"), "- descendant\n").unwrap();
            store.refresh(tine_store::Depth::Bytes).unwrap();
        }
        hosted(&store, |host| {
            if held {
                let window = serde_json::to_value(host.window_reloaded()).unwrap();
                host.open(
                    window["session"].as_u64().unwrap(),
                    window["nextId"].as_u64().unwrap(),
                    &tine_names::PageId::from(rel.as_str()),
                    "Notes",
                )
                .unwrap();
            }
            pages::rename_or_merge_page(&store, host, "Target", "Renamed", None, None, &[], None)
        })
        .unwrap();
        if namespace {
            assert!(root.join("pages/Renamed___child.md").exists());
        }
        assert_eq!(fs::read_to_string(root.join(&rel)).unwrap(),
            "* [[Renamed]] and =[[Target]]= and ~[[Target]]~\n* [[file:./Renamed.org][target file]]\n", "{ext}");
    }
}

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

fn fixture(files: &[(&str, &str)]) -> (PathBuf, std::sync::Arc<Store>) {
    let root = crate::test_support::fresh_dir("tine-c3w-w3-");
    for dir in ["pages", "journals", "assets", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(
        root.join("logseq/config.edn"),
        "{:file/name-format :triple-lowbar}\n",
    )
    .unwrap();
    for (rel, body) in files {
        fs::write(root.join(rel), body).unwrap();
    }
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    (root, store)
}

#[test]
fn w3_rename_rewrites_references_after_an_unmatched_opener_and_fullwidth_tags() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(&[
        ("pages/Target.md", "- the target\n"),
        (
            "pages/Referrer.md",
            "- use [[ to link, then [[Target]] here\n\
             - a tag #[[ opener then #[[Target]] too\n\
             - nested [[a [[Target]] c]]\n\
             - tagged\n  tags:: Other，Target\n\
             - plain [[Target]]\n",
        ),
        (
            "pages/Org.org",
            "* see [[ x and [[file:./Target.org][Target]] and [[Target]]\n",
        ),
    ]);
    hosted(&store, |host| {
        pages::rename_or_merge_page(&store, host, "Target", "Renamed", None, None, &[], None)
    })
    .unwrap();
    assert!(root.join("pages/Renamed.md").exists());
    let referrer = fs::read_to_string(root.join("pages/Referrer.md")).unwrap();
    assert_eq!(
        referrer,
        // The first two lines hold no reference to Target (see the module
        // comment): left as written. O7 also leaves the nested inner name:
        // changing it would repoint the enclosing page reference.
        "- use [[ to link, then [[Target]] here\n\
         - a tag #[[ opener then #[[Target]] too\n\
         - nested [[a [[Target]] c]]\n\
         - tagged\n  tags:: Other，Renamed\n\
         - plain [[Renamed]]\n"
    );
    let org = fs::read_to_string(root.join("pages/Org.org")).unwrap();
    // The labelled link's target is ` x and [[file:./Target.org` (see the
    // module comment): it is not a reference to Target, so it stays; the
    // plain `[[Target]]` after it is one and is rewritten.
    assert_eq!(
        org, "* see [[ x and [[file:./Target.org][Target]] and [[Renamed]]\n",
        "{org}"
    );
    let _ = fs::remove_dir_all(&root);
}

/// CM step 2 batch 8 (`REG-CM-PREAMBLE-PROSE-REFERENCES`; flips batch 6's
/// declared limit): prose before the first bullet is the page's first block,
/// as in OG (graph-parser `with-pre-block-if-exists`; `rename-update-refs!`
/// walks `:block/_refs`, which holds the pre-block), so a rename rewrites a
/// link there on every page: one holding only prose, one whose blocks also
/// link the page, one held open in a window, one with page properties above
/// the prose (they are rewritten as properties), and an Org page's text
/// before its first heading. A link in a fenced code block there stays.
#[test]
fn a_link_in_prose_before_the_first_bullet_is_rewritten_on_every_page() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(&[
        ("pages/Target.md", "- target\n"),
        ("pages/Prose.md", "[[Target]] in prose\n"),
        (
            "pages/Mixed.md",
            "[[Target]] in prose\n\n- [[Target]] in a block\n",
        ),
        ("pages/Held.md", "[[Target]] held\n\n- [[Target]] block\n"),
        (
            "pages/Props.md",
            "tags:: [[Target]]\n\nsee #Target and [[Target]]\n\n```\n[[Target]]\n```\n\n- body\n",
        ),
        (
            "pages/OrgProse.org",
            "#+title: OrgProse\n\nsee [[Target]] here\n* heading\n",
        ),
    ]);
    hosted(&store, |host| {
        let window = serde_json::to_value(host.window_reloaded()).unwrap();
        host.open(
            window["session"].as_u64().unwrap(),
            window["nextId"].as_u64().unwrap(),
            &tine_names::PageId::from("pages/Held.md"),
            "Held",
        )
        .unwrap();
        pages::rename_or_merge_page(&store, host, "Target", "Renamed", None, None, &[], None)
    })
    .unwrap();
    let read = |rel: &str| fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("pages/Prose.md"), "[[Renamed]] in prose\n");
    assert_eq!(
        read("pages/Mixed.md"),
        "[[Renamed]] in prose\n\n- [[Renamed]] in a block\n"
    );
    assert_eq!(
        read("pages/Held.md"),
        "[[Renamed]] held\n\n- [[Renamed]] block\n"
    );
    assert_eq!(
        read("pages/Props.md"),
        "tags:: [[Renamed]]\n\nsee #Renamed and [[Renamed]]\n\n```\n[[Target]]\n```\n\n- body\n"
    );
    assert_eq!(
        read("pages/OrgProse.org"),
        "#+title: OrgProse\n\nsee [[Renamed]] here\n* heading\n"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn query_collection_authored_atom_names_do_not_collide_on_rename() {
    let _integration_guard = crate::integration_lock();

    // 1 / 01 rename in Markdown and Org: renaming `1` leaves `[01]` and
    // numeric tokens untouched while rewriting `[1]`.
    {
        let (root, store) = fixture(&[
            ("pages/1.md", "- one\n"),
            ("pages/01.md", "- zero-one\n"),
            ("pages/QueryOnly01.md", "- {{query (tags [01])}}\n"),
            ("pages/QueryBoth.md", "- {{query (tags [01 1])}}\n"),
            (
                "pages/QueryMixed.md",
                "- {{query (page-tags [01 1.0 0x10 1/2])}}\n",
            ),
            ("pages/Org01.org", "* {{query (tags [01])}}\n"),
        ]);
        hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, "1", "Renamed", None, None, &[], None)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("pages/QueryOnly01.md")).unwrap(),
            "- {{query (tags [01])}}\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("pages/QueryBoth.md")).unwrap(),
            "- {{query (tags [01 Renamed])}}\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("pages/QueryMixed.md")).unwrap(),
            "- {{query (page-tags [01 1.0 0x10 Renamed/2])}}\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("pages/Org01.org")).unwrap(),
            "* {{query (tags [01])}}\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // Reverse direction: renaming `01` rewrites `[01]` and leaves `[1]` alone.
    {
        let (root, store) = fixture(&[
            ("pages/1.md", "- one\n"),
            ("pages/01.md", "- zero-one\n"),
            ("pages/QueryBoth.md", "- {{query (tags [01 1])}}\n"),
        ]);
        hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, "01", "Renamed", None, None, &[], None)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("pages/QueryBoth.md")).unwrap(),
            "- {{query (tags [Renamed 1])}}\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // Alias `01` on another page: renaming `1` must not overwrite `(tags [01])`.
    {
        let (root, store) = fixture(&[
            ("pages/1.md", "- one\n"),
            ("pages/Other.md", "alias:: 01\n\n- other\n"),
            ("pages/Probe.md", "- {{query (tags [01])}}\n"),
        ]);
        hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, "1", "Renamed", None, None, &[], None)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("pages/Probe.md")).unwrap(),
            "- {{query (tags [01])}}\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // `0N` and `-0` must not collide with `0`.
    {
        let (root, store) = fixture(&[
            ("pages/0.md", "- zero\n"),
            ("pages/Probe0N.md", "- {{query (tags [0N])}}\n"),
            ("pages/ProbeNeg0.md", "- {{query (tags [-0])}}\n"),
        ]);
        hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, "0", "Renamed", None, None, &[], None)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("pages/Probe0N.md")).unwrap(),
            "- {{query (tags [0N])}}\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("pages/ProbeNeg0.md")).unwrap(),
            "- {{query (tags [-0])}}\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // Same-file numeric forms (`0x10`, `1e2`, `1/2`, `2r101`, `36rZ`): the file
    // also links the decoded value so candidate selection visits it; only the
    // link follows, never the distinct collection atom.
    for (from, token) in [
        ("16", "0x10"),
        ("100", "1e2"),
        ("0.5", "1/2"),
        ("5", "2r101"),
        ("35", "36rZ"),
    ] {
        let page_rel = format!("pages/{from}.md");
        let probe_before = format!("- [[{from}]] {{{{query (tags [{token}])}}}}\n");
        let probe_want = format!("- [[Renamed]] {{{{query (tags [{token}])}}}}\n");
        let (root, store) =
            fixture(&[(&page_rel, "- source\n"), ("pages/Probe.md", &probe_before)]);
        hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, from, "Renamed", None, None, &[], None)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("pages/Probe.md")).unwrap(),
            probe_want,
            "same-file {from} vs {token}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // EDN character literal `\a`: renaming `"a"` (or `a`) must not overwrite `[\a]`.
    for (file, title_line, from) in [
        ("pages/QuotedA.md", "title:: \"a\"\n\n- quoted\n", "\"a\""),
        ("pages/a.md", "- plain\n", "a"),
    ] {
        let (root, store) = fixture(&[
            (file, title_line),
            ("pages/Probe.md", "- {{query (tags [\\a])}}\n"),
        ]);
        hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, from, "Renamed", None, None, &[], None)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("pages/Probe.md")).unwrap(),
            "- {{query (tags [\\a])}}\n",
            "char literal \\a when renaming {from}"
        );
        let _ = fs::remove_dir_all(&root);
    }
}

fn assert_adjacent_collection_token_stays_whole(
    other_file: &str,
    other_title: &str,
    from: &str,
    to: &str,
    token: &str,
) {
    let _integration_guard = crate::integration_lock();
    let from_file = format!("pages/{from}.md");
    for (clause, open, close) in [
        ("tags", '[', ']'),
        ("tags", '(', ')'),
        ("page-tags", '[', ']'),
        ("page-tags", '(', ')'),
    ] {
        let probe_before = format!("- [[{from}]] {{{{query ({clause} {open}{token}{close})}}}}\n");
        let probe_want = format!("- [[{to}]] {{{{query ({clause} {open}{token}{close})}}}}\n");
        let (root, store) = fixture(&[
            (other_file, other_title),
            (&from_file, "- target\n"),
            ("pages/Probe.md", &probe_before),
        ]);
        hosted(&store, |host| {
            pages::rename_or_merge_page(&store, host, from, to, None, None, &[], None)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("pages/Probe.md")).unwrap(),
            probe_want,
            "{clause} {open}{token}{close} when renaming {from} -> {to}"
        );
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn query_collection_colon_token_stays_whole_on_rename() {
    assert_adjacent_collection_token_stays_whole(
        "pages/1_30.md",
        "title:: 1:30\n\n- whole\n",
        "30",
        "45",
        "1:30",
    );
}

#[test]
fn query_collection_hash_token_stays_whole_on_rename() {
    assert_adjacent_collection_token_stays_whole(
        "pages/1#Old.md",
        "- whole\n",
        "Old",
        "New",
        "1#Old",
    );
}
