use super::{home_query, QueryExportRequest, QueryTextDialect};
use serde::Deserialize;
use tine_config::FileNameFormat;
use tine_names::refs::{rename_rewrite, RenameFormat};

#[derive(Deserialize)]
#[serde(tag = "target", rename_all = "snake_case")]
enum Producer {
    Publication {
        case: String,
        dialect: QueryTextDialect,
        argument: String,
        expected: String,
    },
    Rename {
        case: String,
        name: String,
        source: String,
        expected: String,
    },
}

#[test]
fn native_query_writes_match_reference_bytes() {
    let rows: Vec<Producer> =
        serde_json::from_str(include_str!("../tests/fixtures/query_macro_producers.json")).unwrap();
    assert_eq!(rows.len(), 170);
    for row in rows {
        let (case, expected, actual) = match row {
            Producer::Publication {
                case,
                dialect,
                argument,
                expected,
            } => {
                let request = QueryExportRequest {
                    argument,
                    dialect,
                    properties: vec![
                        ("tine.view".into(), " list ".into()),
                        ("ignored".into(), "yes".into()),
                    ],
                    current_page: None,
                    textual_current_page: None,
                    host_block_id: None,
                    name: "Synthetic query".into(),
                    folder: None,
                    replace: false,
                    asset_budget_bytes: None,
                    include_query_text: true,
                    include_comments: None,
                };
                (case, expected, home_query(&request))
            }
            Producer::Rename {
                case,
                name,
                source,
                expected,
            } => {
                let actual = rename_rewrite(
                    &source,
                    false,
                    &[("Old".into(), name)],
                    RenameFormat::with_names(
                        FileNameFormat::TripleLowbar,
                        tine_store::query_rename_macros(),
                    ),
                );
                (case, expected, actual)
            }
        };
        assert_eq!(actual.as_bytes(), expected.as_bytes(), "{case}");
    }
}
