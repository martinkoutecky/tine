//! The shared local-target table, export side: `AssetName::export_list` over
//! the asset collector, per row. Kept out of `publish_query.rs` so that file
//! names only `Corpus::asset_refs` as its source of asset references.

use std::collections::HashSet;

#[test]
fn local_target_table_export() {
    let table: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/local-target-cases.json")).unwrap();
    let mut failures = Vec::new();
    for row in table["rows"].as_array().unwrap() {
        let id = row["id"].as_str().unwrap();
        let mut found = HashSet::new();
        tine_names::asset_refs::collect_asset_refs(row["source"].as_str().unwrap(), &mut found);
        let copied: Vec<String> = tine_names::link::AssetName::export_list(found)
            .into_iter()
            .map(|a| a.as_str().to_owned())
            .collect();
        let owner = row["owner"].as_str().unwrap();
        let kept: Vec<String> = owner
            .strip_prefix("attachment:")
            .map(|rest| rest.split(" pdf=").next().unwrap())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .into_iter()
            .collect();
        // Every unchanged row keeps its recorded export set exactly.
        if row["change"]["export"].is_null() {
            let recorded: Vec<String> =
                serde_json::from_value(row["today"]["export"].clone()).unwrap();
            if copied != recorded {
                failures.push(format!("{id}: export {copied:?} != {recorded:?}"));
            }
        }
        // Every owner attachment (except double-encoded `%25XX` where export
        // strips the raw percent-encoded duplicate) is included in export.
        for name in &kept {
            let stripped_raw =
                name.contains('%') && tine_names::link::percent_decode(name) != name.as_str();
            if !stripped_raw && !copied.contains(name) {
                failures.push(format!("{id}: export {copied:?} missed owner {name:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
