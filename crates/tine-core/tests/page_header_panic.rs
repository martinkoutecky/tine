//! A page-header read must degrade, never panic, on text lsdoc v2 does not own.
//!
//! In the wasm build (`panic = "abort"`) a panic is an `unreachable` trap with
//! no message; the user saw "Unreachable code should not be executed
//! (evaluating 'page_header_json')" and one page refused to display. Native
//! tine-core hid the same bug behind `catch_unwind`. Invariants: I-2 (one bad
//! file must not refuse the graph), I-22 (every lsdoc call goes through
//! `crates/tine-outline/src/lsdoc_block_parse.rs`). Exemplar: `parse_text_bounded`.

use tine_outline::block_regions::page_header;

#[test]
fn page_header_survives_bare_cr_after_empty_property() {
    for raw in ["- s::\r", "- tags:: x\rid:: ::}}"] {
        let result = std::panic::catch_unwind(|| page_header(raw));
        let header = result.unwrap_or_else(|_| panic!("page_header panicked on {raw:?}"));
        // lsdoc v0.5.8 owns these; as in mldoc, a bare-CR-ended `key::` line is not a property.
        assert!(header.entries.is_empty(), "{raw:?} yielded entries");
        assert!(header.end <= raw.len());
    }
}
