//! The authority over the real store in the simulated world: killed at every call, beside other programs.
//!
//! `TIMES=20` makes twenty times as many runs.
use authority::{
    Add, Answered, Clip, Closed, Cut, Message, News, OfCore, Paste, PasteAt, Reason, Rewrite, Seen, Sender, Spot,
    UndoWhich, What, Who,
};
use page::{Answer, ReadOnly};
use sim_world::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use store::Sizes;
use world::{SIZES, Tine};

mod world;

const PAGE: &str = "/graph/pages/a.md";
const NOTHING: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 20_000 };

/// What somebody who commands remembers, whatever becomes of Tine.
#[derive(Default)]
struct Commander {
    /// The words he has asked for, and as whom.
    asked: Vec<(&'static str, Option<Sender>)>,
    ends: usize,
}

type Shared = Rc<RefCell<Commander>>;

/// Asks for each word, one right after the other. After a crash he asks what became of the last ones, and once more for
/// those of which nobody knows.
fn commanded(words: &'static [&'static str], commander: Shared) -> impl Fn(&Env) + 'static {
    move |env| {
        let Some(mut tine) = Tine::open(env) else { return };
        tine.until(|t| t.page().is_some());
        for (i, word) in words.iter().enumerate() {
            let before = commander.borrow().asked.get(i).and_then(|a| a.1);
            let is_done = |t: &Tine, sender| matches!(t.authority.answered(sender, 1), Some(Answered::Accepted(_)));
            if before.is_some_and(|sender| is_done(&tine, sender)) {
                continue;
            }
            if before.is_none() {
                commander.borrow_mut().asked.push((word, None));
            }
            let sender = tine.asks_for(word);
            commander.borrow_mut().asked[i].1 = Some(sender);
            tine.until(|t| is_done(t, sender));
        }
        tine.takes(Message::Close { patience: Duration::from_secs(3600) });
        tine.until(|t| t.closed.is_some());
        assert_eq!(tine.closed, Some(Closed::Saved));
        drop(tine);
        // closed right after a start, Tine has not looked yet at what it had swapped out before a crash: the next start does
        if !env.files("/graph/logseq/.tine-tmp").is_empty() {
            env.sleep(Duration::from_secs(1));
            let Some(mut tine) = Tine::open(env) else { return };
            let end = env.elapsed() + Duration::from_secs(20);
            tine.until(|t| t.env.elapsed() >= end);
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
            assert_eq!(tine.closed, Some(Closed::Saved));
        }
        commander.borrow_mut().ends += 1;
    }
}

#[derive(Clone, Copy)]
struct Case {
    words: &'static [&'static str],
    others: fn(&mut Sim),
    limits: Limits,
    /// What has to stand in the file once, whoever wrote it.
    wanted: &'static [&'static str],
}

impl Case {
    fn run(&self, sim: &mut Sim) -> Result<(), String> {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- start\n");
        let commander = Shared::default();
        sim.program("tine", commanded(self.words, commander.clone()));
        (self.others)(sim);
        sim.limits = Limits { in_turn: sim.limits.in_turn, ..self.limits };
        sim.run()?;
        if commander.borrow().ends == 0 {
            return Err("no life came to its end".into());
        }
        let text = env.text(PAGE).unwrap_or_default();
        match self.wanted.iter().chain(self.words).find(|w| text.matches(**w).count() != 1) {
            Some(word) => Err(format!("{word} does not stand there once: {text:?}")),
            None => Ok(()),
        }
    }

    fn try_all(&self) {
        tries(&|sim: &mut Sim| self.run(sim));
    }
}

fn tries(run: &dyn Fn(&mut Sim) -> Result<(), String>) {
    let times = std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1);
    for in_turn in [true, false] {
        let run = |sim: &mut Sim| {
            sim.limits.in_turn = in_turn;
            run(sim)
        };
        let searched = every(&run, 2, 1500 * times);
        println!("in turn {in_turn}: {} runs, all: {}", searched.runs, searched.complete);
        if let Some(failure) = searched.failure {
            panic!("{failure}");
        }
    }
    if let Some(failure) = by_chance(&run, 0..(500 * times) as u64) {
        panic!("by chance: {failure}");
    }
}

fn nobody(_: &mut Sim) {}

fn agent(sim: &mut Sim) {
    sim.other("agent", |env| {
        env.sleep(Duration::from_millis(400 + 100 * env.choose(16) as u64));
        env.edit(PAGE, |text| format!("{text}- theirs\n"));
    });
}

/// Two words made of one, the other's while ours was not in the file yet: both are read, and none that nobody wrote (S032).
#[test]
fn the_same_word_is_changed_by_both() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- v1\n");
        sim.program("tine", |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| t.page().is_some());
            if env.life() == 0 {
                let page = tine.page().unwrap();
                let block = tine.authority.snapshot().pages.get(page).unwrap().blocks().next().unwrap().id;
                let what = What::Rewrite(Rewrite { page, block, text: "v2".into(), author: None });
                let sender = tine.asks(what);
                tine.until(|t| t.authority.answered(sender, 1).is_some());
            }
            tine.env.sleep(Duration::from_secs(20));
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
        });
        sim.other("agent", |env| {
            env.sleep(Duration::from_millis(100 + 100 * env.choose(16) as u64));
            env.edit(PAGE, |_| "- v3\n".into());
        });
        sim.limits = Limits { kills: 1, in_turn: sim.limits.in_turn, ..NOTHING };
        sim.run()?;
        let text = env.text(PAGE).unwrap_or_default();
        let is_known = ["- v1\n", "- v2\n", "- v3\n", "- v2\n- v3\n"].contains(&text.as_str());
        if is_known { Ok(()) } else { Err(format!("the page is {text:?}")) }
    };
    tries(&run);
}

/// Another program that never has our words, and never the same text twice: after five rounds it is left alone, until
/// somebody writes here again (D13).
#[test]
fn a_page_comes_to_rest() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- start\n");
        sim.program("tine", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let has = |word: &'static str| move |t: &Tine| t.env.text(PAGE).unwrap().contains(word);
            for &word in &COMMANDS[..2] {
                let almost = word.chars().skip(1).collect::<String>();
                tine.asks_for(word);
                tine.until(has(word));
                for round in 1..=5 {
                    env.put(PAGE, &format!("- start\n- {round} beside {almost}\n"));
                    tine.until(has(word));
                }
                let his = format!("- start\n- the last beside {almost}\n");
                env.put(PAGE, &his);
                let kept = tine.authority.standing().kept_texts;
                let until = env.elapsed() + Duration::from_secs(60);
                tine.until(|t| t.env.elapsed() > until);
                assert_eq!(env.text(PAGE).unwrap(), his);
                assert!(tine.authority.standing().kept_texts > kept);
            }
        });
        sim.limits = Limits { in_turn: sim.limits.in_turn, ..NOTHING };
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// A fault of ours costs the page of that file and not the graph, until the file changes again (T14).
#[test]
fn a_page_that_breaks_tine_is_only_shown() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- start\n");
        env.put("/graph/pages/b.md", "- other\n");
        let text = |tine: &Tine| {
            let snapshot = tine.authority.snapshot();
            let page = snapshot.pages.get(tine.page().unwrap()).unwrap().clone();
            page.blocks().map(|b| b.text().to_owned()).collect::<Vec<_>>()
        };
        sim.program("tine", move |env| {
            let is_only_shown = |t: &Tine| {
                matches!(&t.authority.standing().read_only[..], [(page, ReadOnly::BreaksTine(_))] if Some(*page) == t.page())
            };
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            tine.is_broken = true;
            env.put(PAGE, "- start\n- his\n");
            tine.until(is_only_shown);
            assert_eq!(text(&tine), ["start"]);
            let sender = tine.asks_for("ours");
            tine.until(|t| t.authority.answered(sender, 1).is_some());
            let answer = tine.authority.answered(sender, 1);
            assert!(matches!(answer, Some(Answered::Refused(r)) if matches!(r.reason, Reason::ReadOnly(..))));
            let b = tine.authority.snapshot().pages.iter().find(|p| p.name == "b").unwrap().id;
            tine.asks(What::Add(Add { page: b, place: None, text: "- ours".into(), author: None, sent: None }));
            tine.until(|t| t.env.text("/graph/pages/b.md").as_deref() == Some("- other\n- ours\n"));
            assert_eq!(env.text(PAGE).unwrap(), "- start\n- his\n");

            tine.is_broken = false;
            env.put(PAGE, "- start\n- his\n- more\n");
            tine.until(|t| t.authority.standing().read_only.is_empty());
            assert_eq!(text(&tine), ["start", "his", "more"]);
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
        });
        sim.program("a second one", move |env| {
            env.sleep(Duration::from_secs(60));
            env.put(PAGE, "- start\n- his\n- last\n");
            let mut tine = Tine::open_as(env, true, SIZES).unwrap();
            tine.until(|t| t.page().is_some());
            assert_eq!(text(&tine), ["start", "his", "last"]);
            assert_eq!(tine.authority.standing().read_only.len(), 2, "both files were read with the fault");
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
        });
        sim.program("a repaired one", move |env| {
            env.sleep(Duration::from_secs(120));
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let is_shown = tine.authority.standing().read_only.is_empty();
            assert!(is_shown, "the same files, whatever its version");
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// D10: every window names the page, also one in which nothing was wished, or that was opened only then; and every one hears
/// when it is over.
#[test]
fn each_window_hears_of_what_is_long_unsaved() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- start\n");
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let first = tine.authority.connect().sender;
            env.set("/graph", |s| s.space = Some(0));
            tine.asks_for("ours");
            let named = |t: &Tine, window: Sender| {
                let last = t.heard.iter().rev().find_map(|(s, news)| match news {
                    News::Unsaved(pages) if *s == window => Some(pages.len()),
                    _ => None,
                });
                last.unwrap_or(0)
            };
            tine.until(|t| named(t, first) == 1);
            assert!(env.elapsed() >= Duration::from_secs(60));
            let second = tine.authority.connect().sender;
            tine.takes(Message::Listen { sender: second, pages: vec![] });
            assert_eq!(named(&tine, second), 1);
            env.set("/graph", |s| s.space = None);
            tine.until(|t| named(t, first) + named(t, second) == 0);
            assert_eq!(env.text(PAGE).unwrap(), "- start\n- ours\n");
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// S062: he cuts, pastes on another page and undoes both, and Tine or the computer dies at any moment: the blocks stand on a
/// page or are told of as kept.
#[test]
fn what_was_cut_is_never_nowhere() {
    const PLAN: [&str; 3] = ["Plan", "step one", "step two"];
    fn does(tine: &mut Tine, what: What) {
        let sender = tine.asks_as(Who::Me, what);
        tine.until(|t| t.authority.answered(sender, 1).is_some());
        assert!(matches!(tine.authority.answered(sender, 1), Some(Answered::Accepted(_))));
        let until = tine.env.elapsed() + Duration::from_millis([0, 100, 700, 5000][tine.env.choose(4)]);
        tine.until(|t| t.env.elapsed() >= until);
    }
    fn cuts_and_pastes(tine: &mut Tine) {
        let pages = tine.authority.snapshot().pages.clone();
        let called = |name: &str| pages.iter().find(|p| p.name == name).unwrap().clone();
        let (a, b) = (called("a"), called("b"));
        let plan: Vec<_> = a.blocks().skip(1).collect();
        let blocks =
            plan.iter().map(|b| Seen { block: b.id, print: page::print_of(b, page::Kind::Markdown) }).collect();
        let clip = Clip { page: a.id, blocks: plan.iter().map(|b| b.id).collect(), is_mine: true };
        let text = page::copied(&a, &[a.position(plan[0].id).unwrap()]);
        let at = PasteAt::Spot(Spot { page: b.id, block: b.blocks().next().unwrap().id, behind: None });
        let all = [
            What::Cut(Cut { page: a.id, blocks, unseen: false }),
            What::Paste(Paste { at, text, instead_of: None, clip: Some(clip), is_plain: false }),
            What::OfCore(OfCore::Undo(UndoWhich { page: None, step: None })),
            What::OfCore(OfCore::Undo(UndoWhich { page: None, step: None })),
        ];
        let done = 1 + tine.env.choose(all.len());
        all.into_iter().take(done).for_each(|what| does(tine, what));
        tine.takes(Message::Close { patience: std::time::Duration::from_secs(3600) });
        tine.until(|t| t.closed.is_some());
    }
    fn is_nowhere(tine: &Tine) -> Option<String> {
        let snapshot = tine.authority.snapshot();
        let stands = snapshot.pages.iter().flat_map(|p| p.blocks().map(|b| b.text().to_owned()).collect::<Vec<_>>());
        let told = tine.heard.iter().rev().find_map(|(_, news)| match news {
            News::Kept(texts) => Some(texts.iter().map(|t| t.text.clone()).collect::<Vec<_>>()),
            _ => None,
        });
        let last_cut = match tine.authority.last_cut() {
            Answer::Is(cut) => cut,
            Answer::NotYet => None,
        };
        let all: Vec<String> = stands.chain(told.unwrap_or_default()).chain(last_cut).collect();
        PLAN.iter().find(|w| !all.iter().any(|t| t.contains(**w))).map(|w| format!("{w} is nowhere: {all:?}"))
    }
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- start\n- Plan\n  id:: 66f0a1b2-0000-4000-8000-000000000001\n\t- step one\n\t- step two\n");
        env.put("/graph/pages/b.md", "- bee\n");
        let lost: Rc<RefCell<Option<String>>> = Rc::default();
        let said = lost.clone();
        sim.program("tine", move |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| t.page().is_some());
            if env.life() == 0 {
                return cuts_and_pastes(&mut tine);
            }
            let sender = tine.authority.connect().sender;
            tine.takes(Message::KeptTexts { sender });
            let until = env.elapsed() + Duration::from_secs(10);
            tine.until(|t| t.env.elapsed() >= until);
            *said.borrow_mut() = is_nowhere(&tine);
        });
        sim.limits = Limits { kills: 1, power_losses: 1, in_turn: sim.limits.in_turn, ..NOTHING };
        sim.run()?;
        lost.borrow_mut().take().map_or(Ok(()), Err)
    };
    tries(&run);
}

static WORDS: std::sync::LazyLock<[String; 3]> = std::sync::LazyLock::new(|| [0, 1, 3].map(sim_signs::word));
static COMMANDS: std::sync::LazyLock<[&str; 3]> = std::sync::LazyLock::new(|| WORDS.each_ref().map(String::as_str));

#[test]
fn what_was_answered_is_done_once_whenever_it_is_killed() {
    let limits = Limits { kills: 2, ..NOTHING };
    Case { words: &*COMMANDS, others: nobody, limits, wanted: &["start"] }.try_all();
}

/// D12: where the system gives no notices, an open window has everything looked at. It is in front until it says otherwise,
/// whatever another window says (S018).
#[test]
fn a_window_looks_where_there_are_no_notices() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.set("/graph", |s| s.notices.used_up = true);
        env.put(PAGE, "- start\n");
        sim.program("tine", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let page = tine.page().unwrap();
            let [first, second] = [(); 2].map(|()| tine.authority.connect().sender);
            let sees = |tine: &mut Tine, text: &str| {
                env.put(PAGE, text);
                let late = env.elapsed() + Duration::from_secs(5);
                tine.until(|t| t.env.elapsed() > late);
                tine.authority.text_of(page).as_deref() == Some(text)
            };
            tine.takes(Message::Listen { sender: first, pages: vec![page] });
            assert!(sees(&mut tine, "- start\n- one\n"), "no window has said anything");
            tine.takes(Message::InFront { sender: second, front: false });
            assert!(sees(&mut tine, "- start\n- one\n- two\n"), "one is still in front");
            tine.takes(Message::InFront { sender: first, front: false });
            assert!(!sees(&mut tine, "- start\n- one\n- two\n- three\n"), "nobody looks at it");
            tine.takes(Message::InFront { sender: second, front: true });
            assert!(sees(&mut tine, "- start\n- one\n- two\n- three\n- four\n"), "one is in front again");
        });
        sim.run()
    };
    if let Some(failure) = by_chance(&run, 0..20) {
        panic!("{failure}");
    }
}

/// Another program writes in the moment before our text gets into the file's place, and Tine is just being closed. "Saved"
/// means that his text is in the file, too, and not only where ours lay.
#[test]
fn closing_waits_for_what_a_save_took_out() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(PAGE, "- start\n");
        sim.other("agent", |env| {
            let ready = || env.files("/graph/logseq/.tine-tmp").into_iter().filter_map(|file| env.text(&file));
            while !ready().any(|text| text == "- start\n- žába\n") {
                env.sleep(Duration::from_millis(1));
            }
            env.edit(PAGE, |text| format!("{text}- theirs\n"));
        });
        sim.program("tine", |env| {
            let mut tine =
                Tine::open_as(env, false, Sizes { save_takes: Duration::from_millis(500), ..SIZES }).unwrap();
            tine.until(|t| t.page().is_some());
            tine.asks_for("žába");
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
            assert_eq!(tine.closed, Some(Closed::Saved));
            let text = env.text(PAGE).unwrap();
            let is_there = |word: &&str| text.matches(*word).count() == 1;
            assert!(["start", "žába", "theirs"].iter().all(is_there), "{text:?}");
        });
        sim.run()
    };
    if let Some(failure) = by_chance(&run, 0..100) {
        panic!("{failure}");
    }
}

#[test]
fn another_program_writes_meanwhile() {
    let wanted = &["start", "theirs"];
    Case { words: &*COMMANDS, others: agent, limits: Limits { kills: 1, ..NOTHING }, wanted }.try_all();
}
