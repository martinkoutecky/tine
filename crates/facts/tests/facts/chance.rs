//! Changes by chance (HOW.md, section 5, point 3): answers that follow the changed pages only, that were stopped, whose
//! lists were thrown away, or that are computed late from an old snapshot, against the plain way, which reads every block.
//!
//! `CHANCE_SEEDS=100 CHANCE_STEPS=200 cargo test --release -p facts --test facts chance` for longer.
use crate::small::{Small, answers, clock, told};
use facts::{Answer, Asked, AskedQuery, Found, Lists, OutlineOf, Question};
use page::{Day, Filters, Language, Settings, Snapshot, fold, links_in, name_key, visible};
use rules::{Block, BlockId, Page, PageId, Stamps};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

struct Dice(u64);
impl Dice {
    fn of(&mut self, n: usize) -> usize {
        for (left, by) in [(true, 13), (false, 7), (true, 17)] {
            self.0 ^= if left { self.0 << by } else { self.0 >> by };
        }
        (self.0 >> 11) as usize % n.max(1)
    }
    fn pick<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.of(all.len())]
    }
}

const NAMES: [&str; 12] = [
    "Very used",
    "used",
    "VU",
    "Soil",
    "水",
    "Dec 10th, 2026",
    "2026-12-10",
    "Nobody's page",
    "Čaj/Zelený",
    "Second name",
    "second-name",
    "caj/zeleny",
];

fn links_to(page: &str, words: &str, with: &[&str], without: &[&str]) -> Question {
    let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    let filters = Some(Filters { with: list(with), without: list(without) });
    Question::LinksTo { page: page.into(), words: words.into(), filters }
}

fn questions() -> Vec<Question> {
    let words = |typed: &str| Question::Words { typed: typed.into(), on: None };
    let mut all: Vec<Question> = NAMES.iter().map(|page| links_to(page, "", &[], &[])).collect();
    all.push(links_to("Very used", "new", &["Soil"], &[]));
    all.push(links_to("Soil", "", &["used"], &["done", "2026-12-10"]));
    all.push(links_to("水", "-leto", &[], &["Notes", "Second name"]));
    all.push(links_to("Soil", "", &["todo"], &[]));
    all.extend(["leto", "e soil", "open -todo", "\"new used\" OR 水", "-e", "65f0"].map(words));
    all.push(Question::Names { typed: "u".into() });
    all.push(Question::Names { typed: String::new() });
    all.push(Question::Pages { under: None });
    all.push(Question::Endings { names: NAMES.map(str::to_owned).to_vec() });
    let today = Day::new(2026, 12, 10).unwrap();
    all.extend([false, true].map(|ahead| Question::Days { today, ahead }));
    all.push(Question::Properties { typed: String::new() });
    all.push(Question::Values { of: "status".into(), typed: String::new() });
    all.push(Question::Values { of: "tags".into(), typed: "u".into() });
    all.push(Question::Outline(OutlineOf::Named("Soil".into())));
    all.extend(NAMES.iter().map(|page| Question::Around { page: (*page).into() }));
    all.extend(QUERIES.map(query));
    all
}

const ID: &str = "65f0c0de-0000-4000-8000-00000000000e";

/// These are only compared with themselves, asked for the first time; and of each only so many rows are wanted, so that "more"
/// must be right too.
fn others() -> Vec<Asked> {
    let id = page::GivenId::of(ID);
    let beside = |page: &str| Question::BesideLinksTo {
        page: page.into(),
        words: String::new(),
        filters: None,
        typed: "".into(),
    };
    let own = |page: &str| Question::LinksTo { page: page.into(), words: String::new(), filters: None };
    let mut all = vec![
        Question::Named { names: NAMES.iter().map(|n| n.to_string()).collect() },
        Question::BlocksOf { ids: vec![id.clone()] },
        Question::TemplateNamed { name: "form".into() },
        Question::RefersTo { id: id.clone() },
        Question::Quotes { ids: vec![id] },
        beside("Soil"),
        beside("Very used"),
        own("Soil"),
        own("水"),
        Question::Pages { under: Some("Čaj".into()) },
        Question::Words { typed: "used".into(), on: None },
        Question::ToLink { typed: "used".into(), but: rules::BlockId(rules::Stamp::new(9, 0)) },
    ];
    all.extend(NAMES.iter().take(3).map(|page| own(page)));
    all.extend(NAMES.iter().map(|page| Question::Mentions {
        page: (*page).into(),
        words: String::new(),
        filters: None,
    }));
    all.push(Question::BesideMentions {
        page: "Soil".into(),
        words: String::new(),
        filters: None,
        typed: String::new(),
    });
    all.extend(QUERIES.map(query));
    all.extend(LOOKS.map(query));
    all.extend(LOOKS.map(|text| match query(text) {
        Question::Query(asked) => Question::QueryAsText(asked),
        _ => unreachable!(),
    }));
    all.extend(LOOKS.map(|text| match query(text) {
        Question::Query(asked) => Question::InColumn(asked, "cost".into()),
        _ => unreachable!(),
    }));
    all.push(Question::Take(Box::new(facts::Take {
        from: facts::TakeFrom::Page { name: "Soil".into(), page: None },
        format: facts::TakeFormat::Markdown,
        indent: facts::TakeIndent::Tab,
        blank_lines: false,
        max_depth: None,
        drop_brackets: false,
        drop_emphasis: false,
        drop_tags: false,
        drop_properties: false,
        comments: true,
        labels: facts::TakeLabels {
            comment: "Comment".into(),
            cut_short: "Cut".into(),
            missing: "Missing".into(),
            cycle: "Cycle".into(),
            large_block: "Large".into(),
            not_read: "NotRead".into(),
            resolved: "resolved".into(),
            answer: facts::AnswerLabels {
                not_run: "NotRun".into(),
                too_many: "CutQueries".into(),
                sampled: "{n} of {of}, a sample".into(),
                not_counted: "not counted: {n}".into(),
                ..Default::default()
            },
        },
    })));
    let tine = |text: &str| {
        Question::Query(AskedQuery {
            text: text.into(),
            language: Language::Tine,
            here: Some("Soil".into()),
            within: None,
            draw: 7,
            half: None,
            seen: vec![],
            stays: vec![],
            looks: Default::default(),
        })
    };
    all.extend(["@page and any(blocks, task = 'TODO')", "links to [[Soil]]", "[[Very used]]"].map(tine));
    all.push(tine(page::ARRANGES_TODAY));
    let with_today = page::sections_of_today(&page::Settings::default(), "Due", "Long overdue");
    all.extend(with_today.into_iter().map(|section| match tine(&section.query.text) {
        Question::Query(asked) => Question::Query(AskedQuery { looks: section.query.looks, ..asked }),
        _ => unreachable!(),
    }));
    all.into_iter().map(|question| Asked::new(question, 3)).collect()
}

/// Of these the plain way knows what they mean without reading them (`fits_query`).
const QUERIES: [&str; 9] = [
    "[[Soil]]",
    "(and [[Very used]] (not (task TODO DONE)))",
    "(or (task TODO LATER) (property status open))",
    "(and (property \"second name\" soil) (page-property icon))",
    "(scheduled)",
    "(between -1d +1d)",
    "(and (page Notes) (or \"used\" (search leto)))",
    "(page-property icon true)",
    "(all-page-tags)",
];

/// Sorted, grouped, counted and in a table.
const LOOKS: [&str; 5] = [
    "(and (or [[Soil]] [[Very used]]) (sort-by page asc) (group-by tags) (aggregate count))",
    "(and (task TODO LATER DONE) (group-by state) (aggregate sum status))",
    "(and [[used]] (group-by page)) table",
    "(or (task TODO) [[水]]) table",
    "(and (all-page-tags) (group-by tags))",
];

fn query(text: &str) -> Question {
    Question::Query(AskedQuery {
        text: text.into(),
        language: Language::Logseq,
        here: None,
        within: None,
        draw: 0,
        half: None,
        seen: vec![],
        stays: vec![],
        looks: Default::default(),
    })
}

type Fits<'a> = Box<dyn FnMut(&Block, &Page) -> bool + 'a>;

/// What a user would see: the blocks of each page in their order, or the names with their links.
type Seen = Vec<String>;

fn seen(answer: &facts::Answer) -> Seen {
    match &answer.rows {
        Found::Blocks(sections) => {
            let of = |s: &facts::Section| {
                s.blocks
                    .iter()
                    .flat_map(|r| {
                        let own = at(s.page, r.block, &r.above.iter().map(|a| a.block).collect::<Vec<_>>());
                        std::iter::once(own).chain(r.inside.iter().map(|b| format!("within {b:?}")))
                    })
                    .collect::<Vec<_>>()
            };
            sections.iter().flat_map(of).collect()
        }
        Found::Names(names) => names.iter().map(name).collect(),
        Found::Around(around) => {
            let all = [&around.others, &around.above, &around.below, &around.tagged];
            around.aliases.iter().cloned().chain(all.into_iter().flatten().map(name)).collect()
        }
        Found::Outline(outline) => outline.rows.iter().map(|l| format!("{} {}", l.depth, l.is.written())).collect(),
        Found::Used(used) => used.iter().map(|u| format!("{} {}", u.words, u.blocks)).collect(),
        Found::Text(text) => vec![text.clone()],
        Found::InColumn(all) => all.iter().map(|one| format!("{one:?}")).collect(),
        Found::Taken(taken) => vec![format!("{taken:?}")],
        Found::Printed(printed) => vec![format!("{printed:?}")],
        Found::Quotes(quotes) => quotes.iter().map(|q| format!("{q:?}")).collect(),
        Found::Endings(endings) => endings.clone(),
        Found::Kinds(_) | Found::Conditions(_) | Found::Proposed(_) => unreachable!(),
        Found::NotRun(refused) => panic!("{refused:?}"),
    }
}
fn at(page: PageId, block: BlockId, above: &[BlockId]) -> String {
    format!("{page:?} {block:?} {above:?}")
}
fn name(n: &facts::Name) -> String {
    format!("{} {:?} {:?} {}", n.name, n.alias_of, n.page, n.links)
}

/// Nothing is kept, nothing is sought in raw text: every block is parsed.
fn plainly(graph: &Snapshot, question: &Question) -> Seen {
    let title = &graph.settings.day_title;
    let key = |name: &str| Day::named(name, title).map_or(name_key(name), |d| name_key(&d.as_said(title)));
    let links = |b: &Block, p: &Page| -> HashSet<String> {
        if page::is_favorites(p) {
            return HashSet::new();
        }
        let all = links_in(b, p.kind(), &graph.settings.properties).into_iter();
        all.filter(|l| l.how.is_link()).map(|l| key(&l.name)).collect()
    };
    let mut fits: Fits = match question {
        Question::Words { typed, .. } => {
            let tests: Vec<(String, bool)> = match typed.as_str() {
                "\"new used\" OR 水" => {
                    return blocks(graph, &mut |b, p| {
                        let text = String::from_utf8(fold(&visible(b, p.kind()), false)).unwrap();
                        text.contains("new used") || text.contains("水")
                    });
                }
                typed => {
                    typed.split(' ').map(|w| (w.trim_start_matches('-').to_owned(), !w.starts_with('-'))).collect()
                }
            };
            Box::new(move |b, p| {
                let text = String::from_utf8(fold(&visible(b, p.kind()), false)).unwrap();
                tests.iter().all(|(word, is_there)| text.contains(word.as_str()) == *is_there)
            })
        }
        Question::LinksTo { page, words, filters } => {
            let filters = filters.clone().unwrap();
            let names_of = |name: &str| names_of(graph, name);
            let page::Answer::Is(target) = graph.directory.page_named(page) else { panic!("all is read") };
            let names = names_of(page);
            let with: Vec<_> = filters.with.iter().map(|n| (names_of(n), n.to_uppercase())).collect();
            let without: Vec<_> = filters.without.iter().map(|n| (names_of(n), n.to_uppercase())).collect();
            Box::new(move |b, p| {
                if Some(p.id) == target || links(b, p).is_disjoint(&names) {
                    return false;
                }
                let entry = entry(b, p);
                let own = key(graph.directory.own_name_of(p.id).unwrap());
                let holds = |(names, state): &(HashSet<String>, String)| {
                    let is_in = |b: &Block| !links(b, p).is_disjoint(names) || state_of(b, p) == Some(state.as_str());
                    names.contains(&own) || entry.iter().any(|b| is_in(b))
                };
                let word = words.trim_start_matches('-');
                let in_text =
                    |b: &&Block| String::from_utf8(fold(&visible(b, p.kind()), false)).unwrap().contains(word);
                let has_word = word.is_empty() || entry.iter().any(in_text) != words.starts_with('-');
                has_word && with.iter().all(holds) && !without.iter().any(holds)
            })
        }
        Question::Properties { .. } | Question::Values { .. } => {
            // how one block is read has its tests in `page`; here, that nothing is missed or kept that is gone
            let answer = facts::ask(graph, clock(), &mut Lists::default(), question, usize::MAX);
            let blocks = graph.pages.iter().flat_map(|p| p.row().iter().filter(|b| b.is_here()).map(move |b| (b, p)));
            let used = blocks.flat_map(|(b, p)| page::used_in(b, p.kind(), &graph.settings.properties));
            let count = used.map(|(name, things)| match question {
                Question::Values { of, typed } if *of == name.1.to_lowercase() => things
                    .iter()
                    .filter(|t| {
                        fold(t, false).windows(typed.len().max(1)).any(|w| typed.is_empty() || w == typed.as_bytes())
                    })
                    .count(),
                Question::Values { .. } => 0,
                _ => 1,
            });
            let Found::Used(found) = &answer.rows else { panic!() };
            assert_eq!(found.iter().map(|u| u.blocks).sum::<usize>(), count.sum::<usize>(), "{question:?}");
            return seen(&answer);
        }
        // which ending is right has its tests in `endings.rs`; here, that it follows what the names have become
        Question::Endings { .. } => {
            return seen(&facts::ask(graph, clock(), &mut Lists::default(), question, usize::MAX));
        }
        Question::Outline(OutlineOf::Page(_)) => unreachable!("asked by its name"),
        Question::Outline(OutlineOf::Named(page)) => {
            let page::Answer::Is(id) = graph.directory.page_named(page) else { panic!("all is read") };
            let rows = id
                .and_then(|id| graph.pages.get(id))
                .into_iter()
                .flat_map(|p| p.row().iter().skip(1).map(move |b| (b, p)));
            let line =
                |(b, p): (&Arc<Block>, &Arc<Page>)| format!("{} {}", b.depth, page::Kept::of(b, p.kind()).written());
            return rows.filter(|(b, _)| b.is_here()).map(line).collect();
        }
        Question::Query(AskedQuery { text, .. }) => return plain_query(graph, text),
        // what it says has its tests in `names`; here, that it is the same with lists made anew
        Question::Around { .. }
        | Question::ToLink { .. }
        | Question::Mentions { .. }
        | Question::BesideMentions { .. }
        | Question::QueryAsText(_)
        | Question::InColumn(..)
        | Question::Take(_)
        | Question::Print(_) => {
            return seen(&facts::ask(graph, clock(), &mut Lists::default(), question, usize::MAX));
        }
        Question::Names { .. }
        | Question::Pages { .. }
        | Question::Days { .. }
        | Question::Named { .. }
        | Question::BlocksOf { .. }
        | Question::TemplateNamed { .. }
        | Question::Quotes { .. }
        | Question::BesideLinksTo { .. }
        | Question::RefersTo { .. } => {
            // the order is checked by tests of its own; here with lists made anew, and what there is by looking everywhere
            let answer = facts::ask(graph, clock(), &mut Lists::default(), question, usize::MAX);
            let Found::Names(names) = &answer.rows else { panic!() };
            let mut all: BTreeMap<String, (Option<PageId>, usize)> = BTreeMap::new();
            for p in graph.pages.iter() {
                for b in p.row().iter().filter(|b| b.is_here()) {
                    for name in links(b, p) {
                        all.entry(name).or_default();
                    }
                }
                let page = |name: &str| match graph.directory.page_named(name) {
                    page::Answer::Is(page) => page,
                    page::Answer::NotYet => panic!("all is read"),
                };
                let own = [graph.directory.name_of(p.id).unwrap().to_owned()];
                let aliases = graph.directory.aliases_of(p.id);
                for name in own.iter().chain(aliases) {
                    all.entry(key(name)).or_default().0 = page(name);
                }
            }
            let typed = if let Question::Names { typed } = question { typed } else { "" };
            // an alias that is the name of a day leads nowhere: a day is always its own page (P6)
            let is_linked = |name: &String| {
                graph.pages.iter().any(|p| p.row().iter().any(|b| b.is_here() && links(b, p).contains(name)))
            };
            all.retain(|name, (page, _)| name.contains(typed) && (page.is_some() || is_linked(name)));
            // the number is the length of the list of linked references
            for (name, (_, count)) in &mut all {
                *count = plainly(graph, &links_to(name, "", &[], &[])).len();
            }
            if let Question::Pages { .. } = question {
                // aliases are no pages of their own
                let is_alias = |name: &String, page: PageId| key(graph.directory.name_of(page).unwrap()) != *name;
                all.retain(|name, (page, _)| page.is_none_or(|p| !is_alias(name, p)));
            }
            if let Question::Days { today, ahead } = question {
                all.retain(|name, _| {
                    Day::named(name, title).is_some_and(|d| if *ahead { d > *today } else { d <= *today })
                });
                if !ahead {
                    // it may be another name of a page that is linked to
                    let day = key(&graph.directory.name_of_day(*today));
                    let count = || plainly(graph, &links_to(&day, "", &[], &[])).len();
                    all.entry(day.clone()).or_insert_with(|| (None, count()));
                }
            }
            let found: BTreeMap<_, _> = names.iter().map(|n| (key(&n.name), (n.page, n.links))).collect();
            assert_eq!((found, names.len()), (all.clone(), all.len()), "{question:?}");
            return seen(&answer);
        }
        Question::Kinds | Question::Building(..) => unreachable!("{question:?} is not asked here"),
    };
    blocks(graph, &mut *fits)
}

/// Every block is parsed, and those above it by themselves.
fn plain_query(graph: &Snapshot, query: &str) -> Seen {
    let title = &graph.settings.day_title;
    let key = |name: &str| Day::named(name, title).map_or(name_key(name), |d| name_key(&d.as_said(title)));
    let own = |p: &Page| graph.directory.own_name_of(p.id).unwrap().to_owned();
    let said = |b: &Block, p: &Page, name: &str| -> Option<Vec<String>> {
        let all = page::said_in(b, p.kind(), &graph.settings.properties);
        all.into_iter()
            .find(|s| s.name == name.into())
            .map(|s| if s.names.is_empty() { vec![s.value] } else { s.names })
    };
    let of_page = |p: &Page, name: &str| -> Option<Vec<String>> {
        let all = page::said_by_page(p, &graph.settings.properties);
        all.into_iter()
            .find(|s| s.name == name.into())
            .map(|s| if s.names.is_empty() { vec![s.value] } else { s.names })
    };
    // the block or one above it links to the page or to one under it, or it stands on the page
    let links = |b: &Block, p: &Page, to: &str| {
        let names = names_of(graph, to);
        let is_one = |link: &str| {
            let above = link.match_indices('/').map(|(at, _)| &link[..at]);
            above.chain([link]).any(|l| names.contains(&key(l)))
        };
        let holds = |b: &Block| {
            let all = links_in(b, p.kind(), &graph.settings.properties);
            all.iter().any(|l| l.how.is_link() && is_one(&l.name))
        };
        let mut row = p.position(b.id).unwrap();
        let mut above = vec![];
        while let Some(parent) = p.parent(row).filter(|_| row > 0) {
            row = parent;
            above.push(row);
        }
        names.contains(&key(&own(p))) || holds(b) || above.iter().any(|&i| i > 0 && holds(&p.row()[i]))
    };
    let state = |b: &Block, p: &Page, these: &[&str]| state_of(b, p).is_some_and(|s| these.contains(&s));
    let is = |values: Option<Vec<String>>, value: &str| {
        let names = names_of(graph, value);
        values.is_some_and(|v| v.iter().any(|v| name_key(v) == value || names.contains(&key(v))))
    };
    let day = |p: &Page| Day::named(&own(p), title).map(|d| (d.year, d.month, d.day));
    let mut fits: Fits = match query {
        "[[Soil]]" => Box::new(|b, p| links(b, p, "Soil")),
        "(and [[Very used]] (not (task TODO DONE)))" => {
            Box::new(|b, p| links(b, p, "Very used") && !state(b, p, &["TODO", "DONE"]))
        }
        "(or (task TODO LATER) (property status open))" => {
            Box::new(|b, p| state(b, p, &["TODO", "LATER"]) || is(said(b, p, "status"), "open"))
        }
        "(and (property \"second name\" soil) (page-property icon))" => {
            Box::new(|b, p| is(said(b, p, "second-name"), "soil") && of_page(p, "icon").is_some())
        }
        "(scheduled)" => Box::new(|b, p| {
            let dates = page::meaning(b, p.kind()).dates;
            dates.iter().filter_map(page::Property::as_date).any(|(kind, _)| kind == page::DateKind::Scheduled)
        }),
        "(between -1d +1d)" => Box::new(|_, p| day(p).is_some_and(|d| ((2026, 12, 9)..=(2026, 12, 11)).contains(&d))),
        "(and (page Notes) (or \"used\" (search leto)))" => {
            let names = names_of(graph, "Notes");
            Box::new(move |b, p| {
                let seen = String::from_utf8(fold(&visible(b, p.kind()), false)).unwrap();
                names.contains(&key(&own(p))) && (b.text().contains("used") || seen.contains("leto"))
            })
        }
        "(page-property icon true)" | "(all-page-tags)" => {
            // which pages there are is checked by `Pages`
            let all = facts::ask(graph, clock(), &mut Lists::default(), &Question::Pages { under: None }, usize::MAX);
            let Found::Names(all) = &all.rows else { panic!() };
            let tags: HashSet<String> =
                graph.pages.iter().filter_map(|p| of_page(p, "tags")).flatten().map(|t| key(&t)).collect();
            let is_found = |n: &&facts::Name| match query {
                // a second file of a name is asked by the name it claims
                "(all-page-tags)" => {
                    let own = n.page.and_then(|p| graph.directory.own_name_of(p));
                    tags.contains(&key(own.unwrap_or(&n.name)))
                }
                _ => n.page.is_some_and(|p| is(of_page(graph.pages.get(p).unwrap(), "icon"), "true")),
            };
            return all.iter().filter(is_found).map(name).collect();
        }
        other => panic!("what does {other} mean?"),
    };
    let mut not_empty = |b: &Block, p: &Page| (b.id != p.head().id || !b.whole_text().is_empty()) && fits(b, p);
    let all = rows(graph, &mut not_empty);
    // what stands directly under one that is found is shown within it
    let mut results: Vec<Seen> = Vec::new();
    let mut result_of: BTreeMap<BlockId, usize> = BTreeMap::new();
    for (page, block, above) in all {
        let result = above.last().and_then(|parent| result_of.get(parent)).copied();
        result_of.insert(block, result.unwrap_or(results.len()));
        match result {
            Some(result) => results[result].push(format!("within {block:?}")),
            None => results.push(vec![at(page, block, &above)]),
        }
    }
    results.concat()
}

/// The names of the page that this one leads to, joined through any page: until nothing comes in any more.
fn names_of(graph: &Snapshot, name: &str) -> HashSet<String> {
    let title = &graph.settings.day_title;
    let key = |name: &str| Day::named(name, title).map_or(name_key(name), |d| name_key(&d.as_said(title)));
    let mut names: HashSet<String> = HashSet::from([key(name)]);
    loop {
        let before = names.len();
        for p in graph.pages.iter() {
            let called = graph.directory.name_of(p.id).unwrap().to_owned();
            let shared = graph.directory.own_name_of(p.id).map(str::to_owned);
            let own = std::iter::once(called).chain(shared);
            let said: Vec<String> =
                own.chain(graph.directory.aliases_of(p.id).iter().cloned()).map(|n| key(&n)).collect();
            let is_joined = said.iter().any(|n| names.contains(n));
            names.extend(said.into_iter().filter(|_| is_joined));
        }
        if names.len() == before {
            return names;
        }
    }
}

/// The block, all it stands under and all under it.
fn entry<'a>(block: &Block, page: &'a Page) -> Vec<&'a Block> {
    let here: Vec<&Arc<Block>> = page.row().iter().skip(1).filter(|b| b.is_here()).collect();
    let is_under = |low: usize, high: usize| {
        high < low
            && here[high].depth < here[low].depth
            && here[high + 1..low].iter().all(|b| b.depth > here[high].depth)
    };
    let Some(at) = here.iter().position(|b| b.id == block.id) else { return vec![&page.row()[0]] };
    let belongs = |i: &usize| *i == at || is_under(*i, at) || is_under(at, *i);
    (0..here.len()).filter(belongs).map(|i| &**here[i]).collect()
}
fn state_of(block: &Block, page: &Page) -> Option<&'static str> {
    page::meaning(block, page.kind()).state.map(|(state, _)| state.word())
}

fn blocks(graph: &Snapshot, fits: &mut dyn FnMut(&Block, &Page) -> bool) -> Seen {
    rows(graph, fits).into_iter().map(|(page, block, above)| at(page, block, &above)).collect()
}

/// Those that fit, each with its page and what it stands under.
fn rows(graph: &Snapshot, fits: &mut dyn FnMut(&Block, &Page) -> bool) -> Vec<(PageId, BlockId, Vec<BlockId>)> {
    let title = &graph.settings.day_title;
    let rank = |p: &&Arc<Page>| {
        let name = graph.directory.own_name_of(p.id).unwrap();
        (std::cmp::Reverse(Day::named(name, title)), name_key(name), p.file.clone(), p.id)
    };
    let mut pages: Vec<&Arc<Page>> = graph.pages.iter().collect();
    pages.sort_by_key(rank);
    let mut found = Vec::new();
    for page in pages {
        for (i, block) in page.row().iter().enumerate().filter(|(_, b)| b.is_here()) {
            if fits(block, page) {
                let (mut above, mut at_row) = (Vec::new(), i);
                while let Some(parent) = page.parent(at_row).filter(|_| i > 0) {
                    above.insert(0, page.row()[parent].id);
                    at_row = parent;
                }
                found.push((page.id, block.id, above));
            }
        }
    }
    found
}

fn change(graph: &mut Small, dice: &mut Dice) {
    let ids: Vec<PageId> = graph.graph.pages.iter().map(|p| p.id).collect();
    let page = graph.graph.pages.get(*dice.pick(&ids)).unwrap().clone();
    let mut row: Vec<Arc<Block>> = page.row().to_vec();
    let at = dice.of(row.len());
    let name = *dice.pick(&NAMES);
    let kind = page.kind();
    let with = |b: &Block, text: String, stamps: &mut Stamps| {
        let first = stamps.take(text.len()).first;
        let now = Arc::new(Block::new(b.id, b.depth, text, first));
        page::on_page(&[now], kind, page::Quiet::USUAL).remove(0)
    };
    match dice.of(22) {
        0..=9 => {
            let piece = match dice.of(15) {
                0 => format!("[[{name}]]"),
                1 => format!("#[[{}]]", name.to_uppercase()),
                2 => format!("#{name}"),
                3 => {
                    let key = dice.pick(&["status", "Second_name", "second-Name", "soil"]);
                    format!("\n{key}:: {}", dice.pick(&["open", "Open", "done", "[[Soil]]"]))
                }
                4 => format!("\ntags:: {name}, other"),
                5 => "\nSCHEDULED: <2026-12-10 Thu>".into(),
                6 => format!(" {name} "),
                7 => "\n```\n[[Very used]] LÉTO\n```".into(),
                8 => " le\u{301}to `[[水]]` ".into(),
                9 => format!("[x]([[{name}]])"),
                10 => format!("[{name}]({name})"),
                11 => format!("\nid:: {ID}"),
                13 => format!("(({ID}))"),
                12 => format!("[[about [[{name}]]]]"),
                _ => String::new(),
            };
            let old = &*row[at].whole_text();
            let text = match dice.of(4) {
                0 => format!("{} {old}", dice.pick(&["TODO", "DONE", "LATER", "## TODO"])),
                1 => {
                    let cut = (0..=dice.of(old.len())).rev().find(|&i| old.is_char_boundary(i)).unwrap_or(0);
                    old[..cut].to_owned() + &piece
                }
                2 => format!("{piece} {old}"),
                _ => old.to_owned() + &piece,
            };
            row[at] = with(&row[at], text, &mut graph.stamps);
        }
        10 | 11 if at > 0 => drop(row.remove(at)),
        12 | 13 => {
            let text = format!("new {name} [[{name}]]");
            let depth = if at == 0 { 0 } else { row[at].depth + dice.of(2) as u16 };
            let first = graph.stamps.take(text.len()).first;
            row.insert(at + 1, Arc::new(Block::new(graph.stamps.block(), depth, text, first)));
        }
        14 | 15 if at > 0 => {
            let to = graph.graph.pages.get(*dice.pick(&ids)).unwrap().clone();
            if to.id != page.id {
                let mut there = to.row().to_vec();
                there.push(row.remove(at));
                graph.put(to.with_row(there));
            }
        }
        16 | 17 => {
            let text =
                if dice.of(3) == 0 { String::new() } else { format!("alias:: [[{name}]], [[{}]]", dice.pick(&NAMES)) };
            row[0] = with(&row[0], text, &mut graph.stamps);
        }
        18 => {
            let text = if dice.of(2) == 0 {
                String::new()
            } else {
                format!("title:: {name}\n{}:: true", dice.pick(&["tine.favorites", "icon"]))
            };
            row[0] = with(&row[0], text, &mut graph.stamps);
        }
        19 if ids.len() > 3 => return graph.remove(page.id),
        20 => {
            let path = format!("pages/{}.md", name.replace('/', "___"));
            return if graph.page(&path).is_none() {
                graph.write(&path, "- TODO [[Very used]]\n- leto\n")
            };
        }
        // what a page says of itself, without another name or link
        _ => {
            let old = &*row[0].whole_text();
            let text = match old.split_once(":: ") {
                Some(("tags", said)) => format!("soil:: {said}"),
                Some(("soil", said)) => format!("tags:: {said}"),
                Some(("icon", _)) => format!("icon:: {}", dice.pick(&["🌱", "🔨"])),
                _ if dice.of(2) == 0 => format!("tags:: [[{name}]]"),
                _ => "icon:: 🌱".to_owned(),
            };
            row[0] = with(&row[0], text, &mut graph.stamps);
        }
    }
    graph.put(page.with_row(row));
}

const FILES: &[(&str, &str)] = &[
    ("pages/Very used.md", "alias:: VU\n\n- [[Soil]] and [[VU]]\n\t- under it"),
    ("pages/Soil.md", "- leto [[Very used]]\n- #水"),
    ("pages/Notes.md", "- used\n\t- [[used]] and [[very used]]\n\t\t- open [[2026-12-10]]"),
    ("pages/Org.org", "* [[Very used][x]] :used:\n** #Soil"),
    ("journals/2026_12_10.md", "- [[Čaj/Zelený]]"),
];

fn run(seed: u64, steps: usize) {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut graph = Small::with(Settings::default(), FILES);
    let mut lists = Lists::default();
    let anew = || questions().into_iter().map(|q| Asked::new(q, usize::MAX)).chain(others()).collect::<Vec<_>>();
    let mut asked = anew();
    let mut shown: Vec<Option<Answer>> = asked.iter().map(|_| None).collect();
    let mut old: Vec<Snapshot> = Vec::new();
    for step in 0..steps {
        for _ in 0..1 + dice.of(3) {
            change(&mut graph, &mut dice);
        }
        if dice.of(20) == 0 {
            lists = Lists::default();
        }
        if dice.of(8) == 0 {
            graph.graph.reading = !graph.graph.reading;
        }
        if dice.of(6) == 0 {
            // a file can't be read, or can again, and no page has changed
            let pages: Vec<PageId> = graph.graph.pages.iter().map(|p| p.id).collect();
            let all = &mut graph.graph.not_read;
            if all.pop().is_none() {
                all.push((*dice.pick(&pages), "it is busy".to_owned()));
            }
        }
        if dice.of(10) == 0 {
            let which = dice.of(asked.len());
            asked[which] = anew().remove(which);
            shown[which] = None;
        }
        if dice.of(10) == 0 {
            // nobody waits for it, and a moment later somebody does again
            asked.iter().for_each(|a| a.gone.store(true, Relaxed));
            told(&graph.graph, clock(), &mut lists, &mut asked, &mut shown);
            asked.iter_mut().for_each(|a| a.gone = Arc::default());
        }
        if dice.of(4) == 0 {
            // somebody writes in some rows of a query, or has left them
            let which = questions().len() + dice.of(asked.len() - questions().len());
            if let Question::Query(query) = asked[which].question().clone() {
                let pages: Vec<_> = graph.graph.pages.iter().collect();
                let row = |dice: &mut Dice| {
                    let page = dice.pick(&pages);
                    (page.id, (dice.of(3) > 0).then(|| dice.pick(page.row()).id))
                };
                let stays = (0..dice.of(4)).map(|_| row(&mut dice)).collect();
                assert!(asked[which].retarget(Question::Query(AskedQuery { stays, ..query })));
            }
        }
        if dice.of(3) == 0 {
            old.push(graph.graph.clone());
            continue; // what is shown stays behind by some steps
        }
        // a computation held back until after later edits; the lists come from the newer graph to the older and back
        let late = (dice.of(4) == 0 && !old.is_empty()).then(|| old.swap_remove(dice.of(old.len())));
        for now in late.iter().chain([&graph.graph]) {
            told(now, clock(), &mut lists, &mut asked, &mut shown);
            // to the letter as if it were asked for the first time, though nothing may have been told
            let again = |one: &Asked| Asked::new(one.question().clone(), one.most);
            let new = answers(now, clock(), &mut Lists::default(), &mut asked.iter().map(again).collect::<Vec<_>>());
            let new = new.unwrap();
            for ((asked, answer), new) in asked.iter().zip(&shown).zip(new) {
                let (question, stands) =
                    (asked.question(), Answer { revision: new.revision, ..answer.clone().unwrap() });
                assert_eq!(stands, new, "seed {seed}, step {step}: {question:?}");
            }
            for (question, answer) in questions().iter().zip(&shown) {
                let truth = plainly(now, question);
                assert_eq!(seen(answer.as_ref().unwrap()), truth, "seed {seed}, step {step}: {question:?}");
            }
        }
    }
}

#[test]
fn as_the_plain_way() {
    let number = |name: &str, usual| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    for seed in 1..=number("CHANCE_SEEDS", 8) {
        run(seed, number("CHANCE_STEPS", 60) as usize);
    }
}
