//! The test of `search` that writes through a page host while a search holds its scope: it runs over
//! the library builds, in the integration target, under the module path it had.
use crate::test_host_writer::HostWriter;
use std::sync::Arc;
use tine_graph_features::search::{scoped_search_after_scope, Scope, SearchLanes};
use tine_names::{PageId, PageKind};
use tine_store::{SaveBase, Store};

/// Test helper over the `WholeGraph::query` test oracle (the legacy advanced
/// bridge). Production queries run through `query_ir`.
fn run_advanced_query_after_scope(
    store: &Store,
    query: &str,
    after_scope: impl FnOnce(),
) -> Result<tine_core::query::AdvancedResult, String> {
    tine_query::admit_source(query).map_err(|refusal| format!("{refusal:?}"))?;
    let view = store.whole_graph().map_err(|error| format!("{error:?}"))?;
    after_scope();
    match view
        .query(query, tine_store::QueryDialect::Advanced)
        .map_err(tine_interface::query_error_wire::query_error)?
    {
        tine_store::QueryResult::Advanced(result) => Ok(result),
        tine_store::QueryResult::Simple(_) => unreachable!(),
    }
}

#[test]
fn search_and_advanced_scope_keep_one_generation_during_write() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-d3-search-scope-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(root.join("pages/Scope.md"), "- TODO oldtoken\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = HostWriter::start(&store);
    let lanes = SearchLanes::default();
    let scope = Scope {
        name: "Scope".into(),
        kind: PageKind::Page,
        path: None,
    };
    let scoped = scoped_search_after_scope(
        &store.view(tine_store::Purpose::Lookup).unwrap(),
        &lanes,
        "oldtoken".into(),
        (10, 10),
        scope,
        || {
            let reader = Arc::clone(&store);
            let writer = host.clone();
            std::thread::spawn(move || {
                let id = PageId::from("pages/Scope.md");
                let read = reader.page(&id).unwrap();
                let mut doc = read.doc;
                doc.blocks[0].raw = "DONE newtoken".into();
                writer
                    .save(
                        tine_store::EditKind::ReplacePage,
                        &id,
                        SaveBase::Existing(read.rev),
                        &doc,
                    )
                    .unwrap();
            })
            .join()
            .unwrap();
        },
    )
    .unwrap_or_else(|_| panic!("scoped search failed"));
    assert!(
        !scoped.hits.is_empty(),
        "search must read the resolved generation"
    );

    let id = PageId::from("pages/Scope.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "TODO oldtoken".into();
    host.save(
        tine_store::EditKind::ReplacePage,
        &id,
        SaveBase::Existing(read.rev),
        &doc,
    )
    .unwrap();
    let advanced = run_advanced_query_after_scope(
        &store,
        r#"[:find (pull ?b [*]) :where (task ?b #{"TODO"})]"#,
        || {
            let reader = Arc::clone(&store);
            let writer = host.clone();
            std::thread::spawn(move || {
                let id = PageId::from("pages/Scope.md");
                let read = reader.page(&id).unwrap();
                let mut doc = read.doc;
                doc.blocks[0].raw = "DONE newtoken".into();
                writer
                    .save(
                        tine_store::EditKind::ReplacePage,
                        &id,
                        SaveBase::Existing(read.rev),
                        &doc,
                    )
                    .unwrap();
            })
            .join()
            .unwrap();
        },
    )
    .unwrap_or_else(|_| panic!("advanced query failed"));
    assert!(
        !advanced.groups.is_empty(),
        "advanced query must read the resolved generation"
    );
    store.close();
    std::fs::remove_dir_all(root).unwrap();
}
