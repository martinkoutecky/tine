use std::fs;
use tine_names::Day;
use tine_store::Store;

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
            let from_day = store.day_file_or_proposal(Day::from_ordinal(20260930).unwrap());
            let view = store.whole_graph().unwrap();
            let resolved =
                view.resolve(&tine_names::persisted(stem, tine_names::PageKind::Journal));
            let id = resolved.proposal().expect("fixture day is absent").path();
            assert_eq!(id, &from_day);
            assert_eq!(id.as_str(), format!("diary/{stem}.{ext}"));
            let resolved = view.resolve(&tine_names::persisted(
                "not-a-day",
                tine_names::PageKind::Journal,
            ));
            let id = resolved.proposal().expect("absent invalid name").path();
            assert_eq!(id.as_str(), format!("diary/not-a-day.{ext}"));
            store.close();
        }
    }
    // The path rule is defined once, in the names owner, which both
    // `Store::day_file_or_proposal` (store.rs) and `resolve` (store/name_owners.rs) ask.
    let names = concat!(
        include_str!("../../tine-names/src/target.rs"),
        "\n",
        include_str!("../../tine-names/src/target_inventory.rs"),
    );
    let (store_src, resolve) = (
        include_str!("../src/store.rs"),
        include_str!("../src/store/name_owners.rs"),
    );
    assert_eq!(
        names.matches("fn propose_day(").count(),
        1,
        "I-12: one definition of the journal path rule, in tine-names"
    );
    assert!(
        names.contains("ProposalOp::Day(day) => propose_day(config, format, day)"),
        "I-12: the absent answer of a day proposes through the day rule"
    );
    assert!(
        !store_src.contains("fn propose_day(") && !resolve.contains("fn propose_day("),
        "I-12: the store keeps no copy of the journal path rule"
    );
    assert!(
        store_src.contains("tine_names::ProposalOp::Day(day)"),
        "I-12: Store::day_file_or_proposal proposes through the names owner"
    );
    assert!(
        resolve.contains(".names().resolve(address)")
            && names
                .contains("propose_for_lookup(self.claims.config(), self.claims.format(), lookup)"),
        "I-12: WholeGraph uses the names resolver, which shares the absent proposal"
    );
}
