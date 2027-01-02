//! Where a text says the name of a page without a link (chapter 04).
use page::{Directory, Kind, Named, Settings, card_of};
use rules::{Block, BlockId, Page, PageId, Stamp};
use std::sync::Arc;

fn named(head: &str, name: &str, settings: &Settings) -> Named {
    let head = Block::new(BlockId(Stamp::new(1, 0)), 0, head.to_owned(), Stamp::new(1, 1));
    let page = Page::of(PageId(Stamp::new(8, 0)), name.into(), &*format!("pages/{name}.md"), vec![Arc::new(head)]);
    let mut directory = Directory::new(settings);
    directory.read(&page, card_of(&page));
    Named::of(name, &directory, settings)
}

/// Each in square brackets, and in round ones where no link can be made.
fn found(named: &Named, text: &str, kind: Kind) -> String {
    let block = Block::new(BlockId(Stamp::new(9, 0)), 1, text.to_owned(), Stamp::new(9, 1));
    let mut text = text.to_owned();
    for mention in named.in_block(&block, kind, &Settings::default()).into_iter().rev() {
        let signs = if mention.can_link { ("<", ">") } else { ("(", ")") };
        text.insert_str(mention.part.end, signs.1);
        text.insert_str(mention.part.start, signs.0);
    }
    text
}

#[test]
fn whole_words_that_lead_nowhere_yet() {
    let tea = named("alias:: Green Tea, 茶", "Tea", &Settings::default());
    for (kind, text, says) in [
        (Kind::Markdown, "Tea, tea and TEA.", "<Tea>, <tea> and <TEA>."),
        (Kind::Markdown, "steam teapot team tea2 tea", "steam teapot team tea2 <tea>"),
        (Kind::Markdown, "green tea is a green plant", "<green tea> is a green plant"),
        (Kind::Markdown, "evergreen tea", "evergreen <tea>"),
        (Kind::Markdown, "喝茶好", "喝<茶>好"),
        (Kind::Markdown, "**tea** _tea_", "**<tea>** _<tea>_"),
        (
            Kind::Markdown,
            "[[Tea]] #tea [tea shop](http://x.y/tea) tea",
            "[[Tea]] #tea [tea shop](http://x.y/tea) <tea>",
        ),
        (Kind::Markdown, "http://tea.org [[Tea/Old]] #[[Green Tea]]", "http://tea.org [[Tea/Old]] #[[Green Tea]]"),
        (Kind::Markdown, "{{embed [[Tea]]}} {{query [[Tea]]}}", "{{embed [[Tea]]}} {{query [[Tea]]}}"),
        (Kind::Markdown, "`tea` $tea$ tea", "`(tea)` $(tea)$ <tea>"),
        (Kind::Markdown, "```\ntea\n```", "```\n(tea)\n```"),
        (
            Kind::Markdown,
            "x\ndrink:: cold tea\ntags:: tea, b\ntea:: y",
            "x\ndrink:: cold <tea>\ntags:: tea, b\ntea:: y",
        ),
        (Kind::Markdown, "| tea | b |", "| <tea> | b |"),
        (Kind::Org, "tea ~tea~ [[Tea]] [[Tea][tea]]", "<tea> ~(tea)~ [[Tea]] [[Tea][tea]]"),
    ] {
        assert_eq!(found(&tea, text, kind), says);
    }
}

/// A word goes on with a letter, a digit or `_`, whatever the name itself ends with; `_` round a word is a sign.
#[test]
fn a_part_of_a_longer_word_is_none() {
    let garden = named("", "Garden", &Settings::default());
    for (text, says) in [
        ("Garden_2 my_Garden_x Garden1 Garden", "Garden_2 my_Garden_x Garden1 <Garden>"),
        ("_Garden_ and __Garden__", "_<Garden>_ and __<Garden>__"),
        ("Garden-shed, re-Garden", "<Garden>-shed, re-<Garden>"),
    ] {
        assert_eq!(found(&garden, text, Kind::Markdown), says);
    }
    let cpp = named("", "C++", &Settings::default());
    assert_eq!(found(&cpp, "C++ and C++17 and C++_x, C++.", Kind::Markdown), "<C++> and C++17 and C++_x, <C++>.");
}

/// Brackets may only come where they give a link and change nothing else; elsewhere the place is shown.
#[test]
fn a_link_only_where_brackets_make_one() {
    let garden = named("", "Garden", &Settings::default());
    for (kind, text, says) in [
        (
            Kind::Markdown,
            "<b>Garden</b> and <a href=\"https://x.y/Garden\">link</a>",
            "<b><Garden></b> and <a href=\"https://x.y/(Garden)\">link</a>",
        ),
        (Kind::Markdown, "<img alt=\"Garden\" src=\"a.png\"> Garden", "<img alt=\"(Garden)\" src=\"a.png\"> <Garden>"),
        (Kind::Markdown, "a < Garden and b > 2, x <= Garden", "a < <Garden> and b > 2, x <= <Garden>"),
        (Kind::Markdown, "mailto:Garden@x.com www.Garden.com", "mailto:(Garden)@x.com www.(Garden).com"),
        (Kind::Markdown, "(WWW.Garden.com) Garden@x.com Garden", "(WWW.(Garden).com) Garden@x.com <Garden>"),
        (Kind::Markdown, "[Garden] and [the Garden here]", "[(Garden)] and [the <Garden> here]"),
        (Kind::Markdown, "(Garden) \"Garden\" {Garden}", "(<Garden>) \"<Garden>\" {<Garden>}"),
        (Kind::Markdown, "`Garden` $Garden$ unclosed `Garden", "`(Garden)` $(Garden)$ unclosed `<Garden>"),
        (Kind::Markdown, "template:: Garden", "template:: (Garden)"),
        (Kind::Markdown, "x\n* [ ] Garden\n* Garden", "x\n* [ ] <Garden>\n* <Garden>"),
        (Kind::Org, "/Garden/ =Garden= [Garden] www.Garden.com", "/<Garden>/ =(Garden)= [(Garden)] www.(Garden).com"),
    ] {
        assert_eq!(found(&garden, text, kind), says);
    }
    let head = Block::new(BlockId(Stamp::new(9, 0)), 0, "---\ntopic: Garden\n---\n\nGarden".into(), Stamp::new(9, 1));
    let page = Page::of(PageId(Stamp::new(9, 0)), "x".into(), "pages/x.md", vec![Arc::new(head)]);
    let there = garden.in_block(page.head(), Kind::Markdown, &Settings::default());
    assert_eq!(there.iter().map(|m| m.can_link).collect::<Vec<_>>(), [false, true], "in front matter they are a list");
}

/// Chapter 04: a name with a file of its own always opens that file.
#[test]
fn another_name_with_a_file_of_its_own_says_that_page() {
    let settings = Settings::default();
    let mut directory = Directory::new(&settings);
    for (n, name, head) in [(8, "Machine Learning", "alias:: ML, DeepNet"), (9, "ML", "")] {
        let head = Block::new(BlockId(Stamp::new(n, 1)), 0, head.to_owned(), Stamp::new(n, 2));
        let page = Page::of(PageId(Stamp::new(n, 0)), name.into(), &*format!("pages/{name}.md"), vec![Arc::new(head)]);
        directory.read(&page, card_of(&page));
    }
    let of = |name| found(&Named::of(name, &directory, &settings), "ML, DeepNet, machine learning", Kind::Markdown);
    assert_eq!(of("Machine Learning"), "ML, <DeepNet>, <machine learning>");
    assert_eq!(of("ML"), "<ML>, DeepNet, machine learning");
}

#[test]
fn accents_and_days() {
    let cafe = named("", "Café", &Settings::default());
    assert_eq!(
        found(&cafe, "CAFE\u{301} café cafe", Kind::Markdown),
        "<CAFE\u{301}> <café> cafe",
        "a link would lead there"
    );
    let day = named("", "Dec 10th, 2026", &Settings::default());
    assert_eq!(found(&day, "on 2026-12-10, or dec 10th, 2026", Kind::Markdown), "on <2026-12-10>, or <dec 10th, 2026>");
}
