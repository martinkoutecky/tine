use tine_text::{BlockId, DocBlock};

#[test]
fn authored_ids_keep_exact_bytes_through_document_and_dto_round_trips() {
    for id in [
        "aaaaaaaa-0000-4000-8000-000000000001",
        "AAAAAAAA-0000-4000-8000-000000000001",
        "aaaaaaaa000040008000000000000001",
        "urn:uuid:aaaaaaaa-0000-4000-8000-000000000001",
        "authored-key-é",
    ] {
        for org in [false, true] {
            let source = if org {
                format!("* body\n:PROPERTIES:\n:ID: {id}\n:END:\n")
            } else {
                format!("- body\n  id:: {id}\n")
            };
            for source in [source.clone(), source.replace('\n', "\r\n")] {
                let mut doc = if org {
                    tine_text::org::parse_org(&source)
                } else {
                    tine_text::doc::parse(&source)
                };
                doc.roots[0].uuid = BlockId::from(id);
                let dto = crate::projection::block_to_dto(&doc.roots[0]);
                assert_eq!(dto.id, id);
                doc.roots[0] = crate::projection::dto_block_to_doc(&dto, org);
                // Read without its case; the file keeps it (below).
                assert_eq!(doc.roots[0].property("id"), Some(id.to_ascii_lowercase()));
                let output = if org {
                    tine_text::org::serialize_org_detect(&doc, Some(&source))
                } else {
                    tine_text::doc::serialize_with(
                        &doc,
                        &tine_text::doc::SerializeOpts::detect(Some(&source)),
                    )
                };
                // This canonical serializer emits LF; guarded saves restore
                // the original per-block endings at the store boundary.
                assert_eq!(output.as_bytes(), source.replace("\r\n", "\n").as_bytes());
            }
        }
    }
}

#[test]
fn published_fold_reads_the_editable_block_rows() {
    let cases = [
        ("final quote", false, "x\n> quote\ncollapsed:: true", true),
        (
            "final quote with earlier false",
            false,
            "x\ncollapsed:: false\n> quote\ncollapsed:: true",
            true,
        ),
        (
            "quoted lookalike",
            false,
            "x\n> quote\n> collapsed:: true",
            false,
        ),
        (
            "fenced lookalike",
            false,
            "x\n```\ncollapsed:: true\n```",
            false,
        ),
        (
            "markdown duplicate",
            false,
            "x\ncollapsed:: false\nCOLLAPSED:: true",
            true,
        ),
        (
            "org duplicate",
            true,
            "x\n:PROPERTIES:\n:collapsed: false\n:COLLAPSED: true\n:END:",
            true,
        ),
        (
            "org body drawer",
            true,
            "x\n\nBody\n:PROPERTIES:\n:collapsed: true\n:END:",
            false,
        ),
        (
            "org drawer in markdown",
            false,
            "x\n:PROPERTIES:\n:collapsed: true\n:END:",
            false,
        ),
        ("padded key", false, "x\ncollapsed\u{a0}:: true", false),
        (
            "padded org value",
            true,
            "x\n:PROPERTIES:\n:collapsed: true \n:END:",
            true,
        ),
        (
            "Markdown grouped directive",
            false,
            "x\nowner:: a\n#+collapsed: true",
            false,
        ),
        (
            "Org grouped directive",
            true,
            "x\n:PROPERTIES:\n:owner: a\n:END:\n#+collapsed: true",
            false,
        ),
        ("BOM", false, "x\ncollapsed:: \u{feff}true", true),
        (
            "NBSP",
            true,
            "x\n:PROPERTIES:\n:collapsed: true\u{a0}\n:END:",
            true,
        ),
        (
            "ideographic space",
            false,
            "x\ncollapsed:: true\u{3000}",
            true,
        ),
    ];
    let mut mismatches = Vec::new();
    for (name, org, raw, expected) in cases {
        for nl in ["\n", "\r\n"] {
            let raw = raw.replace('\n', nl);
            let mut block = DocBlock::new(raw.clone());
            block.set_org(org);
            block.uuid = BlockId::from("fixture-block");
            let dto = crate::projection::block_to_dto(&block);
            assert_eq!(dto.raw, raw);
            if dto.collapsed != expected {
                mismatches.push((name, nl, expected, dto.collapsed));
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:?}");
}
