//! What each act costs the core from the wish until its files are saved (12, C18; the frame is `sim/costs`): `acts/tests/each/cost.rs`
//! ends where the act is worked out, and here is what comes behind it, the ways back, kept texts, the clipboard, those who listen.
//! Then what a letter on another page costs while all that is still remembered, and what Undo and Redo cost.
//!
//! The acts are those of `every!` in `acts/tests/each/law.rs`, done by its `Hand`: a new one is counted here by itself. What is
//! of the core alone is done below.
#![allow(dead_code, unused_imports)] // of the acts' law only the hand is needed

#[path = "../../acts/tests/each/back.rs"]
mod back;
#[path = "../../acts/tests/each/law.rs"]
mod law;
#[path = "../../acts/tests/each/small.rs"]
mod small;
mod world;

use acts::{
    Cut, Delete, DeletePage, Duplicate, Indent, Move, MoveNotes, Paste, PasteAt, RenamePage, Replace, SetHeading,
};
use authority::{
    ArrangeToday, BackupId, BackupList, CreatePage, KeepSearch, KeptId, Message, News, OfCore, OldText, PutBack,
    Restore, Sender, Set, UndoWhich, What,
};
use law::{Chance, EVERY, FILLER, Hand, Made, TEMPLATES};
use page::{Heading, Kept, Kind, Looks, Refined, Search, SearchFor, Setting};
use rules::{BlockId, By, Letters, Looked, PageId, Place, Spot};
use sim_costs::{Count, Size, Tried, cost_what_they_change};
use sim_world::Files;
use small::{Graph, PAGE};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Duration;
use world::Tine;
use world::life::*;

const SECOND: Duration = Duration::from_secs(1);

const SMALL: Size = Size { blocks: 40, pages: 50 };
/// What an act does goes by chance.
const ROUNDS: u64 = 3;

/// So often each block of a page may be asked: its file is written whole, and what stood there compared with it.
/// The seventeenth: whether what goes had an `id::` to which something refers.
const THROUGH: usize = 17;

/// What chance puts on few pages.
const SOME: &str = "- word901\n  * [ ] word902\n- word903\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 10:00:00]--[2026-07-07 Tue 11:00:00] =>  01:00:00\n  :END:\n- {{query [[word904]] {:title \"word905\"}}}\n- word906 ![](../assets/a.png)\n  id:: 60f5e0c1-1111-4222-8333-444455556666\n- see ((60f5e0c1-1111-4222-8333-444455556666)) there\n- word907 with Tea\n";

/// By what was done.
type Costs = BTreeMap<String, Looked>;

/// Words on many pages.
fn search() -> Search {
    let words = Refined { all: "word1".into(), ..Refined::default() };
    Search { asks: SearchFor::Words(words), looks: Looks::default(), here: None }
}

/// The core's pages, for the hand. Those on which it acts are known by their numbers: a name may lead elsewhere after a rename.
fn graph(tine: &Tine, [a, b, day]: [PageId; 3]) -> Graph {
    let now = tine.authority.snapshot();
    let mut graph = Graph::of("");
    (graph.page, graph.other, graph.day) = (a, b, day);
    (graph.pages, graph.directory, graph.settings) =
        (now.pages.clone(), (*now.directory).clone(), (*now.settings).clone());
    graph
}

/// Until it is done and saved; what is said of it. `None`: it was refused.
fn does(tine: &mut Tine, row: &mut Row, what: What) -> Result<Looked, String> {
    let before = tine.in_queue;
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    passes(tine, 2 * SECOND);
    match row.answers(tine, wish).pop().unwrap() {
        done if done == "done" => Ok(tine.in_queue.since(before)),
        why => Err(why),
    }
}

/// What is of the core, by name.
fn of_core(page: PageId, backup: Option<BackupId>, text: Option<KeptId>) -> Vec<(&'static str, Option<What>)> {
    let from = backup.clone().map(|backup| OldText::Backup { backup, file: "pages/a.md".into() });
    let all = vec![
        ("Set", Some(OfCore::Set(Set { setting: Setting::Favorites(vec![Kept::Page("b".into())]) }))),
        ("Restore of a page", from.map(|from| OfCore::Restore(Restore::Page { page, from }))),
        ("Restore of all", backup.map(|all| OfCore::Restore(Restore::All(all)))),
        ("PutBack", text.map(|text| OfCore::PutBack(PutBack { text }))),
    ];
    // a new one belongs into the list above; Undo and Redo are done after each act
    for one in all.iter().filter_map(|(_, one)| one.as_ref()) {
        match one {
            OfCore::Set(_) | OfCore::Restore(_) | OfCore::PutBack(_) | OfCore::Undo(_) | OfCore::Redo(_) => {}
            OfCore::Press(_) => {} // it changes nothing itself; tests/press.rs
        }
    }
    all.into_iter().map(|(name, one)| (name, one.map(What::OfCore))).collect()
}

/// All that stands on the page goes to another one, and leaves a trace there after its Undo; so they are done last.
const TAKES_ALL: [&str; 2] = ["Capture", "MoveNotes"];

/// What an act of the core says itself; the others say it of the act alone, which `acts/tests/each/cost.rs` counts. But the
/// notes of a page go with all there are, and so they come back.
fn reasons(name: &str) -> &'static [(By, &'static str)] {
    let act = name.trim_start_matches("Undo of ").trim_start_matches("Redo of ");
    if TAKES_ALL.contains(&act) {
        return What::MoveNotes(MoveNotes { page: PAGE, to: PAGE }).costs_more();
    }
    if name == "Redo of DeletePage" {
        // each block is asked whether another has written there since; and all of it goes
        return What::DeletePage(DeletePage { page: PAGE, print: page::Print(0), called: None }).costs_more();
    }
    let any = Some(BackupId { of: None, name: String::new() });
    let one = of_core(PAGE, any, None).into_iter().find(|(n, _)| *n == name);
    one.and_then(|(_, what)| what).map_or(&[], |what| what.costs_more())
}

/// Asked for by somebody who then goes: the row that acts is not disturbed.
fn asks<T>(tine: &mut Tine, message: fn(Sender) -> Message, answer: impl Fn(&News) -> Option<T>) -> T {
    let (me, before) = (Row::of(tine).me, tine.heard.len());
    tine.takes(message(me));
    let heard = |t: &Tine| t.heard[before..].iter().find_map(|(to, news)| answer(news).filter(|_| *to == me));
    tine.until(|t| heard(t).is_some());
    tine.takes(Message::Gone { sender: me });
    heard(tine).unwrap()
}
fn last_backup(tine: &mut Tine) -> Option<BackupId> {
    asks(
        tine,
        |sender| Message::Backups { sender },
        |news| match news {
            News::Backups(BackupList::Listed(all)) => {
                Some(all.last().map(|b| BackupId { of: None, name: b.name.clone() }))
            }
            _ => None,
        },
    )
}
/// Another program has deleted a file on which something had been written: its text is kept.
fn kept(tine: &mut Tine) -> Option<KeptId> {
    asks(
        tine,
        |sender| Message::KeptTexts { sender },
        |news| match news {
            News::Kept(all) => Some(all.first().map(|text| text.id)),
            _ => None,
        },
    )
}

/// Each act once, in one life, and after each its Undo: so the page is the same before all of them.
fn costs(round: u64, size: Size) -> Costs {
    let mut made = Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind: Kind::Markdown, count: 0, ids: vec![] };
    let filler = |part: std::ops::Range<usize>| part.map(|i| format!("- {FILLER} {i}\n")).collect::<String>();
    let half = size.blocks / 2;
    let a = format!("{}{}{SOME}{}", filler(0..half), made.page(Kind::Markdown), filler(half..size.blocks));
    let mut files = vec![
        ("pages/a.md".to_owned(), a),
        ("pages/b.md".to_owned(), "- there\n".to_owned()),
        ("journals/2026_08_01.md".to_owned(), String::new()),
        ("pages/gone.md".to_owned(), "- one\n".to_owned()),
        (TEMPLATES.1.to_owned(), TEMPLATES.2.to_owned()),
    ];
    files.extend((0..size.pages).map(|i| (format!("pages/more{i}.md"), "- words\n".to_owned())));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let all = Rc::new(RefCell::new(Costs::new()));
    let found = all.clone();
    lives_with(
        &files,
        |_| {},
        move |tine| {
            tine.until(|t| !t.authority.snapshot().reading);
            passes(tine, 5 * SECOND);
            let (mut row, mut second) = (Row::of(tine), Row::of(tine));
            let those = ["a", "b", "Aug 1st, 2026"].map(|name| page(tine, name).id);
            tine.takes(Message::Listen { sender: row.me, pages: vec![those[0]] });
            // after an Undo the file is still there, so each has a name of its own
            let [free, arranging] = ["free", "arranging"].map(|name| {
                tine.takes(Message::PageOf { sender: row.me, name: name.into() });
                page(tine, name).id
            });
            let mut chance = Chance(0x5851_f42d_4c95_7f2d ^ round);
            let mut tries = |tine: &mut Tine, name: &str, whats: &mut dyn FnMut(&mut Tine) -> Option<What>| {
                // what is refused has met a block for which it does nothing
                let Some((was, looked)) = (0..40).find_map(|_| {
                    let was = tine.authority.text_of(those[0]).unwrap();
                    let what = whats(tine)?;
                    Some((was, does(tine, &mut row, what).ok()?))
                }) else {
                    return;
                };
                let mut found = found.borrow_mut();
                found.insert(name.to_owned(), looked);
                let letter = types(tine, "more1", "x");
                found.insert(format!("a letter elsewhere after {name}"), does(tine, &mut row, letter).unwrap());
                does(tine, &mut row, undo()).unwrap();
                if let Ok(looked) = does(tine, &mut row, undo()) {
                    found.insert(format!("Undo of {name}"), looked);
                    let redo = What::OfCore(OfCore::Redo(UndoWhich::default()));
                    if let Ok(looked) = does(tine, &mut row, redo) {
                        found.insert(format!("Redo of {name}"), looked);
                        does(tine, &mut row, undo()).unwrap();
                    }
                }
                let now = tine.authority.text_of(those[0]).unwrap();
                // a link may lead to the id of a block by then, so no Undo takes it away (16)
                assert_eq!(now == was, name != "GiveId", "after the Undo of {name}: {was}\n----\n{now}");
            };
            let (last, first): (Vec<_>, Vec<_>) = EVERY.iter().copied().partition(|name| TAKES_ALL.contains(name));
            for name in first.into_iter().chain(last).filter(|name| *name != "OfCore") {
                tries(tine, name, &mut |tine| match name {
                    "ArrangeToday" => {
                        let sections = vec!["{{upcoming}}".into()];
                        Some(What::ArrangeToday(ArrangeToday { page: arranging, sections }))
                    }
                    "CreatePage" => Some(What::CreatePage(CreatePage { page: free, was_free: true })),
                    "KeepSearch" => Some(What::KeepSearch(KeepSearch { page: free, search: search().into() })),
                    name => {
                        let graph = graph(tine, those);
                        let mut hand = Hand { g: &graph, chance: &mut chance };
                        (0..40).find_map(|_| hand.does(name)).map(|(what, _)| what)
                    }
                });
            }
            let typed = types(tine, "gone", " now");
            let wish = second.wishes(tine, typed);
            second.until_done(tine, wish);
            passes(tine, 5 * SECOND);
            tine.env.remove("/graph/pages/gone.md".as_ref()).unwrap();
            passes(tine, 15 * SECOND);
            let page = those[0];
            for (name, _) in of_core(page, None, None) {
                tries(tine, name, &mut |tine| {
                    let (backup, text) = (last_backup(tine), kept(tine));
                    of_core(page, backup, text).into_iter().find(|(n, _)| *n == name)?.1
                });
            }
        },
    );
    all.take()
}

/// So much is done at once: so many blocks of a page, or so many pages that link to one.
fn costs_of(many: usize) -> Costs {
    let lines = (0..400).map(|i| format!("- word{i}\n")).collect::<String>();
    let mut files = vec![
        ("pages/a.md".to_owned(), lines),
        ("pages/b.md".to_owned(), "- there\n".to_owned()),
        ("pages/named.md".to_owned(), "- one\n".to_owned()),
        ("pages/more1.md".to_owned(), "- words\n".to_owned()),
    ];
    files.extend((0..many).map(|i| (format!("pages/links{i}.md"), "- to [[named]]\n".to_owned())));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let all = Rc::new(RefCell::new(Costs::new()));
    let found = all.clone();
    lives_with(
        &files,
        |_| {},
        move |tine| {
            tine.until(|t| !t.authority.snapshot().reading);
            passes(tine, 5 * SECOND);
            let mut row = Row::of(tine);
            let [a, b, named] = ["a", "b", "named"].map(|name| page_id(tine, name));
            tine.takes(Message::Listen { sender: row.me, pages: vec![a] });
            let ids: Vec<BlockId> = page(tine, "a").blocks().map(|b| b.id).collect();
            let blocks = ids[100..100 + many].to_vec();
            let there = page(tine, "b").blocks().next().unwrap().id;
            let seen = {
                let (graph, mut chance) = (graph(tine, [a, b, b]), Chance(1));
                Hand { g: &graph, chance: &mut chance }.seen(&blocks)
            };
            let text = (0..many).map(|i| format!("- new{i}\n")).collect::<String>();
            let (to, at) = (
                Place { page: b, under: None, after: Some(there) },
                PasteAt::Spot(Spot { page: b, block: there, behind: None }),
            );
            let heading = Some(Heading::Level(2));
            let words = |block: &BlockId| {
                let on = page(tine, "a");
                let own = on.block(*block).unwrap();
                Letters { page: a, block: *block, runs: own.letters(0..own.text().len()) }
            };
            let parts = blocks.iter().map(words).collect();
            let acts = [
                ("Cut", What::Cut(Cut { page: a, blocks: seen.clone(), unseen: false })),
                ("Delete", What::Delete(Delete { page: a, blocks: seen, unseen: false })),
                ("Indent", What::Indent(Indent { page: a, blocks: blocks.clone() })),
                ("Move", What::Move(Move { page: a, blocks: blocks.clone(), to })),
                ("Duplicate", What::Duplicate(Duplicate { page: a, blocks: blocks.clone(), below: true })),
                ("SetHeading", What::SetHeading(SetHeading { page: a, blocks, heading })),
                ("Replace", What::Replace(Replace { parts, text: "other".into() })),
                ("Paste", What::Paste(Paste { at, text, instead_of: None, clip: None, is_plain: false })),
                (
                    "RenamePage",
                    What::RenamePage(RenamePage {
                        page: named,
                        name: "New".into(),
                        is_sure: true,
                        into: vec![],
                        takes_alias: false,
                        had: None,
                    }),
                ),
            ];
            for (name, what) in acts {
                let mut found = found.borrow_mut();
                found.insert(name.to_owned(), does(tine, &mut row, what).unwrap());
                let letter = types(tine, "more1", "x");
                found.insert(format!("a letter elsewhere after {name}"), does(tine, &mut row, letter).unwrap());
                does(tine, &mut row, undo()).unwrap();
                found.insert(format!("Undo of {name}"), does(tine, &mut row, undo()).unwrap());
                let redo = What::OfCore(OfCore::Redo(UndoWhich::default()));
                found.insert(format!("Redo of {name}"), does(tine, &mut row, redo).unwrap());
                does(tine, &mut row, undo()).unwrap();
            }
        },
    );
    all.take()
}
fn page_id(tine: &Tine, name: &str) -> PageId {
    page(tine, name).id
}

/// Not a hundred times. And whatever was done, a letter elsewhere costs what it costs.
fn ten_times_as_much_costs_ten_times() {
    let (few, many) = (costs_of(10), costs_of(100));
    let mut faults = BTreeMap::new();
    for (name, few) in &few {
        let many = &many[name];
        println!("{name}: {few:?}, {many:?}");
        // what is written into a block, or moves it, asks where it is; and what comes under another parent passes those that
        // came there before it (`acts/tests/each/cost.rs`): short ways, 100 blocks pass 150,000
        let passes = if name.contains("Indent") || name.contains("Move") { 100 * 100 * 20 } else { 0 };
        let is_elsewhere = name.starts_with("a letter elsewhere");
        let times = if is_elsewhere { 1 } else { 12 };
        if many.searches > times * few.searches || many.blocks > times * few.blocks + passes || many.pages > few.pages {
            faults.insert(name, format!("{few:?} became {many:?}"));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// nextest asks a program for its tests, and once more for the ignored ones. Counted in a debug build only.
fn main() {
    const NAME: &str = "whole_take";
    let asked: Vec<String> = std::env::args().skip(1).collect();
    let is = |word: &str| asked.iter().any(|a| a == word);
    if is("--list") {
        if cfg!(debug_assertions) && !is("--ignored") {
            println!("{NAME}: test");
        }
        return;
    }
    if !cfg!(debug_assertions) || asked.iter().any(|a| !a.starts_with('-') && !NAME.contains(&**a)) {
        return;
    }
    ten_times_as_much_costs_ten_times();
    let known: RefCell<BTreeMap<(u64, usize, usize), Costs>> = RefCell::default();
    let small = |round| known.borrow_mut().entry((round, 40, 50)).or_insert_with(|| costs(round, SMALL)).clone();
    let names: BTreeSet<String> = (1..=ROUNDS).flat_map(|round| small(round).into_keys()).collect();
    let of_core = of_core(PAGE, None, None).into_iter().map(|(name, _)| name);
    let all = EVERY.iter().copied().filter(|name| *name != "OfCore").chain(of_core);
    let never: Vec<_> = all.filter(|name| !names.contains(*name)).collect();
    assert!(never.is_empty(), "never done: {never:?}");
    cost_what_they_change(names.iter().map(String::as_str), |name, round, size| {
        if round > ROUNDS {
            return None;
        }
        let mut known = known.borrow_mut();
        let all = known.entry((round, size.blocks, size.pages)).or_insert_with(|| costs(round, size));
        let looked = *all.get(name)?;
        println!("{round} {size:?} {name}: {looked:?}");
        let counts = vec![
            Count { of: "blocks looked at", is: looked.blocks, slack: 100 + THROUGH * size.blocks },
            Count { of: "times through a page", is: looked.searches, slack: 2 },
            Count { of: "pages looked at", is: looked.pages, slack: 0 },
        ];
        Some(Tried { counts, reasons: reasons(name) })
    });
}
