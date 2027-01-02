//! What one types in the box for captures stays until it is in the notes, and is there once (15; S055, S125).
use authority::{Add, Capture, KeptText, Message, News, PageId, SLIP, Told, What};
use page::{Day, Moment};
use sim_world::*;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const TODAY: &str = "/graph/journals/2026_03_02.md";
const SECOND: Duration = Duration::from_secs(1);

/// The page of the box, as a window gets it.
fn opens(tine: &mut Tine, row: &Row) -> PageId {
    let since = tine.heard.len();
    tine.takes(Message::PageOf { sender: row.me, name: SLIP.into() });
    let named = |t: &Tine| {
        t.heard[since..].iter().find_map(|(_, news)| match news {
            News::Named { name, page } if name == SLIP => Some(*page),
            _ => None,
        })
    };
    tine.until(|t| named(t).is_some());
    let page = named(tine).unwrap();
    tine.takes(Message::Listen { sender: row.me, pages: vec![page] });
    page
}
fn says(tine: &Tine, slip: PageId) -> String {
    tine.authority.text_of(slip).unwrap()
}
fn does(tine: &mut Tine, row: &mut Row, what: What) -> String {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish).pop().unwrap()
}
fn types_in(tine: &mut Tine, row: &mut Row, slip: PageId, text: &str) {
    let what = What::Add(Add { page: slip, place: None, text: text.into(), author: None, sent: None });
    assert_eq!(does(tine, row, what), "done");
}
fn files(slip: PageId, to: &str) -> What {
    What::Capture(Capture { page: slip, to: to.into() })
}
/// What stands in the field for a page, and where it goes else.
fn field(tine: &mut Tine, row: &Row, to: Option<&str>) -> (String, String) {
    let since = tine.heard.len();
    tine.takes(Message::Slip { sender: row.me, to: to.map(str::to_owned) });
    let news = tine.heard[since..].iter();
    let mut said =
        news.filter_map(|(_, n)| if let News::Slip { to, goes_to } = n { Some((to, goes_to)) } else { None });
    let (to, goes_to) = said.next_back().unwrap();
    (to.clone(), goes_to.clone())
}
fn kept(tine: &mut Tine, row: &Row) -> Vec<KeptText> {
    let since = tine.heard.len();
    tine.takes(Message::KeptTexts { sender: row.me });
    let last = |t: &Tine| {
        let mut news = t.heard[since..].iter().rev();
        news.find_map(|(_, news)| if let News::Kept(texts) = news { Some(texts.clone()) } else { None })
    };
    tine.until(|t| last(t).is_some());
    last(tine).unwrap()
}

/// The lives of Tine one after the other; each ends as if it were killed.
fn lives(files: &[(&str, &str)], lives: Vec<fn(&mut Tine)>) -> Vec<Option<String>> {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        files.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.limits.steps = 2_000_000;
        let lives = lives.clone();
        sim.program("tine", move |env| {
            for life in &lives {
                let mut tine = Tine::open(env).unwrap();
                life(&mut tine);
                drop(tine);
                env.sleep(SECOND);
            }
        });
        sim.run()?;
        *AFTER.lock().unwrap() = vec![env.text(TODAY), env.text("/graph/pages/Shopping.md")];
        Ok(())
    };
    static AFTER: std::sync::Mutex<Vec<Option<String>>> = std::sync::Mutex::new(vec![]);
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
    AFTER.lock().unwrap().clone()
}

/// With the name of the page, and in no list and no answer meanwhile.
#[test]
fn it_stands_there_again_after_a_start_until_it_is_filed() {
    let after = lives(
        &[],
        vec![
            |tine| {
                let mut row = Row::of(tine);
                let slip = opens(tine, &row);
                types_in(tine, &mut row, slip, "milk");
                assert_eq!(field(tine, &row, Some("Shopping")), ("Shopping".into(), "Mar 2nd, 2026".into()));
                passes(tine, 3 * SECOND);
            },
            |tine| {
                let mut row = Row::of(tine);
                let slip = opens(tine, &row);
                assert_eq!((says(tine, slip), field(tine, &row, None).0), ("- milk\n".into(), "Shopping".into()));
                tine.until(|t| t.page().is_some());
                assert!(tine.authority.snapshot().pages.iter().all(|p| p.name != SLIP));
                assert!(kept(tine, &row).is_empty());
                types_in(tine, &mut row, slip, "bread");
                assert_eq!(does(tine, &mut row, files(slip, "Shopping")), "done");
                assert_eq!((says(tine, slip), field(tine, &row, None).0), (String::new(), String::new()));
                assert!(tine.heard.iter().any(|(_, n)| matches!(n, News::Accepted(a)
                    if matches!(a.told.as_slice(), [Told::Captured { name, .. }] if name == "Shopping"))));
                passes(tine, 2 * SECOND);
                assert_eq!(tine.env.text("/graph/pages/Shopping.md").as_deref(), Some("- milk\n- bread\n"));
            },
            |tine| {
                let row = Row::of(tine);
                let slip = opens(tine, &row);
                assert_eq!((says(tine, slip), kept(tine, &row).len()), (String::new(), 0));
                closes(tine);
            },
        ],
    );
    assert_eq!(after, [None, Some("- milk\n- bread\n".into())]);
}

/// It goes in when all is read, and what is typed meanwhile is the next one.
#[test]
fn filed_while_the_graph_is_read_it_waits_without_a_word() {
    let after = lives(
        &[("pages/Shop.md", "alias:: Shopping\n\n- there\n"), ("pages/Far.md", "- far\n")],
        vec![|tine| {
            tine.hangs = Some(("Far", 5 * SECOND));
            let mut row = Row::of(tine);
            let slip = opens(tine, &row);
            types_in(tine, &mut row, slip, "milk");
            let filed = row.wishes(tine, files(slip, "Shopping"));
            passes(tine, SECOND);
            assert!(row.answers(tine, filed).is_empty(), "nobody knows yet whether there is such a page");
            row.until_done(tine, filed);
            assert_eq!(row.answers(tine, filed), ["done"]);
            assert_eq!(text(tine, "Shop"), "alias:: Shopping\n\n- there\n- milk\n");
            closes(tine);
        }],
    );
    assert_eq!(after, [None, None]);
}

/// He ends Tine before all is read: it is called off, and stands in the box the next time.
#[test]
fn a_filing_that_waits_does_not_hold_up_the_end() {
    let after = lives(
        &[("pages/Far.md", "- far\n")],
        vec![
            |tine| {
                tine.hangs = Some(("Far", 60 * SECOND));
                let mut row = Row::of(tine);
                let slip = opens(tine, &row);
                types_in(tine, &mut row, slip, "milk");
                row.wishes(tine, files(slip, "Shopping"));
                passes(tine, SECOND);
                closes(tine);
                assert!(tine.env.elapsed() < 10 * SECOND);
            },
            |tine| {
                let row = Row::of(tine);
                let slip = opens(tine, &row);
                assert_eq!(says(tine, slip), "- milk\n");
                closes(tine);
            },
        ],
    );
    assert_eq!(after, [None, None]);
}

/// One Undo, seen from where he looks.
#[test]
fn undo_takes_it_back_into_the_box_and_only_from_there() {
    let after = lives(
        &[("journals/2026_03_02.md", "- there\n")],
        vec![
            |tine| {
                tine.until(|t| t.page().is_some());
                let (mut row, mut main) = (Row::of(tine), Row::of(tine));
                let slip = opens(tine, &row);
                let a = page(tine, "a").id;
                tine.takes(Message::Listen { sender: main.me, pages: vec![a] });
                let on_a = types(tine, "a", " more");
                assert_eq!(does(tine, &mut main, on_a), "done");
                types_in(tine, &mut row, slip, "milk");
                assert_eq!(does(tine, &mut row, files(slip, "")), "done");
                passes(tine, 5 * SECOND);
                // in the other window it is the word typed there that goes
                assert_eq!(does(tine, &mut main, undo()), "done");
                assert_eq!((text(tine, "a"), says(tine, slip)), ("- one\n".into(), String::new()));
                assert_eq!(does(tine, &mut row, undo()), "done");
                assert_eq!((text(tine, "Mar 2nd, 2026"), says(tine, slip)), ("- there\n".into(), "- milk\n".into()));
                passes(tine, 5 * SECOND);
                assert_eq!(tine.env.text(TODAY).as_deref(), Some("- there\n"));
            },
            |tine| {
                let row = Row::of(tine);
                let slip = opens(tine, &row);
                assert_eq!(says(tine, slip), "- milk\n");
                closes(tine);
            },
        ],
    );
    assert_eq!(after[0].as_deref(), Some("- there\n"));
}

/// Midnight passes while it waits for the template of the day: it was wished for on the 2nd.
#[test]
fn it_goes_to_the_day_on_which_he_filed_it() {
    fn clock(since: Duration) -> Moment {
        let is_over = since > 3 * SECOND;
        let day = Day::new(2026, 3, if is_over { 3 } else { 2 }).unwrap();
        Moment { day, hour: if is_over { 0 } else { 23 }, minute: 0, second: 0 }
    }
    let after = lives(
        &[
            ("pages/Far.md", "- far\n"),
            ("logseq/config.edn", "{:default-templates {:journals \"daily\"}}\n"),
            ("pages/T.md", "- Day\n  template:: Daily\n  template-including-parent:: false\n\t- Morning\n"),
        ],
        vec![|tine| {
            tine.clock = clock;
            tine.takes(Message::Begun(vec![]));
            tine.hangs = Some(("Far", 10 * SECOND));
            let mut row = Row::of(tine);
            let slip = opens(tine, &row);
            types_in(tine, &mut row, slip, "milk");
            let filed = row.wishes(tine, files(slip, ""));
            row.until_done(tine, filed);
            assert!(tine.env.elapsed() > 3 * SECOND);
            closes(tine);
        }],
    );
    assert_eq!(after[0].as_deref(), Some("- milk\n"));
}

#[test]
fn the_history_is_emptied_and_it_stays() {
    lives(
        &[],
        vec![
            |tine| {
                tine.until(|t| t.page().is_some());
                let mut row = Row::of(tine);
                let slip = opens(tine, &row);
                types_in(tine, &mut row, slip, "milk");
                passes(tine, 3 * SECOND);
                tine.takes(Message::Empty { sender: row.me, page: None });
                passes(tine, 5 * SECOND);
            },
            |tine| {
                let row = Row::of(tine);
                let slip = opens(tine, &row);
                assert_eq!(says(tine, slip), "- milk\n");
            },
        ],
    );
}

/// Whenever Tine is killed or the power fails: what was safe is in the box or in the notes, in one of them and once.
#[test]
fn killed_anywhere_it_is_in_the_box_or_in_the_notes() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        sim.program("tine", move |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| t.page().is_some());
            let mut row = Row::of(&mut tine);
            let slip = opens(&mut tine, &row);
            if env.life() == 0 {
                types_in(&mut tine, &mut row, slip, "milk");
                passes(&mut tine, 3 * SECOND);
                env.put("/home/safe", "");
                let wish = row.wishes(&mut tine, files(slip, ""));
                row.until_done(&mut tine, wish);
                types_in(&mut tine, &mut row, slip, "bread");
                passes(&mut tine, 3 * SECOND);
                env.put("/home/over", "");
            } else {
                passes(&mut tine, 3 * SECOND); // what the log owes the files is carried out
                let file = env.text(TODAY).unwrap_or_default();
                env.put("/home/found", &format!("{}{file}", says(&tine, slip)));
            }
            closes(&mut tine);
        });
        sim.limits = Limits {
            in_turn: true,
            kills: 1,
            power_losses: 1,
            faults: 0,
            clock_jumps: 0,
            laggards: false,
            steps: 60_000,
        };
        sim.run()?;
        let Some(found) = env.text("/home/found") else { return Ok(()) };
        let has = |sign: &str| env.text(sign).is_some();
        let times = |word: &str| found.matches(word).count();
        let is_safe = |word: &str, sign: &str| times(word) == 1 || times(word) == 0 && !has(sign);
        if is_safe("milk", "/home/safe") && is_safe("bread", "/home/over") {
            Ok(())
        } else {
            Err(format!("found: {found:?}"))
        }
    };
    let searched = every(&run, 1, 2000);
    println!("{} runs, all: {}", searched.runs, searched.complete);
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}
