use super::*;
use crate::render_query_cache::{QUERY_CACHE_MAX_BYTES, QUERY_CACHE_MAX_ENTRIES};
use std::fs;
use tine_core::query::wire_parse::QueryTextDialect;

// The property value table (REG-PROP-VALUE-LEAD), read by the publishing flags' test.
#[allow(dead_code)]
#[path = "../../tine-text/src/reference_evidence/key_ref_tests.rs"]
mod key_ref_tests;

fn no_refs() -> RefIndex {
    RefIndex::new()
}

mod tests {
    use super::*;

    #[test]
    fn static_child_folds_keep_authored_state_and_all_content() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("pages")).unwrap();
        fs::write(
            dir.path().join("pages/Folds.md"),
            "- Folded [Jump](#b2) [[Folds]]\n  collapsed:: true\n  - Hidden child\n- Open\n  - Visible child\n",
        )
        .unwrap();
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let mut files = HashMap::<String, String>::new();
        publish_graph(
            &graph,
            PageSelection::AllButOptedOut,
            &[],
            &mut |name, bytes| {
                if let Ok(dir) = std::env::var("TINE_VIEW_FOLD_STATIC_DIR") {
                    fs::create_dir_all(&dir)?;
                    fs::write(std::path::Path::new(&dir).join(name), bytes)?;
                }
                files.insert(name.to_owned(), String::from_utf8(bytes.to_vec()).unwrap());
                Ok(())
            },
        )
        .unwrap();
        let html = &files["folds.html"];
        assert!(html.contains("<details class=\"outline-fold\"><summary class=\"b\">"));
        assert!(html.contains(
            "<details class=\"outline-fold\" open><summary class=\"b\">Open</summary><ul>"
        ));
        assert!(!html.contains(">Children<"));
        assert_eq!(html.matches("class=\"outline-fold\"").count(), 2);
        assert!(html.contains("<li id=\"b1\"><div class=\"b\">Hidden child</div></li>"));
        assert!(html.contains("href=\"#b2\""));
        assert!(html.contains("href=\"folds.html\""));
        assert!(html.contains("Hidden child"));
        assert!(html.contains("Visible child"));
        assert!(files["search-index.js"].contains("Hidden child"));
    }

    #[test]
    fn current_page_query_map_preserves_source_and_cache_owner() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("pages")).unwrap();
        for (page, body) in [
            ("Public", "- owner\n"),
            ("Second", "- TODO from second [[Public]]\n"),
            ("Third", "- TODO from third [[Second]]\n"),
        ] {
            fs::write(dir.path().join(format!("pages/{page}.md")), body).unwrap();
        }
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let refs = no_refs();
        let cache = RefCell::new(QueryCache::default());
        let argument = "{:query [:find (pull ?b [*]) :in $ ?current-page :where [?p :block/name ?current-page] [?b :block/refs ?p] [?b :block/marker \"TODO\"]] :inputs [:current-page]}";
        for org in [false, true] {
            for owner in ["Public", "Second", "Public"] {
                let ctx = Ctx {
                    refs: &refs,
                    reverse_refs: None,
                    graph: Some(&graph),
                    pages: None,
                    files: None,
                    published: None,
                    inline_assets: false,
                    print_asset_budget: None,
                    query_cache: Some(&cache),
                    current_page: Some(owner),
                };
                // The cache's direct parse/run already receives complete EDN.
                let bounded =
                    graph.query_bounded(argument, QueryTextDialect::MacroQuery, Some(owner));
                assert_eq!(bounded.total, 1);
                // Exercise the same body/decorator path used by list, embed,
                // query-result and print rendering, including UTF-8 offsets.
                let mut html = String::new();
                emit_block_inner(
                    &format!("  é Before {{{{query {argument}}}}} after"),
                    org,
                    &mut html,
                    &ctx,
                    0,
                );
                let (wanted, excluded) = if owner == "Public" {
                    ("from second", "from third")
                } else {
                    ("from third", "from second")
                };
                assert!(html.contains(wanted), "{html}");
                assert!(!html.contains(excluded), "{html}");
                assert!(html.contains(" after"), "{html}");
                assert!(!html.contains("} after"), "{html}");
            }
        }
        assert_eq!(cache.borrow().entries.len(), 2);
        store.close();
    }

    #[test]
    fn published_alias_links_and_authored_anchors_resolve() {
        let dir = crate::test_support::fresh_dir("tine-publish-alias-anchor-");
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(
            dir.join("pages/Actual.md"),
            "alias:: Other\n\n- authored\n  id:: b0\n- generated\n",
        )
        .unwrap();
        fs::write(dir.join("pages/Source.md"), "- [[Other]] and [[Actual]]\n").unwrap();
        let store = Store::open(&dir, Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let mut files = HashMap::<String, String>::new();
        publish_graph(
            &graph,
            PageSelection::AllButOptedOut,
            &[],
            &mut |name, bytes| {
                files.insert(name.to_owned(), String::from_utf8(bytes.to_vec()).unwrap());
                Ok(())
            },
        )
        .unwrap();
        assert!(files["source.html"].contains("href=\"actual.html\""));
        assert!(!files["source.html"].contains("href=\"other.html\""));
        assert_eq!(files["actual.html"].matches("id=\"b0\"").count(), 1);
        assert!(files["actual.html"].contains("id=\"b1\""));
        assert!(files["source.html"].contains("id=\"b0\""));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn published_page_shows_logbook_badge_and_ordinal_markers() {
        let dir = crate::test_support::fresh_dir("tine-publish-facets-");
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(
            dir.join("pages/Facets.md"),
            "public:: true\n\
             - DONE A task with a logbook\n  \
               :LOGBOOK:\n  \
               CLOCK: [2026-07-01 Wed 10:00:00]--[2026-07-01 Wed 10:30:00] =>  00:30:00\n  \
               :END:\n\
             - Numbered parent\n  \
               logseq.order-list-type:: number\n\
             \t- First\n\
             \t\tlogseq.order-list-type:: number\n\
             \t- Second\n\
             \t\tlogseq.order-list-type:: number\n\
             - Another numbered\n  \
               logseq.order-list-type:: number\n\
             \t- Plain child\n",
        )
        .unwrap();
        let store = Store::open(&dir, Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let mut files = HashMap::<String, String>::new();
        publish_graph(
            &graph,
            PageSelection::AllButOptedOut,
            &[],
            &mut |name, bytes| {
                files.insert(name.to_owned(), String::from_utf8(bytes.to_vec()).unwrap());
                Ok(())
            },
        )
        .unwrap();
        let html = &files["facets.html"];
        // The hidden LOGBOOK drawer still yields its elapsed-time badge.
        assert!(html.contains("<div class=\"planning logbook\">"), "{html}");
        assert!(html.contains("00:30:00"), "clock total: {html}");
        assert!(
            !html.contains("CLOCK: [2026"),
            "drawer stays hidden: {html}"
        );
        // Own-numbered blocks show their ordinal: roots 1. and 2.; the children
        // of an own-numbered parent cycle to letters (a., b.); a plain child
        // and the logbook task show none.
        let marker = |m: &str| format!("<span class=\"ord-marker\">{m}</span>");
        for m in ["1.", "a.", "b."] {
            assert!(html.contains(&marker(m)), "missing {m}: {html}");
        }
        assert!(html.contains(&marker("2.")), "second root run: {html}");
        assert!(!html.contains(&marker("3.")), "{html}");
        assert_eq!(html.matches("ol-item").count(), 4, "{html}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_query_sources_use_one_render_cache_entry() {
        let dir = crate::test_support::fresh_dir("tine-publish-query-memo-cache-");
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(
            dir.join("pages/Tasks.md"),
            "- TODO repeated query memo target\n",
        )
        .unwrap();
        let store = Store::open(&dir, Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let refs = no_refs();
        let cache = RefCell::new(QueryCache::default());
        let ctx = Ctx {
            refs: &refs,
            reverse_refs: None,
            graph: Some(&graph),
            pages: None,
            files: None,
            published: None,
            inline_assets: false,
            print_asset_budget: None,
            query_cache: Some(&cache),
            current_page: None,
        };
        for _ in 0..5 {
            assert!(
                render_query_with_title(&graph, "(task TODO)", None, FormFamily::Edn, &ctx, 0)
                    .contains("repeated query memo target")
            );
        }
        assert_eq!(cache.borrow().entries.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_page_embeds_render_from_corpus_after_source_removal() {
        let dir = crate::test_support::fresh_dir("tine-publish-embed-reuse-corpus-");
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(
            dir.join("pages/Target.md"),
            "- shared embed target\n  id:: 33333333-3333-3333-3333-333333333333\n",
        )
        .unwrap();
        fs::write(
            dir.join("pages/Dashboard.md"),
            "- {{embed [[Target]]}}\n- {{embed [[Target]]}}\n- {{embed [[Target]]}}\n- {{embed [[Target]]}}\n",
        ).unwrap();
        let store = Store::open(&dir, Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        fs::remove_file(dir.join("pages/Target.md")).unwrap();
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let mut dashboard = Vec::new();
        publish_graph(
            &graph,
            PageSelection::AllButOptedOut,
            &[],
            &mut |name, bytes| {
                if name == "dashboard.html" {
                    dashboard = bytes.to_vec();
                }
                Ok(())
            },
        )
        .unwrap();
        let dashboard = String::from_utf8(dashboard).unwrap();
        assert_eq!(dashboard.matches("shared embed target").count(), 4);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Published pages and the print/PDF document emit Hiccup through the shared
    /// sanitizer: no page overlay, handler or form, and the colour stays.
    #[test]
    fn published_and_printed_hiccup_match_the_shared_sanitizer() {
        for (name, hiccup, html, _) in super::super::tests::hiccup_sanitize_cases() {
            let want = tine_core::html_sanitize::sanitize(&html);
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir_all(dir.path().join("pages")).unwrap();
            fs::write(
                dir.path().join("pages/Hiccup.md"),
                format!("- {hiccup}\n- inline {hiccup} text\n"),
            )
            .unwrap();
            let store = Store::open(dir.path(), Default::default()).unwrap().0;
            let printed = crate::print::page_print_html(&store, "Hiccup", Default::default())
                .unwrap()
                .expect("page prints");
            let whole = store.whole_graph().unwrap();
            let corpus = whole.corpus(None, false);
            let graph = RenderGraph::new(&corpus, &whole, &store, None);
            let mut files = HashMap::<String, String>::new();
            publish_graph(
                &graph,
                PageSelection::AllButOptedOut,
                &[],
                &mut |n, bytes| {
                    files.insert(n.to_owned(), String::from_utf8(bytes.to_vec()).unwrap());
                    Ok(())
                },
            )
            .unwrap();
            for (surface, out) in [("print", &printed), ("publish", &files["hiccup.html"])] {
                // The page body: the inlined stylesheet itself positions things.
                let out = &out[out.find("<h1 class=\"page\"").expect("page title")..];
                assert_eq!(
                    out.matches(want.as_str()).count(),
                    2,
                    "[{name}] {surface}: {out}"
                );
                for needle in [
                    "inset:0",
                    "steal()",
                    "<form><input",
                    "name=\"pw\"",
                    "<button>Log in",
                ] {
                    assert!(
                        !out.contains(needle),
                        "[{name}] {surface} kept {needle}: {out}"
                    );
                }
            }
            store.close();
        }
    }

    #[test]
    fn print_nested_assets_keep_their_full_identity() {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [
            ("paper/scan.png", b"paper".as_slice()),
            ("other/scan.png", b"other".as_slice()),
            ("scan.png", b"root".as_slice()),
            ("paper/only.png", b"nested only".as_slice()),
            ("paper/space name.png", b"space".as_slice()),
        ] {
            let path = dir.path().join("assets").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let refs = no_refs();
        let budget = RefCell::new(PrintAssetBudget::standard());
        let ctx = Ctx {
            refs: &refs,
            reverse_refs: None,
            graph: Some(&graph),
            pages: None,
            files: None,
            published: None,
            inline_assets: true,
            print_asset_budget: Some(&budget),
            query_cache: None,
            current_page: None,
        };
        for (src, expected) in [
            ("../assets/paper/scan.png", "cGFwZXI="),
            ("assets/other/scan.png", "b3RoZXI="),
            ("../assets/paper/only.png", "bmVzdGVkIG9ubHk="),
            ("../assets/paper/space%20name.png", "c3BhY2U="),
        ] {
            assert_eq!(
                inline_print_asset_data_uri(&ctx, src),
                Some(format!("data:image/png;base64,{expected}")),
                "{src}"
            );
        }
        for src in [
            "../assets/../scan.png",
            "../elsewhere/scan.png",
            "https://example.com/assets/scan.png",
            "data:image/png;base64,eA==",
        ] {
            assert_eq!(inline_print_asset_data_uri(&ctx, src), None, "{src}");
        }
        store.close();
    }

    #[test]
    fn print_asset_inlining_enforces_per_file_and_shared_export_budgets() {
        let dir = crate::test_support::fresh_dir("tine-print-budget-");
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join("assets/one.png"), b"1234").unwrap();
        fs::write(dir.join("assets/two.png"), b"5678").unwrap();
        fs::write(dir.join("assets/large.png"), b"123456").unwrap();
        let store = Store::open(&dir, Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let refs = no_refs();
        let cumulative = RefCell::new(PrintAssetBudget {
            per_asset: 5,
            remaining: 7,
        });
        let cumulative_ctx = Ctx {
            refs: &refs,
            reverse_refs: None,
            graph: Some(&graph),
            pages: None,
            files: None,
            published: None,
            inline_assets: true,
            print_asset_budget: Some(&cumulative),
            query_cache: None,
            current_page: None,
        };

        assert!(inline_print_asset_data_uri(&cumulative_ctx, "../assets/one.png").is_some());
        assert_eq!(cumulative.borrow().remaining, 3);
        assert!(
            inline_print_asset_data_uri(&cumulative_ctx, "../assets/two.png").is_none(),
            "the second valid file must not cross the shared export ceiling"
        );
        assert_eq!(
            cumulative.borrow().remaining,
            3,
            "a rejection consumes no budget"
        );

        let per_file = RefCell::new(PrintAssetBudget {
            per_asset: 5,
            remaining: 20,
        });
        let per_file_ctx = Ctx {
            print_asset_budget: Some(&per_file),
            ..cumulative_ctx
        };
        assert!(
            inline_print_asset_data_uri(&per_file_ctx, "../assets/large.png").is_none(),
            "one oversized file must be rejected before it is returned"
        );
        assert_eq!(per_file.borrow().remaining, 20);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn publication_rejects_query_sources_before_keying_and_bounds_valid_memos() {
        let dir = crate::test_support::fresh_dir("tine-publish-query-source-bound-");
        fs::create_dir_all(dir.join("journals")).unwrap();
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::create_dir_all(dir.join("logseq")).unwrap();
        fs::write(dir.join("pages").join("P.md"), "- TODO target\n").unwrap();
        let store = Store::open(&dir, Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        let _ = whole.corpus(None, false);
        let refs = RefIndex::new();
        let cache: SharedQueryCache = RefCell::new(QueryCache::default());
        let ctx = Ctx {
            refs: &refs,
            reverse_refs: None,
            graph: Some(&graph),
            pages: None,
            files: None,
            published: None,
            inline_assets: false,
            print_asset_budget: None,
            query_cache: Some(&cache),
            current_page: None,
        };

        let oversized = "x".repeat(tine_query::QUERY_SOURCE_MAX_BYTES + 1);
        assert!(
            render_query_with_title(&graph, &oversized, None, FormFamily::Edn, &ctx, 0)
                .contains("publication limit")
        );
        let nested = format!("{}(task TODO){}", "(and ".repeat(1_000), ")".repeat(1_000));
        assert!(
            render_query_with_title(&graph, &nested, None, FormFamily::Edn, &ctx, 0)
                .contains("nesting is too deep")
        );
        assert!(cache.borrow().entries.is_empty());

        for index in 0..(QUERY_CACHE_MAX_ENTRIES + 20) {
            let source = format!("(and (task TODO) (content \"memo-{index}\"))");
            let html = render_query_with_title(&graph, &source, None, FormFamily::Edn, &ctx, 0);
            assert!(html.contains("Query could not run"), "{html}");
        }
        let cache = cache.borrow();
        assert_eq!(cache.entries.len(), QUERY_CACHE_MAX_ENTRIES);
        assert!(cache.bytes <= QUERY_CACHE_MAX_BYTES);
        let _ = fs::remove_dir_all(&dir);
    }

    /// I-15: embeds, queries and namespace lists look pages up in indexes built
    /// once per publish, so lookup work does not grow with the macro count.
    #[test]
    fn publish_macro_lookups_are_built_once_per_publish() {
        let dir = crate::test_support::fresh_dir("tine-publish-probes-");
        fs::create_dir_all(dir.join("pages")).unwrap();
        const PAGES: usize = 40;
        const MACROS: usize = 30;
        let mut host = String::new();
        for i in 0..PAGES {
            let id = format!("00000000-0000-4000-8000-{i:012}");
            fs::write(
                dir.join(format!("pages/P{i}.md")),
                format!("- TODO item {i}\n  id:: {id}\n"),
            )
            .unwrap();
            if i < MACROS {
                host.push_str(&format!(
                    "- {{{{embed (({id}))}}}}\n- {{{{query (property k{i} v)}}}}\n- {{{{namespace N{i}}}}}\n"
                ));
            }
        }
        fs::write(dir.join("pages/Host.md"), host).unwrap();
        let store = Store::open(&dir, Default::default()).unwrap().0;
        let whole = store.whole_graph().unwrap();
        let corpus = whole.corpus(None, false);
        let graph = RenderGraph::new(&corpus, &whole, &store, None);
        render_lookups::PAGE_PROBES.with(|probes| probes.set(0));
        let mut host_html = String::new();
        publish_graph(
            &graph,
            PageSelection::AllButOptedOut,
            &[],
            &mut |name, bytes| {
                if name == "host.html" {
                    host_html = String::from_utf8(bytes.to_vec()).unwrap();
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(host_html.matches("embed block-embed").count(), MACROS);
        assert_eq!(host_html.matches("<div class=\"query\">").count(), MACROS);
        let probes = render_lookups::PAGE_PROBES.with(|probes| probes.get());
        assert!(
            probes <= 3 * (PAGES + 1),
            "{probes} page probes for {MACROS} embeds + queries + namespaces over {} pages",
            PAGES + 1
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

/// A render reads the config of the view it renders, not the store's newer
/// one: an export holding a view taken before a config reload renders that
/// view's hidden properties (one generation per export).
#[test]
fn a_render_reads_the_config_of_its_view() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["pages", "logseq"] {
        std::fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let config = dir.path().join("logseq/config.edn");
    std::fs::write(&config, "{:block-hidden-properties #{:mine}}\n").unwrap();
    std::fs::write(dir.path().join("pages/Page.md"), "- x\n  mine:: y\n").unwrap();
    let options = tine_store::OpenOptions {
        approved_external_assets: None,
        watch: tine_store::WatchMode::Poll,
        launch_checkpoint: None,
    };
    let store = tine_store::Store::open(dir.path(), options).unwrap().0;
    let view = store.whole_graph().unwrap();
    let temp = dir.path().join("logseq/config.edn.tmp");
    std::fs::write(&temp, "{}\n").unwrap();
    std::fs::rename(&temp, &config).unwrap();
    let began = std::time::Instant::now();
    while !store.config().block_hidden_properties.is_empty() {
        assert!(
            began.elapsed() < std::time::Duration::from_secs(20),
            "the store reloads the config"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let corpus = view.corpus(None, true);
    let render = RenderGraph::new(&corpus, &view, &store, None);
    assert_eq!(render.hidden_props, ["mine"]);
    store.close();
}

/// REG-PROP-VALUE-LEAD (R2b, R2b'): over the page rows of the property value table, every page
/// form's `public` and `tine.exports` value is read as its parser row (Logseq's trimmed value), so
/// publishing keeps `true` (`= true ?pub`), leaves out `false` (`= false ?pub`), and an edged
/// value that is neither is no flag.
#[test]
fn publishing_reads_the_page_flags_logseq_reads() {
    let mut wrong = Vec::new();
    for v in key_ref_tests::value_cases() {
        if !v.page || !matches!(v.key, "public" | "tine.exports") {
            continue;
        }
        let (text, org) = (&v.case.text, v.case.org);
        let page = CorpusPage {
            id: if org { "pages/P.org" } else { "pages/P.md" }.into(),
            name: "P".into(),
            kind: PageKind::Page,
            document: Arc::new(if org {
                tine_text::org::parse_org(text)
            } else {
                doc::parse(text)
            }),
        };
        let value = v.value.as_deref();
        let exports = v.key == "tine.exports" && value == Some("true");
        let public = (v.key == "public").then_some(value).flatten();
        let left_out = if exports {
            Some(LeftOut::ExportsPage)
        } else {
            (public == Some("false")).then_some(LeftOut::Private)
        };
        let want = (
            !exports && public == Some("true"),
            !exports && public != Some("false"),
            left_out,
        );
        let got = (
            PageSelection::Marked.includes(&page),
            PageSelection::AllButOptedOut.includes(&page),
            export_left_out(&page),
        );
        if got != want {
            wrong.push((text.clone(), got));
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {wrong:?}", wrong.len());
}

#[test]
fn static_video_export_embeds_youtube_links_other_providers_and_keeps_provider_macros_raw() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::write(
        dir.path().join("pages/Videos.md"),
        concat!(
            "- {{video https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42}}\n",
            "- {{video http://youtu.be/dQw4w9WgXcQ?t=3}}\n",
            "- {{video https://vimeo.com/76979871}}\n",
            "- {{video javascript:alert(1)}}\n",
            "- {{youtube dQw4w9WgXcQ}}\n",
            "- {{vimeo 76979871}}\n",
            "- {{bilibili BV1xx411c7mD}}\n",
        ),
    )
    .unwrap();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    let whole = store.whole_graph().unwrap();
    let corpus = whole.corpus(None, false);
    let graph = RenderGraph::new(&corpus, &whole, &store, None);
    let mut files = HashMap::<String, String>::new();
    publish_graph(
        &graph,
        PageSelection::AllButOptedOut,
        &[],
        &mut |name, bytes| {
            files.insert(name.to_owned(), String::from_utf8(bytes.to_vec()).unwrap());
            Ok(())
        },
    )
    .unwrap();
    let html = &files["videos.html"];
    assert_eq!(
        html.matches(r#"<iframe src="https://www.youtube.com/embed/dQw4w9WgXcQ" allowfullscreen loading="lazy" frameborder="0"></iframe>"#).count(),
        2,
        "{html}"
    );
    assert!(
        html.contains(
            r#"<div class="video-embed"><a href="https://vimeo.com/76979871">https://vimeo.com/76979871</a></div>"#
        ),
        "{html}"
    );
    assert!(
        html.contains(r#"<div class="video-embed unsafe-link">javascript:alert(1)</div>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<span class="macro-raw">{{youtube dQw4w9WgXcQ}}</span>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<span class="macro-raw">{{vimeo 76979871}}</span>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<span class="macro-raw">{{bilibili BV1xx411c7mD}}</span>"#),
        "{html}"
    );
    assert!(
        html.contains("frame-src https://www.youtube.com https://player.vimeo.com"),
        "{html}"
    );
}

/// HTML export snippets (`@@html: …@@`) reach published pages, print/PDF, and
/// sheet cells through the same sanitizer policy (`fixtures/html-sanitize-policy.json`)
/// and `ExportUrl` rule as typed raw HTML and Hiccup, in both Markdown and Org.
#[test]
fn export_snippets_follow_the_shared_sanitizer_policy() {
    let html_snippets = [
        r#"<a href="javascript:alert(1)">js-link</a>"#,
        r#"<a href="data:text/html,<script>alert(1)</script>">data-link</a>"#,
        r#"<a href="vbscript:msgbox(1)">vbs-link</a>"#,
        r#"<a href="//evil.example/x">net-link</a>"#,
        r#"<a href="https://example.test/ok">ok-link</a>"#,
        r#"<img src="../assets/pic.png" alt="ok-img">"#,
        r#"<img src="javascript:alert(1)" alt="bad-img">"#,
        r#"<img src="vbscript:x" alt="vbs-img">"#,
        r#"<img class="inline-image" data-asset="javascript:alert(1)" alt="smuggled-img">"#,
        r#"<video src="https://example.test/v.mp4"></video>"#,
        r#"<video src="javascript:alert(1)" poster="data:image/png;base64,AAAA"></video>"#,
        r#"<video class="media-embed" data-asset="javascript:alert(1)"></video>"#,
        r#"<audio src="../assets/clip.mp3"></audio>"#,
        r#"<audio src="vbscript:x"><source src="javascript:alert(1)"></audio>"#,
        r#"<script>steal()</script><img src="x" onerror="steal()">"#,
    ];

    // 1. Unit parity against the shared sanitizer across Markdown and Org
    //    and across inline containers (paragraph, heading, list, quote, table).
    let refs = no_refs();
    let ctx = Ctx {
        current_page: None,
        refs: &refs,
        reverse_refs: None,
        graph: None,
        published: None,
        inline_assets: false,
        print_asset_budget: None,
        query_cache: None,
        pages: None,
        files: None,
    };
    for snippet in html_snippets {
        let want = tine_core::html_sanitize::sanitize(snippet);
        let raw = format!("@@html: {snippet}@@");
        for org in [false, true] {
            let got = render_body_html(&body_blocks(&raw, org), org, &ctx, 0);
            assert_eq!(got, want, "org={org} snippet={snippet}");
        }
    }
    // Non-html export snippets emit nothing.
    for org in [false, true] {
        let got = render_body_html(
            &body_blocks(r#"@@latex: \textbf{not-html}@@"#, org),
            org,
            &ctx,
            0,
        );
        assert_eq!(got, "", "org={org} non-html snippet");
    }

    // 2. End-to-end across static publish, print/PDF, and sheet export in MD + Org.
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    let mut md_lines = String::from("public:: true\n\n");
    let mut org_lines = String::from("#+public: true\n\n");
    for snippet in html_snippets {
        md_lines.push_str(&format!("- @@html: {snippet}@@\n"));
        org_lines.push_str(&format!("* @@html: {snippet}@@\n"));
    }
    md_lines.push_str("- @@latex: \\textbf{not-html}@@\n");
    org_lines.push_str("* @@latex: \\textbf{not-html}@@\n");
    fs::write(dir.path().join("pages/SnippetMd.md"), &md_lines).unwrap();
    fs::write(dir.path().join("pages/SnippetOrg.org"), &org_lines).unwrap();
    // Separate page for sheet cell rendering (render_sheets.rs -> render_body_html).
    fs::write(
        dir.path().join("pages/SnippetSheet.md"),
        "public:: true\n\n- SheetRoot\n  tine.view:: table\n  - Row\n    note:: cell\n",
    )
    .unwrap();

    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    let whole = store.whole_graph().unwrap();
    let corpus = whole.corpus(None, false);
    let graph_for_inputs = RenderGraph::new(&corpus, &whole, &store, None);
    let sheet_inputs =
        crate::render::render_sheets::sheet_inputs(&corpus, Some(&graph_for_inputs), None);
    let sheet_exports: Vec<crate::render::render_sheets::SheetExport> = sheet_inputs
        .into_iter()
        .map(|s| {
            serde_json::from_value(serde_json::json!({
                "page": s.page,
                "path": s.path,
                "fp": s.fp,
                "view": "table",
                "columns": [{"label": "Note", "formula": false}],
                "rows": [{
                    "ix": 0,
                    "title": "Row",
                    "bg": null,
                    "cells": [{"k": "inline", "text": "@@html: <a href=\"javascript:alert(1)\">sheet-js</a>@@"}]
                }],
                "footer": null,
                "filterError": null,
                "omitted": 0
            }))
            .unwrap()
        })
        .collect();
    assert!(!sheet_exports.is_empty(), "expected sheet export input");
    let sheet_index = crate::render::render_sheets::SheetIndex::new(sheet_exports);
    let graph = RenderGraph::new(&corpus, &whole, &store, Some(&sheet_index));

    let mut files = HashMap::<String, String>::new();
    publish_graph(
        &graph,
        PageSelection::AllButOptedOut,
        &[],
        &mut |name, bytes| {
            files.insert(name.to_owned(), String::from_utf8(bytes.to_vec()).unwrap());
            Ok(())
        },
    )
    .unwrap();
    let print_md = crate::print::page_print_html(&store, "SnippetMd", Default::default())
        .unwrap()
        .expect("md print");
    let print_org = crate::print::page_print_html(&store, "SnippetOrg", Default::default())
        .unwrap()
        .expect("org print");

    let forbidden = [
        "javascript:",
        "vbscript:",
        "data:text/html",
        "data:image/png",
        "data-asset=",
        "<script",
        "onerror",
        "steal()",
        "//evil.example",
        "not-html",
    ];
    let required = [
        r#"<a href="https://example.test/ok" rel="noopener noreferrer">ok-link</a>"#,
        r#"<img src="../assets/pic.png" alt="ok-img">"#,
        r#"<video src="https://example.test/v.mp4"></video>"#,
        r#"<audio src="../assets/clip.mp3"></audio>"#,
        r#"<a rel="noopener noreferrer">js-link</a>"#,
        r#"<a rel="noopener noreferrer">data-link</a>"#,
        r#"<a rel="noopener noreferrer">vbs-link</a>"#,
    ];

    for (surface, html) in [
        ("publish-md", &files["snippetmd.html"]),
        ("publish-org", &files["snippetorg.html"]),
        ("print-md", &print_md),
        ("print-org", &print_org),
    ] {
        let start = html.find("<h1 class=\"page\"").expect("page body");
        let end = html[start..]
            .find("</main>")
            .map_or(html.len(), |i| start + i);
        let body = &html[start..end];
        for bad in forbidden {
            assert!(
                !body.contains(bad),
                "[{surface}] leaked forbidden {bad:?} in:\n{body}"
            );
        }
        for ok in required {
            assert!(
                body.contains(ok),
                "[{surface}] missing expected {ok:?} in:\n{body}"
            );
        }
    }
    let sheet_html = &files["snippetsheet.html"];
    let sheet_start = sheet_html.find("<h1 class=\"page\"").unwrap();
    let sheet_end = sheet_html[sheet_start..]
        .find("</main>")
        .map_or(sheet_html.len(), |i| sheet_start + i);
    let sheet_body = &sheet_html[sheet_start..sheet_end];
    assert!(
        sheet_body.contains(r#"<a rel="noopener noreferrer">sheet-js</a>"#),
        "sheet cell snippet not sanitized:\n{sheet_body}"
    );
    assert!(
        !sheet_body.contains("javascript:"),
        "sheet cell leaked javascript:\n{sheet_body}"
    );
    store.close();
}

#[test]
fn publish_graph_matches_favorites_and_welcome_by_page_key() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::write(
        dir.path().join("pages/Welcome.md"),
        "title:: /Welcome to Tine/\npublic:: true\n\n- Welcome home body\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/Mixed.md"),
        "title:: MixedCase\npublic:: true\n\n- mixed\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/Slashed.md"),
        "title:: /SlashedFav/\npublic:: true\n\n- slashed\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/Greek.md"),
        "title:: ΌΣΟΣ\npublic:: true\n\n- greek\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/Uber.md"),
        "title:: Über\npublic:: true\n\n- uber\n",
    )
    .unwrap();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    let whole = store.whole_graph().unwrap();
    let corpus = whole.corpus(None, false);
    let graph = RenderGraph::new(&corpus, &whole, &store, None);
    let favs: Vec<String> = ["mixedcase", "SlashedFav", "όσος", "U\u{0308}ber"]
        .into_iter()
        .map(String::from)
        .collect();
    let mut files = HashMap::<String, String>::new();
    publish_graph(
        &graph,
        PageSelection::AllButOptedOut,
        &favs,
        &mut |name, bytes| {
            files.insert(name.to_owned(), String::from_utf8(bytes.to_vec()).unwrap());
            Ok(())
        },
    )
    .unwrap();
    // KEY-C28: boundary-slashed /Welcome to Tine/ matches by page_key and becomes index.html.
    assert!(
        files["index.html"].contains("Welcome home body"),
        "index.html should render /Welcome to Tine/"
    );
    // KEY-C27: favorites match by page_key (case, boundary slash, Greek Final_Sigma, NFD).
    let index_js = &files["search-index.js"];
    let pages_json = index_js
        .strip_prefix("window.__tinePages=")
        .unwrap()
        .split(";\nwindow.__tineBlocks=")
        .next()
        .unwrap();
    let pages: Vec<serde_json::Value> = serde_json::from_str(pages_json).unwrap();
    let fav_by_title: HashMap<&str, bool> = pages
        .iter()
        .map(|p| {
            (
                p["title"].as_str().unwrap(),
                p["favorite"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(fav_by_title["MixedCase"], true);
    assert_eq!(fav_by_title["/SlashedFav/"], true);
    assert_eq!(fav_by_title["ΌΣΟΣ"], true);
    assert_eq!(fav_by_title["Über"], true);
    assert_eq!(fav_by_title["/Welcome to Tine/"], false);
}
