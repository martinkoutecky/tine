//! What a block says in the other language (chapter 13).
use page::{Kind, copy_in_kind, in_kind, paint};
use rules::{Block, BlockId, Stamp};

fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(0, 0)), 0, text.to_owned(), Stamp::new(0, 0))
}

fn there(text: &str, from: Kind, to: Kind) -> String {
    let mut text = text.to_owned();
    for step in in_kind(&block(&text), from, to) {
        assert!(step.windows(2).all(|p| p[0].part.end < p[1].part.start), "{step:?}");
        step.iter().rev().for_each(|p| text.replace_range(p.part.clone(), &p.text));
    }
    text
}

const ID: &str = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";

#[test]
fn both_ways() {
    for (md, org) in [
        ("words", "words"),
        ("**b** *i* ~~s~~ ==h== `c` ***x***", "*b* /i/ +s+ ^^h^^ ~c~ /*x*/"),
        ("a <u>under</u> b", "a _under_ b"),
        ("**bold with *both* in it**", "*bold with /both/ in it*"),
        ("a `~x` b", "a =~x= b"),
        (
            "[l](https://a.b/c) [l]([[N]]) [[N]] #t #[[a b]] https://a.b",
            "[[https://a.b/c][l]] [[N][l]] [[N]] #t #[[a b]] https://a.b",
        ),
        ("[l](((ID))) ((ID)) {{embed ((ID))}}", "[[id:ID][l]] ((ID)) {{embed ((ID))}}"),
        ("![](../assets/a.png) [z](../assets/z.zip)", "[[../assets/a.png]] [[../assets/z.zip][z]]"),
        (
            "TODO [#A] x\nSCHEDULED: <2026-07-07 Tue>\nid:: ID\nb:: 2\nmore",
            "TODO [#A] x\nSCHEDULED: <2026-07-07 Tue>\n:PROPERTIES:\n:id: ID\n:b: 2\n:END:\nmore",
        ),
        ("id:: ID", "\n:PROPERTIES:\n:id: ID\n:END:"),
        ("x\nc::", "x\n:PROPERTIES:\n:c:\n:END:"),
        ("## TODO x\nmore", "TODO x\n:PROPERTIES:\n:heading: 2\n:END:\nmore"),
        ("# x\nid:: ID", "x\n:PROPERTIES:\n:id: ID\n:heading: 1\n:END:"),
        ("x\nheading:: true", "x\n:PROPERTIES:\n:heading: true\n:END:"),
        ("a\n```rust\n**x** `y`\n* z\nid:: 1\n```\nb", "a\n#+BEGIN_SRC rust\n**x** `y`\n* z\nid:: 1\n#+END_SRC\nb"),
        ("```\nx\n```", "#+BEGIN_SRC\nx\n#+END_SRC"),
        ("a\n* [ ] one\n  * [x] two", "a\n+ [ ] one\n  + [x] two"),
        ("a\n| x | y |\n|---|:-:|\n| 1 | 2 |", "a\n| x | y |\n|---+:-:|\n| 1 | 2 |"),
        ("a\n> q", "a\n> q"),
        (
            "DONE x\n:LOGBOOK:\n* State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30]\nCLOCK: [2026-07-07 Tue 14:30]\n:END:",
            "DONE x\n:LOGBOOK:\n- State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30]\nCLOCK: [2026-07-07 Tue 14:30]\n:END:",
        ),
    ] {
        let (md, org) = (md.replace("ID", ID), org.replace("ID", ID));
        assert_eq!(there(&md, Kind::Markdown, Kind::Org), org);
        assert_eq!(there(&org, Kind::Org, Kind::Markdown), md, "back again");
        assert_eq!(marks(&md, Kind::Markdown), marks(&org, Kind::Org), "{md:?}");
    }
}

/// An Org quote takes in all up to a blank line; in Markdown a fence ends one, and so does `id::`.
#[test]
fn what_is_read_below_a_quote_is_read_there() {
    let said = |text: &str, kind| {
        let said = page::meaning(&block(text), kind);
        let names: Vec<_> =
            said.property_lines().iter().map(|p| p.name.as_page().to_owned()).filter(|n| n != "heading").collect();
        (names, said.records.len(), said.dates.len(), said.code.len())
    };
    let clock = ":LOGBOOK:\nCLOCK: [2026-07-07 Tue 14:30]\n:END:";
    for above in ["> q", "a\n> q\nstill", "id:: 1\n> q", "## > q"] {
        for below in [
            "```\nx **y**\n```\nb".to_owned(),
            format!("id:: {ID}\n{clock}"),
            format!("id:: {ID}\nSCHEDULED: <2026-07-07 Tue>\n> r\n```\nx\n```"),
            format!("\n{clock}\nb"),
        ] {
            let md = format!("{above}\n{below}");
            let org = there(&md, Kind::Markdown, Kind::Org);
            assert_eq!(said(&org, Kind::Org), said(&md, Kind::Markdown), "{md:?} is {org:?}");
            let back = there(&org, Kind::Org, Kind::Markdown);
            assert_eq!(said(&back, Kind::Markdown), said(&md, Kind::Markdown), "{org:?} is {back:?}");
        }
    }
}

/// What it looks like, without the signs.
fn marks(text: &str, kind: Kind) -> Vec<String> {
    let looks = paint(&block(text), kind).into_iter().map(|m| format!("{:?}", m.kind));
    // Org has no sign for a heading and for the sides of a table, and calls a file without words a page
    let is_other = |m: &String| {
        [
            "Sign",
            "Fence",
            "Language",
            "Table",
            "Property",
            "Heading",
            "Address(\"..",
            "PageLink(\"..",
            "Address(\"id:",
            "BlockLink",
        ]
        .iter()
        .any(|o| m.starts_with(o))
    };
    let mut looks: Vec<String> = looks.filter(|m| !is_other(m)).collect();
    looks.sort();
    looks
}

#[test]
fn only_one_way() {
    for (org, md) in [
        ("_u_ =v= [[https://x.y]] [[../assets/z.zip]]", "<u>u</u> `v` https://x.y [z.zip](../assets/z.zip)"),
        ("a\n- one\n+ two", "a\n* one\n* two"),
        ("a\n#+BEGIN_EXAMPLE\ny\n#+END_EXAMPLE", "a\n```\ny\n```"),
        ("a\n#+begin_src sh\n```\n#+end_src", "a\n~~~sh\n```\n~~~"),
    ] {
        assert_eq!(there(org, Kind::Org, Kind::Markdown), md);
    }
    for (md, org) in [
        ("__b__ _i_ ^^h^^ ``c`d``", "*b* /i/ ^^h^^ ~c`d~"),
        ("![a name](../assets/a.png) ![a.png](../assets/a.png)", "[[../assets/a.png][a name]] [[../assets/a.png]]"),
        ("[l](https://a.b \"t\") `~=`", "[l](https://a.b \"t\") `~=`"),
    ] {
        assert_eq!(there(md, Kind::Markdown, Kind::Org), org);
    }
    // a drawer in Markdown, alone and among other properties: in Org none is in another, and all properties are read
    let [a, b, c] = ["a:: 1\n", ":PROPERTIES:\n:b: 2\n:END:\n", "c:: 3\n"];
    for (md, names) in [
        (format!("x\n{b}y"), "b"),
        (format!("x\n{a}{b}{c}y"), "a b c"),
        (format!("x\n{b}{c}y"), "b c"),
        (format!("x\n{a}{b}y"), "a b"),
        (format!("{b}{b}{c}y"), "b b c"),
        (format!("x\n{a}:LOGBOOK:\nCLOCK: [2026-07-07 Tue 14:30]\n:END:\n{c}y"), "a c"),
    ] {
        let org = there(&md, Kind::Markdown, Kind::Org);
        let said = page::meaning(&block(&org), Kind::Org);
        assert_eq!(
            said.property_lines().iter().map(|p| p.spelled.as_str()).collect::<Vec<_>>().join(" "),
            names,
            "{org}"
        );
        let records = said.records.len(); // it stays where it is, with properties before and behind it
        assert_eq!((said.drawers.len(), org.matches(":END:").count()), (1 + records, 1 + 2 * records), "{org}");
    }
    let said = copy_in_kind(&block(&format!("**x**\nid:: {ID}\nb:: 2\ncollapsed:: true")), Kind::Markdown, Kind::Org);
    assert_eq!(said, "*x*\n:PROPERTIES:\n:b: 2\n:END:");
}

/// Whatever the text is: nothing breaks down, and no letter of a word goes.
#[test]
fn any_text() {
    let parts = [
        "a",
        " ",
        "\n",
        "*",
        "**",
        "_",
        "/",
        "~",
        "`",
        "[[",
        "]]",
        "][",
        "(",
        ")",
        "::",
        ":",
        "#",
        "-",
        "|",
        "é",
        "x:: y",
        "```",
        ":PROPERTIES:",
        ":END:",
        "#+BEGIN_SRC",
        "#+END_SRC",
        "https://a.b",
    ];
    let mut n: u64 = 7;
    for _ in 0..20_000 {
        let mut text = String::new();
        for _ in 0..10 {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            text.push_str(parts[(n >> 33) as usize % parts.len()]);
        }
        for (from, to) in [(Kind::Markdown, Kind::Org), (Kind::Org, Kind::Markdown)] {
            let after = there(&text, from, to);
            let words = |t: &str| t.chars().filter(|c| matches!(c, 'a' | 'é' | 'x' | 'y')).count();
            assert!(words(&after) >= words(&text), "{text:?} is {after:?}");
        }
    }
}

/// 13: "Do in an Org page what you do in a Markdown page; Tine writes what Org and Logseq expect there."
/// Q62 (4): "A block moved between a Markdown and an Org page keeps its identity and is written anew in the other language: ... links"
#[test]
fn bare_org_id_link_becomes_markdown_block_reference() {
    let org = format!("see [[id:{ID}]]");
    let md = there(&org, Kind::Org, Kind::Markdown);
    assert_eq!(md, format!("see (({ID}))"), "bare Org [[id:UUID]] must convert to Markdown ((UUID))");
    let refs: Vec<_> = page::slots(&block(&md), Kind::Markdown)
        .into_iter()
        .filter(|s| matches!(s.what, page::SlotKind::Reference(_)))
        .collect();
    assert_eq!(refs.len(), 1, "converted Markdown link must parse as a block reference: {md:?}");
}
