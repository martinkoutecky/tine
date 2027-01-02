//! What each act looks at (12, C18); the frame is `sim/costs`. The acts are those of `every!` in `law.rs`, done as `Hand::does`
//! does them there, with something selected or not. An act that costs more than what it changes says why in its own file
//! (`Act::costs_more`).
use super::law::*;
use super::small::*;
use acts::*;
use page::Kind;
use rules::{BlockId, Looked, PageId, Stamp, looked};
use sim_costs::{Count, Tried, cost_what_they_change};
use std::collections::BTreeMap;

/// The same page in each graph for the same `round`: a few blocks in the middle of `blocks` others, among `pages`.
fn graph(round: u64, blocks: usize, pages: usize) -> (Graph, Chance) {
    let mut made = Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind: Kind::Markdown, count: 0, ids: vec![] };
    let kind = *made.chance.of(&[Kind::Markdown, Kind::Org]);
    made.kind = kind;
    let (sign, end) = if kind == Kind::Org { ("*", "org") } else { ("-", "md") };
    let filler = |part: std::ops::Range<usize>| part.map(|i| format!("{sign} {FILLER} {i}\n")).collect::<String>();
    let (head, mut few) = (made.head(), made.blocks());
    if round.is_multiple_of(2) {
        // nothing closes them, also not one the other
        few.extend(
            ["```", "~~~", "#+BEGIN_NOTE", "$$", "#+BEGIN_SRC"]
                .map(|begun| format!("{sign} open\n  {begun}\n  words\n")),
        );
    }
    let page = format!("{head}{}{few}{}", filler(0..blocks / 2), filler(blocks / 2..blocks));
    // sometimes yesterday and today, for what goes from day to day
    let folder = if round.is_multiple_of(3) { "journals/2026_07_0" } else { "pages/" };
    let mut g = Graph::at(&format!("{folder}6.{end}"), &page);
    g.and(OTHER, &format!("{folder}7.md"), "- there\n");
    g.and(DAY, "journals/2026_08_01.md", "");
    g.and(TEMPLATES.0, TEMPLATES.1, TEMPLATES.2);
    for i in 0..pages as u32 {
        g.and(PageId(Stamp::new(1, i)), &format!("pages/more{i}.md"), "- words\n");
    }
    (g, made.chance)
}

/// What the act looks at. `None`: there is nothing here for it.
fn cost(g: &mut Graph, what: What, selected: Option<Vec<BlockId>>) -> Option<Looked> {
    let mut wish = g.wish(what);
    wish.given.cursor = selected.map_or(Cursor::Stays, |blocks| Cursor::Selects { page: PAGE, blocks });
    let before = looked();
    let done = g.outcome(&wish);
    let after = looked();
    matches!(done, Outcome::Edited(_)).then(|| after.since(before))
}

#[test]
fn an_act_costs_what_it_changes() {
    let names = EVERY.iter().filter(|n| !NOT_TRIED.contains(n)).copied();
    cost_what_they_change(names, |name, round, size| {
        let (mut g, mut chance) = graph(round, size.blocks, size.pages);
        let mut hand = Hand { g: &g, chance: &mut chance };
        let (mut what, _) = hand.does(name)?;
        match &mut what {
            What::Rewrite(rewrite) => rewrite.text = "```\nbegun".to_owned(),
            What::SetCells(set) => set.cells.iter_mut().for_each(|cell| cell.to = "x".to_owned()),
            _ => {}
        }
        let (selected, reasons) = (hand.some(), what.costs_more());
        let looked = cost(&mut g, what, (round % 3 > 0).then_some(selected))?;
        let counts = vec![
            Count { of: "blocks looked at", is: looked.blocks, slack: 100 },
            Count { of: "times through a page", is: looked.searches, slack: 2 },
            Count { of: "pages looked at", is: looked.pages, slack: 0 },
        ];
        Some(Tried { counts, reasons })
    });
}

/// Of many blocks a page is not searched for each.
#[test]
fn many_blocks_are_found_at_once() {
    let mut faults = BTreeMap::new();
    let source: String = (0..300).map(|i| format!("- word{i}\n")).collect();
    let g = Graph::of(&source);
    let ids: Vec<BlockId> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
    let page = PAGE;
    let cost = |what: &dyn Fn(Vec<BlockId>, Vec<Seen>) -> What, count: usize| {
        let mut g = Graph::of(&source);
        let lines: Vec<String> = (100..100 + count).map(|i| format!("word{i}")).collect();
        let seen = g.seen(&lines.iter().map(|l| &**l).collect::<Vec<_>>());
        let blocks = ids[100..100 + count].to_vec();
        cost(&mut g, what(blocks.clone(), seen), Some(blocks)).expect("it is done")
    };
    let to = place(None, Some(ids[250]));
    let text = |n: usize| (0..n).map(|i| format!("- new{i}\n")).collect::<String>();
    let end = g.spot("word299|");
    // and how often each block makes the page be gone through: what writes into a block, or moves it, asks where it is
    type Makes<'a> = Box<dyn Fn(Vec<BlockId>, Vec<Seen>) -> What + 'a>;
    let all: Vec<(&str, usize, Makes)> = vec![
        ("Delete", 0, Box::new(|_, blocks| What::Delete(Delete { page, blocks, unseen: false }))),
        ("Cut", 0, Box::new(|_, blocks| What::Cut(Cut { page, blocks, unseen: false }))),
        ("Move", 4, Box::new(|blocks, _| What::Move(Move { page, blocks, to }))),
        ("Indent", 5, Box::new(|blocks, _| What::Indent(Indent { page, blocks }))),
        ("Shift", 4, Box::new(|blocks, _| What::Shift(Shift { page, blocks, down: true, day: None }))),
        ("Duplicate", 1, Box::new(|blocks, _| What::Duplicate(Duplicate { page, blocks, below: true }))),
        ("Cycle", 7, Box::new(|blocks, _| What::Cycle(Cycle { page, blocks }))),
        ("Number", 8, Box::new(|blocks, _| What::Number(Number { page, blocks, on: None }))),
        (
            "Paste",
            5,
            Box::new(|blocks, _| {
                What::Paste(Paste {
                    at: PasteAt::Spot(end),
                    text: text(blocks.len()),
                    instead_of: None,
                    clip: None,
                    is_plain: false,
                })
            }),
        ),
    ];
    for (name, times, what) in &all {
        let (few, many) = (cost(what, 2), cost(what, 100));
        println!("{name}: {few:?}, {many:?}");
        // what each needs for itself, and not the page again; under a new parent each passes those that came before it
        if many.searches > few.searches + times * 98 || many.blocks > few.blocks + 98 * 200 {
            faults.insert(name, format!("{few:?} became {many:?}"));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}
