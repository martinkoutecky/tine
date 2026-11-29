//! Which bytes a property edit touches: a cleared row is the parser's entry
//! (its range and its own terminator), and a refilled empty Markdown value is
//! written after `::` with the grammar's space, so the line still reads as a
//! property. Through the structural edit the window and the page submit use.
use tine_outline::block_regions::{self, Edit};

fn edit(raw: &str, key: &str, value: Option<&str>) -> String {
    let edit = Edit::Property {
        key: key.into(),
        value: value.map(str::to_string),
        exact: false,
    };
    block_regions::edit(raw, false, edit).unwrap()
}

const DRAWER_TAIL: &str = "Title\n:PROPERTIES:\n:a: A\n:END: b:: B";
const UUID: &str = "6566c5a3-0000-4000-8000-000000000001";

#[test]
fn clearing_a_row_after_a_bare_cr_removes_only_that_row() {
    let id = format!("id:: {UUID}");
    // The LF control and its bare-CR siblings: only the row goes. A bare CR
    // before a last row ends the line before it (dropping it would make
    // `k:: v` a row), so it stays, where an LF goes with the row.
    let cases = [
        ("Title\nkey:: v".to_string(), "key", "Title".to_string()),
        ("Title\rkey:: v".into(), "key", "Title\r".into()),
        (
            "Title\rk:: v\rkey:: v".into(),
            "key",
            "Title\rk:: v\r".into(),
        ),
        (
            "Title\nB\rkey:: v\nOther".into(),
            "key",
            "Title\nB\rOther".into(),
        ),
        (
            "Title\nB\nkey:: v\nOther".into(),
            "key",
            "Title\nB\nOther".into(),
        ),
        ("Title\r\nB\rkey:: v".into(), "key", "Title\r\nB\r".into()),
        (format!("Title\n{id}"), "id", "Title".into()),
        (format!("Title\r{id}"), "id", "Title\r".into()),
        // The read trims the block's lead; on the row's line it is the row's.
        ("  key:: v".into(), "key", "".into()),
        ("\n  key:: v\nB".into(), "key", "\nB".into()),
        ("\u{feff}key:: v\nB".into(), "key", "B".into()),
        ("T\n  key:: v\nB".into(), "key", "T\nB".into()),
        // An entry folded after a closer shares the delimiter line: no row.
        (DRAWER_TAIL.into(), "b", DRAWER_TAIL.into()),
    ];
    let wrong: Vec<_> = cases
        .iter()
        .map(|(raw, key, want)| (raw, edit(raw, key, None), want))
        .filter(|(_, got, want)| got != *want)
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {}: {wrong:?}",
        wrong.len(),
        cases.len()
    );
}

#[test]
fn refilling_an_empty_value_writes_the_space_after_the_delimiter() {
    // Develop's output for each gap: ` z` goes right after `::`, and the gap's
    // bytes stay after the value, so the line reads as `key:: z`.
    let mut cases = Vec::new();
    for nl in ["\n", "\r\n", "\r"] {
        for gap in ["", "\t", "\x0c", "\t ", "\t\t", " ", "  ", " \t"] {
            cases.push((format!("T{nl}key::{gap}"), format!("T{nl}key:: z{gap}")));
            // A row ended by a bare CR is not a property, so no follower there.
            if nl != "\r" {
                cases.push((
                    format!("T{nl}key::{gap}{nl}B"),
                    format!("T{nl}key:: z{gap}{nl}B"),
                ));
            }
        }
    }
    let wrong: Vec<_> = cases
        .iter()
        .map(|(raw, want)| (raw, edit(raw, "key", Some("z")), want))
        .filter(|(_, got, want)| got != *want)
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {}: {wrong:?}",
        wrong.len(),
        cases.len()
    );
    // Each result reopens as the property `key` with the value `z`.
    for (_, want) in &cases {
        let regions = block_regions::parse(want, false);
        assert_eq!(
            regions.property("key").map(|p| p.value.as_str()),
            Some("z"),
            "{want:?}"
        );
    }
}
