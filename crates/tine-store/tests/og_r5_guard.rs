//! I-15/I-12: parsers at preparation, indexed identity at move preflight.
#[test]
fn save_publication_reuses_only_verified_prepared_bytes() {
    let _integration_guard = crate::integration_lock();
    let host = include_str!("../../tine-pagehost/src/page_host/binding.rs");
    let published = host.split_once("let handoff = self").unwrap().1;
    let published = published.split_once("Event::Observed").unwrap().0;
    let (version, verified) = published
        .split_once(".filter(|h| h.bytes == *bytes);")
        .expect("I-4/I-15: a prepared parse must match the published bytes");
    assert!(version.contains(".and_then(|v| v.remove(version))"));
    assert!(verified.contains("own: Some((*version, handoff.and_then(|h| h.document)))"));
    assert!(verified.contains("writer_session: handoff.as_ref().map(|h| h.session)"));
    let model = include_str!("../src/model/transaction_publish.rs");
    let publish = model
        .split("if let Some(saved) = saved {")
        .nth(1)
        .unwrap()
        .split("} else {")
        .next()
        .unwrap();
    assert!(
        publish.contains("self.cache_upsert(entry, saved.clone(), DiskObs::of(content))"),
        "I-15: publish the checked serialization parse; exemplar model/transaction_publish.rs verified saved branch"
    );
    assert!(!publish.contains("parse(") && !publish.contains("parse_page(") && !publish.contains("parse_page_content("),
        "I-15: do not reparse a verified prepared page during publication; exemplar model/transaction_publish.rs verified saved branch");
    let layout = include_str!("../../tine-text/src/layout_retention.rs");
    assert!(layout.contains("let (reparsed, _) = parse_page("),
        "I-4: retained layout must reparse the splice before publication; exemplar tine-text/src/layout_retention.rs");
}

#[test]
fn move_twin_checks_use_the_published_name_answerer() {
    let _integration_guard = crate::integration_lock();
    let tx = include_str!("../../tine-engine/src/transaction.rs");
    let twin = tx
        .split("fn twin(")
        .nth(1)
        .unwrap()
        .split("fn disk_twin(")
        .next()
        .unwrap();
    assert!(
        twin.contains(".claimant(&entry.name, entry.kind, indexed)"),
        "I-12/I-25: a move consults the published identity index through the write door; exemplar store/snapshot.rs indexed_claimant"
    );
    let door = include_str!("../src/write_door.rs");
    assert!(
        door.contains("true => self.0.indexed_claimant(name, kind, None)"),
        "I-12/I-25: Door::claimant consults the published identity index when indexed is true; exemplar store/snapshot.rs indexed_claimant"
    );
    let snapshot = include_str!("../src/store/snapshot.rs");
    assert!(
        snapshot.contains(".winner_in_bucket(name, kind, day)"),
        "I-12: move and WholeGraph resolve share the published Claims buckets"
    );
    let resolver = include_str!("../../tine-names/src/name_claims.rs");
    assert!(
        resolver.contains("self.physical.bucket_raw(&lookup.name, kind)"),
        "I-12: the resolver reads the same typed bucket"
    );
}
