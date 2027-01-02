//! An Undo says that references lead nowhere now only if they do (chapter 04).
use authority::{Clip, Cut, Join, Message, News, OfCore, Page, Paste, PasteAt, Seen, Told, UndoWhich, What};
use page::{Kind, print_of};
use sim_world::{Clock, Settings, Sim, every};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const ID: &str = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";

fn told(tine: &Tine) -> Vec<Told> {
    let news =
        tine.heard.iter().filter_map(|(_, n)| if let News::Accepted(a) = n { Some(a.told.clone()) } else { None });
    let is_of_links = |t: &Told| matches!(t, Told::LinksLeadNowhere { .. } | Told::LinksMayLeadNowhere);
    news.flatten().filter(is_of_links).collect()
}
fn does(tine: &mut Tine, row: &mut Row, what: authority::What) {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    assert_eq!(row.answers(tine, wish), ["done"]);
}

#[test]
fn the_undo_of_a_join_breaks_nothing() {
    let (a, b) = (format!("- up\n- low\n  id:: {ID}\n"), format!("- see (({ID}))\n"));
    let was = a.clone();
    lives_with(
        &[("pages/a.md", &a), ("pages/b.md", &b)],
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            let page = page(tine, "a");
            let [upper, lower] = page.blocks().map(|b| b.id).collect::<Vec<_>>()[..] else { panic!() };
            does(tine, &mut row, authority::What::Join(Join { page: page.id, upper: Some(upper), lower }));
            does(tine, &mut row, undo());
            tine.until(|t| t.env.text("/graph/pages/a.md").is_some_and(|text| text == was));
            assert_eq!(told(tine), []);
        },
    );
}

/// Undo after "Copy block ref" takes back what was done before it.
#[test]
fn an_id_that_was_given_stays_whatever_is_taken_back() {
    let b = format!("- see (({ID}))\n");
    lives_with(
        &[("pages/a.md", "- low\n- last\n"), ("pages/b.md", &b)],
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            let typed = types(tine, "a", " more");
            does(tine, &mut row, typed);
            let page = page(tine, "a");
            let ids = page.blocks().map(|b| b.id).zip([ID, "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40002"]);
            let ids = ids.map(|(block, id)| (block, id.into())).collect();
            does(tine, &mut row, authority::What::GiveId(authority::GiveId { page: page.id, ids }));
            does(tine, &mut row, undo());
            let after = format!("- low\n  id:: {ID}\n- last\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40002\n");
            tine.until(|t| t.env.text("/graph/pages/a.md").as_ref() == Some(&after));
            does(tine, &mut row, What::OfCore(OfCore::Redo(UndoWhich::default())));
            tine.until(|t| {
                t.env.text("/graph/pages/a.md").is_some_and(|text| text.contains(" more") && text.contains(ID))
            });
            assert_eq!(told(tine), []);
        },
    );
}

const LOW: &str = "- up\n- low\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n";
const SEES: &str = "- see ((6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001))\n";

fn cuts_low(tine: &mut Tine, row: &mut Row) -> (Page, What) {
    let page = page(tine, "a");
    let low = page.blocks().last().unwrap();
    let blocks = vec![Seen { block: low.id, print: print_of(low, Kind::Markdown) }];
    tine.takes(Message::Copied);
    does(tine, row, What::Cut(Cut { page: page.id, blocks, unseen: false }));
    let at = PasteAt::Blocks { page: page.id, blocks: vec![page.blocks().next().unwrap().id] };
    let clip = Some(Clip { page: page.id, blocks: vec![low.id], is_mine: true });
    let paste = What::Paste(Paste { at, text: "- low\n".into(), instead_of: None, clip, is_plain: false });
    (Page::clone(&page), paste)
}
fn nowhere() -> Told {
    Told::LinksLeadNowhere { links: 1, ids: vec![ID.into()] }
}
fn last_step(tine: &Tine) -> Option<authority::Step> {
    tine.heard.iter().rev().find_map(|(_, n)| if let News::Accepted(a) = n { Some(a.because_of) } else { None })?
}

#[test]
fn a_cut_breaks_them_when_something_else_is_copied() {
    lives_with(
        &[("pages/a.md", LOW), ("pages/b.md", SEES)],
        |_| {},
        |tine| {
            let (mut row, _other) = (Row::of(tine), Row::of(tine));
            cuts_low(tine, &mut row);
            assert_eq!(told(tine), [], "it waits for the paste");
            tine.takes(Message::Copied);
            assert_eq!(told(tine), [nowhere(), nowhere()], "each window hears it, wherever he copied");
            tine.takes(Message::Copied);
            assert_eq!(told(tine).len(), 2, "once");
            let step = last_step(tine);
            assert!(step.is_some());
            does(tine, &mut row, What::OfCore(OfCore::Undo(UndoWhich { page: None, step })));
            tine.until(|t| t.env.text("/graph/pages/a.md").is_some_and(|text| text == LOW));
            does(tine, &mut row, What::OfCore(OfCore::Redo(UndoWhich::default())));
            assert_eq!(told(tine).len(), 3, "done again, it waits for nothing");
        },
    );
}

#[test]
fn what_was_pasted_is_not_broken_by_the_next_copy() {
    lives_with(
        &[("pages/a.md", LOW), ("pages/b.md", SEES)],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let (_, paste) = cuts_low(tine, &mut row);
            does(tine, &mut row, paste);
            tine.takes(Message::Copied);
            assert_eq!(told(tine), []);
        },
    );
}

#[test]
fn a_cut_that_is_done_again_waits_while_it_is_on_the_clipboard() {
    lives_with(
        &[("pages/a.md", LOW), ("pages/b.md", SEES)],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            cuts_low(tine, &mut row);
            does(tine, &mut row, undo());
            does(tine, &mut row, What::OfCore(OfCore::Redo(UndoWhich::default())));
            assert_eq!(told(tine), []);
            tine.takes(Message::Copied);
            assert_eq!(told(tine), [nowhere()]);
        },
    );
}

#[test]
fn the_next_start_says_what_a_cut_has_left() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", LOW);
        env.put("/graph/pages/b.md", SEES);
        sim.limits.steps = 2_000_000;
        sim.program("tine", |env| {
            for life in 0..2 {
                let mut tine = Tine::open(env).unwrap();
                tine.until(|t| !t.authority.snapshot().reading);
                let mut row = Row::of(&mut tine);
                passes(&mut tine, Duration::from_secs(5));
                if life == 0 {
                    cuts_low(&mut tine, &mut row);
                }
                let wanted = if life == 0 { vec![] } else { vec![nowhere()] };
                assert_eq!(told(&tine), wanted, "life {life}");
                closes(&mut tine);
                drop(tine);
                env.sleep(Duration::from_secs(1));
            }
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}
