//! The settings file, over the real store in the simulated world.
use authority::{Closed, Message, News, OfCore, Reason, Set, Told, UndoWhich, What};
use page::Setting;
use sim_world::*;
use std::path::Path;
use std::time::Duration;
use world::Tine;

mod world;

const FILE: &str = "/graph/logseq/config.edn";
const SECOND: Duration = Duration::from_secs(1);

/// One life of Tine in a graph with this settings file.
fn lives(config: Option<&'static str>, life: impl Fn(&mut Tine) + Clone + 'static) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        has_files(&env, config);
        sim.record();
        let life = life.clone();
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| !t.authority.snapshot().reading);
            tine.authority.connect();
            life(&mut tine);
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
            assert_eq!(tine.closed, Some(Closed::Saved));
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}
fn has_files(env: &Env, config: Option<&str>) {
    env.mount("/graph", Settings::ext4()).unwrap();
    env.put("/graph/pages/a.md", "- one\n");
    env.put("/graph/journals/2026_03_01.md", "- yesterday\n");
    env.put("/graph/private/b.md", "- two\n");
    config.into_iter().for_each(|text| env.put(FILE, text));
}

fn favorites(names: &[&str]) -> Setting {
    Setting::Favorites(names.iter().map(|n| page::Kept::Page(n.to_string())).collect())
}
fn home(page: &str) -> Setting {
    Setting::Home(Some(page.into()))
}
/// Why not, if it was refused.
fn sets(tine: &mut Tine, setting: Setting) -> Option<Reason> {
    let me = tine.asks(What::OfCore(OfCore::Set(Set { setting })));
    let answer =
        |t: &Tine| t.heard.iter().any(|(to, n)| *to == me && matches!(n, News::Accepted(_) | News::Refused(_)));
    tine.until(answer);
    refused(tine, me)
}
fn refused(tine: &Tine, me: authority::Sender) -> Option<Reason> {
    let mine = tine.heard.iter().filter(|(to, _)| *to == me);
    mine.filter_map(|(_, n)| if let News::Refused(r) = n { Some(r.reason.clone()) } else { None }).next()
}
fn passes(tine: &mut Tine, time: Duration) {
    let end = tine.env.elapsed() + time;
    tine.until(|t| t.env.elapsed() >= end);
}
fn told(tine: &Tine) -> Vec<Told> {
    let mut told: Vec<Told> = Vec::new();
    for (_, news) in &tine.heard {
        if let News::Accepted(accepted) = news {
            told.extend(accepted.told.iter().filter(|t| !told.contains(t)).cloned().collect::<Vec<_>>());
        }
    }
    told
}
fn names(tine: &Tine) -> Vec<String> {
    let snapshot = tine.authority.snapshot();
    let mut names: Vec<_> =
        snapshot.pages.iter().map(|p| snapshot.directory.name_of(p.id).unwrap().to_owned()).collect();
    names.sort();
    names
}
fn now(tine: &Tine) -> (Vec<page::Kept>, Option<String>) {
    let settings = &tine.authority.snapshot().settings;
    (settings.favorites.clone(), settings.home.clone())
}
fn is(names: &[&str], home: Option<&str>) -> (Vec<page::Kept>, Option<String>) {
    (names.iter().map(|n| page::Kept::Page(n.to_string())).collect(), home.map(str::to_owned))
}

/// Only that entry differs, every window hears it at once, and it is no step of Undo.
#[test]
fn a_setting_is_saved() {
    lives(Some("{:a 1 ; mine\n :hidden [\"/private\"]}\n"), |tine| {
        let other = tine.authority.connect().sender;
        assert_eq!(sets(tine, favorites(&["a", "Mar 1st, 2026"])), None);
        assert_eq!(now(tine), is(&["a", "Mar 1st, 2026"], None));
        let heard = tine.heard.iter().filter(|(to, n)| *to == other && matches!(n, News::Settings(_))).count();
        assert_eq!(heard, 1);
        assert_eq!(tine.authority.connect().settings.favorites.len(), 2);
        assert_eq!(sets(tine, home("a")), None);
        passes(tine, 3 * SECOND);
        let text = "{:a 1 ; mine\n :hidden [\"/private\"]\n :favorites [\"a\" \"Mar 1st, 2026\"]\n :default-home {:page \"a\"}}\n";
        assert_eq!(tine.env.text(FILE).unwrap(), text);
        let me = tine.asks(What::OfCore(OfCore::Undo(UndoWhich::default())));
        passes(tine, SECOND);
        assert_eq!(refused(tine, me), Some(Reason::NothingToUndo));
        assert_eq!((names(tine), told(tine)), (vec!["Mar 1st, 2026".to_owned(), "a".to_owned()], vec![]));
    });
}

/// A graph without the file gets one in which its names mean the same, but only when something is set.
#[test]
fn the_first_setting() {
    lives(None, |tine| {
        assert_eq!(sets(tine, Setting::Home(None)), None);
        passes(tine, 3 * SECOND);
        assert_eq!(tine.env.text(FILE), None);
        assert_eq!(sets(tine, home("a")), None);
        passes(tine, 3 * SECOND);
        let text = "{:file/name-format :triple-lowbar\n :default-home {:page \"a\"}}\n";
        assert_eq!(tine.env.text(FILE).unwrap(), text);
        assert!(!tine.heard.iter().any(|(_, n)| matches!(n, News::Page(_))));
    });
}

/// What is changed by hand takes effect at once: names of days, and which files are pages.
#[test]
fn another_program_changes_the_file() {
    lives(Some("{:hidden [\"/private\"]}"), |tine| {
        assert_eq!(names(tine), ["Mar 1st, 2026", "a"]);
        let me = tine.authority.connect().sender;
        let day = tine.authority.snapshot().pages.iter().find(|p| p.name != "a").unwrap().id;
        tine.takes(Message::Listen { sender: me, pages: vec![day] });
        tine.env.put(FILE, "{:journal/page-title-format \"yyyy-MM-dd\" :favorites [\"a\"]}");
        passes(tine, 7 * SECOND);
        assert_eq!(names(tine), ["2026-03-01", "a", "b"]);
        assert_eq!(now(tine), is(&["a"], None));
        let last = tine.heard.iter().rev().find_map(|(_, n)| if let News::Page(p) = n { Some(p) } else { None });
        assert_eq!(last.unwrap().page.name, "2026-03-01");
        assert!(tine.authority.standing().owed.is_empty());
    });
}

/// Of two values for one entry that of the file holds, and the user is told; what the other did not touch stands.
#[test]
fn both_change_it() {
    for (set, his, after, not_set) in [
        (favorites(&["x"]), "{:default-home {:page \"h\"}}", is(&["x"], Some("h")), None),
        (home("x"), "{:default-home {:page \"h\"}}", is(&[], Some("h")), Some(home("x"))),
        (home("h"), "{:default-home {:page \"h\"} :a 1}", is(&[], Some("h")), None),
    ] {
        for wait in [0, 100, 250, 400, 700, 900, 1100, 1500, 4000] {
            let (set, after, not_set) = (set.clone(), after.clone(), not_set.clone());
            lives(Some("{:favorites []}"), move |tine| {
                assert_eq!(sets(tine, set.clone()), None);
                passes(tine, Duration::from_millis(wait));
                // he had read it before it was set, unless he comes late
                let old = tine.env.text(FILE).unwrap();
                let is_saved = old != "{:favorites []}";
                tine.env.put(FILE, his);
                passes(tine, 10 * SECOND);
                if is_saved {
                    return; // then it was his to take it out
                }
                assert_eq!(now(tine), after, "{set:?} {wait}");
                let expected: Vec<Told> = not_set.iter().map(|s| Told::NotSet { setting: s.clone() }).collect();
                assert_eq!(told(tine), expected, "{set:?} {wait}");
                let settings = page::Settings::read(&tine.env.text(FILE).unwrap()).unwrap();
                assert_eq!((settings.favorites, settings.home), after, "{set:?} {wait}");
            });
        }
    }
}

/// Half written, broken or gone: those last read stay in force, and nothing is written until it can be read again (12).
#[test]
fn a_broken_file() {
    for broken in [Some("{:favorites [\"a\""), Some(""), None] {
        lives(Some("{:favorites [\"a\"]}"), move |tine| {
            match broken {
                Some(text) => tine.env.put(FILE, text),
                None => tine.env.remove(Path::new(FILE)).unwrap(),
            }
            passes(tine, 20 * SECOND);
            assert_eq!(now(tine), is(&["a"], None), "{broken:?}");
            assert_eq!(sets(tine, home("a")), Some(Reason::SettingsBroken));
            passes(tine, 3 * SECOND);
            assert_eq!(tine.env.text(FILE).as_deref(), broken);
            tine.env.put(FILE, "{:favorites [\"a\" \"b\"]}");
            passes(tine, 7 * SECOND);
            assert_eq!(now(tine), is(&["a", "b"], None), "{broken:?}");
            assert_eq!((sets(tine, home("a")), told(tine)), (None, vec![]));
        });
    }
}

/// Whoever has never been able to read it, only reads the notes; that ends when it can be read.
#[test]
fn a_file_that_was_broken_at_the_start() {
    lives(Some("{:hidden ["), |tine| {
        assert_eq!(sets(tine, home("a")), Some(Reason::SettingsBroken));
        tine.env.put(FILE, "{:hidden [\"/private\"]}");
        passes(tine, 7 * SECOND);
        assert_eq!(sets(tine, home("a")), None);
        let word = tine.asks_for("word");
        passes(tine, 3 * SECOND);
        assert_eq!(refused(tine, word), None);
        assert_eq!(tine.env.text("/graph/pages/a.md").unwrap(), "- one\n- word\n");
    });
}

/// The same if the drive refuses it for a while, and nobody writes it: Tine asks again by itself.
#[test]
fn a_file_that_cannot_be_read_at_the_start() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        has_files(&env, Some("{:hidden [\"/private\"], :favorites [\"a\"]}"));
        env.set_allowed(FILE, false, false).unwrap();
        sim.program("tine", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| !t.authority.snapshot().reading);
            assert_eq!(sets(&mut tine, home("a")), Some(Reason::SettingsBroken));
            passes(&mut tine, 7 * SECOND);
            env.set_allowed(FILE, true, true).unwrap();
            passes(&mut tine, 7 * SECOND);
            assert_eq!(tine.authority.snapshot().settings.favorites, [page::Kept::Page("a".into())]);
            assert_eq!(sets(&mut tine, home("a")), None);
            tine.asks_for("word");
            passes(&mut tine, 3 * SECOND);
            assert_eq!(env.text("/graph/pages/a.md").unwrap(), "- one\n- word\n");
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Killed wherever it may be, the file is whole, and what was answered in the log stands after the next start.
#[test]
fn whole_or_not_at_all() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        has_files(&env, Some("{:a 1}"));
        sim.program("tine", |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| !t.authority.snapshot().reading);
            if env.life() == 0 {
                sets(&mut tine, home("a"));
            }
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
            let settings = page::Settings::read(&env.text(FILE).unwrap()).unwrap();
            assert_eq!(settings.home, tine.authority.snapshot().settings.home);
        });
        sim.limits = Limits {
            kills: 1,
            power_losses: 1,
            faults: 0,
            clock_jumps: 0,
            laggards: false,
            in_turn: true,
            steps: 20_000,
        };
        sim.run()?;
        match env.text(FILE).as_deref() {
            Some("{:a 1}" | "{:a 1\n :default-home {:page \"a\"}}") => Ok(()),
            other => Err(format!("{other:?}")),
        }
    };
    if let Some(failure) = every(&run, 1, 1500).failure {
        panic!("{failure}");
    }
}

/// Properties that are not to be shown (05) are hidden at once in every row, as what programs keep for themselves: nothing that
/// one writes reaches them, and the file keeps them where they were. Named no longer, they show again in their place.
#[test]
fn properties_that_are_not_to_be_shown() {
    const PAGE: &str = "/graph/pages/p.md";
    const HAS: &str = "mood:: calm\nowner:: Ada\n\n- one\n  mood:: [[glad]]\n  cost:: 3\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n  more\n- mood:: x\n";
    lives(None, |tine| {
        tine.env.put(PAGE, HAS);
        passes(tine, 12 * SECOND);
        let rows = |tine: &Tine| {
            let pages = &tine.authority.snapshot().pages;
            let page = pages.iter().find(|p| p.name == "p").unwrap().clone();
            page.with_head().map(|b| b.text().to_owned()).collect::<Vec<_>>()
        };
        let seen = ["mood:: calm\nowner:: Ada", "one\nmood:: [[glad]]\ncost:: 3\nmore", "mood:: x"];
        assert_eq!(rows(tine), seen);
        let quiet = |names: &[&str]| Setting::Quiet(page::Quiet(names.iter().map(|n| (*n).into()).collect()));
        assert_eq!(sets(tine, quiet(&["mood"])), None);
        assert_eq!(rows(tine), ["owner:: Ada", "one\ncost:: 3\nmore", ""]);
        // what is written there goes into the words, and what another program writes is hidden as it comes
        let types = |tine: &mut Tine, word: &str, text: &str| {
            let pages = &tine.authority.snapshot().pages;
            let page = pages.iter().find(|p| p.name == "p").unwrap().clone();
            let block = page.blocks().find(|b| b.text().contains(word)).unwrap();
            let behind = block.behind(block.text().find(word).unwrap() + word.len());
            let spot = rules::Spot { page: page.id, block: block.id, behind };
            tine.asks(What::Type(acts::Type { spot, text: text.into(), instead_of: None }));
            passes(tine, 12 * SECOND);
        };
        types(tine, "one", "!");
        let now = HAS.replace("one", "one!");
        assert_eq!(tine.env.text(PAGE).unwrap(), now);
        let now = now.replace("calm", "wild").replace("- mood:: x\n", "- mood:: x\n- new\n  mood:: y\n");
        tine.env.put(PAGE, &now);
        passes(tine, 12 * SECOND);
        assert_eq!(rows(tine), ["owner:: Ada", "one!\ncost:: 3\nmore", "", "new"]);
        assert_eq!(tine.env.text(PAGE).unwrap(), now);
        // another is hidden, and this one is seen again
        assert_eq!(sets(tine, quiet(&["cost"])), None);
        assert_eq!(
            rows(tine),
            ["mood:: wild\nowner:: Ada", "one!\nmood:: [[glad]]\nmore", "mood:: x", "new\nmood:: y"]
        );
        types(tine, "more", "!");
        assert_eq!(tine.env.text(PAGE).unwrap(), now.replace("more", "more!"));
        assert_eq!(told(tine), vec![]);
    });
}
