//! A property value is the parse's value less the whitespace Logseq's
//! (JavaScript) `trim` removes at both ends, for every row kind.
use tine_outline::block_regions::{self, Edit};

fn value(raw: &str, org: bool) -> (String, String) {
    let regions = block_regions::parse(raw, org);
    let [row] = regions.properties.as_slice() else {
        panic!("one row in {raw:?}: {:?}", regions.properties);
    };
    (row.value.clone(), row.value_range.slice(raw).to_string())
}

fn set(raw: &str, org: bool, to: &str) -> String {
    let edit = Edit::Property {
        key: "k".into(),
        value: Some(to.into()),
        exact: false,
    };
    block_regions::edit(raw, org, edit).unwrap()
}

#[test]
fn trailing_space_or_tab_is_not_part_of_a_value() {
    for raw in [
        "T\n:PROPERTIES:\n:k: v \n:END:",
        "T\n:PROPERTIES:\n:k: v\t\n:END:",
    ] {
        assert_eq!(value(raw, true), ("v".into(), "v".into()), "{raw:?}");
        let tail = &raw[raw.find('v').unwrap() + 1..];
        assert_eq!(set(raw, true, "z"), format!("T\n:PROPERTIES:\n:k: z{tail}"));
    }
    assert_eq!(value("T\nk:: v ", false), ("v".into(), "v".into()));
}

#[test]
fn a_directive_value_is_its_trimmed_range() {
    assert_eq!(value("T\n#+K: v ", true), ("v".into(), "v".into()));
    assert_eq!(value("T\n#+K: v\t", true), ("v".into(), "v".into()));
}

#[test]
fn next_line_is_kept_and_byte_order_mark_trimmed_at_either_end() {
    let drawer = "T\n:PROPERTIES:\n:k: v\u{85} \n:END:";
    assert_eq!(value(drawer, true), ("v\u{85}".into(), "v\u{85}".into()));
    assert_eq!(set(drawer, true, "z"), "T\n:PROPERTIES:\n:k: z \n:END:");
    assert_eq!(value("T\nk:: v\u{feff}", false), ("v".into(), "v".into()));
}
