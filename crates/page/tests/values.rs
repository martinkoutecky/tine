//! Links in the values of properties, as they are drawn (chapter 05).
use page::{Kind, PropertyLinks, Settings, links_in_values};
use rules::{Block, BlockId, Stamp};

fn found(text: &str, kind: Kind, properties: &PropertyLinks) -> Vec<String> {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 0, text.into(), Stamp::new(1, 10));
    let say = |m: page::Mark| format!("{:?} {}", m.kind, &text[m.from..m.to]);
    links_in_values(&block, kind, properties).into_iter().map(say).collect()
}

#[test]
fn what_leads_elsewhere() {
    let settings = Settings::default().properties;
    let settings = PropertyLinks { lists: vec!["crops".into()], without_links: vec!["note".into()], ..settings };
    let named = settings.clone();
    let settings = PropertyLinks { by_name: false, ..settings };
    let is = |text: &str, all: &[&str]| assert_eq!(found(text, Kind::Markdown, &settings), all, "{text}");
    is(
        "tags:: plant, [[old tree]]",
        &[r#"Tag("plant") plant"#, r#"Tag("old tree") [[old tree]]"#, "Sign [[", "Sign ]]"],
    );
    is("crops:: rye", &[r#"PageLink("rye") rye"#]);
    is(
        "crops:: rye/new, [[a/b]]",
        &[
            r#"PageLink("rye/new") rye/new"#,
            r#"Path("rye/new") rye/new"#,
            r#"PageLink("a/b") [[a/b]]"#,
            "Sign [[",
            "Sign ]]",
            r#"Path("a/b") a/b"#,
        ],
    );
    is("tags:: #a/b", &[r##"Tag("a/b") #a/b"##, r#"Path("a/b") a/b"#]);
    is("author:: see [[Ann]] and #bio", &[r#"PageLink("Ann") [[Ann]]"#, "Sign [[", "Sign ]]", r##"Tag("bio") #bio"##]);
    is("a\nsite:: https://x.org", &[r#"Address("https://x.org") https://x.org"#]);
    is("alias:: Plot, [[Den]]", &[r#"PageLink("Plot") Plot"#, r#"PageLink("Den") [[Den]]"#, "Sign [[", "Sign ]]"]);
    is("author:: \"[[Ann]]\"", &[]);
    is("note:: [[Ann]]", &[]);
    is("a [[Ann]]", &[]); // that `paint` finds
    is("author:: **bold** `[[x]]`", &[]);
    let org = found(":PROPERTIES:\n:author: [[Ann]]\n:END:", Kind::Org, &settings);
    assert_eq!(org, [r#"PageLink("Ann") [[Ann]]"#, "Sign [[", "Sign ]]"]);
    let tags = Block::new(BlockId(Stamp::new(1, 1)), 0, "#+tags: plant".into(), Stamp::new(1, 10)).as_head();
    let marks = links_in_values(&tags, Kind::Org, &settings);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].kind, page::MarkKind::Tag("plant".into()));
    assert_eq!(&tags.text()[marks[0].from..marks[0].to], "plant");

    // the name itself, where it leads to a page
    assert_eq!(found("a\nOwner:: \"x\"\nid:: 5", Kind::Markdown, &named), [r#"PageLink("owner") Owner"#]);
}

/// At the head of an Org page the lines `#+name: value` are its properties (chapter 13).
#[test]
fn what_is_used_at_the_head_of_an_org_page() {
    let head = rules::Block::new(
        rules::BlockId(rules::Stamp::new(9, 0)),
        0,
        "#+topic: math\n#+tags: a, b\n#+with: [[C]]".to_owned(),
        rules::Stamp::new(9, 1),
    );
    let used = |block: &rules::Block| page::used_in(block, page::Kind::Org, &page::Settings::default().properties);
    let said: Vec<_> = used(&head.clone().as_head())
        .into_iter()
        .map(|((_, name), things)| format!("{name}: {}", things.join("; ")))
        .collect();
    assert_eq!(said, ["topic: math", "tags: a; b", "with: [[C]]"]);
    assert_eq!(used(&head), vec![]);
}
