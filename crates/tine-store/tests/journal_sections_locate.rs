//! GH #605: the today-sections page is found by its marker page property
//! `tine.journal-sections:: true` (Org: `#+tine.journal-sections: true`), or the
//! stable spelling `tine/journal-sections` (D-20261102-PNS, one alias table),
//! through the query engine, the way `src/journalSections.ts`
//! `locateSectionsPages` asks (`markerQuery` in `src/tineKeys.ts`): one
//! `(page-property KEY true)` per accepted spelling under `or`, page-anchored
//! rows. A block-level property or `false` is not the marker.

use std::collections::BTreeSet;

use tine_query::ir::ExecutionContext;

use tine_core::query::registry::Registry;
use tine_core::query::QueryRows;
use tine_query::{parse_query_input, QueryInput};
use tine_store::{IrAnswer, IrRequest, Store};

#[test]
fn the_sections_marker_locates_markdown_and_org_pages_only() {
    let _integration_guard = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("pages")).unwrap();
    std::fs::create_dir(dir.path().join("journals")).unwrap();
    let w =
        |name: &str, text: &str| std::fs::write(dir.path().join("pages").join(name), text).unwrap();
    w(
        "Journal sections.md",
        "tine/journal-sections:: true\n\n- {{query (task NOW)}}\n",
    );
    w(
        "Org sections.org",
        "#+tine/journal-sections: true\n\n* {{query (task LATER)}}\n",
    );
    w(
        "New sections.md",
        "tine.journal-sections:: true\n\n- {{query (task NOW)}}\n",
    );
    w(
        "New org.org",
        "#+tine.journal-sections: true\n\n* {{query (task NOW)}}\n",
    );
    w("Off.md", "tine/journal-sections:: false\n\n- body\n");
    w("New off.md", "tine.journal-sections:: false\n\n- body\n");
    w("Block level.md", "- body\n  tine/journal-sections:: true\n");
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    let graph = store.whole_graph().unwrap();
    let spellings = tine_core::tine_keys::spellings(tine_core::tine_keys::JOURNAL_SECTIONS_MARKER);
    assert_eq!(
        spellings,
        ["tine.journal-sections", "tine/journal-sections"]
    );
    let terms: Vec<String> = spellings
        .iter()
        .map(|key| format!("(page-property {key} true)"))
        .collect();
    let (query, view) = parse_query_input(
        &format!("(or {})", terms.join(" ")),
        QueryInput::MacroQuery,
        tine_config::date::JournalDate::today(),
        Registry::none(),
    );
    let IrAnswer::Result(result) = graph
        .query_ir(
            IrRequest::Run {
                query: &query,
                view: &view,
                context: &ExecutionContext::default(),
            },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
        .unwrap()
    else {
        panic!("query_ir(Run) returns a result");
    };
    let QueryRows::Page { pages } = result.rows else {
        panic!("page-property is page-anchored");
    };
    let names: BTreeSet<String> = pages.into_iter().map(|p| p.name.to_lowercase()).collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "journal sections".to_string(),
            "org sections".to_string(),
            "new sections".to_string(),
            "new org".to_string(),
        ])
    );
}
