//! Old texts come back from a backup (chapter 12): of one page or of all, over the real store in the simulated world.
use authority::{
    BackupId, BackupList, Compared, DeletePage, Message, News, OfCore, OldText, OldTextSeen, RenamePage, Restore,
    RestoreCut, Sender, Set, Told, What, WouldRestore,
};
use page::{Kept, Setting, print_of_page};
use sim_world::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

/// The old text again, out of the comparison with today's.
fn then(beside: &[Compared]) -> String {
    let lines = beside.iter().flat_map(|some| -> Vec<String> {
        match some {
            Compared::Same(lines) => lines.clone(),
            Compared::Other { then, .. } => {
                then.iter().map(|line| line.iter().map(|part| part.text.as_str()).collect()).collect()
            }
        }
    });
    lines.map(|line| line + "\n").collect()
}

const SECOND: Duration = Duration::from_secs(1);
const NO_LIMITS: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 40_000 };
const FILES: &[(&str, &str)] = &[
    ("logseq/config.edn", "{:favorites [\"b\"]}\n"),
    ("logseq/custom.css", "p { color: red }\n"),
    ("pages/a.md", "- one\n- two\n"),
    ("pages/b.md", "- three\n  id:: 65f0c0de-0000-4000-8000-000000000001\n\t- four\n"),
    ("pages/c.md", "- five\n"),
];
const A: &str = "/graph/pages/a.md";
const CSS: &str = "/graph/logseq/custom.css";

/// All files that a backup holds, and no other.
fn files(env: &Env) -> Vec<(String, String)> {
    let mut all: Vec<_> = ["logseq", "pages"]
        .iter()
        .flat_map(|folder| env.files(&format!("/graph/{folder}")))
        .filter(|f| !f.contains("/.") && !f.contains("/bak/") && !f.ends_with("tine-graph-id"))
        .map(|f| (f["/graph/".len()..].to_owned(), env.text(&f).unwrap()))
        .collect();
    all.sort();
    all
}
fn as_it_was() -> Vec<(String, String)> {
    FILES.iter().map(|(path, text)| ((*path).into(), (*text).into())).collect()
}
fn does(tine: &mut Tine, row: &mut Row, what: What) -> String {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish).pop().unwrap()
}
/// The first answer that is one.
fn asks<T>(tine: &mut Tine, message: Message, answer: impl Fn(&News) -> Option<T>) -> T {
    let before = tine.heard.len();
    tine.takes(message);
    let heard = |t: &Tine| t.heard[before..].iter().find_map(|(_, news)| answer(news));
    tine.until(|t| heard(t).is_some());
    heard(tine).unwrap()
}
/// The newest first, and whether each was made before a restoring.
fn backups(tine: &mut Tine, row: &Row) -> Vec<(BackupId, bool)> {
    let all = asks(tine, Message::Backups { sender: row.me }, |news| match news {
        News::Backups(BackupList::Listed(all)) => Some(all.clone()),
        _ => None,
    });
    all.into_iter().map(|b| (BackupId { of: None, name: b.name }, b.before_restoring)).collect()
}
/// The backup that is made when all is read.
fn first(tine: &mut Tine, row: &Row) -> BackupId {
    tine.until(|t| !t.authority.snapshot().reading);
    passes(tine, 5 * SECOND);
    let mut all = backups(tine, row);
    assert_eq!(all.len(), 1);
    all.pop().unwrap().0
}
fn all_of(backup: &BackupId) -> What {
    What::OfCore(OfCore::Restore(Restore::All(backup.clone())))
}
fn of_backup(name: &str, backup: &BackupId) -> OldText {
    OldText::Backup { backup: backup.clone(), file: format!("pages/{name}.md") }
}
fn one_of(tine: &Tine, name: &str, backup: &BackupId) -> What {
    let from = of_backup(name, backup);
    What::OfCore(OfCore::Restore(Restore::Page { page: page(tine, name).id, from }))
}
fn deletes(tine: &Tine, name: &str) -> What {
    let page = page(tine, name);
    What::DeletePage(DeletePage { page: page.id, print: print_of_page(&page), called: None })
}
fn told(tine: &Tine) -> Vec<Told> {
    let news =
        tine.heard.iter().filter_map(|(_, n)| if let News::Accepted(a) = n { Some(a.told.clone()) } else { None });
    news.flatten().collect()
}
fn restored(files: usize, left_out: &[&str]) -> Told {
    Told::Restored { files, left_out: left_out.iter().map(|f| (*f).to_owned()).collect(), before: None }
}

/// Every way in which a graph can have changed since.
fn changes(tine: &mut Tine, row: &mut Row) {
    let typed = types(tine, "a", " now");
    assert_eq!(does(tine, row, typed), "done");
    let what = deletes(tine, "b");
    assert_eq!(does(tine, row, what), "done");
    let what = What::RenamePage(RenamePage {
        page: page(tine, "c").id,
        name: "D".into(),
        is_sure: false,
        into: vec![],
        takes_alias: false,
        had: None,
    });
    assert_eq!(does(tine, row, what), "done");
    let what = What::OfCore(OfCore::Set(Set { setting: Setting::Favorites(vec![Kept::Page("a".into())]) }));
    assert_eq!(does(tine, row, what), "done");
    tine.env.put("/graph/pages/new.md", "- made since\n");
    tine.env.put(CSS, "p { color: blue }\n");
    passes(tine, 15 * SECOND);
    assert_ne!(files(&tine.env), as_it_was());
}

#[test]
fn all_there_and_back() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            changes(tine, &mut row);
            let since = files(&tine.env);
            let before = tine.authority.snapshot().pages.iter().count();
            let me = row.me;
            let would = |tine: &mut Tine| {
                let asks_that = Message::WouldRestore { sender: me, backup: backup.clone() };
                asks(tine, asks_that, |news| match news {
                    News::WouldRestore { would, .. } => Some(would.clone().unwrap()),
                    _ => None,
                })
            };
            assert_eq!(would(tine), WouldRestore { change: 1, come_back: 2, go: 2 });
            assert_eq!(tine.authority.snapshot().pages.iter().count(), before, "a question begins no page");

            assert_eq!(does(tine, &mut row, all_of(&backup)), "done");
            passes(tine, 15 * SECOND);
            assert_eq!(files(&tine.env), as_it_was());
            assert_eq!(would(tine), WouldRestore::default());
            assert_eq!(text(tine, "a"), "- one\n- two\n");
            let is_restored = |t: &Told| matches!(t, Told::Restored { left_out, .. } if left_out.is_empty());
            assert!(told(tine).iter().any(is_restored), "{:?}", told(tine));
            assert!(trash(&tine.env).contains(&"- made since\n".into()));
            assert!(trash(&tine.env).contains(&"p { color: blue }\n".into()));
            let now = backups(tine, &row);
            assert!(now[0].1, "what stood before is never let go: {now:?}");

            assert!(!told(tine).iter().any(|t| matches!(t, Told::Kept { .. })), "all was in its file");

            // the pages by Undo, and all of it by the backup made before
            assert_eq!(does(tine, &mut row, undo()), "done");
            let way_on = Told::OnlyPagesBack { backup: now[0].0.name.clone() };
            assert!(told(tine).contains(&way_on), "{:?}", told(tine));
            passes(tine, 15 * SECOND);
            let pages =
                |all: Vec<(String, String)>| all.into_iter().filter(|f| f.0.starts_with("pages")).collect::<Vec<_>>();
            assert_eq!(pages(files(&tine.env)), pages(since.clone()));
            assert_eq!(does(tine, &mut row, all_of(&now[0].0)), "done");
            passes(tine, 15 * SECOND);
            assert_eq!(files(&tine.env), since);
            closes(tine);
        },
    );
}

/// What is not in its file yet when it is asked for is in the backup made before; what is written while that is made is
/// among the kept texts.
#[test]
fn what_is_typed_just_before_and_meanwhile() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let (mut row, mut other) = (Row::of(tine), Row::of(tine));
            let backup = first(tine, &row);
            let typed = types(tine, "a", " before");
            row.wishes(tine, typed);
            let wish = row.wishes(tine, all_of(&backup));
            let zips = |t: &Tine| t.env.files("/home").iter().filter(|f| f.ends_with(".zip")).count();
            tine.until(|t| zips(t) == 2 || row.is_done(t, wish));
            assert!(!row.is_done(tine, wish));
            let typed = types(tine, "a", " meanwhile");
            other.wishes(tine, typed);
            row.until_done(tine, wish);
            assert_eq!(row.answers(tine, wish).last().unwrap(), "done");
            assert_eq!(text(tine, "a"), "- one\n- two\n");
            passes(tine, 15 * SECOND);
            assert_eq!(files(&tine.env), as_it_was());
            let kept = asks(tine, Message::KeptTexts { sender: row.me }, |news| match news {
                News::Kept(all) => Some(all.iter().map(|k| k.text.clone()).collect::<Vec<_>>()),
                _ => None,
            });
            assert_eq!(kept, ["- one\n- two before meanwhile\n"]);
            let a = page(tine, "a").id;
            assert!(told(tine).contains(&Told::Kept { page: a }), "he is told where it went");
            let before = backups(tine, &row).remove(0).0;
            let what = one_of(tine, "a", &before);
            assert_eq!(does(tine, &mut row, what), "done");
            assert_eq!(text(tine, "a"), "- one\n- two before\n");
            closes(tine);
        },
    );
}

/// The log has no room for it: nothing is restored, and what stands on the page as before is not kept beside it.
#[test]
fn what_was_not_restored_keeps_nothing() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let (mut row, mut other) = (Row::of(tine), Row::of(tine));
            let has_room =
                |t: &Tine, space| ["/", "/home"].iter().for_each(|path| t.env.set(path, |s| s.space = space));
            let backup = first(tine, &row);
            let wish = row.wishes(tine, all_of(&backup));
            let zips = |t: &Tine| t.env.files("/home").iter().filter(|f| f.ends_with(".zip")).count();
            tine.until(|t| zips(t) == 2 || row.is_done(t, wish));
            let typed = types(tine, "a", " meanwhile");
            other.wishes(tine, typed);
            has_room(tine, Some(0));
            row.until_done(tine, wish);
            assert_eq!(row.answers(tine, wish).last().unwrap(), "CannotLog");
            has_room(tine, None);
            passes(tine, 60 * SECOND);
            assert_eq!(tine.env.text("/graph/pages/a.md").as_deref(), Some("- one\n- two meanwhile\n"));
            let kept = asks(tine, Message::KeptTexts { sender: row.me }, |news| match news {
                News::Kept(all) => Some(all.iter().map(|k| k.text.clone()).collect::<Vec<_>>()),
                _ => None,
            });
            assert_eq!(kept, [""; 0]);
            closes(tine);
        },
    );
}

/// Another program takes the line away on which he writes, and it takes a while to be believed: when the backup is made his
/// letters are in no file, though they are older than the wish.
#[test]
fn letters_that_wait_for_another_programs_version() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            tine.env.edit_for_good("/graph/pages/a.md", |_| "- one\n".into());
            let typed = types(tine, "a", " mine");
            row.wishes(tine, typed);
            passes(tine, SECOND);
            assert_eq!(does(tine, &mut row, all_of(&backup)), "done");
            passes(tine, 15 * SECOND);
            assert_eq!(files(&tine.env), as_it_was());
            let kept = asks(tine, Message::KeptTexts { sender: row.me }, |news| match news {
                News::Kept(all) => Some(all.iter().map(|k| k.text.clone()).collect::<Vec<_>>()),
                _ => None,
            });
            assert!(kept.iter().any(|text| text.contains(" mine")), "{kept:?}");
            closes(tine);
        },
    );
}

#[test]
fn one_page() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            changes(tine, &mut row);
            let since = files(&tine.env);
            let what = one_of(tine, "a", &backup);
            assert_eq!(does(tine, &mut row, what), "done");
            passes(tine, 15 * SECOND);
            let mut wanted = since.clone();
            wanted.iter_mut().filter(|f| f.0 == "pages/a.md").for_each(|f| f.1 = "- one\n- two\n".into());
            assert_eq!(files(&tine.env), wanted, "nothing else has changed");
            assert_eq!(does(tine, &mut row, undo()), "done");
            passes(tine, 15 * SECOND);
            assert_eq!(files(&tine.env), since);
            // a deleted one, and one that was not there
            let what = one_of(tine, "b", &backup);
            assert_eq!(does(tine, &mut row, what), "done");
            tine.until(|t| t.env.text("/graph/pages/b.md").as_deref() == Some(FILES[3].1));
            let what = one_of(tine, "new", &backup);
            assert_eq!(does(tine, &mut row, what), "NoOldText");
            closes(tine);
        },
    );
}

/// The oldest of as many as are kept: the one made before it does not push it out.
#[test]
fn one_page_from_the_oldest_backup() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let oldest = first(tine, &row);
            tine.takes(Message::KeepBackups(2));
            for n in 0..3 {
                let typed = types(tine, "a", &format!(" {n}"));
                assert_eq!(does(tine, &mut row, typed), "done");
                passes(tine, 5 * SECOND);
                let what = one_of(tine, "a", &oldest);
                assert_eq!(does(tine, &mut row, what), "done");
                assert_eq!(text(tine, "a"), "- one\n- two\n");
            }
            closes(tine);
        },
    );
}

/// What is set while the restoring waits is in no backup, so it stays, and he is told.
#[test]
fn a_setting_changed_meanwhile() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let (mut row, mut other) = (Row::of(tine), Row::of(tine));
            let backup = first(tine, &row);
            let sets = |page: &str| {
                What::OfCore(OfCore::Set(Set { setting: Setting::Favorites(vec![Kept::Page(page.into())]) }))
            };
            assert_eq!(does(tine, &mut row, sets("a")), "done");
            let wish = row.wishes(tine, all_of(&backup));
            let zips = |t: &Tine| t.env.files("/home").iter().filter(|f| f.ends_with(".zip")).count();
            tine.until(|t| zips(t) == 2);
            other.wishes(tine, sets("c"));
            row.until_done(tine, wish);
            passes(tine, 5 * SECOND);
            assert!(tine.env.text("/graph/logseq/config.edn").unwrap().contains("\"c\""));
            assert_eq!(told(tine), [restored(0, &["logseq/config.edn"])]);
            closes(tine);
        },
    );
}

/// Styles are on their way into their file while it is put back: it holds one of the two whole, and who wrote them hears which.
#[test]
fn styles_saved_meanwhile() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            let was = tine.env.text(CSS).unwrap();
            let wish = row.wishes(tine, all_of(&backup));
            let held = |text: &str| Some(text.as_bytes().into());
            let came = tine.authority.save_styles(held(&was), held("p { color: red }\n"));
            row.until_done(tine, wish);
            passes(tine, 15 * SECOND);
            let (said, now) = (came.try_iter().last(), tine.env.text(CSS).unwrap());
            match said {
                Some(authority::StylesSaved::Yes) => assert!([&*was, "p { color: red }\n"].contains(&&*now), "{now}"),
                Some(authority::StylesSaved::Changed(holds)) => assert_eq!(holds.as_deref(), Some(now.as_bytes())),
                other => panic!("{other:?}"),
            }
            closes(tine);
        },
    );
}

/// Which texts there are, and one of them to be looked at.
#[test]
fn what_a_page_was() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            changes(tine, &mut row);
            let id = page(tine, "a").id;
            let all = asks(tine, Message::OldTexts { sender: row.me, page: id }, |news| match news {
                News::OldTexts { page, texts, failed: None } if *page == id => Some(texts.clone()),
                _ => None,
            });
            assert!(all.is_sorted_by_key(|text| std::cmp::Reverse(text.at)), "{all:?}");
            let from = of_backup("a", &backup);
            let is_it = |seen: &&OldTextSeen| seen.from == from && seen.bytes == 12;
            assert_eq!(all.iter().filter(is_it).count(), 1, "{all:?}");
            let mut text = |from: OldText| {
                asks(tine, Message::OldText { sender: row.me, page: id, from }, |news| match news {
                    News::OldText { beside, .. } => Some(beside.as_deref().map(then).map_err(String::clone)),
                    _ => None,
                })
            };
            let was = Ok("- one\n- two\n".to_owned());
            assert_eq!(text(from), was);
            // and the same out of the history, by the same act
            let versions = all.iter().filter(|seen| matches!(seen.from, OldText::Version(_)));
            let texts: Vec<_> = versions.map(|seen| (seen.from.clone(), text(seen.from.clone()))).collect();
            let from = texts.iter().find(|(_, text)| *text == was).expect("what stood there first").0.clone();
            let what = What::OfCore(OfCore::Restore(Restore::Page { page: id, from }));
            let now = tine.env.text(A);
            assert_eq!(does(tine, &mut row, what), "done");
            tine.until(|t| t.env.text(A).as_deref() == Some("- one\n- two\n"));
            assert_eq!(does(tine, &mut row, undo()), "done");
            tine.until(|t| t.env.text(A) == now);
            let what = Restore::Page { page: id, from: OldText::Version("no such".into()) };
            let said = does(tine, &mut row, What::OfCore(OfCore::Restore(what)));
            assert!(said.starts_with("CannotReadBackup"), "{said}");
            closes(tine);
        },
    );
}

/// Whatever a window has asked for: it closes before the store has answered, and nothing in the core is for it any more. A
/// comparison that nobody closes would be made anew at each save, with the graph held.
#[test]
fn nothing_is_left_of_a_window_that_closed_before_its_answer() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            changes(tine, &mut row);
            let id = page(tine, "a").id;
            let all = asks(tine, Message::OldTexts { sender: row.me, page: id }, |news| match news {
                News::OldTexts { texts, .. } => Some(texts.clone()),
                _ => None,
            });
            let mut from: Vec<OldText> = all.into_iter().map(|seen| seen.from).collect();
            from.retain(|from| matches!(from, OldText::Version(_)));
            from.truncate(1);
            from.push(of_backup("a", &backup));
            let looks = from.into_iter().map(|from| -> Asks {
                Box::new(move |sender| Message::OldText { sender, page: id, from: from.clone() })
            });
            let mut questions: Vec<Asks> = looks.collect();
            assert_eq!(questions.len(), 2);
            questions.push(Box::new(move |sender| Message::OldTexts { sender, page: id }));
            let of_its_dialog = questions.len();
            questions.push(Box::new(|sender| Message::Backups { sender }));
            questions.push(Box::new(|sender| Message::Shelves { sender, without: None }));
            questions.push(Box::new(|sender| Message::Trash { sender }));
            for (i, question) in questions.iter().enumerate() {
                for leaves in [|sender| Message::Gone { sender }, |sender| Message::LooksNoMore { sender }] {
                    let window = Row::of(tine);
                    tine.takes(question(window.me));
                    let leaves = leaves(window.me);
                    if matches!(leaves, Message::LooksNoMore { .. }) && i >= of_its_dialog {
                        continue;
                    }
                    tine.takes(leaves);
                    let before = tine.heard.len();
                    passes(tine, 5 * SECOND);
                    let typed = types(tine, "a", " more");
                    assert_eq!(does(tine, &mut row, typed), "done");
                    passes(tine, 15 * SECOND);
                    let is_late = |news: &News| {
                        matches!(
                            news,
                            News::OldText { .. }
                                | News::OldTexts { .. }
                                | News::Backups(_)
                                | News::Shelves(_)
                                | News::Trash(_)
                        )
                    };
                    let late = tine.heard[before..].iter().find(|(to, news)| *to == window.me && is_late(news));
                    assert!(late.is_none(), "question {i}: {late:?}");
                }
            }
            closes(tine);
        },
    );
}
type Asks = Box<dyn Fn(Sender) -> Message>;

/// S057: a page that can't be saved now: nothing is restored until that is settled.
#[test]
fn not_while_a_page_cannot_be_saved() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            tine.env.set_allowed("/graph/pages", true, false).unwrap();
            let typed = types(tine, "a", " now");
            row.wishes(tine, typed);
            passes(tine, 15 * SECOND);
            let a = page(tine, "a").id;
            assert_eq!(does(tine, &mut row, all_of(&backup)), format!("CannotWrite({a:?}, \"pages/a.md\")"));
            assert_eq!(text(tine, "a"), "- one\n- two now\n");
            tine.env.set_allowed("/graph/pages", true, true).unwrap();
            tine.until(|t| t.env.text(A).unwrap().contains("now"));
            passes(tine, 2 * SECOND);
            assert_eq!(does(tine, &mut row, all_of(&backup)), "done");
            assert_eq!(told(tine), [restored(1, &[])]);
            closes(tine);
        },
    );
}

/// Another program has written there, and nobody has noticed it yet.
#[test]
fn what_has_only_just_changed() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            tine.env.put(A, "- one\n- his\n");
            tine.env.put("/graph/pages/new.md", "- made since\n");
            assert_eq!(does(tine, &mut row, all_of(&backup)), "done");
            passes(tine, 15 * SECOND);
            assert_eq!(files(&tine.env), as_it_was());
            assert_eq!(text(tine, "a"), "- one\n- two\n");
            closes(tine);
        },
    );
}

/// A damaged one is not used, nor one that isn't there.
#[test]
fn not_from_a_damaged_backup() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            changes(tine, &mut row);
            let since = files(&tine.env);
            let zip = tine.env.files("/home").into_iter().find(|f| f.ends_with(&backup.name)).unwrap();
            tine.env.put(&zip, "PK");
            let nobody = BackupId { of: Some("nobody".into()), name: backup.name.clone() };
            for backup in [backup, nobody] {
                let said = does(tine, &mut row, all_of(&backup));
                assert!(said.starts_with("CannotReadBackup"), "{said}");
            }
            assert_eq!(files(&tine.env), since);
            closes(tine);
        },
    );
}

/// What is said of restores that ended in the middle.
fn cuts(tine: &Tine) -> Vec<Option<RestoreCut>> {
    tine.heard
        .iter()
        .filter_map(|(_, n)| if let News::RestoreCut(cut) = n { Some(cut.clone()) } else { None })
        .collect()
}

/// It ended after the looks were back. It is said at every start until he goes one of the two ways, or leaves it so.
#[test]
fn cut_off_in_the_middle() {
    let runs = |way: fn(&mut Tine, &mut Row, RestoreCut)| {
        let run = move |sim: &mut Sim| {
            let env = sim.env();
            env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
            FILES.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
            sim.program("tine", move |env| {
                let Some(mut tine) = Tine::open(env) else { return };
                let mut row = Row::of(&mut tine);
                if env.life() == 0 {
                    let backup = first(&mut tine, &row);
                    env.put(CSS, "p { color: blue }\n");
                    env.put(A, "- one\n- two now\n");
                    passes(&mut tine, 15 * SECOND);
                    env.say("restores");
                    does(&mut tine, &mut row, all_of(&backup));
                } else {
                    tine.until(|t| !t.authority.snapshot().reading);
                    passes(&mut tine, 15 * SECOND);
                    let is_half = env.text(CSS).as_deref() == Some(FILES[1].1)
                        && env.text(A).as_deref() == Some("- one\n- two now\n");
                    if let (true, Some(Some(cut))) = (is_half, cuts(&tine).pop()) {
                        env.say("was cut");
                        way(&mut tine, &mut row, cut);
                        assert_eq!(cuts(&tine).last(), Some(&None), "it is over");
                        let sender = Row::of(&mut tine).me;
                        passes(&mut tine, SECOND);
                        let late = tine.heard.iter().any(|(to, n)| *to == sender && matches!(n, News::RestoreCut(_)));
                        assert!(!late, "a new window hears nothing of it");
                        env.put("/graph/tried", "yes");
                    }
                }
                tine.takes(Message::LastNumber { sender: row.me, request: 1, number: row.number });
                closes(&mut tine);
                if env.text("/graph/tried").is_some() {
                    assert!(!env.files("/home").iter().any(|f| f.ends_with("/replacing")), "the note is struck out");
                }
            });
            sim.limits = Limits { in_turn: true, kills: 1, ..NO_LIMITS };
            sim.run()?;
            if env.text("/graph/tried").is_some() { Err("tried".into()) } else { Ok(()) }
        };
        let failure = every(&run, 1, 3000).failure.expect("it is cut off somewhere").to_string();
        assert!(failure.contains("tried"), "{failure}");
    };
    runs(|tine, row, cut| {
        assert_eq!(does(tine, row, all_of(&cut.backup)), "done");
        passes(tine, 5 * SECOND);
        assert_eq!(files(&tine.env), as_it_was());
    });
    runs(|tine, row, cut| {
        assert_eq!(does(tine, row, all_of(&cut.before.unwrap())), "done");
        passes(tine, 5 * SECOND);
        assert_eq!(tine.env.text(CSS).as_deref(), Some("p { color: blue }\n"));
        assert_eq!(tine.env.text(A).as_deref(), Some("- one\n- two now\n"));
    });
    runs(|tine, _, _| {
        tine.takes(Message::LeaveRestoreCut);
        passes(tine, SECOND);
    });
}

/// Killed wherever it may be, while another program writes: the pages are all as they were then or all as they are, and
/// no text is gone.
#[test]
fn whole_or_not_at_all() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        FILES.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.program("tine", move |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| !t.authority.snapshot().reading);
            if env.life() == 0 {
                let mut row = Row::of(&mut tine);
                let backup = first(&mut tine, &row);
                env.put("/graph/pages/new.md", "- made since\n");
                env.put(CSS, "p { color: blue }\n");
                env.put(A, "- one\n- two now\n");
                passes(&mut tine, 15 * SECOND);
                env.say("restores");
                env.put("/home/began", "");
                does(&mut tine, &mut row, all_of(&backup));
                assert_eq!(cuts(&tine), [], "it is done");
                tine.takes(Message::LastNumber { sender: row.me, request: 1, number: row.number });
            } else {
                Row::of(&mut tine);
                passes(&mut tine, 5 * SECOND);
                let (css, a) = (env.text(CSS), env.text(A));
                if (css.as_deref(), a.as_deref()) == (Some(FILES[1].1), Some("- one\n- two now\n")) {
                    assert!(
                        matches!(cuts(&tine)[..], [Some(_)]),
                        "the looks are back, the pages are not, and nobody says so"
                    );
                } else if a.as_deref() == Some(FILES[2].1) && css.as_deref() == Some(FILES[1].1) {
                    assert_eq!(cuts(&tine), [], "all is back");
                }
            }
            closes(&mut tine);
        });
        sim.limits = Limits { in_turn: true, kills: 1, power_losses: 1, ..NO_LIMITS };
        sim.run()?;
        if env.text("/home/began").is_none() {
            return Ok(()); // it had not begun
        }
        let there = |path: &str| env.text(&format!("/graph/pages/{path}"));
        let is_back = there("a.md").as_deref() == Some("- one\n- two\n") && there("new.md").is_none();
        let is_not = there("a.md").as_deref() == Some("- one\n- two now\n") && there("new.md").is_some();
        let is_whole =
            |f: &(String, String)| FILES.contains(&(&f.0, &f.1)) || f.0.contains("a.md") || f.0.contains("new.md");
        let css = env.text(CSS);
        let is_there =
            css.as_deref() == Some("p { color: blue }\n") || trash(&env).contains(&"p { color: blue }\n".into());
        let others = files(&env).into_iter().find(|f| f.0 != "logseq/custom.css" && !is_whole(f));
        let is_first = there("a.md").as_deref() == Some("- one\n- two\n") && css.as_deref() == Some(FILES[1].1);
        let new_is_kept = there("new.md").is_some() || trash(&env).contains(&"- made since\n".into()) || is_first;
        if (is_back || is_not || is_first) && is_there | is_first && others.is_none() && new_is_kept {
            Ok(())
        } else {
            Err(format!("by half: {:?} {:?}", files(&env), trash(&env)))
        }
    };
    let searched = every(&run, 1, 3000);
    println!("{} runs, {}", searched.runs, if searched.complete { "all there are" } else { "not all" });
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}

/// Somebody has brought in so many pages, doesn't like it, and restores what was before.
fn goes_back_behind(pages: usize) -> usize {
    let looked = Rc::new(RefCell::new(0));
    let found = looked.clone();
    lives_with(
        FILES,
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            let backup = first(tine, &row);
            let text: String = (0..40).map(|i| format!("- block {i}\n")).collect();
            (0..pages).for_each(|i| tine.env.put(&format!("/graph/pages/brought {i}.md"), &text));
            passes(tine, 20 * SECOND);
            let before = tine.in_queue.blocks;
            assert_eq!(does(tine, &mut row, all_of(&backup)), "done");
            *found.borrow_mut() = tine.in_queue.blocks - before;
            passes(tine, 15 * SECOND);
            assert_eq!(files(&tine.env), as_it_was());
        },
    );
    looked.take()
}

/// It grew with the square of the pages: 3,000 of them would have ended the program.
#[test]
fn ten_times_as_many_pages_go_for_ten_times_the_cost() {
    let (few, many) = (goes_back_behind(4), goes_back_behind(40));
    println!("4 pages: {few}, 40 pages: {many}");
    assert!(many < 12 * few, "4 pages: {few}, 40 pages: {many}");
}

/// Tine itself, that it can be opened a second time.
fn first_life(files: &[(&str, &str)], life: impl Fn(Tine) + Clone + 'static) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        for (path, text) in files {
            env.put(&format!("/graph/{path}"), text);
        }
        sim.limits.steps = 100000;
        let life = life.clone();
        sim.program("tine", move |env| {
            let mut t = Tine::open(env).unwrap();
            t.until(|t| t.page().is_some());
            life(t);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Each file of the backup is a page of its own.
#[test]
fn two_files_of_one_name() {
    first_life(
        &[("pages/a.md", "- stay\n"), ("pages/one/log.md", "- north\n"), ("pages/two/log.md", "- south\n")],
        |mut before| {
            let t = &mut before;
            let row = Row::of(t);
            let b = first(t, &row);
            closes(t);
            let env = t.env.clone();
            drop(before);
            env.sleep(SECOND);
            for p in ["one", "two"] {
                env.remove(format!("/graph/pages/{p}/log.md").as_ref()).unwrap();
            }
            let t = &mut Tine::open(&env).unwrap();
            passes(t, 10 * SECOND);
            let mut row = Row::of(t);
            let status = does(t, &mut row, all_of(&b));
            passes(t, 15 * SECOND);
            assert_eq!((status.as_str(), told(t)), ("done", vec![restored(2, &[])]));
            closes(t);
            assert_eq!(env.text("/graph/pages/one/log.md").as_deref(), Some("- north\n"));
            assert_eq!(env.text("/graph/pages/two/log.md").as_deref(), Some("- south\n"));
        },
    );
}

/// Meanwhile the page has got the name of another one that the backup has too.
#[test]
fn what_was_looked_at_comes_back() {
    lives_with(
        FILES,
        |_| {},
        |t| {
            let mut row = Row::of(t);
            let b = first(t, &row);
            let p = page(t, "a").id;
            let old = one_of(t, "a", &b);
            let typed = types(t, "a", " now");
            assert_eq!(does(t, &mut row, typed), "done");
            passes(t, 5 * SECOND);
            let preview =
                asks(t, Message::OldText { sender: row.me, page: p, from: of_backup("a", &b) }, |n| match n {
                    News::OldText { beside: Ok(x), .. } => Some(then(x)),
                    _ => None,
                });
            let mut other = Row::of(t);
            let del = deletes(t, "b");
            assert_eq!(does(t, &mut other, del), "done");
            passes(t, 5 * SECOND);
            let rename = What::RenamePage(RenamePage {
                page: p,
                name: "b".into(),
                is_sure: true,
                into: vec![],
                takes_alias: false,
                had: None,
            });
            assert_eq!(does(t, &mut other, rename), "done");
            passes(t, 5 * SECOND);
            let status = does(t, &mut row, old);
            passes(t, 10 * SECOND);
            closes(t);
            assert_eq!((status.as_str(), t.env.text("/graph/pages/b.md")), ("done", Some(preview)));
        },
    );
}

/// Backups that were made before 31 December hold notes that are attachments: they stay as they are.
#[test]
fn attachments_are_left_alone() {
    let files =
        [("pages/a.md", "- one\n"), ("assets/notes.md", "- a paper\n"), ("assets/paper.edn", "{:highlights []}\n")];
    lives_with(
        &files,
        |_| {},
        move |t| {
            let mut row = Row::of(t);
            let backup = first(t, &row);
            t.env.put("/graph/assets/notes.md", "- a newer paper\n");
            t.env.put("/graph/assets/paper.edn", "{:highlights [1]}\n");
            passes(t, 5 * SECOND);
            assert_eq!(does(t, &mut row, all_of(&backup)), "done");
            passes(t, 5 * SECOND);
            assert_eq!(t.env.text("/graph/assets/notes.md").as_deref(), Some("- a newer paper\n"));
            assert_eq!(t.env.text("/graph/assets/paper.edn").as_deref(), Some(files[2].1), "what he marked in a PDF");
            closes(t);
        },
    );
}
