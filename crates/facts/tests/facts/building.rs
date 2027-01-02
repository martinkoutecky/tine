use crate::looks::asked;
use crate::small::{Small, answers, clock};
use facts::{Asked, Building, Found, Lists, Question, ValueKind};
use page::Language;
use queries::{Builder, EditCondition, Predicate, Subject, TestAs};

fn found(graph: &Small, question: Question) -> Found {
    let asked = &mut [Asked::new(question, usize::MAX)];
    answers(&graph.graph, clock(), &mut Lists::default(), asked).unwrap().pop().unwrap().rows
}

#[test]
fn the_two_counts_are_the_actual_queries() {
    let graph = Small::of(&[
        ("pages/Now.md", "- TODO [#A] mend\n\t- TODO [#A] paint\n- TODO mow\n- DONE [#B] other\n"),
        ("pages/Then.md", "- DONE [#A] mend\n- plain\n"),
    ]);
    for (query, conditions) in [
        (
            "{{query (and (task DONE) (or (priority A) (priority B)) (task TODO))}}",
            vec![
                ("(task DONE)", "(and (or (priority A) (priority B)) (task TODO))"),
                ("(or (priority A) (priority B))", "(and (task DONE) (task TODO))"),
                ("(task TODO)", "(and (task DONE) (or (priority A) (priority B)))"),
            ],
        ),
        (
            "{{tine-query @block and (task = 'TODO' or priority = 'B') and not (priority = 'A') and task = 'DONE'}}",
            vec![
                ("@block and (task = 'TODO' or priority = 'B')", "@block and not (priority = 'A') and task = 'DONE'"),
                ("@block and not (priority = 'A')", "@block and (task = 'TODO' or priority = 'B') and task = 'DONE'"),
                ("@block and task = 'DONE'", "@block and (task = 'TODO' or priority = 'B') and not (priority = 'A')"),
            ],
        ),
        (
            "{{tine-query @page and name='Now' and name='Then'}}",
            vec![("@page and name='Now'", "@page and name='Then'"), ("@page and name='Then'", "@page and name='Now'")],
        ),
    ] {
        let original = asked(query);
        let count = |s: &str| {
            let mut q = original.clone();
            q.text = s.into();
            graph.ask(&mut Lists::default(), &Question::Query(q)).arranged.unwrap().matches
        };
        let result = found(&graph, Question::Building(original.clone(), Building::Explain));
        let Found::Conditions(tree) = result else { panic!("{query} gave {result:?}") };
        let rows = &tree.nodes[0].children;
        let counts = tree.counts.as_ref().unwrap();
        assert_eq!(rows.len(), conditions.len());
        for (row, (alone, without)) in rows.iter().zip(conditions) {
            assert_eq!(counts[row.id], (count(alone), count(without)), "{query} {alone}");
        }
    }
}

#[test]
fn structural_changes_preserve_siblings() {
    use queries::{Connect, EditCondition::*};
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let text = "(  and (task TODO)  (or [[A]] #B) (priority A)) {:title \"T\"}";
    let (tree, _) = Builder::read(text, Language::Logseq, asked).unwrap();
    for (edit, expected) in [
        (Group(6, Connect::Any), text.replacen("and", "or", 1)),
        (Ungroup(4), text.replace("(or [[A]] #B)", "[[A]] #B")),
        (Delete(1), text.replace("(task TODO)", "")),
        (Move(1, 4), text.replace("(task TODO)", "").replace("#B)", "#B (task TODO))")),
        (Swap(1, 4), text.replace("(task TODO)  (or [[A]] #B)", "(or [[A]] #B)  (task TODO)")),
    ] {
        let (lang, after) = tree.edit(text, Language::Logseq, &edit, asked).unwrap();
        assert_eq!(after, expected);
        Builder::read(&after, lang, asked).unwrap();
    }
    let (lang, off) = tree.edit(text, Language::Logseq, &Toggle(1), asked).unwrap();
    assert_eq!(off, "@block and off(task = 'TODO') and ([[A]] or #B) and priority = 'A' {:title \"T\"}");
    let (tree, _) = Builder::read(&off, lang, asked).unwrap();
    let (_, on) = tree.edit(&off, lang, &Toggle(1), asked).unwrap();
    assert_eq!(on, off.replace("off(task = 'TODO')", "task = 'TODO'"));
}

#[test]
fn graph_kinds_distinguish_empty_missing_and_outliers() {
    let graph = Small::of(&[
        ("pages/cost.md", "tine.type:: number\n"),
        ("pages/Here.md", "- one\n  cost:: 5\n  due:: 2026-03-09\n  empty::\n- two\n  cost:: about seven\n"),
    ]);
    let Found::Kinds(all) = found(&graph, Question::Kinds) else { panic!() };
    let kind = |k: &str| all.iter().find(|kind| kind.name.as_page() == k);
    let cost = kind("cost").unwrap();
    assert!(cost.declared);
    assert_eq!((cost.kind, cost.wrong), (ValueKind::Number, 1));
    assert_eq!(kind("due").unwrap().kind, ValueKind::Date);
    assert_eq!(kind("empty").unwrap().kind, ValueKind::Unknown);
    assert_eq!(kind("absent"), None);
    assert_eq!(all[0].name.as_page(), "cost", "the most used first");
}

#[test]
fn patches_are_local_even_when_the_same_words_occur_twice() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: Some("Here"), settings: &settings };
    let done = Predicate { field: Subject::Task, op: TestAs::Equal, value: "DONE".into(), to: String::new() };
    for (language, text, old, new) in [
        (
            Language::Logseq,
            "(and  (task TODO) (or (task TODO) (content-regex \"é\")))  {:title \"Q\"}",
            "(task TODO)",
            "(task DONE)",
        ),
        (
            Language::Tine,
            "@block AND task = 'TODO'  and any(children, task = 'TODO') and off(broken) {:title \"é\"}",
            "task = 'TODO'",
            "task = 'DONE'",
        ),
        (Language::Tine, "@block and task = 'TODO'\n-- leave me\nand task = 'TODO'", "task = 'TODO'", "task = 'DONE'"),
    ] {
        let (tree, _) = Builder::read(text, language, asked).unwrap();
        let change = EditCondition::Put(tree.nodes[0].children[0].id, done.clone());
        let (written, after) = tree.edit(text, language, &change, asked).unwrap();
        assert_eq!(written, language);
        assert_eq!(after, text.replacen(old, new, 1));
        Builder::read(&after, language, asked).unwrap();
    }
}

/// In Tine's language, with one more condition behind. Empty: it can't be said there.
fn with_a_date(text: &str) -> String {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: Some("Here"), settings: &settings };
    let (tree, _) = Builder::read(text, Language::Logseq, asked).unwrap();
    let line = Predicate { field: Subject::Scheduled, op: TestAs::Between, value: "today".into(), to: "+7d".into() };
    let new = tree.edit(text, Language::Logseq, &EditCondition::Add(None, line), asked);
    new.map_or(String::new(), |(language, new)| {
        assert_eq!(language, Language::Tine);
        let own = new.strip_prefix("@block and ").unwrap();
        own.replacen(" and scheduled between today and '+7d'", "", 1)
    })
}

#[test]
fn what_logseq_asks_is_asked_in_the_other_language_too_or_not_at_all() {
    for (simple, tine) in [
        ("(task TODO)   {:title \"Keep\"}", "task = 'TODO'   {:title \"Keep\"}"),
        ("(and [[Road map]] #x (task DONE TODO))", "[[Road map]] and #x and task in ('DONE', 'TODO')"),
        ("(or (priority A) (not (page \"It's\")))", "(priority = 'A' or not (page.name = 'It''s'))"),
        ("(and (task) (page-tags a b))", "off((task)) and (page_tag('a') or page_tag('b'))"),
        ("(and (between -7d today) (property cost 5))", "page.day between '-7d' and today and prop('cost') = 5"),
        ("(between [[Jan 31st, 2026]] 2026-01-02)", "page.day between '2026-01-02' and 'Jan 31st, 2026'"),
        ("\"costs 5.- (each)\"", r"content regexp 'costs 5\.- \(each\)'"),
        (
            "(and (page <% current page %>) <% current page %>)",
            "page.name = '<% current page %>' and <% current page %>",
        ),
        // they would stand still, or be sorted otherwise
        ("(page <% today %>)", ""),
        ("(between created-at -7d now)", ""),
        ("(and (task TODO) (sort-by priority))", ""),
        ("(and (task TODO) (sample 3))", ""),
        ("(property when today)", ""),
        ("(property when +7d)", ""),
    ] {
        assert_eq!(with_a_date(simple), tine, "{simple}");
    }
}

#[test]
fn a_group_changes_its_words_and_nothing_else() {
    use queries::{Connect, EditCondition::*};
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let line = Predicate { field: Subject::Task, op: TestAs::Equal, value: "NOW".into(), to: String::new() };
    let tine = Language::Tine;
    for (text, at, edit, expected) in [
        ("( #a  AND #b )", 0, Group(0, Connect::Any), "( #a  or #b )"),
        ("not (#a and  #b)", 0, Group(0, Connect::Any), " (#a or  #b)"),
        ("not #a", 0, Group(0, Connect::All), "( #a)"),
        ("(#a or #b)", 0, Group(0, Connect::NotAll), "not (#a and #b)"),
        ("#a or #b", 0, Group(0, Connect::NotAll), "not (#a and #b)"),
        ("#a or #b", 0, Add(Some(0), line.clone()), "#a or #b or task = 'NOW'"),
        ("#a or #b", 0, Add(None, line.clone()), "(#a or #b) and task = 'NOW'"),
        ("not #a", 0, Add(Some(0), line.clone()), "not (#a and task = 'NOW')"),
        ("not (#a and #b)", 0, Add(Some(0), line.clone()), "not (#a and #b and task = 'NOW')"),
        ("#c and not (#a or #b)", 1, Ungroup(0), "#c and (#a or #b)"),
    ] {
        let whole = format!("@block and {text}");
        let (tree, _) = Builder::read(&whole, tine, asked).unwrap();
        let id = if at == 0 { tree.nodes[0].id } else { tree.nodes[0].children[at].id };
        let edit = match edit {
            Group(_, join) => Group(id, join),
            Add(Some(_), line) => Add(Some(id), line),
            Ungroup(_) => Ungroup(id),
            other => other,
        };
        let (_, new) = tree.edit(&whole, tine, &edit, asked).unwrap();
        assert_eq!(new, format!("@block and {expected}"), "{text} {edit:?}");
        Builder::read(&new, tine, asked).unwrap();
    }
}

#[test]
fn a_row_that_would_say_something_else_is_no_row() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: Some("He said \"hi\" (task DONE)"), settings: &settings };
    let line = |text: &str, language| Builder::read(text, language, asked).unwrap().0.nodes[0].line.clone();
    assert_eq!(line("@block and prop('k') = 'today'", Language::Tine), None, "the word, and not the day");
    assert!(line("@block and prop('k') = today", Language::Tine).is_some());
    assert_eq!(line("(search dig)", Language::Logseq), None);
    // a name with a quote cuts this text elsewhere than it is written
    if let Ok((tree, _)) = Builder::read("(and \"<% current page %>\" (task TODO))", Language::Logseq, asked) {
        assert!(tree.opaque && tree.nodes.is_empty());
    }
}

#[test]
fn spelling_of_neighbours_and_outer_brackets() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: Some("Přítomnost"), settings: &settings };
    let done = Predicate { field: Subject::Task, op: TestAs::Equal, value: "DONE".into(), to: String::new() };
    for (language, text, old, new) in [
        (Language::Logseq, "( AND <% current page %>  (task TODO) [[J]] )", "(task TODO)", "(task DONE)"),
        (Language::Tine, "@block AND ((   task = 'TODO'  )) and off(x)", "task = 'TODO'", "task = 'DONE'"),
    ] {
        let (tree, _) = Builder::read(text, language, asked).unwrap();
        let id = if language == Language::Logseq { 2 } else { 1 };
        let (_, after) = tree.edit(text, language, &EditCondition::Put(id, done.clone()), asked).unwrap();
        assert_eq!(after, text.replacen(old, new, 1));
    }
}

#[test]
fn values_are_not_syntax() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    for (language, text) in
        [(Language::Logseq, "(and \"x\" (task TODO))"), (Language::Tine, "@block and content = 'x' and task='TODO'")]
    {
        let (tree, _) = Builder::read(text, language, asked).unwrap();
        for v in [String::new(), " ) or '\"\\λ".to_owned(), "hé".repeat(2000)] {
            let mut line = tree.nodes[0].children[0].line.clone().unwrap();
            line.value = v.clone();
            let (_, after) = tree.edit(text, language, &EditCondition::Put(1, line), asked).unwrap();
            let (new, _) = Builder::read(&after, language, asked).unwrap();
            assert_eq!(new.nodes[0].children.len(), 2);
            assert_eq!(new.nodes[0].children[0].line.as_ref().unwrap().value, v);
        }
    }
}

/// Of what is added to an empty query: in Logseq's words, and as its `query_dsl.cljs` reads them, wherever it has some.
#[test]
fn what_logseq_has_a_word_for_is_written_so() {
    use TestAs::{Between, Contains, Different, Equal, Set};
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let key = || page::PropertyName::of("rated");
    for (field, op, value, to, expected) in [
        (Subject::Ref, Equal, "Eva Novak", "", "[[Eva Novak]]"),
        (Subject::Ref, Equal, "#home", "", "[[home]]"),
        (Subject::Ref, Equal, "[[Eva Novak]]", "", "[[Eva Novak]]"),
        (Subject::Tag, Equal, "#home", "", "@block and tag('home')"),
        (Subject::DirectRef, Equal, "[[Eva Novak]]", "", "@block and direct_ref('Eva Novak')"),
        (Subject::PageTag, Equal, "#x", "", "@block and page_tag('x')"),
        (Subject::Ref, Equal, "a \"b\"", "", "@block and ref('a \"b\"')"),
        (Subject::Task, Equal, "todo, DOING", "", "(task TODO DOING)"),
        (Subject::Task, Equal, "soon", "", "(task soon)"),
        (Subject::Priority, Equal, "very high", "", "(priority \"very high\")"),
        (Subject::Task, Different, "DONE CANCELED", "", "@block and task not in ('DONE', 'CANCELED')"),
        (Subject::Content, Contains, "say \"yes\"", "", r#""say \"yes\"""#),
        (Subject::Content, Contains, "see #x", "", "\"see #x\""),
        (Subject::Day, Between, "-1m", "today", "(between -1m today)"),
        (Subject::Day, Between, "2026-01-31", "today", "(between [[Jan 31st, 2026]] today)"),
        (Subject::Day, Equal, "yesterday", "", "(between yesterday yesterday)"),
        (Subject::Day, Equal, "Sunday", "", "(between \"Sunday\" \"Sunday\")"),
        (Subject::Property(key()), Equal, "[[Eva]]", "", "(property \"rated\" \"Eva\")"),
        (Subject::Property(key()), Set, "", "", "(property \"rated\")"),
        (Subject::PageProperty(key()), Set, "", "", "@block and page_prop('rated') is not null"),
        (Subject::Scheduled, Equal, "today", "", "@block and scheduled = today"),
    ] {
        let line = Predicate { field, op, value: value.into(), to: to.into() };
        let (tree, _) = Builder::read("", Language::Logseq, asked).unwrap();
        let (language, new) = tree.edit("", Language::Logseq, &EditCondition::Add(None, line.clone()), asked).unwrap();
        assert_eq!(new, expected);
        let (tree, _) = Builder::read(&new, language, asked).unwrap();
        assert!(tree.nodes[0].line.is_some(), "{new} is no row");
        assert_eq!(tree.nodes[0].line.as_ref().unwrap().field, line.field, "{new}");
    }
}

#[test]
fn a_mistake_is_marked_and_takes_no_row_away() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    for (language, text, wrong, good) in [
        (
            Language::Logseq,
            "(and (task TODO) (priority high) (foo x))",
            "high",
            "(and (task TODO) (priority A) (foo x))",
        ),
        (
            Language::Tine,
            "@block and task = 'TODO' and scheduled = 'Sunday' and not priority = 'high'",
            "'Sunday'",
            "@block and task = 'TODO' and priority = 'A' and not priority = 'high'",
        ),
    ] {
        queries::Query::read(text, language, &page::Looks::default(), None, asked).unwrap_err();
        let (tree, _) = Builder::read(text, language, asked).unwrap();
        let rows = &tree.nodes[0].children;
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].wrong, None);
        assert_eq!(rows[1].wrong.as_ref().unwrap().part, wrong);
        assert!(rows[1].line.is_some());
        let line = Predicate { field: Subject::Priority, op: TestAs::Equal, value: "A".into(), to: String::new() };
        let (_, new) = tree.edit(text, language, &EditCondition::Put(rows[1].id, line), asked).unwrap();
        assert_eq!(new, good, "the other mistake stays");
        assert!(tree.edit(text, language, &EditCondition::Delete(rows[0].id), asked).is_ok());
    }
}

#[test]
fn landed_deleting_a_task_does_not_change_find_blocks_to_find_pages() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let text = "(and (task TODO) (page-property kind project))";
    let (tree, _) = Builder::read(text, Language::Logseq, asked).unwrap();
    assert!(tree.blocks);
    let edit = EditCondition::Delete(tree.nodes[0].children[0].id);
    let (lang, after) = tree.edit(text, Language::Logseq, &edit, asked).unwrap();
    assert!(Builder::read(&after, lang, asked).unwrap().0.blocks, "{after}");
}

#[test]
fn landed_swap_keeps_and_together_in_its_new_parent() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let text = "@block and task='TODO' and priority='A' or not task='DONE'";
    let (tree, _) = Builder::read(text, Language::Tine, asked).unwrap();
    let rows = &tree.nodes[0].children;
    let edit = EditCondition::Move(rows[0].id, rows[1].children[0].id);
    let (lang, after) = tree.edit(text, Language::Tine, &edit, asked).unwrap();
    let actual = Builder::read(&after, lang, asked).unwrap().1;
    let want = "@block and task='DONE' or not (task='TODO' and priority='A')";
    assert_eq!(actual.what, Builder::read(want, lang, asked).unwrap().1.what, "{after}");
}

#[test]
fn landed_change_parenthesized_negation_to_all() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let text = "@block and (not (task='TODO' and priority='A'))";
    let (tree, _) = Builder::read(text, Language::Tine, asked).unwrap();
    let edit = EditCondition::Group(tree.nodes[0].id, queries::Connect::All);
    let result = tree.edit(text, Language::Tine, &edit, asked);
    assert!(result.is_ok(), "{result:?}");
}

/// What a row says, every group in brackets; with `swapped` each of the two in the place of the other.
fn in_brackets(row: &queries::Clause, text: &str, swapped: Option<(&queries::Clause, &queries::Clause)>) -> String {
    use queries::Connect;
    let row = match swapped {
        Some((a, b)) if a.id == row.id => return in_brackets(b, text, None),
        Some((a, b)) if b.id == row.id => return in_brackets(a, text, None),
        _ => row,
    };
    let Some(join) = row.join else { return text[row.at.clone()].to_owned() };
    let word = if join == Connect::Any { " or " } else { " and " };
    let all: Vec<_> = row.children.iter().map(|child| in_brackets(child, text, swapped)).collect();
    format!("{}({})", if join == Connect::NotAll { "not " } else { "" }, all.join(word))
}

fn rows_of<'a>(row: &'a queries::Clause, all: &mut Vec<&'a queries::Clause>) {
    all.push(row);
    row.children.iter().for_each(|child| rows_of(child, all));
}

/// `a and (b and c)` is `a and b and c`.
fn flat(what: queries::Condition) -> queries::Condition {
    use queries::Condition::{All, Any, Not};
    match what {
        All(these) => {
            let each = these.into_iter().map(flat).flat_map(|one| if let All(inner) = one { inner } else { vec![one] });
            All(each.collect())
        }
        Any(these) => {
            let each = these.into_iter().map(flat).flat_map(|one| if let Any(inner) = one { inner } else { vec![one] });
            Any(each.collect())
        }
        Not(one) => Not(Box::new(flat(*one))),
        other => other,
    }
}

#[test]
fn two_that_change_places_say_there_what_they_said() {
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let tine = Language::Tine;
    let what =
        |text: &str| Builder::read(text, tine, asked).unwrap_or_else(|e| panic!("{text}: {e:?}")).1.what.map(flat);
    for text in [
        "#a and #b or not #c",
        "#a and #b or #c and (#d or #e)",
        "not (#a and #b) and (not (#c or #d)) or #e",
        "((#a or #b and #c) and not not #d)",
        "(not #a) and #b and #c or (#d)",
    ] {
        let whole = format!("@block and {text}");
        let (tree, _) = Builder::read(&whole, tine, asked).unwrap();
        let mut rows = vec![];
        rows_of(&tree.nodes[0], &mut rows);
        for (a, b) in rows.iter().flat_map(|a| rows.iter().map(move |b| (*a, *b))) {
            if a.at.start < b.at.end && b.at.start < a.at.end {
                continue;
            }
            let (_, new) = tree.edit(&whole, tine, &EditCondition::Swap(a.id, b.id), asked).unwrap();
            let expected = format!("@block and {}", in_brackets(&tree.nodes[0], &whole, Some((a, b))));
            assert_eq!(what(&new), what(&expected), "{new} from {whole}");
        }
        for row in &rows {
            let (_, off) = tree.edit(&whole, tine, &EditCondition::Toggle(row.id), asked).unwrap();
            let (without, _) = Builder::read(&off, tine, asked).unwrap();
            let mut all = vec![];
            without.nodes.iter().for_each(|root| rows_of(root, &mut all));
            let Some(id) = all.iter().find(|row| row.off.is_some()).map(|row| row.id) else { continue };
            let (_, on) = without.edit(&off, tine, &EditCondition::Toggle(id), asked).unwrap();
            assert_eq!(what(&on), what(&whole), "{off}");
        }
    }
}

#[test]
fn what_is_done_with_a_group_reaches_no_further() {
    use queries::{Connect, EditCondition::*};
    let settings = page::Settings::default();
    let asked = queries::Asked { now: clock().now, here: None, settings: &settings };
    let line = || Predicate { field: Subject::Task, op: TestAs::Equal, value: "NOW".into(), to: String::new() };
    for (text, edit, expected) in [
        ("(not #a)", Group(0, Connect::All), "( #a)"),
        ("(not (#a and #b))", Group(0, Connect::Any), "( (#a or #b))"),
        ("(not #a)", Add(Some(0), line()), "(not (#a and task = 'NOW'))"),
        ("(not (#a or #b))", Add(Some(0), line()), "(not ((#a or #b) and task = 'NOW'))"),
        ("#c and (not #a)", Group(1, Connect::NotAll), "#c and (not #a)"),
        ("#c and not (#a or #b)", Ungroup(2), "#c and not (#a and #b)"),
    ] {
        let whole = format!("@block and {text}");
        let (tree, _) = Builder::read(&whole, Language::Tine, asked).unwrap();
        let root = &tree.nodes[0];
        let edit = match edit {
            Group(0, join) => Group(root.id, join),
            Group(_, join) => Group(root.children[1].id, join),
            Add(_, line) => Add(Some(root.id), line),
            _ => Ungroup(root.children[1].children[0].id),
        };
        let (_, new) = tree.edit(&whole, Language::Tine, &edit, asked).unwrap();
        assert_eq!(new, format!("@block and {expected}"), "{text}");
    }
}
