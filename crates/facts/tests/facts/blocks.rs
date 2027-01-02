//! Words in the texts, and who links to a page (chapters 04 and 07).
use crate::small::{Small, answers, clock, told};
use facts::{Answer, Asked, AskedQuery, Found, Lists, OutlineOf, Question, Whole, answer, answer_and};
use page::{Filters, Language, Settings};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::atomic::Ordering::Relaxed;

/// `Page: first line < what it stands under` of each block.
fn said(graph: &Small, answer: &Answer) -> Vec<String> {
    let Found::Blocks(sections) = &answer.rows else { panic!("{answer:?}") };
    let mut said = Vec::new();
    for section in sections {
        let page = graph.graph.pages.get(section.page).unwrap();
        let line = |id| page.block(id).unwrap().text().lines().next().unwrap_or_default().to_owned();
        for row in &section.blocks {
            let above: String = row.above.iter().rev().map(|b| format!(" < {}", line(b.block))).collect();
            said.push(format!("{}: {}{above}", section.name, line(row.block)));
        }
    }
    said
}
fn words(graph: &Small, typed: &str) -> Vec<String> {
    said(graph, &graph.ask(&mut Lists::default(), &Question::Words { typed: typed.into(), on: None }))
}
fn links_to(graph: &Small, page: &str) -> Vec<String> {
    let question = Question::LinksTo { page: page.into(), words: String::new(), filters: None };
    said(graph, &graph.ask(&mut Lists::default(), &question))
}

const WORDS: &[(&str, &str)] = &[
    (
        "pages/Soil.md",
        "- The Łódź report\n\t- dry year, north field\n\t  id:: 65f0c0de-0000-4000-8000-00000000000e\n\t\t- a dry field\n- no OR here",
    ),
    ("pages/Air.md", "- `dry` in code\n- 水の音\n  collapsed:: true"),
    ("journals/2026_12_10.md", "- Dry again\n  status:: Open"),
];

/// Chapter 05: a property that is not to be shown is no word to be found, as bookkeeping is none; what it links to still says so.
#[test]
fn a_property_that_is_not_shown_is_no_word() {
    let files = [("pages/a.md", "- calm sea\n  mood:: [[calm]] wind\n  place:: wind\n- x\n  mood:: wind")];
    let found = |settings| {
        let graph = Small::with(settings, &files);
        (words(&graph, "wind").len(), words(&graph, "calm").len(), links_to(&graph, "calm").len())
    };
    assert_eq!(found(Settings::default()), (2, 1, 1));
    let quiet = page::Quiet(vec!["mood".into()]);
    assert_eq!(found(Settings { quiet: quiet.clone(), ..Settings::default() }), (1, 1, 1));
    let hidden = Small::with(Settings { quiet, ..Settings::default() }, &[("pages/a.md", "- x\n  mood:: wind")]);
    assert_eq!(words(&hidden, "wind"), Vec::<String>::new());
}

/// Chapter 03: one broken or odd piece spoils only itself; the page is still searched.
#[test]
fn a_page_with_odd_pieces_is_searched() {
    let code = "  let a = 1;\n".repeat(20_000);
    let odd = format!(
        "- before needle\n- ```rust\n{code}  needle\n  ```\n- <b half needle\n- {{{{me needle}}}}\n- after needle"
    );
    let graph = Small::of(&[("pages/Odd.md", &odd)]);
    let found = words(&graph, "needle");
    assert_eq!(
        found,
        ["Odd: before needle", "Odd: ```rust", "Odd: <b half needle", "Odd: {{me needle}}", "Odd: after needle"]
    );
}

#[test]
fn words_in_blocks() {
    let graph = Small::of(WORDS);
    let dry = [
        "Dec 10th, 2026: Dry again",
        "Air: `dry` in code",
        "Soil: dry year, north field < The Łódź report",
        "Soil: a dry field < dry year, north field < The Łódź report",
    ];
    assert_eq!(words(&graph, "dry"), dry);
    assert_eq!(words(&graph, " DRY  iel"), dry[2..], "all of them, also as parts of words");
    assert_eq!(words(&graph, "\"dry field\""), dry[3..]);
    assert_eq!(words(&graph, "dry -field"), dry[..2]);
    assert_eq!(words(&graph, "again OR code"), dry[..2]);
    assert_eq!(words(&graph, "\"OR\" here"), ["Soil: no OR here"]);
    assert_eq!(words(&graph, "lodz"), ["Soil: The Łódź report"]);
    assert_eq!(words(&graph, "音"), ["Air: 水の音"]);
    assert_eq!(words(&graph, "status open"), dry[..1], "a property by its name and value");
    for hidden in ["65f0c0de", "collapsed", ""] {
        assert_eq!(words(&graph, hidden), [""; 0], "{hidden}");
    }
}

#[test]
fn a_hit_says_enough_to_choose_by() {
    let mut graph = Small::of(WORDS);
    let long = "é".repeat(300);
    graph.write("pages/Long.md", &format!("- north {long}"));
    let answer = graph.ask(&mut Lists::default(), &Question::Words { typed: "north".into(), on: None });
    let Found::Blocks(sections) = &answer.rows else { panic!("{answer:?}") };
    let hits: Vec<_> = sections.iter().flat_map(|s| &s.blocks).collect();
    let [cut, whole] = hits[..] else { panic!("{hits:?}") };
    assert_eq!((cut.words.as_str(), &cut.id), (&*format!("north {}", "é".repeat(194)), &None));
    let id = Some("65f0c0de-0000-4000-8000-00000000000e".into());
    assert_eq!((whole.words.as_str(), &whole.id), ("dry year, north field", &id));
    assert_eq!(whole.above.iter().map(|a| a.words.as_str()).collect::<Vec<_>>(), ["The Łódź report"]);
}

#[test]
fn on_one_page_only() {
    let mut graph = Small::of(&[("pages/a.md", "- soil"), ("pages/b.md", "- wet soil\n- sand")]);
    let on = graph.page("pages/b.md").map(|page| page.id);
    let mut asked = [Asked::new(Question::Words { typed: "soil".into(), on }, 50)];
    let mut lists = Lists::default();
    let now = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap();
    assert_eq!(said(&graph, &now[0]), ["b: wet soil"]);
    graph.write("pages/a.md", "- more soil");
    graph.write("pages/b.md", "- wet soil\n- soil");
    let now = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap();
    assert_eq!(said(&graph, &now[0]), ["b: wet soil", "b: soil"], "also when it follows the changes");
}

/// Chapter 04: what `((` offers can be linked to, and the block one writes in holds the words too.
#[test]
fn blocks_to_link_to() {
    let mut graph = Small::of(&[
        ("pages/a.md", "about:: dry soil\n\n- dry soil\n- see soil dry"),
        ("pages/b.md", "- dry\n- wet soil"),
    ]);
    let but = graph.page("pages/a.md").unwrap().row()[2].id;
    let asks = |graph: &Small| {
        let question = Question::ToLink { typed: "soil dry".into(), but };
        said(graph, &graph.ask(&mut Lists::default(), &question))
    };
    assert_eq!(asks(&graph), ["a: dry soil"]);
    graph.write("pages/b.md", "- dry, but good soil\n- wet soil");
    assert_eq!(asks(&graph).len(), 2);
}

#[test]
fn where_the_sought_words_stand() {
    let first = |text: &str, typed: &str| {
        let graph = Small::of(&[("pages/a.md", &format!("- {text}"))]);
        let answer = graph.ask(&mut Lists::default(), &Question::Words { typed: typed.into(), on: None });
        let Found::Blocks(sections) = answer.rows else { panic!() };
        let hit = &sections[0].blocks[0];
        let units: Vec<u16> = hit.words.encode_utf16().collect();
        let marked = hit.marks.iter().map(|(from, to)| String::from_utf16(&units[*from..*to]).unwrap());
        (hit.words.clone(), marked.collect::<Vec<_>>())
    };
    assert_eq!(first("🌱 Dry LÉTO, wet léto", "leto dry -x").1, ["Dry", "LÉTO", "léto"], "as they are written");
    assert_eq!(first("cafe\u{301}s", "café").1, ["cafe\u{301}"], "with the marks that belong to it");
    assert_eq!(first("ananas", "ana nas").1, ["ananas"], "what overlaps is one");
    let read = first("**dry** ==soil== in [[Łódź]], `code` [a map](https://soil.org) #[[two words]]", "soil");
    let (as_it_reads, kept) = ("dry soil in Łódź, code ", "[a map](https://soil.org)");
    assert_eq!(
        read.0,
        format!("{as_it_reads}{kept} #two words"),
        "signs only where something of what was sought stands"
    );
    assert_eq!(read.1, ["soil", "soil"]);
    let (words, marked) = first(&format!("{} here soil lies {}", "é ".repeat(300), "x ".repeat(300)), "soil");
    assert!(words.starts_with("… ") && words.chars().count() == 202, "{words}");
    assert_eq!(marked, ["soil"]);
}

#[test]
fn links_narrowed_by_what_else_is_in_the_entry() {
    let graph = Small::of(&[
        ("pages/Garden.md", "alias:: Plot\n\n- its own"),
        ("pages/Soil.md", "alias:: Earth\n\n- dark"),
        (
            "pages/A.md",
            "- [[earth]]\n\t- in the [[Garden]]\n\t\t- TODO dig [[Tool]]\n\t- beside it: [[Rain]]\n- a [[plot]] with [[rain]] and [[2026-12-10]]",
        ),
        ("pages/B.md", "tags:: Garden, Tool\n\n- LATER #Garden"),
    ]);
    let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let that = |words: &str, with: &[&str], without: &[&str]| {
        let filters = Some(Filters { with: list(with), without: list(without) });
        let question = Question::LinksTo { page: "Garden".into(), words: words.into(), filters };
        let said = said(&graph, &graph.ask(&mut Lists::default(), &question));
        said.iter().map(|s| s.split(" <").next().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let (deep, rain) = ("A: in the [[Garden]]", "A: a [[plot]] with [[rain]] and [[2026-12-10]]");
    let (head, later) = ("B: tags:: Garden, Tool", "B: LATER #Garden");
    assert_eq!(that(" ", &[], &[]), [deep, rain, head, later]);
    assert_eq!(that("", &["Soil"], &[]), [deep], "above it, by another name");
    assert_eq!(that("", &["tool"], &[]), [deep, head], "under it");
    assert_eq!(that("", &["Rain"], &[]), [rain], "not what stands beside it");
    assert_eq!(that("", &["Tool"], &["Soil"]), [head]);
    assert_eq!(that("", &["todo"], &[]), [deep], "a state");
    assert_eq!(that("", &[], &["b", "Dec 10th, 2026"]), [deep], "a whole page, and a day in another spelling");
    assert_eq!(that("dig earth", &[], &[]), [deep], "words in different blocks of the entry");
    assert_eq!(that("-dig", &[], &["later"]), [rain, head]);

    let beside_with = |without: &[&str], typed: &str| {
        let filters = Some(Filters { without: list(without), ..Filters::default() });
        let question =
            Question::BesideLinksTo { page: "Plot".into(), words: String::new(), filters, typed: typed.into() };
        let answer = graph.ask(&mut Lists::default(), &question);
        let Found::Names(names) = answer.rows else { panic!() };
        names.into_iter().map(|n| format!("{} {}", n.name, n.links)).collect::<Vec<_>>()
    };
    let beside = |without: &[&str]| beside_with(without, "");
    assert_eq!(beside_with(&[], "tO"), ["Tool 2", "TODO 1"], "what was typed");
    assert_eq!(beside(&[]), ["Tool 2", "Dec 10th, 2026 1", "LATER 1", "Rain 1", "Soil 1", "TODO 1"]);
    assert_eq!(beside(&["Soil", "rain"]), ["LATER 1", "Tool 1"]);
}

#[test]
fn links_narrowed_as_the_page_says() {
    let mut graph = Small::of(&[
        ("pages/Garden.md", "filters:: {\"earth\" true, \"todo\" false}\n\n- its own"),
        ("pages/Soil.md", "alias:: Earth\n\n- dark"),
        ("pages/A.md", "- [[Soil]] [[Garden]]\n- TODO [[Soil]] [[Garden]]\n- [[Garden]]"),
    ]);
    let mut lists = Lists::default();
    let mut asked = [Asked::new(Question::LinksTo { page: "Garden".into(), words: String::new(), filters: None }, 9)];
    let mut ask = |graph: &Small| {
        let answer = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap().remove(0);
        (said(graph, &answer), answer.filters)
    };
    let filters = Filters { with: vec!["Soil".into()], without: vec!["TODO".into()] };
    assert_eq!(ask(&graph), (vec!["A: [[Soil]] [[Garden]]".to_owned()], filters), "with the names the pages have");
    graph.write("pages/Garden.md", "- its own");
    assert_eq!(ask(&graph).0.len(), 3, "no longer");
    assert!(ask(&graph).1.are_none());
}

/// After each change every question on the screen is asked again, and mostly nothing in its answer is otherwise.
#[test]
fn only_another_answer_is_told() {
    let mut graph = Small::of(LINKS);
    graph.write("pages/Fire.md", "- smoke");
    let questions = || {
        let links = |page: &str| Question::LinksTo { page: page.into(), words: String::new(), filters: None };
        let words = Question::Words { typed: "eden".into(), on: None };
        let todo = Question::Query(AskedQuery {
            text: "(task TODO)".into(),
            language: Language::Logseq,
            here: None,
            within: None,
            draw: 0,
            half: None,
            seen: vec![],
            stays: vec![],
            looks: Default::default(),
        });
        [links("Garden"), links("Soil"), words, todo, Question::Pages { under: None }]
    };
    let mut asked = questions().map(|q| Asked::new(q, 50));
    let mut lists = Lists::default();
    let mut tells = |graph: &Small| {
        let mut told = Vec::new();
        answer(&graph.graph, clock(), &mut lists, &mut asked.each_mut(), |i, _| told.push(i));
        told.sort_unstable();
        told
    };
    assert_eq!(tells(&graph).len(), 5);
    assert_eq!(tells(&graph), [0; 0]);
    graph.write("pages/Fire.md", "- smoke\n- another word");
    assert_eq!(tells(&graph), [0; 0], "it says nothing that was asked about");
    graph.write("pages/Air.md", "- TODO x\n  tags:: other, Garden\n- the [[eden]] is another\n- [[2026-12-01]]");
    assert_eq!(tells(&graph), [0, 2, 3], "read from the file its blocks are others, and one is a task now");
    graph.write("pages/Fire.md", "- [[eden]]");
    assert_eq!(tells(&graph), [2, 4]);
}

#[test]
fn who_refers_to_a_block() {
    let id = "65f0c0de-0000-4000-8000-00000000000e";
    let more = format!("- a\n\t- see (({id})) and (({id}))\n- {{{{embed (({}))}}}}\n- {id}", id.to_uppercase());
    let mut graph = Small::of(WORDS);
    graph.write("pages/More.md", &more);
    let answer = graph.ask(&mut Lists::default(), &Question::RefersTo { id: id.into() });
    let said: Vec<_> =
        said(&graph, &answer).iter().map(|s| s.split(' ').take(2).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(said, ["More: see", "More: {{embed"]);
}

#[test]
fn where_an_id_leads() {
    let mut graph = Small::of(WORDS);
    let id = "65f0c0de-0000-4000-8000-00000000000e";
    let ids = ["65f0c0de-0000-4000-8000-00000000000f", id, id].map(page::GivenId::of).to_vec();
    let ask = |graph: &Small| said(graph, &graph.ask(&mut Lists::default(), &Question::BlocksOf { ids: ids.clone() }));
    assert_eq!(ask(&graph), ["Soil: dry year, north field < The Łódź report"]);
    // always the same of two, not the one that came last
    graph.write("pages/Zoo.md", &format!("- another\n  id:: {id}"));
    assert_eq!(ask(&graph).len(), 1);
    assert_eq!(ask(&graph), ["Soil: dry year, north field < The Łódź report"]);
    graph.write("pages/Soil.md", "- nothing");
    assert_eq!(ask(&graph), ["Zoo: another"]);
}

#[test]
fn where_a_template_stands() {
    let forms = "- a\n  template:: Weekly Plan\n- b\n  template:: weekly plan";
    let graph = Small::of(&[("pages/Forms.md", forms), ("pages/Zoo.md", "- z\n  template:: Weekly plan")]);
    let ask =
        |name: &str| said(&graph, &graph.ask(&mut Lists::default(), &Question::TemplateNamed { name: name.into() }));
    assert!(ask("WEEKLY plan")[0].starts_with("Forms: a"), "{:?}", ask("WEEKLY plan"));
    assert_eq!((ask("weekly plan").len(), ask("weekly").len()), (1, 0));
}

/// `ONE`, `TWO` and `NONE` are ids.
fn with_ids(text: &str) -> String {
    let id = |n: u8| format!("65f0c0de-0000-4000-8000-00000000000{n}");
    text.replace("NONE", &id(0)).replace("ONE", &id(1)).replace("TWO", &id(2))
}

#[test]
fn what_a_reference_shows() {
    let mut graph = Small::of(&[
        ("pages/a.md", &with_ids("- see ((ONE))\n- ((ONE)) and [so](((TWO)))\n\t- {{embed ((ONE))}}")),
        ("pages/b.md", &with_ids("- TODO **é** milk\n  second\n  id:: ONE\n- by ((ONE))\n  id:: TWO")),
    ]);
    let ids: Vec<page::GivenId> = ["TWO", "NONE", "ONE"].map(|id| with_ids(id).as_str().into()).to_vec();
    let mut asked = [Asked::new(Question::Quotes { ids }, 3)];
    let mut lists = Lists::default();
    let mut shown = [None];
    let mut ask = |graph: &Small| {
        told(&graph.graph, clock(), &mut lists, &mut asked, &mut shown);
        let Found::Quotes(quotes) = shown[0].clone().unwrap().rows else { panic!() };
        let one = |q: &facts::Quote| {
            let says = q.of.as_ref().map(|of| format!("{} {}", of.says.text, of.says.more));
            format!("{} {}", q.refers, says.unwrap_or_default())
        };
        (quotes.iter().map(one).collect::<Vec<_>>(), quotes)
    };
    let (said, quotes) = ask(&graph);
    assert_eq!(said, [with_ids("1 by ((ONE)) false"), "0 ".into(), "4 TODO **é** milk true".into()]);
    let bold = quotes[2].of.as_ref().unwrap().says.marks.iter().find(|m| m.kind == page::MarkKind::Bold).unwrap();
    assert_eq!((bold.from, bold.to), (5, 10), "as JavaScript counts");
    graph.write("pages/b.md", &with_ids("- NOW milk\n  id:: ONE"));
    assert_eq!(ask(&graph).0, ["1 ", "0 ", "3 NOW milk false"], "also when the block has changed");
    graph.types("pages/b.md", &with_ids("NOW bread\nid:: ONE"));
    assert_eq!(ask(&graph).0[2], "3 NOW bread false", "and when only its words have");
}

#[test]
fn a_hit_reads_a_reference_as_its_words() {
    let text = "- *see* ((ONE)) of soil\n- soil ((NONE))\n- **milk** ((TWO))\n  id:: ONE\n- x\n  id:: TWO";
    let graph = Small::of(&[("pages/a.md", &with_ids(text))]);
    let answer = graph.ask(&mut Lists::default(), &Question::Words { typed: "soil".into(), on: None });
    let Found::Blocks(sections) = &answer.rows else { panic!("{answer:?}") };
    let said: Vec<_> = sections[0].blocks.iter().map(|b| (b.words.as_str(), b.marks[0])).collect();
    assert_eq!(said, [("see milk … of soil", (14, 18)), (with_ids("soil NONE").as_str(), (0, 4))]);
}

#[test]
fn a_hit_follows_the_words_it_quotes() {
    let mut graph =
        Small::of(&[("pages/a.md", &with_ids("- see ((ONE)) soil")), ("pages/b.md", &with_ids("- milk\n  id:: ONE"))]);
    let mut asked = [Asked::new(Question::Words { typed: "soil".into(), on: None }, 3)];
    let mut lists = Lists::default();
    let mut shown = [None];
    let mut ask = |graph: &Small| {
        told(&graph.graph, clock(), &mut lists, &mut asked, &mut shown);
        let Found::Blocks(sections) = &shown[0].as_ref().unwrap().rows else { panic!() };
        sections[0].blocks[0].words.clone()
    };
    assert_eq!(ask(&graph), "see milk soil");
    graph.types("pages/b.md", &with_ids("bread\nid:: ONE"));
    assert_eq!(ask(&graph), "see bread soil", "its own page is as before");
}

const LINKS: &[(&str, &str)] = &[
    ("pages/Garden.md", "alias:: Plot, den, [[Dec 1st, 2026]]\n\n- [[Garden]] of its own"),
    ("pages/Soil.md", "- a\n\t- #garden and [[plot]]\n- garden without brackets\n- [x](Garden)\n- `[[Garden]]`"),
    ("pages/Air.md", "- x\n  tags:: other, Garden\n- the [[eden]] is another\n- [[2026-12-01]]"),
    ("journals/2026_12_10.md", "- see [[Den]]"),
    ("journals/2026_12_12.md", "- [[Garden/Bed]] is not it"),
];

#[test]
fn who_links_to_a_page() {
    let graph = Small::of(LINKS);
    let garden = ["Dec 10th, 2026: see [[Den]]", "Air: x", "Soil: #garden and [[plot]] < a", "Soil: [x](Garden)"];
    let of_day = "Air: [[2026-12-01]]";
    assert_eq!(links_to(&graph, "Garden"), [garden[0], garden[1], of_day, garden[2], garden[3]]);
    assert_eq!(links_to(&graph, "plot").len(), 5, "whatever name was asked for");
    assert_eq!(links_to(&graph, "Dec 10th, 2026"), [""; 0]);
    assert_eq!(links_to(&graph, "eden"), ["Air: the [[eden]] is another"], "no page is needed");
}

#[test]
fn the_first_come_before_the_rest_and_more_is_counted() {
    let text: String = (0..300).map(|i| format!("- leaf {i}\n")).collect();
    let files: Vec<(String, &str)> = (0..10).map(|i| (format!("pages/P{i}.md"), text.as_str())).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), *t)).collect();
    let graph = Small::of(&files);
    let mut asked = [
        Asked::new(Question::Words { typed: "leaf".into(), on: None }, 50),
        Asked::new(Question::Words { typed: "leaf 299".into(), on: None }, 50),
        Asked::new(Question::Names { typed: "p".into() }, 4),
    ];
    let (mut lists, mut told) = (Lists::default(), Vec::new());
    answer(&graph.graph, clock(), &mut lists, &mut asked.each_mut(), |i, a| told.push((i, a)));
    let order: Vec<_> = told.iter().map(|(i, a)| (*i, a.whole, a.more)).collect();
    let (yes, looking) = (Whole::Yes, Whole::StillLooking);
    assert_eq!(order.len(), 4, "{order:?}");
    assert_eq!((order[0], order[1].0, order[1].1), ((2, yes, 6), 0, looking), "names wait for no text");
    assert_eq!(order[2..], [(0, yes, 2950), (1, yes, 0)]);
    assert_eq!(told[1].1.rows, told[2].1.rows);
    // more of it, without asking anew
    asked[0].most = 100;
    told.clear();
    answer(&graph.graph, clock(), &mut lists, &mut asked.each_mut(), |i, a| told.push((i, a)));
    let order: Vec<_> = told.iter().map(|(i, a)| (*i, a.whole, a.more)).collect();
    assert_eq!(order, [(0, yes, 2900)], "nothing is sought, and the others say what they said");
    // a name typed while they are sought for the first time comes before their end, and what takes a walk itself does not
    asked.iter_mut().for_each(|one| *one = Asked::new(one.question().clone(), 50));
    let mut late = [Question::Names { typed: "p".into() }, Question::Words { typed: "leaf".into(), on: None }]
        .map(|question| Asked::new(question, 50));
    let (order, mut lists) = (RefCell::new(vec![]), Lists::default());
    let tell = |i, a: Answer| order.borrow_mut().push((i, a.whole));
    answer_and(&graph.graph, clock(), &mut lists, &mut asked.each_mut(), tell, &mut |lists| {
        late.iter_mut()
            .zip([7, 8])
            .for_each(|(one, i)| _ = one.answers_from(lists, &graph.graph, clock(), |a| tell(i, a)));
    });
    assert_eq!(order.take(), [(2, yes), (0, looking), (7, yes), (0, yes), (1, yes)], "and it is told once");
    // it goes on as long as somebody waits for one of them
    let again = |asked: &mut [Asked; 3]| answers(&graph.graph, clock(), &mut Lists::default(), asked).is_some();
    asked[0].gone.store(true, Relaxed);
    assert!(again(&mut asked));
    asked.iter().for_each(|a| a.gone.store(true, Relaxed));
    assert!(!again(&mut asked));
}

/// The pages with a block that fits are sought before the walk of the query itself.
#[test]
fn a_name_waits_for_no_walk_within_a_query() {
    let text = "- TODO leaf\n".repeat(300);
    let files: Vec<(String, &str)> = (0..10).map(|i| (format!("pages/p{i}.md"), &*text)).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), *t)).collect();
    let graph = Small::of(&files);
    let of_pages = |text: &str| {
        let (text, language) = (text.into(), Language::Tine);
        Asked::new(
            Question::Query(AskedQuery {
                text,
                language,
                looks: Default::default(),
                here: None,
                within: None,
                draw: 1,
                half: None,
                seen: vec![],
                stays: vec![],
            }),
            50,
        )
    };
    let mut lists = Lists::default();
    let mut asks = |asked: Asked| {
        let mut times = 0;
        answer_and(&graph.graph, clock(), &mut lists, &mut [&mut { asked }], |_, _| {}, &mut |_| times += 1);
        times
    };
    asks(of_pages("@page")); // so that the lists are known
    let without = asks(of_pages("@page"));
    let within = asks(of_pages("@page and any(blocks, task = 'TODO')"));
    assert!(within >= without + 5, "{without} times, and {within} with ten long pages");
}

#[test]
fn a_page_as_an_outline() {
    let mut graph = Small::of(&[(
        "pages/Kept.md",
        "tine.favorites:: true\n\n- [[A]]\n- Work\n  collapsed:: true\n\t- [[B]]\n\t  id:: 65f0c0de-0000-4000-8000-00000000000e\n",
    )]);
    let said = |graph: &Small, page: &str| {
        let ask = |of| {
            let answer = graph.ask(&mut Lists::default(), &Question::Outline(of));
            let Found::Outline(outline) = answer.rows else { panic!("it is an outline") };
            outline
        };
        let outline = ask(OutlineOf::Named(page.into()));
        if let Some(page) = outline.page {
            assert_eq!(ask(OutlineOf::Page(page)), outline, "however it is called");
        }
        let line = |l: &facts::OutlineRow| format!("{}{} {}", l.depth, if l.folded { "+" } else { "" }, l.is.written());
        (outline.page.is_some(), outline.rows.iter().map(line).collect::<Vec<_>>())
    };
    assert_eq!(said(&graph, "kept"), (true, vec!["0 [[A]]".into(), "0+ Work".into(), "1 [[B]]".into()]));
    assert_eq!(said(&graph, "nobody"), (false, vec![]));
    graph.write("pages/Kept.md", "tine.favorites:: true\n");
    assert_eq!(said(&graph, "kept"), (true, vec![]), "it is there, and says that there are none");
}

/// No name and no link is otherwise by these changes, and still a name is shown otherwise.
#[test]
fn an_icon_and_the_tags_of_a_page_are_told() {
    let mut graph = Small::of(&[
        ("pages/Oak.md", "icon:: 🌳\n\n- [[Garden]]"),
        ("pages/Ash.md", "tags:: [[Garden]], x\nkind:: [[y]]\n\n- z"),
        ("pages/Garden.md", "- z"),
    ]);
    let asks = [
        Question::Named { names: vec!["Oak".into()] },
        Question::Names { typed: "oa".into() },
        Question::Pages { under: None },
        Question::Around { page: "Garden".into() },
        Question::LinksTo { page: "Garden".into(), words: String::new(), filters: None },
    ];
    let (mut lists, mut asked) = (Lists::default(), asks.map(|question| Asked::new(question, 50)));
    let mut tells = |graph: &Small| {
        let mut told = BTreeSet::new();
        answer(&graph.graph, clock(), &mut lists, &mut asked.each_mut(), |i, _| _ = told.insert(i));
        Vec::from_iter(told)
    };
    tells(&graph);
    graph.sets_head("Oak", "icon:: 🌲");
    assert_eq!(tells(&graph), [0, 1, 2]);
    graph.sets_head("Ash", "tags:: [[y]], x\nkind:: [[Garden]]");
    assert_eq!(tells(&graph), [3, 4], "it is no longer tagged, though it links as before");
    graph.sets_head("Ash", "tags:: [[y]], x\nkind:: [[Garden]] ");
    assert_eq!(tells(&graph), [4], "only the row itself is written otherwise");
}

/// Places that say a page's name without a link: asked anew only of the pages that are otherwise now.
#[test]
fn who_names_a_page_without_a_link() {
    let mut graph = Small::of(&[
        ("pages/Tea.md", "alias:: Green Tea\n\n- tea itself"),
        ("pages/Shop.md", "- buy tea and **Tea**\n\t- `tea`\n- [[Tea]]\n- steam"),
        ("pages/Odd.md", "- [[Shop]]\n\t- green tea, TODO"),
        ("journals/2026_12_10.md", "- tea [[Tea]]"),
    ]);
    let mut lists = Lists::default();
    let question = |with: &[&str], words: &str| Question::Mentions {
        page: "Tea".into(),
        words: words.into(),
        filters: Some(Filters { with: with.iter().map(|w| (*w).to_owned()).collect(), without: vec![] }),
    };
    let all = [
        "Dec 10th, 2026: tea [[Tea]]",
        "Odd: green tea, TODO < [[Shop]]",
        "Shop: buy tea and **Tea**",
        "Shop: `tea` < buy tea and **Tea**",
    ];
    let mut asked = [Asked::new(question(&[], ""), 50)];
    let answer = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap().remove(0);
    assert_eq!(said(&graph, &answer), all);
    let Found::Blocks(sections) = &answer.rows else { panic!() };
    let shop = &sections.iter().find(|s| s.name == "Shop").unwrap().blocks;
    assert_eq!(shop[0].words, "buy tea and Tea", "as one reads it");
    assert_eq!((shop[0].marks.as_slice(), shop[0].mentions.len()), ([(4, 7), (12, 15)].as_slice(), 2));
    assert_eq!((shop[0].mentions[0].can_link, shop[1].mentions[0].can_link), (true, false));
    assert_eq!(
        said(&graph, &graph.ask(&mut lists, &question(&["Shop"], ""))).len(),
        3,
        "its pages and links narrow it"
    );
    assert_eq!(said(&graph, &graph.ask(&mut lists, &question(&[], "steam"))).len(), 0);
    let beside =
        Question::BesideMentions { page: "Tea".into(), words: String::new(), filters: None, typed: String::new() };
    let Found::Names(names) = graph.ask(&mut lists, &beside).rows else { panic!() };
    assert!(names.iter().any(|n| n.name == "Shop"));
    graph.write("pages/Shop.md", "- buy [[tea]]");
    let now = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap().remove(0);
    assert_eq!(said(&graph, &now), all[..2], "what is a link now has gone");
    graph.write("pages/Tea.md", "- tea itself");
    let now = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap().remove(0);
    assert_eq!(said(&graph, &now).len(), 2, "`green tea` still says tea");
}

/// Chapter 04: a name with a file of its own always opens that file. So from then on it says that page, in an open list too.
#[test]
fn another_name_gets_a_file_of_its_own() {
    let mut graph = Small::of(&[("pages/Learning.md", "alias:: ML\n\n- own"), ("pages/a.md", "- ML here\n- learning")]);
    let question = Question::Mentions { page: "Learning".into(), words: String::new(), filters: None };
    let (mut lists, mut asked) = (Lists::default(), [Asked::new(question, 50)]);
    let answer = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap().remove(0);
    assert_eq!(said(&graph, &answer), ["a: ML here", "a: learning"]);
    graph.write("pages/ML.md", "- ML itself");
    let now = answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap().remove(0);
    assert_eq!(said(&graph, &now), ["a: learning"]);
}
