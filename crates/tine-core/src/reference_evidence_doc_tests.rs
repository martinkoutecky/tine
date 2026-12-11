use crate::key_ref_tests;
use tine_text::property_keys::fold_property_key;
use tine_text::reference_evidence::project;
use tine_text::{block_regions, render};

/// REG-MD-DIRECTIVE-RENAME-WS: over the generated property and directive
/// cases, every key evidence range holds exactly the bytes the key's name
/// is read from (no edge whitespace); `Title\n#+ x: value` highlights `x`.
#[test]
fn a_property_key_reference_is_its_trimmed_key_part() {
    fn keys(block: &crate::doc::DocBlock, out: &mut Vec<(String, String)>) {
        for r in block.projection().reference_source().explicit {
            if r.rule == "explicit_property_key" {
                out.push((r.name.clone(), block.raw()[r.range.clone()].to_owned()));
            }
        }
        block.children.iter().for_each(|c| keys(c, out));
    }
    let (mut wrong, mut seen) = (Vec::new(), 0);
    for case in key_ref_tests::cases() {
        let doc = if case.org {
            crate::org::parse_org(&case.text)
        } else {
            crate::doc::parse(&case.text)
        };
        let mut got = Vec::new();
        if let (Some(pre), false) = (&doc.pre_block, case.org) {
            keys(&crate::doc::DocBlock::new(pre.clone()), &mut got);
        }
        doc.roots.iter().for_each(|b| keys(b, &mut got));
        for (name, bytes) in got {
            seen += 1;
            if bytes.trim() != bytes || fold_property_key(&bytes) != name {
                wrong.push((case.text.clone(), name, bytes));
            }
        }
    }
    assert!(seen > 1000, "{seen} key ranges");
    assert!(wrong.is_empty(), "{} of {seen}: {wrong:?}", wrong.len());
    // D7: a NEL-led `#+key:` line is prose; its tag covers exactly `#+key`.
    for (text, key, _) in key_ref_tests::NEL_PROSE {
        let doc = crate::doc::parse(text);
        let mut tags = Vec::new();
        let pre = doc.pre_block.clone().map(crate::doc::DocBlock::new);
        for block in pre.into_iter().chain(doc.roots.iter().cloned()) {
            for r in block.projection().reference_source().explicit {
                if r.rule == "explicit_tag" && r.name.starts_with('+') {
                    tags.push((r.name.clone(), block.raw()[r.range.clone()].to_owned()));
                }
            }
        }
        let want = (format!("+{key}"), format!("#+{key}"));
        assert_eq!(tags, [want], "{text:?}");
    }
    let raw = "Title\n#+ x: value";
    let (text, _) = render::parse_projection(raw, false);
    let key = project(raw, false, &text)
        .explicit
        .into_iter()
        .find(|r| r.rule == "explicit_property_key")
        .unwrap();
    assert_eq!(key.range, 9..10);
}

/// REG-PROP-VALUE-LEAD (M2/W3): a live raw block's `#+` line that shares its LF line with
/// other text through a bare CR has no row and no evidence; a whitespace or U+FEFF
/// remainder keeps the row, valued without it.
#[test]
fn a_directive_sharing_its_line_through_a_bare_cr_has_no_row() {
    for (raw, org, rows, evidence) in key_ref_tests::BARE_CR {
        let got = (block_regions::parse(raw, org).properties.iter())
            .map(|p| format!("{}={}", p.key, p.value))
            .collect::<Vec<_>>();
        assert_eq!(got.join(";"), rows, "{raw:?}");
        let mut block = crate::doc::DocBlock::new(raw);
        block.set_org(org);
        let got = (block.projection().reference_source().explicit.iter())
            .map(|r| format!("{}@{}", r.name, &raw[r.range.clone()]))
            .collect::<Vec<_>>();
        assert_eq!(got.join(";"), evidence, "{raw:?}");
    }
}

#[test]
fn a_directive_value_names_the_page_logseq_trims_it_to() {
    for raw in [
        "- Title\n  #+alias: value\u{feff}",
        "- Title\n  #+alias: \u{feff}value",
    ] {
        let doc = crate::doc::parse(raw);
        assert_eq!(doc.roots[0].projection().refs_page(), ["value"], "{raw:?}");
    }
}
