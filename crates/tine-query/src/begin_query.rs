/// The ASCII opener of a whole Logseq query container.
pub const BEGIN_QUERY_OPENER: &str = "#+BEGIN_QUERY";

/// The ASCII closer of a whole Logseq query container.
pub const BEGIN_QUERY_CLOSER: &str = "#+END_QUERY";

/// Borrow the payload of a whole terminated BEGIN_QUERY block. Delimiters
/// allow ASCII case variants and horizontal padding. LF, CR and CRLF are
/// line endings, with one optional ending after the closer. The opener and
/// closer each need a separate line ending around the payload.
///
/// O(delimiter bytes), with no allocation or I/O. Callers confirm the block
/// with the document AST before interpreting the returned text as a query.
pub fn begin_query_payload(raw: &str) -> Option<&str> {
    const PADDING: [char; 2] = [' ', '\t'];

    let (begin, rest) = raw
        .trim_start_matches(PADDING)
        .split_at_checked(BEGIN_QUERY_OPENER.len())?;
    if !begin.eq_ignore_ascii_case(BEGIN_QUERY_OPENER) {
        return None;
    }
    let rest = rest.trim_start_matches(PADDING);
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix(['\n', '\r']))?;
    let rest = strip_line_ending(rest)
        .unwrap_or(rest)
        .trim_end_matches(PADDING);
    let (before, end) = rest.split_at_checked(rest.len().checked_sub(BEGIN_QUERY_CLOSER.len())?)?;
    if !end.eq_ignore_ascii_case(BEGIN_QUERY_CLOSER) {
        return None;
    }
    strip_line_ending(before.trim_end_matches(PADDING))
}

fn strip_line_ending(raw: &str) -> Option<&str> {
    raw.strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix(['\n', '\r']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begin_query_container_matches_the_shared_golden() {
        let golden: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/i12-begin-query-container-golden.json"
        ))
        .expect("golden parses");
        for case in golden["cases"].as_array().expect("cases") {
            let raw = case[0].as_str().unwrap();
            assert_eq!(begin_query_payload(raw), case[1].as_str(), "{raw:?}");
        }
    }
}
