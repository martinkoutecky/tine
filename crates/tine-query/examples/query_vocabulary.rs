fn main() {
    println!(
        "{}",
        serde_json::to_string(&(
            tine_query::QUERY_MACRO_NAMES,
            tine_query::BEGIN_QUERY_OPENER
        ))
        .unwrap()
    );
}
