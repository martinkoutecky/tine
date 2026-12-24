//! What a CLI query export costs: one planning walk to resolve its source and review the selection,
//! one fresh walk to confirm. Its own binary, because the stamp counter is process-global.
use tine_base::cost_counters;
use tine_owner::query_export::{publish, Args, Source};
use tine_store::{OpenOptions, Store, WatchMode};

const UUID: &str = "6512aaaa-0000-4000-8000-000000000002";

#[test]
fn a_cli_query_export_walks_once_for_review_and_once_for_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("pages")).unwrap();
    for (name, text) in [
        (
            "Query",
            format!("- {{{{query (task TODO)}}}}\n  id:: {UUID}\n"),
        ),
        ("Selected", "- TODO selected\n".into()),
    ] {
        std::fs::write(tmp.path().join(format!("pages/{name}.md")), text).unwrap();
    }
    let options = OpenOptions {
        watch: WatchMode::Poll,
        ..Default::default()
    };
    let store = Store::open(tmp.path(), options).unwrap().0;
    let run = |source, name: Option<&str>| {
        let args = Args {
            source,
            name: name.map(Into::into),
            force: true,
            no_comments: false,
            epoch: 0,
            asset_budget_bytes: None,
        };
        let bundle = [("index.html".to_string(), b"<head></head>".to_vec())];
        let before = cost_counters::snapshot().listing_stamps;
        let outcome = publish(&store, args, &bundle);
        (outcome, cost_counters::snapshot().listing_stamps - before)
    };
    store.plan_view().unwrap();
    let before = cost_counters::snapshot().listing_stamps;
    store.plan_view().unwrap();
    let walk = cost_counters::snapshot().listing_stamps - before;
    assert!(walk > 0);

    let query = || "(task TODO)".to_string();
    for (label, source) in [
        ("inline", Source::Inline { query: query() }),
        ("uuid", Source::Uuid { uuid: UUID.into() }),
        (
            "page",
            Source::Page {
                page: "Query".into(),
            },
        ),
    ] {
        let (outcome, stamps) = run(source, Some("Review"));
        assert_eq!(outcome.unwrap().pages, 1, "{label}");
        assert_eq!(stamps, 2 * walk, "{label}");
    }

    // An inline query without a name is refused before any walk.
    let (refused, stamps) = run(Source::Inline { query: query() }, None);
    assert_eq!(refused.unwrap_err(), "inline --query requires --name");
    assert_eq!(stamps, 0);
    store.close();
}
