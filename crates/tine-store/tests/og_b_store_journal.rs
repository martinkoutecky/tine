use std::fs;
use tine_names::Resolved;
use tine_names::{PageKind, Request};
use tine_store::{Day, Store};

#[test]
fn absent_journal_proposals_share_the_path_rule() {
    let _integration_guard = crate::integration_lock();
    for (preferred, ext) in [("Markdown", "md"), ("Org", "org")] {
        for (format, stem) in [("yyyy_MM_dd", "2026_09_30"), ("dd-MM-yyyy", "30-09-2026")] {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir_all(dir.path().join("logseq")).unwrap();
            fs::write(dir.path().join("logseq/config.edn"), format!(
                "{{:journals-directory \"diary\" :preferred-format \"{preferred}\" :journal/file-name-format \"{format}\"}}"
            )).unwrap();
            let store = Store::open(dir.path(), Default::default()).unwrap().0;
            let from_day = store.journal_id(Day(20260930), false);
            let view = store.whole_graph().unwrap();
            let Resolved::Absent { id, .. } =
                view.resolve(Request::legacy(stem, PageKind::Journal))
            else {
                panic!("fixture day is absent")
            };
            assert_eq!(id, from_day);
            assert_eq!(id.as_str(), format!("diary/{stem}.{ext}"));
            let Resolved::Absent { id, .. } =
                view.resolve(Request::legacy("not-a-day", PageKind::Journal))
            else {
                panic!("absent invalid name")
            };
            assert_eq!(id.as_str(), format!("diary/not-a-day.{ext}"));
            store.close();
        }
    }
    // The path rule is defined once, in the names owner, which both
    // `Store::journal_id` (store.rs) and `resolve` (store/name_owners.rs) ask.
    let names = include_str!("../../tine-names/src/lib.rs");
    let (journal_id, resolve) = (
        include_str!("../src/store.rs"),
        include_str!("../src/store/name_owners.rs"),
    );
    assert_eq!(
        names.matches("fn proposed_journal_id(").count(),
        1,
        "I-12: one definition of the journal path rule, in tine-names"
    );
    assert!(
        names.contains("proposed_day_file(config, format, JournalDate::from_ordinal(day))"),
        "I-12: the absent answer of a day proposes through the day rule"
    );
    assert!(
        !journal_id.contains("proposed_journal_id") && !resolve.contains("proposed_journal_id"),
        "I-12: the store keeps no copy of the journal path rule"
    );
    assert!(
        journal_id.contains("tine_names::proposed_day_file("),
        "I-12: Store::journal_id proposes through the names owner"
    );
    assert!(
        resolve.contains(".names().resolve(request)")
            && names.contains("id: proposed_for_lookup(config, format, lookup)"),
        "I-12: WholeGraph uses the names resolver, which shares the absent proposal"
    );
}
