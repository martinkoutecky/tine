#[test]
fn query_policies_have_one_answerer() {
    let _integration_guard = crate::integration_lock();
    let atom = include_str!("../../tine-core/src/query/atom.rs");
    let eval = include_str!("../src/query/eval.rs");
    let print = include_str!("../../tine-query/src/print.rs");
    let og = include_str!("../../tine-query/src/og.rs");
    let tql = include_str!("../../tine-query/src/tql.rs");
    let ir = include_str!("../../tine-query/src/ir.rs");
    assert!(atom.contains("AtomDeduper") && eval.contains("AtomDeduper"), "I-12/I-22: both atomization and cross-row flattening must use atom::AtomDeduper (exemplar query/atom.rs), never scan previous atoms");
    assert!(
        !eval.contains("existing.key == atom.key") && !atom.contains("seen: &mut Vec<String>"),
        "I-22: atom uniqueness must cost O(A log A) or better; imitate query/atom.rs"
    );
    assert!(
        !print.contains("fn escape_like_literal") && !og.contains("fn escape_like("),
        "I-12: LIKE literal encoding belongs to tine-query text.rs::escape_like_literal"
    );
    assert!(
        !print.contains("number.fract()")
            && print.contains("format_number")
            && ir.contains("pub fn format_number")
            && !atom.contains("fn format_number"),
        "I-12: tine-query ir.rs::format_number owns numeric spelling"
    );
    assert!(
        !tql.contains("fn starts_with_prefix") && tql.contains("LikePattern"),
        "I-12: LIKE prefix recognition must reuse tine-query text.rs::LikePattern"
    );
}

#[test]
fn memo_charging_covers_the_answer_and_its_plan() {
    let _integration_guard = crate::integration_lock();
    let memo = include_str!("../src/query/memo.rs");
    let plan = include_str!("../src/query/exec.rs");
    assert!(memo.contains("serialized_bytes(result.as_ref())") && memo.contains("plan.estimated_bytes()") && plan.contains("self.compiled.estimated_bytes()"), "I-22: memo retention must charge complete answers and compiled plans; imitate query/memo.rs and query/retained.rs");
}
