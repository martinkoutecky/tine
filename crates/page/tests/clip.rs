//! Blocks to the clipboard's text and back (chapter 02).
use conformance::abilities::Subject;
use page::{Kind, Pasted, copied, is_only_properties, pasted, pasted_over, read};
use rules::{Page, PageId, Stamp, Stamps};

fn page(file: &str, source: &str) -> Page {
    let row = read(source.as_bytes(), Kind::of(file).unwrap(), &mut Stamps::of(1)).row;
    Page::of(PageId(Stamp::new(0, 1)), "a".into(), file, row)
}

pub(crate) struct Mine;
impl Subject for Mine {
    fn copy_blocks(&mut self, format: &str, source: &str, select: &[String]) -> Option<String> {
        let page = page(&format!("a.{format}"), source);
        let begins = |i: &usize| select.iter().any(|s| page.row()[*i].text().starts_with(s.as_str()));
        Some(copied(&page, &(1..page.row().len()).filter(begins).collect::<Vec<_>>()))
    }
    fn copy_reference(&mut self, id: &str, embed: bool) -> Option<String> {
        Some(page::GivenId::of(id).reference(embed))
    }
    fn paste_over(&mut self, format: &str, selected: &str, address: &str) -> Option<String> {
        pasted_over(selected, address, true, if format == "org" { Kind::Org } else { Kind::Markdown })
    }
}

#[test]
fn the_examples() {
    let mut report = conformance::report::Report { verbose: true, ..Default::default() };
    conformance::abilities::export::run(&mut Mine, &mut report);
    assert!(report.failed.is_empty());
}

fn blocks(text: &str, kind: Kind) -> String {
    match pasted(text, kind) {
        Pasted::Words(words) => format!("words {words:?}"),
        Pasted::Blocks(blocks) => {
            blocks.iter().map(|(depth, text)| format!("{depth} {text:?}")).collect::<Vec<_>>().join(", ")
        }
    }
}

#[test]
fn a_text_from_outside() {
    let table = [
        ("", r#"words """#),
        ("one word", r#"words "one word""#),
        ("a line with its end\r\n", r#"words "a line with its end""#),
        ("two lines\nof one paragraph\n\n", r#"words "two lines\nof one paragraph""#),
        ("one\n\n\ntwo\nlines\n", r#"0 "one", 0 "two\nlines""#),
        ("- a\n\t- b\n\t  more\n- c", r#"0 "a", 1 "b\nmore", 0 "c""#),
        ("- one", r#"0 "one""#),
        ("- a\n      - far in\n  - less", r#"0 "a", 1 "far in", 1 "less""#),
        ("before\n- a\n- b", r#"0 "before", 0 "a", 0 "b""#),
        ("# H\ntext\n## I\nmore", r###"0 "# H\ntext", 0 "## I\nmore""###),
        ("* a\n  * b\n\n* c", r#"0 "a", 1 "b", 0 "c""#),
        ("•\ta\n•\tb", r#"0 "a", 0 "b""#),
        ("– a\n– b", r#"0 "a", 0 "b""#),
        ("* a\n** b\n* c", r#"0 "a", 1 "b", 0 "c""#),
        ("* a\nno point", r#"words "* a\nno point""#),
        ("+ 5 points", r#"words "+ 5 points""#),
        ("**bold**\n*it*", r#"words "**bold**\n*it*""#),
        ("```\na\n\n- b\n```", r#"words "```\na\n\n- b\n```""#),
        ("see\n\n```\na\n\nb\n```\n\nend", r#"0 "see", 0 "```\na\n\nb\n```", 0 "end""#),
        ("    a\n      b", r#"words "a\n  b""#),
        ("<<<<<<< ours\n=======\n>>>>>>> theirs", r#"words "<<<<<<< ours\n=======\n>>>>>>> theirs""#),
    ];
    let wrong: Vec<_> =
        table.iter().map(|(t, w)| (t, w, blocks(t, Kind::Markdown))).filter(|(_, w, is)| *w != is).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn onto_an_org_page() {
    assert_eq!(blocks("* a\n** b\ntext", Kind::Org), r#"0 "a", 1 "b\ntext""#);
    let outline = "- a\n  price:: 5\n  words\n\t- # b";
    assert_eq!(
        blocks(outline, Kind::Org),
        r#"0 "a\n:PROPERTIES:\n:price: 5\n:END:\nwords", 1 "b\n:PROPERTIES:\n:heading: 1\n:END:""#
    );
    let org = "* a\n:PROPERTIES:\n:id: 6a3f0c1e-0031-4c2b-9d5a-7e10b2c40031\n:price: 5\n:END:\n:LOGBOOK:\nCLOCK: [2026-12-10 Thu 14:00:05]\n:END:\nwords\n** b\n";
    let text = copied(&page("a.org", org), &[1]);
    assert_eq!(text, "- a\n  price:: 5\n  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 14:00:05]\n  :END:\n  words\n\t- b");
}

/// In Markdown a list ends the block's own text for the file: what stands below it would be torn into blocks.
#[test]
fn a_record_below_a_list_is_copied_whole() {
    let record = ":LOGBOOK:\n- Note taken on [2026-07-07 Tue 14:30] \\\\ 5\nCLOCK: [2026-07-07 Tue 06:06:00]\n:END:";
    let org = format!("* a\nSCHEDULED: <2030-01-10 Thu>\n:PROPERTIES:\n:tine.author: who\n:END:\n{record}\n- x\n- y\n");
    let text = copied(&page("a.org", &org), &[1]);
    let Pasted::Blocks(blocks) = pasted(&text, Kind::Markdown) else { panic!("{text}") };
    assert_eq!(blocks.len(), 1, "{text}");
    assert!(blocks[0].1.contains(record), "{text}");
}

/// The clipboard's text is Markdown, whatever page it comes from, so that it is read as what it was.
#[test]
fn an_org_block_and_its_formatting_come_back() {
    let org = "* *bold* /slanted/ ~code~ +gone+ [[https://a.b][words]]\n:PROPERTIES:\n:price: 5\n:END:\n** #+BEGIN_SRC sh\nls\n#+END_SRC\n";
    let page = page("a.org", org);
    let md = "- **bold** *slanted* `code` ~~gone~~ [words](https://a.b)\n  price:: 5\n\t- ```sh\n\t  ls\n\t  ```";
    assert_eq!(copied(&page, &[1]), md);
    assert_eq!(page::set_aside("", page.blocks(), Kind::Org, Kind::Markdown).trim_end(), md);
    let said: Vec<_> = page.blocks().map(|b| (b.depth, b.text().to_owned())).collect();
    assert_eq!(pasted(md, Kind::Org), Pasted::Blocks(said));
}

/// What was copied reads as the same blocks.
#[test]
fn there_and_back() {
    let source = "- a\n\t- b\n\t  price:: 5\n\n\t  behind a blank line\n\t\t- ```\n\t\t  - no block\n\n\t\t  x\n\t\t  ```\n\t- \n- # H\n  more\n- | a |\n  | b |\n";
    let page = page("a.md", source);
    let roots: Vec<_> = (1..page.row().len()).filter(|i| page.row()[*i].depth == 0).collect();
    let said: Vec<_> = page.blocks().map(|b| (b.depth, b.text().to_owned())).collect();
    assert_eq!(pasted(&copied(&page, &roots), Kind::Markdown), Pasted::Blocks(said));
}

#[test]
fn links() {
    let over = |target| pasted_over("x", target, true, Kind::Markdown);
    let id = "((6a3f0c1e-0031-4c2b-9d5a-7e10b2c40031))";
    assert_eq!(over("https://a.org/b_(c)").as_deref(), Some("[x](https://a.org/b_(c))"));
    assert_eq!(over("https://a.org/b)").as_deref(), Some("[x](https://a.org/b%29)"));
    assert_eq!(over("mailto:a@b.org\n").as_deref(), Some("[x](mailto:a@b.org)"));
    assert_eq!(over(id), Some(format!("[x]({id})")));
    for no in ["", "words", "https://", "https://a.org b", "note: this", "12:30", "((x))", "a::b", "C:\\x"] {
        assert_eq!(over(no), None, "{no}");
    }
}

#[test]
fn only_properties() {
    assert!(is_only_properties("title:: x\nalias:: y"));
    assert!(!is_only_properties("title:: x\nwords") && !is_only_properties("words"));
}

#[test]
fn a_link_of_the_words_over_which_it_is_pasted() {
    let over = |words, target, blocks| pasted_over(words, target, blocks, Kind::Markdown);
    let id = "((6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001))";
    assert_eq!(over(" the fence ", "https://a.org\n", false).unwrap(), " [the fence](https://a.org) ");
    assert_eq!(over("the fence", id, false), None);
    assert_eq!(over("the fence", id, true).unwrap(), format!("[the fence]({id})"));
    for (words, target) in [
        ("https://b.org", "https://a.org"),
        ("see [b](c)", "https://a.org"),
        ("", "https://a.org"),
        ("a\nb", "https://a.org"),
        ("a", "word"),
    ] {
        assert_eq!(over(words, target, true), None, "{words:?} {target}");
    }
}

#[test]
fn blanks_around_a_few_words_stay() {
    assert_eq!(pasted(" right \r\n", Kind::Markdown), Pasted::Words(" right ".into()));
    assert_eq!(pasted("\r\n", Kind::Markdown), Pasted::Words("\n".into()));
}

/// What a page says of itself is said in the other language, too, and its words stay.
#[test]
fn a_page_set_aside_for_the_other_language() {
    for (from, to, source) in [
        (Kind::Markdown, Kind::Org, "---\ntags: G\n---\nIntro\n\n- b\n"),
        (Kind::Markdown, Kind::Org, "tags:: G\n\nIntro\n\n- b\n"),
        (Kind::Markdown, Kind::Org, "---\ntags: G\n---\n\n- b\n"),
        (Kind::Org, Kind::Markdown, "#+tags: G\nIntro\n* b\n"),
        (Kind::Org, Kind::Markdown, ":PROPERTIES:\n:tags: G\n:END:\n* b\n"),
    ] {
        let now = page::set_aside_in_kind(source, from, to);
        let there = page(if to == Kind::Org { "a.org" } else { "a.md" }, &now);
        let said = page::properties_of_page(&there);
        let said: Vec<_> = said.iter().map(|p| (p.name.as_page(), p.value.trim())).collect();
        assert_eq!(said, [("tags", "G")], "{source:?} -> {now:?}");
        assert_eq!(now.contains("Intro"), source.contains("Intro"), "{now:?}");
        assert!(!now.contains("---") && there.blocks().count() == 1, "{now:?}");
    }
}
