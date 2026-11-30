//! Which bytes a property row owns when it is cleared (`None`) or refilled
//! (`z`), through the structural edit the window and the page submit use and
//! through the page-properties writer. A row is the whole LF line of a parsed
//! entry that only whitespace (or U+FEFF) shares; anything else on the line (a
//! bare-CR neighbour, a list marker, a drawer delimiter) means no row, so a
//! clear leaves the text and a set adds a row.
//!
//! `fixtures/property_rows.json`: one `[family, writer, org, raw, key, value,
//! want]` per case. The first 475 are the as-is run's model column
//! (`text-row-bytes` table, develop's output outside the listed cells M1-M5 and
//! step 1's value-slot cells); the rest are the model's extra M1/M3/M4/M5 cells.
//! A set's bytes are `text-directive-refs.md`'s W1 (r7): every row of the key
//! refilled in place, nothing but its old value removed, no line deleted.
//! `want` is the output text, or `{"err": message}`.
use serde_json::Value;
use tine_outline::block_regions::{self, Edit};
use tine_outline::page_property_edit;

/// The edit's output, its refusal, or `{"panic": true}` (a panic counts as a
/// wrong row instead of ending the table).
fn run(writer: &str, org: bool, raw: &str, key: &str, value: Option<&str>) -> Value {
    let edit = || match writer {
        "block" => block_regions::edit(
            raw,
            org,
            Edit::Property {
                key: key.into(),
                value: value.map(str::to_string),
                exact: false,
            },
        ),
        "page" => {
            page_property_edit::set(&[raw.to_string()], org, key, value).map(|v| v.join("\u{1}"))
        }
        other => panic!("unknown writer {other}"),
    };
    match std::panic::catch_unwind(edit) {
        Ok(Ok(text)) => Value::String(text),
        Ok(Err(err)) => serde_json::json!({ "err": err }),
        Err(_) => serde_json::json!({ "panic": true }),
    }
}

#[test]
fn each_edit_writes_the_models_bytes() {
    let cases: Vec<(String, String, bool, String, String, Option<String>, Value)> =
        serde_json::from_str(include_str!("fixtures/property_rows.json")).unwrap();
    let wrong: Vec<_> = cases
        .iter()
        .filter_map(|(family, writer, org, raw, key, value, want)| {
            let got = run(writer, *org, raw, key, value.as_deref());
            (got != *want)
                .then(|| format!("{family} {writer} {raw:?} {key} {value:?}: {got} != {want}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}
