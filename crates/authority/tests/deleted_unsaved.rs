//! Words that have come into no file yet when their page is deleted, and another program's text stands in the file by then: the
//! deletion takes that into the trash, and the words are to be found again all the same (D3, chapter 12).
use authority::{Closed, DeletePage, Message, News, Spot, Type, What};
use page::print_of_page;
use rules::BlockId;
use sim_world::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

/// All that can be found again: in a file of the graph, in its trash, or among the kept texts.
fn can_be_found(tine: &mut Tine, row: &Row) -> String {
    let before = tine.heard.len();
    tine.takes(Message::KeptTexts { sender: row.me });
    let kept = |t: &Tine| {
        t.heard[before..].iter().rev().find_map(|(_, news)| match news {
            News::Kept(texts) => Some(texts.iter().map(|t| t.text.clone()).collect::<Vec<_>>().join("\n")),
            _ => None,
        })
    };
    tine.until(|t| kept(t).is_some());
    let files = tine.env.files("/graph").into_iter().filter(|file| !file.contains(".tine-tmp"));
    files.filter_map(|file| tine.env.text(&file)).chain(kept(tine)).collect::<Vec<_>>().join("\n")
}

fn does(tine: &mut Tine, row: &mut Row, what: What) -> bool {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish) == ["done"]
}

fn writes(tine: &mut Tine, row: &mut Row, words: &str) -> bool {
    let page = page(tine, "a");
    let (block, behind) = match page.blocks().last() {
        Some(last) => (last.id, last.behind(last.text().len())),
        None => (BlockId(row.stamps.one()), None),
    };
    let spot = Spot { page: page.id, block, behind };
    does(tine, row, What::Type(Type { spot, text: words.into(), instead_of: None }))
}

fn deletes(tine: &mut Tine, row: &mut Row) -> bool {
    let page = page(tine, "a");
    does(tine, row, What::DeletePage(DeletePage { page: page.id, print: print_of_page(&page), called: None }))
}

#[test]
fn another_program_writes_before_either_is_saved() {
    for is_begun_anew in [true, false] {
        for pause in [0, 200, 400, 600, 800, 1000] {
            lives(move |tine| {
                let mut row = Row::of(tine);
                assert!(writes(tine, &mut row, " mine") && deletes(tine, &mut row));
                assert!(!is_begun_anew || writes(tine, &mut row, "brandnew"));
                passes(tine, Duration::from_millis(pause));
                tine.env.put("/graph/pages/a.md", "- one\n- two\n- his\n");
                passes(tine, Duration::from_secs(40));
                let found = can_be_found(tine, &row);
                for word in ["one", "two", "mine", "his"].into_iter().chain(is_begun_anew.then_some("brandnew")) {
                    assert!(
                        found.contains(word),
                        "{word} can't be found, anew {is_begun_anew}, after {pause}: {found:?}"
                    );
                }
                closes(tine);
            });
        }
    }
}

/// Its folder couldn't be listed, so the page seemed to have no file.
#[test]
fn what_is_deleted_before_its_file_was_seen_can_be_found_again() {
    for is_begun_anew in [true, false] {
        let met = Rc::new(Cell::new(0));
        let run = |sim: &mut Sim| {
            let env = sim.env();
            let drive = Settings { faults: vec![Fault::Denied], ..Settings::ext4() };
            env.mount("/graph", drive).map_err(|e| e.to_string())?;
            env.put("/graph/pages/a.md", "- one\n- two\n");
            sim.limits = Limits { faults: 1, in_turn: true, steps: 200_000, ..sim.limits };
            let met = met.clone();
            sim.program("tine", move |env| {
                let Some(mut tine) = Tine::open(env) else { return };
                let mut row = Row::of(&mut tine);
                tine.takes(Message::PageOf { sender: row.me, name: "a".into() });
                let is_there = |t: &Tine| t.authority.snapshot().pages.iter().any(|p| p.name == "a");
                tine.until(is_there);
                let is_unseen = page(&tine, "a").file.is_none();
                let mut said = vec![];
                if writes(&mut tine, &mut row, "mine") {
                    said.push("mine");
                    if deletes(&mut tine, &mut row) && is_begun_anew && writes(&mut tine, &mut row, "brandnew") {
                        said.push("brandnew");
                    }
                }
                passes(&mut tine, Duration::from_secs(90));
                let found = can_be_found(&mut tine, &row);
                said.extend(["one", "two"]);
                let lost: Vec<_> = said.iter().filter(|word| !found.contains(**word)).collect();
                assert!(lost.is_empty(), "{lost:?} can't be found, file unseen: {is_unseen}, in {found:?}");
                met.set(met.get() + usize::from(is_unseen && found.contains("mine")));
                tine.takes(Message::Close { patience: Duration::from_secs(3600) });
                tine.until(|t| t.closed.is_some());
                assert_eq!(tine.closed, Some(Closed::Saved));
            });
            sim.run()
        };
        let searched = every(&run, 1, 3000);
        println!("anew {is_begun_anew}: {} runs, all: {}, unseen in {}", searched.runs, searched.complete, met.get());
        if let Some(failure) = searched.failure {
            panic!("anew {is_begun_anew}: {failure}");
        }
        assert!(met.get() > 0, "its file was seen at once in every run");
    }
}

/// The same, and then Tine is killed: what its log has of such words is not forgotten by the next start.
#[test]
fn what_was_deleted_so_can_be_found_after_a_kill() {
    for is_begun_anew in [true, false] {
        let met = Rc::new(Cell::new(0));
        let run = |sim: &mut Sim| {
            let env = sim.env();
            let drive = Settings { faults: vec![Fault::Denied], ..Settings::ext4() };
            env.mount("/graph", drive).map_err(|e| e.to_string())?;
            env.put("/graph/pages/a.md", "- one\n- two\n");
            sim.limits = Limits { faults: 1, kills: 1, in_turn: true, steps: 200_000, ..sim.limits };
            let (met, is_logged) = (met.clone(), Rc::new(Cell::new(false)));
            sim.program("tine", move |env| {
                let Some(mut tine) = Tine::open(env) else { return };
                let mut row = Row::of(&mut tine);
                tine.takes(Message::PageOf { sender: row.me, name: "a".into() });
                let is_next_life = is_logged.get();
                if !is_next_life {
                    tine.until(|t| t.authority.snapshot().pages.iter().any(|p| p.name == "a"));
                    if page(&tine, "a").file.is_some()
                        || !writes(&mut tine, &mut row, "mine")
                        || !deletes(&mut tine, &mut row)
                        || is_begun_anew && !writes(&mut tine, &mut row, "brandnew")
                    {
                        return;
                    }
                    passes(&mut tine, Duration::from_millis(500)); // in the log by now, and in no file yet
                    is_logged.set(true);
                }
                passes(&mut tine, Duration::from_secs(90));
                let found = can_be_found(&mut tine, &row);
                let all = ["one", "two", "mine"].into_iter().chain(is_begun_anew.then_some("brandnew"));
                let lost: Vec<_> = all.filter(|word| !found.contains(word)).collect();
                assert!(lost.is_empty(), "{lost:?} can't be found, next life: {is_next_life}, in {found:?}");
                met.set(met.get() + usize::from(is_next_life));
            });
            sim.run()
        };
        let searched = every(&run, 2, 1000);
        println!("anew {is_begun_anew}: {} runs, all: {}, killed in {}", searched.runs, searched.complete, met.get());
        if let Some(failure) = searched.failure {
            panic!("anew {is_begun_anew}: {failure}");
        }
        assert!(met.get() > 0, "it was never killed behind that");
    }
}
