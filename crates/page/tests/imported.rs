use page::{Kind::*, MarkKind, embeds, meaning, paint, queries, slots};
use rules::{Block, BlockId, Stamp};

fn row(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(1, 1)), 1, text.into(), Stamp::new(1, 2))
}

#[test]
fn literal() {
    for kind in [Markdown, Org] {
        for prefix in ["", "words\n", "words\n1. Simple queries:\n "] {
            let b = row(&format!(
                "{prefix}#+BEGIN_EXAMPLE\n {{{{query [[a]]}}}} {{{{embed [[b]]}}}} {{{{video x}}}}\n #+END_EXAMPLE"
            ));
            assert!(
                queries(&b, kind).is_empty()
                    && embeds(&b, kind).is_empty()
                    && slots(&b, kind).iter().all(|s| matches!(s.what, page::SlotKind::Code { .. })),
                "{kind:?} {prefix:?} {:?}",
                paint(&b, kind)
            );
        }
    }
}

#[test]
fn custom_id() {
    let b = row("words\n:PROPERTIES:\n:custom_id: 5fa52e3a-db5a-4666-b18c-78224e8f4a6f\n:END:");
    assert!(meaning(&b, Org).id().is_some());
}

#[test]
fn frame() {
    let b = row(r#"<div style="height:0"><iframe src="https://example.org/" allowfullscreen></iframe></div>"#);
    let found = slots(&b, Markdown);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].from..found[0].to, 0..b.text().len());
    assert_eq!(found[0].what, page::SlotKind::Player { site: "iframe".into(), source: "https://example.org/".into() });
    for other in [b.text().replace("https:", "http:"), b.text().replace("</div>", "words</div>")] {
        assert!(slots(&row(&other), Markdown).is_empty());
    }
}

#[test]
fn org_label() {
    let b = row("[[https://example.org/][2020_12_29_Screenshot.png]]");
    let marks = paint(&b, Org);
    assert!(!marks.iter().any(|m| m.kind == MarkKind::Lowered), "{marks:?}");
}

#[test]
fn org_escape() {
    let b = row(r"see \#tag");
    let marks = paint(&b, Org);
    assert!(!marks.iter().any(|m| matches!(m.kind, MarkKind::Tag(_))), "{marks:?}");
}

#[test]
fn directives() {
    let b = row("words\n   #+CAPTION: A photo\n   #+NAME: fig:photo");
    let marks = paint(&b, Org);
    assert!(marks.iter().any(|m| m.kind == MarkKind::Bold), "{marks:?}");
    let properties = page::Settings::default().properties;
    assert!(page::links_in(&b, Org, &properties).is_empty());
    assert!(page::links_in_values(&b, Org, &properties).is_empty());
}

#[test]
fn closed() {
    let b = row("DONE read\n   CLOSED: [2020-08-25 Tue 11:10]");
    let marks = paint(&b, Org);
    assert!(marks.iter().any(|m| m.kind == MarkKind::Strike), "{marks:?}");
}

#[test]
fn listed() {
    let b = row(
        "Kinds\ncreated_at:: 1609237373442\n1. Simple queries by using `{{query }}`, like this:\n #+BEGIN_EXAMPLE\n {{query Something}}\n #+END_EXAMPLE\n You can type.\n2. More",
    );
    assert!(queries(&b, Markdown).is_empty());
}

#[test]
fn title() {
    let r = page::read(b"#+TITLE: Name\n#+PUBLIC: true\n\n** abc\n", Org, &mut rules::Stamps::of(1));
    let p = rules::Page::of(rules::PageId(Stamp::new(0, 1)), "Name".into(), "pages/Name.org", r.row);
    let b = p.head();
    let marks = paint(b, Org);
    assert_eq!(marks.iter().filter(|m| m.kind == MarkKind::PropertyName).count(), 2, "{:?} {marks:?}", b.text());
}

#[test]
fn raw_bodies_do_not_mask_a_later_query() {
    for kind in [Markdown, Org] {
        for name in ["EXAMPLE", "SRC", "COMMENT", "EXPORT html"] {
            let end = name.split_whitespace().next().unwrap();
            let b = row(&format!("before\n#+BEGIN_{name}\n{{{{query literal}}}}\n#+END_{end}\n{{{{query live}}}}"));
            let found = queries(&b, kind);
            assert_eq!(found.iter().map(|q| q.text.as_str()).collect::<Vec<_>>(), ["live"], "{name} {kind:?}");
        }
    }
}
