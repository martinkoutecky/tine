//! Where a query stands in a text (chapter 08). How it is read is tried in `queries`.
use page::{
    Field, GroupBy, Kind, Language, LookChange, Looks, PagesBy, QueryText, Refined, SearchFor, SortBy, Total, TotalOf,
    View, queries, set_answer_look, set_query_title,
};
use rules::{Block, BlockId, Stamp};

/// Each as it stands in the text, what is read of it, and its title.
fn written(text: &str) -> Vec<(String, String, Option<String>)> {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
    let all = queries(&block, Kind::Markdown).into_iter();
    all.map(|q| (text[q.part].to_owned(), q.text, q.title)).collect()
}

#[test]
fn disabled_lines_survive_saving_a_search() {
    let query = SearchFor::of("@block and #a\n-- #x\nand #b", Language::Tine);
    assert_eq!(query.as_text().as_deref(), Some("{{tine-query @block and #a off(#x) and #b}}"));
    let of = |line: &str| SearchFor::of(&format!("@block and #a\n-- {line}"), Language::Tine).as_text().unwrap();
    assert_eq!(
        of("and (task = 'TODO' or [[b]])"),
        "{{tine-query @block and #a off(and (task = 'TODO' or [[b]]))}}",
        "as it can stand, readable"
    );
    assert!(of("it's :)").contains("off(raw_hex('syntax', '"), "what would end elsewhere is kept, coded");
}

#[test]
fn follows_the_page_in_view() {
    assert!(QueryText::alone("{:inputs [:query-page]}", Language::Logseq).asks_here);
}

#[test]
fn where_a_query_stands() {
    let one = |part: &str, text: &str, title: Option<&str>| vec![(part.into(), text.into(), title.map(Into::into))];
    let cases = [
        ("{{query (task TODO)}}", "(task TODO)", None),
        ("{{query}}", "", None),
        ("{{query \"a }} b\"}}", "\"a }} b\"", None),
        ("{{query (task #{TODO NOW})}}", "(task #{TODO NOW})", None),
        (
            "{{query a {:title \"Books {b}\" :collapsed? true}}}",
            "a {:title \"Books {b}\" :collapsed? true}",
            Some("Books {b}"),
        ),
        (
            "{{query {:title [:h2 \"Open\" [:b \"tasks\"]]\n :query a}}}",
            "{:title [:h2 \"Open\" [:b \"tasks\"]]\n :query a}",
            Some("Open tasks"),
        ),
        ("{{tine-query @block and task = '}}' }}", "@block and task = '}}'", None),
        // a quote that is not closed ends with the braces
        ("{{query \"a}}", "\"a", None),
    ];
    for (part, text, title) in cases {
        for (before, behind) in [("", ""), ("é [[x]] ", " and }} more"), ("one\n", "\ntwo:: 3")] {
            assert_eq!(written(&format!("{before}{part}{behind}")), one(part, text, title), "{before}{part}{behind}");
        }
    }
    let lines = "#+BEGIN_QUERY\n{:title \"b\"\n :query a}\n#+END_QUERY";
    assert_eq!(written(&format!("x\n{lines}\ny")), one(lines, "{:title \"b\"\n :query a}", Some("b")));
    assert_eq!(written(&lines.to_lowercase()).len(), 1);
    assert_eq!(written("{{query a}} {{query b}}").len(), 2);
}

#[test]
fn a_query_alone() {
    let read = |text: &str, language| {
        let query = QueryText::alone(text, language);
        (query.text, query.language)
    };
    for text in ["(task TODO)", " {{query (task TODO) }}", "#+BEGIN_QUERY\n(task TODO)\n#+END_QUERY\n"] {
        assert_eq!(read(text, Language::Logseq), ("(task TODO)".into(), Language::Logseq), "{text}");
    }
    assert_eq!(read("{{tine-query @page}}", Language::Logseq), ("@page".into(), Language::Tine));
    assert_eq!(read("@page", Language::Tine), ("@page".into(), Language::Tine));
}

#[test]
fn a_query_that_asks_nothing_yet() {
    let asks_nothing = |text: &str| QueryText::alone(text, Language::Logseq).asks_nothing;
    for text in ["", "{{query }}", "{{tine-query}}", "{{query {:title \"a\"}}}", "{{query {}}}"] {
        assert!(asks_nothing(text), "{text}");
    }
    for text in [
        "{{query a}}",
        "{{query a {:title \"a\"}}}",
        "{{query {:query a}}}",
        "{{query {:title}}",
        "{{tine-query @page}}",
    ] {
        assert!(!asks_nothing(text), "{text}");
    }
}

#[test]
fn what_is_no_query() {
    let none: [&str; 9] = [
        "{{querys a}}",
        "{{embed ((query a))}}",
        "`{{query a}}`",
        "```\n{{query a}}\n```",
        "```\n#+BEGIN_QUERY\na\n#+END_QUERY\n```",
        "{{query a",
        "{{query a}",
        "#+BEGIN_QUERY\n{:query a}",
        "query {{ a }}",
    ];
    for text in none {
        assert_eq!(written(text), [], "{text}");
    }
    let many = "{{query {".repeat(11_000);
    assert_eq!(written(&many), []);
}

#[test]
fn the_title_alone_is_written_anew() {
    let block = |text: &str| Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
    let set = |text: &str, title: &str| {
        let patch = set_query_title(&block(text), Kind::Markdown, title)?;
        let new = [&text[..patch.part.start], &patch.text, &text[patch.part.end..]].concat();
        let read = queries(&block(&new), Kind::Markdown);
        let wanted = title.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(read[0].title.as_deref().unwrap_or(""), wanted, "{new}");
        Some(new)
    };
    let becomes = |text: &str, title: &str, wanted: &str| assert_eq!(set(text, title).as_deref(), Some(wanted));
    becomes("so: {{query (task TODO) }} on", "Work", "so: {{query (task TODO) {:title \"Work\"} }} on");
    becomes("{{query (task TODO) {:collapsed? true}}}", "a", "{{query (task TODO) {:title \"a\" :collapsed? true}}}");
    becomes("{{query (task TODO) {:title \"a\" :collapsed? true}}}", "", "{{query (task TODO) { :collapsed? true}}}");
    becomes("{{query (task TODO) {}}}", "a", "{{query (task TODO) {:title \"a\"}}}");
    becomes(
        "{{tine-query @block and task = 'TODO'}}",
        "Ada's",
        "{{tine-query @block and task = 'TODO' {:title \"Ada's\"}}}",
    );
    becomes("{{query [[a]] {:title [:h2 \"Open\"]}}}", "Shut", "{{query [[a]] {:title [:h2 \"Shut\"]}}}");
    becomes(
        r#"{{query [[a]] {:title [:h2 {:id "Open"} "Open"]}}}"#,
        "Shut",
        r#"{{query [[a]] {:title [:h2 {:id "Open"} "Shut"]}}}"#,
    );
    becomes(
        r#"{{query [[a]] {:title [:h2 {:id "Open tasks"} "Open" [:b "tasks"]]}}}"#,
        "Shut",
        r#"{{query [[a]] {:title [:h2 {:id "Open tasks"} "Shut" [:b ""]]}}}"#,
    );
    becomes(
        "#+BEGIN_QUERY\n{:query (task TODO)\n ; mine\n :collapsed? true}\n#+END_QUERY",
        "a",
        "#+BEGIN_QUERY\n{:title \"a\"\n :query (task TODO)\n ; mine\n :collapsed? true}\n#+END_QUERY",
    );
    becomes(
        "#+BEGIN_QUERY\n{:title \"b\"\n :query (task TODO)}\n#+END_QUERY\nafter",
        "a",
        "#+BEGIN_QUERY\n{:title \"a\"\n :query (task TODO)}\n#+END_QUERY\nafter",
    );
    for title in ["a \"b\" c", "6\" pots", "a } b", "{{x}}", "back\\slash", "two\nlines", "častka", "[[Page]]", "; no"]
    {
        for text in [
            "{{query (task TODO)}}",
            "{{query [[a]] {:title \"x\"}}}",
            "{{tine-query @page {:title \"x\"}}}",
            "#+BEGIN_QUERY\n{:query [[a]]}\n#+END_QUERY",
        ] {
            assert!(set(text, title).is_some(), "{text} {title}");
        }
    }
    assert_eq!(set("{{query [[a]] {:title \"x\"}}}", "x"), None);
    assert_eq!(set("{{query [[a]] {:title \"x\" :b}}}", "y"), None);
    assert_eq!(set("no query", "y"), None);
}

fn looks(lines: &str) -> Looks {
    let text = format!("{{{{query (task TODO)}}}}\n{lines}");
    let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text, Stamp::new(1, 2));
    queries(&block, Kind::Markdown).remove(0).looks
}
fn field(name: &str) -> Field {
    Field::named(name).unwrap()
}

/// Chapter 08, "How the look of a query is kept".
#[test]
fn how_an_answer_is_to_look() {
    let of = |line: &str| looks(line).blocks;
    assert_eq!(of("tine.view:: Search").view, Some(View::Excerpts));
    assert_eq!(of("tine.view:: grid").view, Some(View::Grid));
    let sort = |field_name: &str, descending| SortBy { field: field(field_name), descending };
    assert_eq!(of("tine.sort:: priority desc; page").sort, Some(vec![sort("priority", true), sort("page", false)]));
    assert_eq!(of("tine.sort:: Due Date DESC;").sort, Some(vec![sort("due-date", true)]));
    assert_eq!(of("tine.sort::").sort, Some(vec![]), "empty: not sorted, whatever the query says");
    assert_eq!(of("tine.sample:: 10").sample, Some(10));
    assert_eq!(of("tine.sample:: some").sample, None);
    assert_eq!(of("tine.columns:: a; prop:state; state").columns, Some(["a", "prop:state", "state"].map(field).into()));
    assert_eq!(of("tine.fields:: a; b").columns, Some(["a", "b"].map(field).into()));
    assert_eq!(of("tine.fields:: a=number; b=text").columns, None);
    assert_eq!(of("tine.breadcrumbs:: false").ways, Some(false));
    assert_eq!(of("tine.group-field:: prop:cost").group, Some(GroupBy::Field(field("cost"))));
    assert_eq!(of("tine.group-field::\ntine.group-by:: state").group, Some(GroupBy::Nothing));
    assert_eq!(of("tine.group-by:: formula.rest").group, Some(GroupBy::Field(Field::Formula("rest".into()))));
    let total = |name: &str, how| TotalOf::Field(field(name), how);
    let totals = vec![TotalOf::Count, total("cost", Total::Sum), total("score", Total::Average)];
    assert_eq!(of("tine.col-aggregates:: count; cost=sum; score=avg; x=mode").totals, Some(totals));
}

#[test]
fn each_part_of_an_answer_may_look_otherwise() {
    let looks = looks("tine.view:: table\ntine.page-view:: list\ntine.block-sample:: 3");
    assert_eq!((looks.pages.view, looks.blocks.view), (Some(View::List), Some(View::Table)));
    assert_eq!((looks.pages.sample, looks.blocks.sample), (None, Some(3)));
}

#[test]
fn a_table_of_logseqs() {
    let logseq =
        looks("query-table:: true\nquery-properties:: [:block :page :status :state]\nquery-sort-by:: status").logseq;
    assert_eq!(logseq.view, Some(View::Table));
    assert_eq!(logseq.columns, Some(["title", "page", "status", "prop:state"].map(field).into()));
    assert_eq!(logseq.sort, Some(vec![SortBy { field: field("status"), descending: true }]), "as Logseq has it");
    assert_eq!(looks("query-sort-by:: block\nquery-sort-desc:: false").logseq.sort.unwrap()[0].field, Field::Title);
    assert_eq!(looks("cost:: 3"), Looks::default());
}

/// A property that the block gets lies in none of its queries, takes nothing of them and goes again.
#[test]
fn a_property_lies_in_no_query() {
    let many = "{{query (and (task TODO)\n(page \"Shed\"))}}";
    let named = "#+BEGIN_QUERY\n{:title \"open\"\n :query (task TODO)}\n#+END_QUERY";
    let fence = "```\n{{query (task NOW)}}\n```";
    let texts = [
        many.to_owned(),
        format!("TODO {many}"),
        format!("words {many} and words"),
        format!("words\n{many}\nwords"),
        format!("{many}\n{many}"),
        format!("{fence}\n{many}"),
        format!("{many}\n{fence}"),
        format!("{fence} \nwords\n{{{{query (task TODO)}}}}\n{fence}"),
        format!("> {many}"),
        format!("- a\n- {many}"),
        named.to_owned(),
        format!("words\n{named}\n{fence}"),
        "{{query\n(task TODO)\n\n}}".to_owned(),
        "{{tine-query @block and\ntask = 'TODO'}}\n\n| a | b |\n|---|---|\n| 1 | 2 |".to_owned(),
    ];
    let block = |text: &str| Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
    let set = |text: &str, kind, name: &page::PropertyName, value| {
        let mut new = text.to_owned();
        for patch in page::set_property(&block(text), kind, name, value).into_iter().rev() {
            new.replace_range(patch.part, &patch.text);
        }
        new
    };
    for kind in [Kind::Markdown, Kind::Org] {
        for text in &texts {
            for name in ["tine.view", "collapsed", "id"] {
                let said = |text: &str| {
                    queries(&block(text), kind).into_iter().map(|q| (q.text, q.part.len())).collect::<Vec<_>>()
                };
                let name = page::PropertyName::of(name);
                let new = set(text, kind, &name, Some("table"));
                assert_eq!(said(&new), said(text), "{kind:?}\n{text}\n--- is\n{new}");
                assert_eq!(
                    page::meaning(&block(&new), kind).value(&name).map(str::trim),
                    Some("table"),
                    "{kind:?}\n{text}\n--- is\n{new}"
                );
                let back = set(&new, kind, &name, None);
                assert_eq!(back.trim(), text.trim(), "{kind:?}: and back from\n{new}");
            }
        }
    }
}

/// Where pages are found beside the blocks, what is changed for the one is no change for the others.
#[test]
fn each_part_is_changed_apart() {
    let changed = |lines: &str, of_pages, change: LookChange| {
        let mut text = format!("{{{{query (task TODO)}}}}\n{lines}");
        let block = |text: &str| Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
        for (name, value) in set_answer_look(&block(&text), Kind::Markdown, of_pages, &change) {
            for patch in page::set_property(&block(&text), Kind::Markdown, &name, value.as_deref()).into_iter().rev() {
                text.replace_range(patch.part, &patch.text);
            }
        }
        text.split_once('\n').map_or(String::new(), |(_, lines)| lines.to_owned())
    };
    let both = "tine.result-kinds:: pages-and-blocks";
    let table = || LookChange::View(Some(View::Table));
    assert_eq!(changed(both, false, table()), format!("{both}\ntine.block-view:: table"));
    assert_eq!(changed(both, true, table()), format!("{both}\ntine.page-view:: table"));
    let all = format!("{both}\ntine.view:: table");
    let looks_now = looks(&changed(&all, true, LookChange::View(None)));
    assert_eq!((looks_now.pages.view, looks_now.blocks.view), (None, Some(View::Table)));
    assert_eq!(changed("tine.view:: list", true, table()), "tine.view:: table");

    let by = |by| changed("", false, LookChange::PagesToo(by));
    for how in [None, Some(PagesBy::Name), Some(PagesBy::Text), Some(PagesBy::Either)] {
        assert_eq!(looks(&by(how)).pages_too, how, "{}", by(how));
    }
    assert_eq!(changed(&by(Some(PagesBy::Text)), false, LookChange::PagesToo(None)), "");
    assert_eq!(looks("tine.page-match-scope:: both").pages_too, None);
}

/// Chapter 07: refined with plain fields, or as a query.
#[test]
fn a_search_as_a_query() {
    let text = |all: &str, any: &str, phrase: &str, none: &str| {
        Refined { all: all.into(), any: any.into(), phrase: phrase.into(), none: none.into() }.query()
    };
    assert_eq!(text(" oak  -pine", "", "", ""), "@block and content match 'oak  -pine'");
    assert_eq!(text("", "a \"b c\" OR -d", "", ""), "@block and content match 'a OR \"b c\" OR d'");
    let all = text("oak OR ash", "a b", "it's \"so\"", "x \"y z\"");
    let parts = ["'oak OR ash'", "'a OR b'", "'\"it''s  so\"'", "'-x -\"y z\"'"];
    assert_eq!(all, format!("@block and content match {}", parts.join(" and content match ")));
    assert_eq!(text("", "", "", ""), "@block and content match ''");
    for all in ["oak", "it's", "", "' and content match '"] {
        let asks = SearchFor::Words(Refined { all: all.into(), ..Refined::default() });
        let (query, language) = asks.query();
        assert_eq!(SearchFor::of(&query, language), asks);
    }
    let fields = ["it's b", "c \"d e\"", "f g", "h \"i j\""];
    for which in 0..16 {
        let field = |at: usize| if which >> at & 1 == 1 { fields[at].to_owned() } else { String::new() };
        let asked = Refined { all: field(0), any: field(1), phrase: field(2), none: field(3) }.query();
        let SearchFor::Words(again) = SearchFor::of(&asked, Language::Tine) else { panic!("{asked}") };
        assert_eq!(again.query(), asked);
        assert!(!again.all.contains(" OR ") || which & 1 == 0, "{again:?}");
    }
    for query in [
        "@block and content match 'a' and task = 'TODO'",
        "@page",
        "@block and content match 'a b' and content match 'c d'",
    ] {
        let asks = SearchFor::of(query, Language::Tine);
        assert_eq!(asks, SearchFor::Query { text: query.into(), language: Language::Tine });
    }
}
