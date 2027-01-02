//! Renaming a page (chapter 04; T4, T17), over the real store in the simulated world.
use authority::{DeletePage, OfCore, Reason, RenamePage, Retitle, Spot, Step, Told, Type, UndoWhich, What};
use page::print_of_page;
use sim_world::{Clock, Env, Settings, Sim, actors, every};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const FILES: &[(&str, &str)] = &[
    ("pages/a.md", "- one\n- of [[a]]\n"),
    ("pages/a___x.md", "- under\n"),
    ("pages/b.md", "- see [[A]] and #a\n- [[a/x]]\n"),
    ("pages/far.md", "- nothing\n"),
    ("logseq/config.edn", "{:favorites [\"far\" \"a\" \"job\"] :file/name-format :triple-lowbar}\n"),
];

fn rename(tine: &Tine, name: &str, new: &str) -> What {
    What::RenamePage(RenamePage {
        page: page(tine, name).id,
        name: new.into(),
        is_sure: false,
        into: vec![],
        takes_alias: false,
        had: None,
    })
}
/// Every file of a page, by its name.
fn files(tine: &Tine) -> Vec<(String, String)> {
    let mut all: Vec<_> =
        tine.env.files("/graph/pages").into_iter().map(|f| (f[13..].into(), tine.env.text(&f).unwrap())).collect();
    all.sort();
    all
}
fn are(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned())).collect()
}
fn told(tine: &Tine) -> Vec<Told> {
    let news =
        tine.heard.iter().filter_map(|(_, n)| if let authority::News::Accepted(a) = n { Some(&a.told) } else { None });
    news.flatten().cloned().collect()
}
fn does(tine: &mut Tine, row: &mut Row, what: What) -> Vec<String> {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish)
}
const AFTER: &[(&str, &str)] = &[
    ("b.md", "- see [[Job]] and #Job\n- [[Job/x]]\n"),
    ("far.md", "- nothing\n"),
    ("Job.md", "- one\n- of [[Job]]\n"),
    ("Job___x.md", "- under\n"),
];
fn sorted(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all = are(files);
    all.sort();
    all
}

#[test]
fn files_links_and_favourites_there_and_back() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let id = page(tine, "a").id;
            let what = rename(tine, "a", "Job");
            assert_eq!(does(tine, &mut row, what), ["done"]);
            assert_eq!(page(tine, "Job").id, id, "whoever shows the page goes on showing it");
            tine.until(|t| files(t) == sorted(AFTER));
            let config = |t: &Tine| page::Settings::read(&t.env.text("/graph/logseq/config.edn").unwrap()).unwrap();
            tine.until(|t| config(t).favorites == ["far", "Job"].map(|n| page::Kept::Page(n.into())));
            assert_eq!(told(tine), []);

            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            let before: Vec<_> = FILES[..4].iter().map(|(path, text)| (&path[6..], *text)).collect();
            tine.until(|t| files(t) == sorted(&before));
            tine.until(|t| config(t).favorites == ["far", "a"].map(|n| page::Kept::Page(n.into())));
            assert_eq!(does(tine, &mut row, What::OfCore(OfCore::Redo(UndoWhich::default()))), ["done"]);
            tine.until(|t| files(t) == sorted(AFTER));
            closes(tine);
        },
    );
}

/// S085: the title is there first, and what carries the old name follows when it is left.
#[test]
fn by_the_title() {
    let mut titled = FILES.to_vec();
    titled[0].1 = "title:: Job\n\n- one\n- of [[a]]\n";
    lives_with(
        &titled.clone(),
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            let what = What::Retitle(Retitle { page: page(tine, "a").id, old: "a".into() });
            assert_eq!(does(tine, &mut row, what), ["done"]);
            let mut after = AFTER.to_vec();
            after[2].1 = "title:: Job\n\n- one\n- of [[Job]]\n";
            tine.until(|t| files(t) == sorted(&after));
            let config = |t: &Tine| page::Settings::read(&t.env.text("/graph/logseq/config.edn").unwrap()).unwrap();
            tine.until(|t| config(t).favorites == ["far", "Job"].map(|n| page::Kept::Page(n.into())));
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            let before: Vec<_> = titled[..4].iter().map(|(path, text)| (&path[6..], *text)).collect();
            tine.until(|t| files(t) == sorted(&before));
            closes(tine);
        },
    );
}

/// The title was typed, and what follows is of the same step.
#[test]
fn one_undo_takes_back_a_typed_title_and_its_links() {
    lives_with(
        &[("pages/a.md", "- title:: Jo\n- one\n"), ("pages/b.md", "- [[Jo]]\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let titled = page(tine, "a").id;
            let head = page(tine, "a").head().clone();
            let spot = Spot { page: titled, block: head.id, behind: head.behind(head.text().len()) };
            let what = What::Type(Type { spot, text: "b".into(), instead_of: None });
            assert_eq!(does(tine, &mut row, what), ["done"]);
            assert_eq!(does(tine, &mut row, What::Retitle(Retitle { page: titled, old: "Jo".into() })), ["done"]);
            assert_eq!(text(tine, "b"), "- [[Job]]\n");
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            assert_eq!(text(tine, "b"), "- [[Jo]]\n");
            closes(tine);
        },
    );
}

/// What only names it, and leads nobody there: by what a list is narrowed, and the page that arranges the favourites.
#[test]
fn filters_and_the_page_of_favourites() {
    let files = [
        ("pages/a.md", "- one\n"),
        ("pages/b.md", "filters:: {\"a\" true, \"far\" false}\n\n- see [[a]]\n"),
        ("logseq/config.edn", "{:tine/favorites-page \"a\"}\n"),
    ];
    lives_with(
        &files,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            assert_eq!(does(tine, &mut row, what), ["done"]);
            assert_eq!(text(tine, "b"), "filters:: {\"job\" true, \"far\" false}\n\n- see [[Job]]\n");
            let says = |t: &Tine, name: &str| t.env.text("/graph/logseq/config.edn").unwrap().contains(name);
            tine.until(|t| says(t, "\"Job\""));
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            tine.until(|t| says(t, "\"a\""));
            assert_eq!(text(tine, "b"), "filters:: {\"a\" true, \"far\" false}\n\n- see [[a]]\n");
            closes(tine);
        },
    );
}

/// 07: "While it exists, it alone decides the favorites, and `:favorites` is written only by the hand-over command"
/// 13: "A rename carries the new name into `:default-home`, and into `:favorites` while that list decides the favorites (chapter 07)."
#[test]
fn rename_leaves_flat_favorites_alone_while_favorites_page_exists() {
    let config = "{:favorites [\"a\"] :tine/favorites-page \"Kept\" :file/name-format :triple-lowbar}\n";
    let files = [
        ("pages/a.md", "- one\n"),
        ("pages/Kept.md", "tine.favorites:: true\n\n- [[a]]\n"),
        ("logseq/config.edn", config),
    ];
    lives_with(
        &files,
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            assert_eq!(does(tine, &mut row, what), ["done"]);
            tine.until(|t| {
                t.env.text("/graph/pages/Kept.md").as_deref() == Some("tine.favorites:: true\n\n- [[Job]]\n")
            });
            passes(tine, 5 * SECOND);
            assert_eq!(
                tine.env.text("/graph/logseq/config.edn").as_deref(),
                Some(config),
                "config.edn :favorites must not be rewritten while a favorites arrangement page exists"
            );
            closes(tine);
        },
    );
}

/// Links written since go back with it, and one that somebody has changed stays (C1).
#[test]
fn undo_on_the_text_as_it_is() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            does(tine, &mut row, what);
            tine.until(|t| files(t) == sorted(AFTER));
            passes(tine, 700 * SECOND); // else he may not have read it (T6)
            tine.env.put("/graph/pages/b.md", "- see [[Jo]] and #Job\n- [[Job/x]]\n");
            tine.env.put("/graph/pages/far.md", "- nothing but [[Job]]\n");
            passes(tine, 8 * SECOND);
            assert_eq!(text(tine, "far"), "- nothing but [[Job]]\n");
            assert_eq!(text(tine, "b"), "- see [[Jo]] and #Job\n- [[Job/x]]\n");
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            assert_eq!(text(tine, "far"), "- nothing but [[a]]\n");
            assert_eq!(text(tine, "b"), "- see [[Jo]] and #a\n- [[a/x]]\n");
            assert_eq!(text(tine, "a"), "- one\n- of [[a]]\n");
            closes(tine);
        },
    );
}

/// S099: what another device writes under the old name afterwards is a page of its own.
#[test]
fn the_old_file_comes_again() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            does(tine, &mut row, what);
            tine.until(|t| files(t) == sorted(AFTER));
            tine.env.put("/graph/pages/a.md", "- one\n- of [[a]]\n- his\n");
            passes(tine, 20 * SECOND);
            assert_eq!(text(tine, "a"), "- one\n- of [[a]]\n- his\n");
            assert_eq!(text(tine, "Job"), "- one\n- of [[Job]]\n");
            assert_eq!(tine.env.text("/graph/pages/a.md").unwrap(), "- one\n- of [[a]]\n- his\n");
            closes(tine);
        },
    );
}

/// D10: once a file of the act is done, none of it is struck out: it is tried on, and no page stands under both names.
#[test]
fn an_old_file_that_cannot_be_deleted() {
    lives_with(
        FILES,
        |env| {
            assert!(env.wait_for_text("/graph/pages/Job.md", "[[Job]]", 100 * SECOND));
            let _ = actors::scanner(env, Path::new("/graph/pages/a.md"), 150 * SECOND);
        },
        |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            assert_eq!(does(tine, &mut row, what), ["done"]);
            passes(tine, 130 * SECOND);
            assert!(files(tine).contains(&("a.md".into(), "- one\n- of [[a]]\n".into())));
            assert_eq!(text(tine, "Job"), "- one\n- of [[Job]]\n");
            assert_eq!(text(tine, "a"), "");
            assert!(!told(tine).iter().any(|t| matches!(t, Told::NotDeleted { .. })));
            passes(tine, 60 * SECOND);
            assert_eq!(files(tine), sorted(AFTER));
            closes(tine);
        },
    );
}

/// The same if Tine has died in between: that the deletion belongs to an act over several files is known from the log.
#[test]
fn an_old_file_that_cannot_be_deleted_also_after_a_start() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ntfs()).map_err(|e| e.to_string())?;
        FILES.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.limits.steps = 40_000;
        sim.other("another", |env| {
            assert!(env.wait_for_text("/graph/pages/Job.md", "[[Job]]", 100 * SECOND));
            let _ = actors::scanner(env, Path::new("/graph/pages/a.md"), 150 * SECOND);
        });
        sim.program("before", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let mut row = Row::of(&mut tine);
            let what = rename(&tine, "a", "Job");
            assert_eq!(does(&mut tine, &mut row, what), ["done"]);
            passes(&mut tine, 10 * SECOND);
        });
        sim.program("after", |env| {
            env.sleep(20 * SECOND);
            let mut tine = Tine::open(env).unwrap();
            passes(&mut tine, 100 * SECOND);
            assert!(files(&tine).contains(&("a.md".into(), "- one\n- of [[a]]\n".into())));
            assert_eq!(text(&tine, "Job"), "- one\n- of [[Job]]\n");
            assert_eq!(text(&tine, "a"), "");
            assert!(!told(&tine).iter().any(|t| matches!(t, Told::NotDeleted { .. })));
            passes(&mut tine, 100 * SECOND);
            assert_eq!(files(&tine), sorted(AFTER));
            closes(&mut tine);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// S093, S150: one file that can be read and not written stops all.
#[test]
fn a_file_that_cannot_be_written() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            tine.env.set_allowed("/graph/pages/b.md", true, false).unwrap();
            let mut row = Row::of(tine);
            let b = page(tine, "b").id;
            let what = rename(tine, "a", "Job");
            assert_eq!(
                does(tine, &mut row, what).last().unwrap(),
                &format!("{:?}", Reason::CannotWrite(b, "pages/b.md".into()))
            );
            passes(tine, 10 * SECOND);
            let before: Vec<_> = FILES[..4].iter().map(|(path, text)| (&path[6..], *text)).collect();
            assert_eq!(files(tine), sorted(&before));
            closes(tine);
        },
    );
}

/// S174: one that can't be read, or holds the marks of a merge, is left out and named.
#[test]
fn files_that_are_left_out() {
    const MARKS: &str = "<<<<<<< a\n- [[a]]\n=======\n- x [[a]]\n>>>>>>> b\n";
    let mut with = FILES.to_vec();
    with.push(("pages/m.md", MARKS));
    lives_with(
        &with,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            assert_eq!(does(tine, &mut row, what), ["done"]);
            assert_eq!(told(tine), [Told::LeftOut { pages: vec!["m".into()] }]);
            tine.until(|t| t.env.text("/graph/pages/a.md").is_none());
            assert_eq!(tine.env.text("/graph/pages/m.md").unwrap(), MARKS);
            closes(tine);
        },
    );
}

/// The empty page of the new name, on which somebody has written since: it stands on the renamed one.
#[test]
fn typing_on_the_empty_page_of_that_name() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            tine.takes(authority::Message::PageOf { sender: row.me, name: "Job".into() });
            tine.until(|t| t.heard.iter().any(|(_, n)| matches!(n, authority::News::Named { .. })));
            let empty = page(tine, "Job").id;
            let what = rename(tine, "a", "Job");
            assert_eq!(does(tine, &mut row, what), ["done"]);
            let typed = authority::Type {
                spot: authority::Spot { page: empty, block: row.stamps.block(), behind: None },
                text: "mine".into(),
                instead_of: None,
            };
            assert_eq!(does(tine, &mut row, What::Type(typed)), ["done"]);
            tine.until(|t| t.env.text("/graph/pages/Job.md").is_some_and(|text| text.ends_with("- mine\n")));
            closes(tine);
        },
    );
}

/// The name of a page that was deleted, given to another deleted one; then the first one's file comes again.
#[test]
fn typing_on_a_page_that_is_only_a_name() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let (only_a_name, far) = (page(tine, "a").id, page(tine, "far").id);
            for name in ["a", "far"] {
                let page = page(tine, name);
                let print = print_of_page(&page);
                assert_eq!(
                    does(tine, &mut row, What::DeletePage(DeletePage { page: page.id, print, called: None })),
                    ["done"]
                );
            }
            let what = What::RenamePage(RenamePage {
                page: far,
                name: "a".into(),
                is_sure: true,
                into: vec![],
                takes_alias: false,
                had: None,
            });
            assert_eq!(does(tine, &mut row, what), ["done"]);
            tine.until(|t| t.env.text("/graph/pages/far.md").is_none());
            tine.env.put("/graph/pages/a.md", "- his\n");
            passes(tine, 10 * SECOND);
            let (block, head) =
                (row.stamps.block(), tine.authority.snapshot().pages.get(only_a_name).unwrap().head().id);
            for (block, text) in [(block, "mine"), (head, "area:: garden")] {
                let spot = authority::Spot { page: only_a_name, block, behind: None };
                let typed = authority::Type { spot, text: text.into(), instead_of: None };
                assert_eq!(does(tine, &mut row, What::Type(typed)), ["done"]);
            }
            let is_whole = |text: String| text.starts_with("area:: garden\n") && text.ends_with("- his\n- mine\n");
            tine.until(|t| t.env.text("/graph/pages/a.md").is_some_and(is_whole));
            closes(tine);
        },
    );
}

/// The name is all that is left of a page, and gets another; then the page is taken back, and its old file comes again.
#[test]
fn a_deleted_page_with_another_name_is_taken_back() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let far = page(tine, "far");
            let print = print_of_page(&far);
            assert_eq!(
                does(tine, &mut row, What::DeletePage(DeletePage { page: far.id, print, called: None })),
                ["done"]
            );
            let deleted = Step(tine.authority.snapshot().revision);
            let what = What::RenamePage(RenamePage {
                page: far.id,
                name: "Job".into(),
                is_sure: true,
                into: vec![],
                takes_alias: false,
                had: None,
            });
            assert_eq!(does(tine, &mut row, what), ["done"]);
            let back = What::OfCore(OfCore::Undo(UndoWhich { page: None, step: Some(deleted) }));
            assert_eq!(does(tine, &mut row, back), ["done"]);
            tine.until(|t| t.env.text("/graph/pages/Job.md").is_some_and(|text| text == "- nothing\n"));
            tine.until(|t| t.env.text("/graph/pages/far.md").is_none());
            tine.env.put("/graph/pages/far.md", "- his\n");
            passes(tine, 10 * SECOND);
            assert_eq!((text(tine, "far"), text(tine, "Job")), ("- his\n".into(), "- nothing\n".into()));
            closes(tine);
        },
    );
}

/// Deleted, called otherwise, and both taken back when the file has long been in the trash: it is made again.
#[test]
fn a_deleted_page_comes_back_after_another_name() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let far = page(tine, "far");
            let print = print_of_page(&far);
            assert_eq!(
                does(tine, &mut row, What::DeletePage(DeletePage { page: far.id, print, called: None })),
                ["done"]
            );
            tine.until(|t| t.env.text("/graph/pages/far.md").is_none());
            passes(tine, SECOND);
            let what = What::RenamePage(RenamePage {
                page: far.id,
                name: "Job".into(),
                is_sure: true,
                into: vec![],
                takes_alias: false,
                had: None,
            });
            assert_eq!(does(tine, &mut row, what), ["done"]);
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            tine.until(|t| t.env.text("/graph/pages/far.md").is_some_and(|text| text == "- nothing\n"));
            closes(tine);
        },
    );
}

/// The same, but another program has begun the page anew meanwhile: that one keeps its file.
#[test]
fn a_deleted_page_gets_its_name_back_when_that_has_a_file_again() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let far = page(tine, "far");
            let print = print_of_page(&far);
            assert_eq!(
                does(tine, &mut row, What::DeletePage(DeletePage { page: far.id, print, called: None })),
                ["done"]
            );
            let what = What::RenamePage(RenamePage {
                page: far.id,
                name: "Job".into(),
                is_sure: true,
                into: vec![],
                takes_alias: false,
                had: None,
            });
            assert_eq!(does(tine, &mut row, what), ["done"]);
            tine.until(|t| t.env.text("/graph/pages/far.md").is_none());
            passes(tine, SECOND);
            tine.env.put("/graph/pages/far.md", "- anew\n");
            passes(tine, 5 * SECOND);
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            passes(tine, 5 * SECOND);
            assert_eq!(tine.env.text("/graph/pages/far.md").as_deref(), Some("- anew\n"));
            closes(tine);
        },
    );
}

/// Nothing is left of an act that the log does not take.
#[test]
fn the_log_does_not_take_it() {
    let long = format!("- {}\n- of [[a]]\n", "long ".repeat(2000)); // more than is left in the log
    let mut files = FILES.to_vec();
    files[0].1 = long.leak();
    lives_with(
        &files,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            tine.env.set("/home", |s| s.space = Some(0));
            tine.env.set("/", |s| s.space = Some(0));
            assert_eq!(does(tine, &mut row, what).last().unwrap(), "CannotLog");
            assert_eq!(page(tine, "a").file.as_deref(), Some("pages/a.md"));
            tine.env.set("/", |s| s.space = None);
            tine.env.set("/home", |s| s.space = None);
            let typed = types(tine, "a", " on");
            does(tine, &mut row, typed);
            tine.until(|t| t.env.text("/graph/pages/a.md").is_some_and(|text| text.ends_with("- of [[a]] on\n")));

            closes(tine);
        },
    );
}

/// What the store has of old texts of this file, the newest first.
fn stood(env: &Env, file: &str) -> Vec<String> {
    let (queue, came) = channel::<store::Message>();
    let (graph, drawers) = (Path::new("/graph"), Path::new("/home/drawers"));
    // until the one before has let go of it
    env.sleep(SECOND);
    let (store, _) = store::open_in(env.clone(), graph, drawers, false, queue, world::SIZES).unwrap();
    let file = store::FilePath::new(file).unwrap();
    let hears = |is_it: fn(&store::Message) -> bool| loop {
        env.sleep(SECOND);
        if let Some(message) = came.try_iter().find(is_it) {
            return message;
        }
    };
    let reading = store::Reading { lines: |_| vec![], changed: |_, _| (0, 0), words: BTreeMap::new(), had: |_, _| 0 };
    store.versions(&file, reading);
    let store::Message::Versions(_, Ok(all)) = hears(|m| matches!(m, store::Message::Versions(..))) else { panic!() };
    let text = |version: &store::OldVersion| {
        store.read_version(&file, &version.id);
        let is_it = |m: &store::Message| matches!(m, store::Message::VersionRead(..));
        let store::Message::VersionRead(_, Ok(text)) = hears(is_it) else { panic!() };
        String::from_utf8(text.to_vec()).unwrap()
    };
    let texts = all.iter().map(text).collect();
    store.close();
    hears(|m| *m == store::Message::Closed);
    texts
}

/// A page has one past, whatever it is called: the store knows from the act that its history goes along (D11).
#[test]
fn what_stood_there_before_goes_along() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ntfs()).map_err(|e| e.to_string())?;
        FILES.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.program("tine", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let mut row = Row::of(&mut tine);
            let what = rename(&tine, "a", "Job");
            does(&mut tine, &mut row, what);
            tine.until(|t| files(t) == sorted(AFTER));
            closes(&mut tine);
            drop(tine);
            assert_eq!(stood(env, "pages/Job.md"), ["- one\n- of [[Job]]\n", "- one\n- of [[a]]\n"]);
            assert_eq!(stood(env, "pages/a.md"), [""; 0]);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Values that are names by the settings, and an alias asked for, go along in the queries, and come back.
#[test]
fn values_that_are_names_in_queries() {
    fn asks(owner: &str) -> String {
        format!(
            "- {{{{query (property owners \"{owner}\")}}}}\n- {{{{tine-query @block and prop('owners') = '{owner}'}}}}\n- {{{{query (property kind \"a\")}}}}\n"
        )
    }
    let files: &[(&str, &str)] = &[
        ("pages/a.md", "- one\n"),
        ("pages/b.md", "- of\n  owners:: a\n"),
        ("pages/c.md", &asks("a")),
        ("logseq/config.edn", "{:property/separated-by-commas #{:owners}}\n"),
    ];
    lives_with(
        files,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let what = rename(tine, "a", "Job");
            assert_eq!(does(tine, &mut row, what), ["done"]);
            assert_eq!(text(tine, "b"), "- of\n  owners:: Job\n");
            assert_eq!(text(tine, "c"), asks("Job"), "kind holds no names");
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            assert_eq!(text(tine, "c"), asks("a"));
            closes(tine);
        },
    );
}

/// What is moved to a deleted page begins the file that the page had, in its language, and what is typed there goes on in it.
#[test]
fn a_block_moved_to_a_deleted_page_begins_its_old_file() {
    lives_with(
        &[("pages/a.md", "- one\n- **two**\n"), ("pages/foo.org", "* old\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let foo = page(tine, "foo");
            let print = print_of_page(&foo);
            assert_eq!(
                does(tine, &mut row, What::DeletePage(DeletePage { page: foo.id, print, called: None })),
                ["done"]
            );
            tine.until(|t| t.env.text("/graph/pages/foo.org").is_none());
            let a = page(tine, "a");
            let blocks = vec![a.blocks().last().unwrap().id];
            let to = rules::Place { page: foo.id, under: None, after: None };
            assert_eq!(does(tine, &mut row, What::Move(authority::Move { page: a.id, blocks, to })), ["done"]);
            tine.until(|t| t.env.text("/graph/pages/foo.org").is_some_and(|text| text.contains("* *two*")));
            assert_eq!(tine.env.files("/graph/pages").len(), 2, "{:?}", files(tine));
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            tine.until(|t| t.env.text("/graph/pages/foo.org").is_none());
            tine.until(|t| t.env.text("/graph/pages/a.md").is_some_and(|text| text == "- one\n- **two**\n"));
            closes(tine);
        },
    );
}
