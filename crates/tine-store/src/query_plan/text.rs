//! The same search text supplies membership, ranking, snippets and evidence.
use super::*;
use std::borrow::Cow;
use tine_base::format::Format;

pub(super) fn pre_blocks_with_config(
    entry: &PageEntry,
    pre: &str,
    config: &tine_config::ParseConfig,
) -> Vec<DocBlock> {
    use tine_text::page_properties::{pre_block_projections, PreBlockKind};
    let org = Format::from_path(&entry.path) == Format::Org;
    pre_block_projections(pre, org)
        .into_iter()
        .map(|(kind, mut block)| {
            block.set_property_ref_config(config);
            let prefix = match kind {
                PreBlockKind::Properties => "page-property",
                PreBlockKind::Preamble => "page-preamble",
            };
            block.uuid = format!(
                "{prefix}:{:?}:{}",
                entry.kind,
                tine_names::page_key(&entry.name)
            )
            .into();
            block
        })
        .collect()
}

pub(super) struct SearchText<'a> {
    pub original: Cow<'a, str>,
    pub folded: Cow<'a, str>,
}

#[inline]
pub(super) fn search_text<'a>(
    block: &'a DocBlock,
    plan: &QueryPlan,
    graph: &ReadSnapshot,
) -> SearchText<'a> {
    if !plan.include_user_properties {
        return SearchText {
            original: Cow::Borrowed(block.visible_text()),
            folded: Cow::Borrowed(block.visible_folded(plan.remove_accents)),
        };
    }
    let hidden = &graph.config().block_hidden_properties;
    if block.has_hidden_search_properties(hidden) {
        let original = block.search_text_excluding(hidden);
        let folded = plan.fold(&original);
        SearchText {
            original: Cow::Owned(original),
            folded: Cow::Owned(folded),
        }
    } else {
        let (original, folded) = block.search_text_pair(plan.remove_accents);
        SearchText {
            original: Cow::Borrowed(original),
            folded: Cow::Borrowed(folded),
        }
    }
}

/// Conservative prefilter: simple ASCII native property sources cannot invent
/// an alphabetic atom when projected. Everything else still takes the parser
/// path (YAML, escapes, Unicode, other punctuation, regex, OR and negation included).
pub(super) fn pre_block_may_match(plan: &QueryPlan, expr: &QueryExpr, raw: &str) -> bool {
    fn required_atom(expr: &QueryExpr) -> Option<&str> {
        match expr {
            QueryExpr::Text(pred)
                if pred.field == TextField::VisibleContent
                    && pred.mode == TextMatchMode::Contains
                    && !pred.value.is_empty()
                    && pred.value.bytes().all(|b| b.is_ascii_alphabetic()) =>
            {
                Some(&pred.value)
            }
            QueryExpr::And(children) => children.iter().find_map(required_atom),
            _ => None,
        }
    }
    // Digits and commas only delimit words in bare property lists. Alongside
    // markup or escapes they still take the parser path.
    let numeric = raw.bytes().any(|b| b.is_ascii_digit() || b == b',');
    if raw.trim_start().starts_with("---")
        || !raw.bytes().all(|b| {
            b.is_ascii_alphabetic()
                || b.is_ascii_whitespace()
                || b == b':'
                || if numeric {
                    b.is_ascii_digit() || b == b','
                } else {
                    matches!(b, b'#' | b'+' | b'.' | b'-' | b'_')
                }
        })
    {
        return true;
    }
    required_atom(expr).is_none_or(|atom| plan.fold(raw).contains(atom))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Header projections a block search for `query` makes of the header `raw`.
    fn projections(query: &str, raw: &str) -> usize {
        let plan = QueryPlan::friendly(query, 10, 10);
        let blocks = plan
            .branches
            .iter()
            .find(|branch| branch.target == QueryTarget::Blocks)
            .unwrap();
        usize::from(pre_block_may_match(&plan, &blocks.predicate, raw))
    }

    #[test]
    fn bare_lists_with_digits_or_commas_are_projected_only_for_a_possible_match() {
        for raw in ["tags:: tag1,tag2", "alias:: Topic 4 alpha"] {
            assert_eq!(projections("absent", raw), 0, "{raw}");
            assert_eq!(projections("absent t", raw), 0, "one absent term: {raw}");
        }
        assert_eq!(projections("tag", "tags:: tag1,tag2"), 1);
        assert_eq!(projections("TOPIC", "alias:: Topic 4 alpha"), 1);
    }

    #[test]
    fn other_headers_and_predicates_still_take_the_parser_path() {
        for raw in [
            "tags:: tag1\\,tag2",
            "---\ntags: tag1, tag2\n---",
            "tags:: tag1, #tag2",
            "tags:: tag1, [[tag2]]",
            "tags:: hello_world_3",
            "version:: 1.2",
            "alias:: Topic/4",
            "tags:: tag1,caf\u{e9}",
        ] {
            assert_eq!(projections("absent", raw), 1, "{raw}");
        }
        for query in [
            "absent OR missing",
            "tag -absent",
            "\"absent\"",
            "/absent/",
            "absent1",
        ] {
            assert_eq!(projections(query, "tags:: tag1,tag2"), 1, "{query}");
        }
    }
}
