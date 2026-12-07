use tine_core::doc::Document;
pub(crate) use tine_core::page_properties::page_property_lines;
use tine_text::property_keys::fold_property_key;

/// Extract property pairs and parser-tokenized tags from the document preblock.
/// A properties-only first root is excluded, unlike document_aliases. Malformed
/// lines are skipped. O(preblock text), without external I/O.
pub(crate) fn page_facets(doc: &Document) -> (Vec<(String, String)>, Vec<String>) {
    let mut props = Vec::new();
    let mut tags = Vec::new();
    if let Some(pre) = doc.pre_block.as_deref() {
        for (k, v) in page_property_lines(pre, doc.org) {
            if fold_property_key(&k) == "tags" {
                tags = tine_core::property_refs::linkable_names(&v, doc.org);
            }
            props.push((k, v));
        }
    }
    (props, tags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_names::{PageKind, Request};

    #[test]
    fn gh699_page_tag_facets_follow_parser_tokens() {
        for value in [
            "#eng #exec #founder",
            "#eng,#exec,#founder",
            "#eng, #exec, #founder",
            "[[eng]] [[exec]] [[founder]]",
        ] {
            let doc = Document {
                pre_block: Some(format!("tags:: {value}")),
                roots: Vec::new(),
                org: false,
            };
            assert_eq!(
                page_facets(&doc).1,
                vec!["eng", "exec", "founder"],
                "{value}"
            );
        }
        let doc = Document {
            pre_block: Some("tags:: #a plain text #b".into()),
            roots: Vec::new(),
            org: false,
        };
        let mut tags = page_facets(&doc).1;
        tags.sort();
        assert_eq!(tags, vec!["a", "b", "plain text"]);
    }

    #[test]
    fn org_preamble_does_not_treat_markdown_alias_as_page_property() {
        assert_eq!(
            page_property_lines("alias:: Ghost\n#+ALIAS: Novel", true),
            vec![("alias".into(), "Novel".into())],
            "I-12: Org page properties come from Org syntax; alias:: Ghost is Markdown syntax"
        );
    }

    #[test]
    fn full_width_comma_separates_page_tags_like_every_other_answerer() {
        let doc = Document {
            pre_block: Some("tags:: Alpha，Beta, Gamma".into()),
            roots: Vec::new(),
            org: false,
        };
        assert_eq!(
            page_facets(&doc).1,
            vec!["Alpha".to_string(), "Beta".into(), "Gamma".into()],
            "OG sep-by-comma splits on `,` and `，`; page tags must agree with aliases and refs"
        );
    }

    #[test]
    fn drawer_only_org_page_has_facets() {
        let doc = Document {
            pre_block: Some(":PROPERTIES:\n:alias: Vacant\n:END:".into()),
            roots: Vec::new(),
            org: true,
        };
        assert_eq!(
            page_facets(&doc).0,
            vec![("alias".into(), "Vacant".into())],
            "I-12: a drawer-only Org page still contributes its alias facet"
        );
    }

    #[test]
    fn org_page_aliases_follow_org_syntax_through_graph_resolution() {
        let dir = crate::test_support::fresh_dir("tine-org-page-properties-");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("pages/Book.org"),
            "alias:: Ghost\n#+ALIAS: Novel\n\n* chapter\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("pages/Empty.org"),
            ":PROPERTIES:\n:alias: Vacant\n:END:\n",
        )
        .unwrap();
        let (store, _, _) =
            crate::store::Store::open(&dir, crate::store::OpenOptions::default()).unwrap();
        let graph = store.whole_graph().unwrap();
        assert!(
            !matches!(
                graph.resolve(Request::legacy("Ghost", PageKind::Page)),
                tine_names::Resolved::Alias { .. }
            ),
            "I-12: plain alias:: is not an Org page alias"
        );
        assert!(matches!(
            graph.resolve(Request::legacy("Novel", PageKind::Page)),
            tine_names::Resolved::Alias { .. }
        ));
        assert!(
            matches!(
                graph.resolve(Request::legacy("Vacant", PageKind::Page)),
                tine_names::Resolved::Alias { .. }
            ),
            "I-12: a drawer-only .org file still contributes a page alias"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
