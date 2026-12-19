//! The configured journal queries, through tine-core's query parser and the
//! window's `GraphMeta`.
use tine_config::Config;

#[test]
fn configured_queries_use_the_shared_macro_parser_and_metadata() {
    use tine_query::{parse_query_input, QueryInput};
    let cfg = Config::parse(
        r#"{:default-queries {:journals [
        {:query (and (task TODO DOING) (priority A)) :collapsed? true}
        {:query [:find (pull ?b [*]) :where [?b :block/marker "TODO"]] :inputs []}
        {:query [:find ?b :where (graph-code ?b)]}]}}"#,
    );
    let today = tine_config::date::JournalDate {
        year: 2026,
        month: 10,
        day: 8,
    };
    let format = tine_config::date::JournalFormat::default();
    let registry =
        crate::query::registry::Registry::empty(&crate::query::atom::ParseConfig::default());
    for (i, configured) in cfg.default_journal_queries.iter().enumerate() {
        let argument = configured.body.strip_prefix("query ").unwrap();
        let (query, _) = parse_query_input(argument, QueryInput::MacroQuery, today, &registry);
        if i == 0 {
            assert!(!query.is_invalid(), "{:?}", query.diagnostics);
        }
        if i == 1 {
            assert!(matches!(
                query.source,
                tine_query::ir::Source::Advanced { .. }
            ));
            let resolved = tine_query::resolve_for_execution(
                &query,
                &tine_query::ir::ExecutionContext::default(),
                today,
                &format,
            );
            assert!(
                !resolved.query().is_invalid(),
                "{:?}",
                resolved.query().diagnostics
            );
        }
        if i == 2 {
            let resolved = tine_query::resolve_for_execution(
                &query,
                &tine_query::ir::ExecutionContext::default(),
                today,
                &format,
            );
            assert!(resolved.query().is_invalid());
        }
    }
    let meta = crate::model::GraphMeta::from_config(
        String::new(),
        &cfg,
        &tine_config::date::JournalFormat::new(None, None),
    );
    assert_eq!(meta.default_journal_queries.len(), 3);
    assert_eq!(meta.scheduled_future_days, None);
}
