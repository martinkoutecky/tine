//! Kept texts are the last net: each is whole, is there exactly as long as its text stands nowhere else, and comes back as the
//! same blocks (D8, D11, C11, C12; S062).
use authority::{
    BackupId, BackupList, Clip, Cut, KeptText, Message, News, OfCore, Page, Paste, PasteAt, PutBack, Restore, Seen,
    Spot, UndoWhich, What,
};
use page::{Answer, Kind, print_of};
use sim_world::{Clock, Env, Files, Settings, Sim, by_chance, every};
use std::sync::Arc;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const A: &str = "/graph/pages/a.md";
const SECOND: Duration = Duration::from_secs(1);

fn does(tine: &mut Tine, row: &mut Row, what: What) -> String {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish).pop().unwrap()
}
fn redo() -> What {
    What::OfCore(OfCore::Redo(UndoWhich::default()))
}
fn puts_back(kept: &KeptText) -> What {
    What::OfCore(OfCore::PutBack(PutBack { text: kept.id }))
}
fn kept(tine: &mut Tine, row: &Row) -> Vec<KeptText> {
    let before = tine.heard.len();
    tine.takes(Message::KeptTexts { sender: row.me });
    let last = |t: &Tine| {
        let mut news = t.heard[before..].iter().rev();
        news.find_map(|(_, news)| if let News::Kept(texts) = news { Some(texts.clone()) } else { None })
    };
    tine.until(|t| last(t).is_some());
    last(tine).unwrap()
}
fn texts(kept: &[KeptText]) -> Vec<&str> {
    kept.iter().map(|k| k.text.as_str()).collect()
}
fn is_deleted_elsewhere(tine: &mut Tine, file: &str) {
    tine.env.remove(file.as_ref()).unwrap();
    passes(tine, 15 * SECOND);
}
fn seen(page: &Page, which: impl Fn(usize) -> bool) -> Vec<Seen> {
    let all = page.blocks().enumerate().filter(|(i, _)| which(*i));
    all.map(|(_, b)| Seen { block: b.id, print: print_of(b, page.kind()) }).collect()
}
fn cuts(page: &Page, which: impl Fn(usize) -> bool) -> What {
    What::Cut(Cut { page: page.id, blocks: seen(page, which), unseen: false })
}
/// What stands on the page: the head, and the blocks with their depths.
fn outline(page: &Page) -> (String, Vec<(u16, String)>) {
    (page.head().text().to_owned(), page.blocks().map(|b| (b.depth, b.text().to_owned())).collect())
}
fn last_cut(tine: &Tine) -> Option<String> {
    match tine.authority.last_cut() {
        Answer::Is(cut) => cut,
        Answer::NotYet => None,
    }
}
fn has_room(tine: &Tine, space: Option<u64>) {
    ["/", "/home"].iter().for_each(|path| tine.env.set(path, |s| s.space = space));
}

/// The lives of Tine one after the other, each closed in good order.
fn two_lives(files: &[(&str, &str)], first: fn(&mut Tine), then: fn(&mut Tine)) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        files.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.limits.steps = 2_000_000;
        sim.program("tine", move |env| {
            for life in [first, then] {
                let mut tine = Tine::open(env).unwrap();
                tine.until(|t| t.page().is_some());
                life(&mut tine);
                closes(&mut tine);
                drop(tine);
                env.sleep(SECOND);
            }
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Another window has written in the second block: that one stays, and what went is what one can paste, and is kept.
#[test]
fn a_cut_of_a_part_keeps_what_it_took() {
    fn cuts_both(tine: &mut Tine) -> Row {
        let (mut row, mut other) = (Row::of(tine), Row::of(tine));
        let both = cuts(&page(tine, "a"), |_| true);
        let typed = types(tine, "a", " changed");
        assert_eq!(does(tine, &mut other, typed), "done");
        assert_eq!(does(tine, &mut row, both), "done");
        passes(tine, 5 * SECOND);
        assert_eq!(tine.env.text(A).as_deref(), Some("- two changed\n"));
        row
    }
    let files = [("pages/a.md", "- one\n- two\n")];
    two_lives(
        &files,
        |tine| {
            cuts_both(tine);
        },
        |tine| {
            let row = Row::of(tine);
            passes(tine, 5 * SECOND);
            assert_eq!((last_cut(tine).as_deref(), texts(&kept(tine, &row))), (Some("- one\n"), vec![]));
        },
    );
    // and if it is not closed in good order, he is told
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, files[0].1);
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            cuts_both(&mut tine);
            drop(tine);
            env.sleep(SECOND);
            let mut tine = Tine::open(env).unwrap();
            let row = Row::of(&mut tine);
            passes(&mut tine, 5 * SECOND);
            assert_eq!(texts(&kept(&mut tine, &row)), ["- one\n"]);
            closes(&mut tine);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// A backup brings the block back that was cut, with older words: those that were cut stand nowhere.
#[test]
fn a_restore_of_older_words_does_not_end_the_cut() {
    two_lives(
        &[("pages/a.md", "- one\n- two\n")],
        |tine| {
            let mut row = Row::of(tine);
            tine.until(|t| !t.authority.snapshot().reading);
            passes(tine, 5 * SECOND);
            tine.takes(Message::Backups { sender: row.me });
            let listed = |t: &Tine| {
                let mut news = t.heard.iter().rev();
                news.find_map(
                    |(_, n)| if let News::Backups(BackupList::Listed(all)) = n { Some(all.clone()) } else { None },
                )
            };
            tine.until(|t| listed(t).is_some());
            let backup = BackupId { of: None, name: listed(tine).unwrap().remove(0).name };
            let typed = types(tine, "a", " new");
            assert_eq!(does(tine, &mut row, typed), "done");
            passes(tine, 5 * SECOND);
            let cut = cuts(&page(tine, "a"), |i| i == 1);
            assert_eq!(does(tine, &mut row, cut), "done");
            passes(tine, 5 * SECOND);
            assert_eq!(does(tine, &mut row, What::OfCore(OfCore::Restore(Restore::All(backup)))), "done");
            passes(tine, 15 * SECOND);
            assert_eq!(tine.env.text(A).as_deref(), Some("- one\n- two\n"));
        },
        |tine| {
            passes(tine, 5 * SECOND);
            assert_eq!(last_cut(tine).as_deref(), Some("- two new\n"));
        },
    );
}

/// The file goes, and what is put back is what stood there: head, blocks, depths and properties.
#[test]
fn what_is_put_back_is_what_went() {
    let pages: &[(&'static str, &'static str)] = &[
        ("md", "status:: open\n\n- IMPORTANT\n- two\n"),
        ("md", "- one\n  id:: 66f0a1b2-0000-4000-8000-000000000001\n  key:: value\n\t- lower\n\t\t- lowest\n- last\n"),
        ("md", "- ---\n- -\n\t- +\n- \n- > a\n  > b\n"),
        ("md", "- code\n  ```\n  - none\n  ```\n- *** \n- two\n  lines\n\n  and a third\n"),
        ("md", "- ```\n- open\n"),
        ("org", "* upper\n** lower\n* last\n"),
        ("org", "#+status: open\n\n* TODO upper\n:PROPERTIES:\n:key: value\n:END:\n*** lower\n* -\n"),
    ];
    for &(ending, was) in pages {
        lives_with(
            &[("pages/a.md", "- stay\n"), (&format!("pages/b.{ending}"), was)],
            |_| {},
            move |tine| {
                let file = format!("/graph/pages/b.{ending}");
                let mut row = Row::of(tine);
                passes(tine, 5 * SECOND);
                let before = outline(&page(tine, "b"));
                is_deleted_elsewhere(tine, &file);
                let there = kept(tine, &row);
                assert_eq!(there.len(), 1, "{was}");
                // once onto the empty page, once behind what somebody else has begun there
                tine.env.put(&file, if ending == "org" { "* other\n" } else { "- other\n" });
                passes(tine, 15 * SECOND);
                assert_eq!(does(tine, &mut row, puts_back(&there[0])), "done");
                passes(tine, 5 * SECOND);
                let (_, blocks) = outline(&page(tine, "b"));
                let (head, all) = before.clone();
                let head = (!head.is_empty()).then_some((0, head));
                let wanted: Vec<_> = [(0, "other".to_owned())].into_iter().chain(head).chain(all).collect();
                assert_eq!(blocks, wanted, "{was}: {:?}", there[0].text);
                assert_eq!(kept(tine, &row), []);
                assert_eq!(does(tine, &mut row, undo()), "done");
                passes(tine, 5 * SECOND);
                assert_eq!(texts(&kept(tine, &row)), texts(&there));
                closes(tine);
            },
        );
        if ending == "org" {
            continue;
        }
        lives_with(
            &[("pages/a.md", "- stay\n"), ("pages/b.md", was)],
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                passes(tine, 5 * SECOND);
                let before = outline(&page(tine, "b"));
                is_deleted_elsewhere(tine, "/graph/pages/b.md");
                let there = kept(tine, &row);
                assert_eq!(does(tine, &mut row, puts_back(&there[0])), "done");
                passes(tine, 5 * SECOND);
                assert_eq!(outline(&page(tine, "b")), before);
                closes(tine);
            },
        );
    }
}

/// The page is in the other language by now: the blocks are the same, said as they are said there.
#[test]
fn an_org_text_goes_back_to_a_page_in_markdown() {
    lives_with(
        &[("pages/a.md", "- stay\n"), ("pages/b.org", "* upper\n** *lower*\n* last\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            is_deleted_elsewhere(tine, "/graph/pages/b.org");
            let there = kept(tine, &row);
            tine.env.put("/graph/pages/b.md", "- other\n");
            passes(tine, 15 * SECOND);
            assert_eq!(does(tine, &mut row, puts_back(&there[0])), "done");
            passes(tine, 5 * SECOND);
            assert_eq!(
                tine.env.text("/graph/pages/b.md").as_deref(),
                Some("- other\n- upper\n\t- **lower**\n- last\n")
            );
            closes(tine);
        },
    );
}

/// Undo and Redo as often as one likes: the text stands on the page or is offered, never both.
#[test]
fn what_is_put_back_again_is_kept_no_more() {
    lives(|tine| {
        let mut row = Row::of(tine);
        is_deleted_elsewhere(tine, A);
        let there = kept(tine, &row);
        assert_eq!(does(tine, &mut row, puts_back(&there[0])), "done");
        for wait in [5 * SECOND, Duration::ZERO] {
            for _ in 0..2 {
                passes(tine, wait);
                assert_eq!(does(tine, &mut row, undo()), "done");
                passes(tine, wait);
                assert_eq!(does(tine, &mut row, redo()), "done");
            }
            passes(tine, 5 * SECOND);
            assert_eq!(kept(tine, &row), []);
            assert_eq!(tine.env.text(A).as_deref(), Some("- one\n- two\n"));
        }
        assert_eq!(does(tine, &mut row, undo()), "done");
        passes(tine, 5 * SECOND);
        assert_eq!(texts(&kept(tine, &row)), ["- one\n- two\n"]);
        closes(tine);
    });
}

/// The drive takes a part of the text and no more, and later all: it is kept once, and whole.
#[test]
fn a_torn_beginning_is_no_kept_text() {
    lives_with(
        &[("pages/a.md", "- Transfer fifty dollars to Pat\n")],
        |_| {},
        |tine| {
            let row = Row::of(tine);
            passes(tine, 6 * SECOND);
            let used: u64 = tine.env.files("/home").iter().map(|f| tine.env.bytes(f).unwrap().len() as u64).sum();
            has_room(tine, Some(used + 13));
            is_deleted_elsewhere(tine, A);
            has_room(tine, None);
            passes(tine, 50 * SECOND);
            assert_eq!(texts(&kept(tine, &row)), ["- Transfer fifty dollars to Pat\n"]);
            closes(tine);
        },
    );
}

/// Signs are words too: a page of nothing but a divider is not empty. One of empty blocks is.
#[test]
fn a_divider_is_a_text() {
    for (text, is_kept) in [("- ---\n", true), ("- -\n", true), ("- \n\t- \n", false)] {
        lives_with(
            &[("pages/a.md", text)],
            |_| {},
            move |tine| {
                let row = Row::of(tine);
                passes(tine, 5 * SECOND);
                is_deleted_elsewhere(tine, A);
                assert_eq!(texts(&kept(tine, &row)), if is_kept { vec![text] } else { vec![] });
                closes(tine);
            },
        );
    }
}

/// Deeds by chance, together: cuts of a part, pastes, texts put back, Undo and Redo, another program that deletes the file,
/// and a drive without room. Every block stands on a page or is kept, never twice, and no text is kept that stands. But he can
/// fetch a single block, by Undo or a paste, of a page that went and is kept whole: then there are two, by his own hand.
/// Likewise if he undoes that a page was put back which has gone again since: it is kept as it was at both times.
#[test]
fn each_block_stands_or_is_kept_whatever_is_done() {
    let times: u64 = std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1);
    if let Some(failure) = by_chance(&deeds, 0..300 * times) {
        panic!("{failure}");
    }
}

const PLAN: [&str; 6] = ["one", "---", "two\nkey:: value", "+++", "...", "six"];

fn deeds(sim: &mut Sim) -> Result<(), String> {
    let env = sim.env();
    env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
    env.put(A, "- one\n\t- ---\n- two\n  key:: value\n\t- +++\n\t\t- ...\n- six\n");
    env.put("/graph/pages/b.md", "- bee\n");
    sim.limits.steps = 2_000_000;
    sim.program("tine", |env| {
        let mut tine = Tine::open(env).unwrap();
        tine.until(|t| t.page().is_some());
        passes(&mut tine, 5 * SECOND);
        let (fate, done) = by_hands(env, &mut tine);
        is_right(&mut tine, &fate, &done);
        let was_kept = {
            let row = Row::of(&mut tine);
            kept(&mut tine, &row).len()
        };
        closes(&mut tine);
        drop(tine);
        env.sleep(SECOND);
        let mut tine = Tine::open(env).unwrap();
        // the page itself may be gone by now
        tine.until(|t| !t.authority.snapshot().reading);
        passes(&mut tine, 5 * SECOND);
        is_right(&mut tine, &fate, &format!("{done}, a start"));
        let row = Row::of(&mut tine);
        assert!(kept(&mut tine, &row).len() >= was_kept);
        closes(&mut tine);
    });
    sim.run()
}

/// Answers with the blocks that were cut and stood nowhere when something else was cut: they may be gone. And with what was
/// done.
fn by_hands(env: &Env, tine: &mut Tine) -> (Fate, String) {
    let mut row = Row::of(tine);
    let (mut clipboard, mut fate, mut done) = (None, Fate::default(), String::new());
    for _ in 0..12 {
        let on = page(tine, ["a", "b"][env.choose(2)]);
        let blocks = on.blocks().count();
        let deed = env.choose(8);
        let stood = all_standing(tine);
        done += &format!("\n{:?} {deed} on {} {:?}: ", env.elapsed(), on.name, outline(&on).1);
        match deed {
            0 | 1 if blocks > 0 => {
                let (from, many) = (env.choose(blocks), 1 + env.choose(3));
                let which = |i: usize| (from..from + many).contains(&i);
                let mut blocks = seen(&on, which);
                // one of them another window has changed, as far as this one knows
                if blocks.len() > 1 && env.choose(3) == 1 {
                    let i = env.choose(blocks.len());
                    blocks[i].print =
                        print_of(&rules::Block::new(blocks[i].block, 0, "else".into(), on.head().id.0), Kind::Markdown);
                }
                let nowhere: Vec<String> = stand(tine, false);
                let ids = blocks.iter().map(|b| b.block).collect();
                let roots: Vec<usize> = on
                    .row()
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| blocks.first().is_some_and(|f| f.block == b.id))
                    .map(|(i, _)| i)
                    .collect();
                let text = page::copied(&on, &roots);
                done += &format!("cuts {text:?}");
                if does(tine, &mut row, What::Cut(Cut { page: on.id, blocks, unseen: false })) == "done" {
                    fate.replaced.extend(nowhere);
                    clipboard = Some((text, Clip { page: on.id, blocks: ids, is_mine: true }));
                }
            }
            2 => {
                let Some((text, clip)) = clipboard.take() else { continue };
                let last = on.blocks().last().unwrap_or(on.head());
                let at = PasteAt::Spot(Spot { page: on.id, block: last.id, behind: last.behind(last.text().len()) });
                // only as the same blocks: other pastes are copies, and what was cut stays kept
                let is_whole = clip
                    .blocks
                    .iter()
                    .all(|b| !tine.authority.snapshot().pages.iter().any(|p| p.blocks().any(|o| o.id == *b)));
                if is_whole && !last.text().contains("::") && text.matches("- ").count() == clip.blocks.len() {
                    done += &does(
                        tine,
                        &mut row,
                        What::Paste(Paste { at, text, instead_of: None, clip: Some(clip), is_plain: false }),
                    );
                }
            }
            3 => {
                let there = kept(tine, &row);
                if !there.is_empty() {
                    let one = &there[env.choose(there.len())];
                    done += &format!("{:?} {}", one.text, does(tine, &mut row, puts_back(one)));
                    // what he had fetched of it is another block by now, also if he has cut that again
                    fate.doubled.extend(blocks_of(&one.text).into_iter().filter(|b| fate.fetched.contains(b)));
                }
            }
            4 => done += &does(tine, &mut row, undo()),
            5 => done += &does(tine, &mut row, redo()),
            6 => {
                let file = format!("/graph/pages/{}.md", on.name);
                passes(tine, 5 * SECOND);
                if env.text(&file).is_some() {
                    has_room(tine, None);
                    passes(tine, 50 * SECOND);
                    let _ = env.remove(file.as_ref());
                    passes(tine, 15 * SECOND);
                    // what he cut there may be kept with the page as it was: pasted now it is a copy
                    clipboard = None;
                }
            }
            _ => {
                let used: u64 = env.files("/home").iter().map(|f| env.bytes(f).unwrap().len() as u64).sum();
                has_room(tine, [Some(used + 10 + 30 * env.choose(4) as u64), None][env.choose(2)]);
            }
        }
        if [2, 4, 5].contains(&deed) {
            fate.fetched.extend(all_standing(tine).into_iter().filter(|b| !stood.contains(b)));
        }
        let all = all_standing(tine);
        fate.doubled.extend(all.iter().filter(|t| all.iter().filter(|other| other == t).count() > 1).cloned());
        passes(tine, Duration::from_millis([0, 200, 2000, 8000][env.choose(4)]));
        if [4, 5].contains(&deed) {
            // a page that was put back went again, and is kept as it was then; now it is also kept as it was before
            let all: Vec<String> = kept(tine, &row).iter().flat_map(|k| blocks_of(&k.text)).collect();
            fate.fetched.extend(all.iter().filter(|t| all.iter().filter(|other| other == t).count() > 1).cloned());
        }
    }
    has_room(tine, None);
    passes(tine, 60 * SECOND);
    (fate, done)
}

#[derive(Default)]
struct Fate {
    /// Cut, and it stood nowhere when something else was cut.
    replaced: Vec<String>,
    /// Fetched by a paste, Undo or Redo: the page that it was on may be kept. Or kept twice, as he has undone that it was put back.
    fetched: Vec<String>,
    /// It has stood twice, after a page of which he had fetched it was put back: two blocks, each with a fate of its own.
    doubled: Vec<String>,
}

fn blocks_of(text: &str) -> Vec<String> {
    let row = page::read(text.as_bytes(), Kind::Markdown, &mut rules::Stamps::of(7)).row;
    row.iter().map(|b| b.text().to_owned()).filter(|t| !t.is_empty()).collect()
}

/// Those of the plan's blocks that stand on a page, or those that don't.
fn stand(tine: &Tine, do_they: bool) -> Vec<String> {
    let all = all_standing(tine);
    PLAN.iter().filter(|w| all.iter().any(|t| t == *w) == do_they).map(|w| (*w).to_owned()).collect()
}
fn all_standing(tine: &Tine) -> Vec<String> {
    let pages = &tine.authority.snapshot().pages;
    let of_page = |p: &Arc<rules::Page>| {
        page::in_file(p)[1..].iter().filter(|b| b.is_here()).map(|b| b.text().to_owned()).collect()
    };
    pages.iter().flat_map::<Vec<String>, _>(of_page).collect()
}

fn is_right(tine: &mut Tine, fate: &Fate, done: &str) {
    let row = Row::of(tine);
    let texts: Vec<String> = kept(tine, &row).into_iter().map(|k| k.text).chain(last_cut(tine)).collect();
    let kept: Vec<String> = texts.iter().flat_map(|text| blocks_of(text)).collect();
    let on_page = all_standing(tine);
    for text in &texts {
        let stands = blocks_of(text).iter().all(|b| on_page.contains(b) && !fate.doubled.contains(b));
        assert!(!stands, "{text:?} is kept and stands: {on_page:?}{done}");
    }
    for words in PLAN {
        let of = |all: &[String]| all.iter().filter(|t| *t == words).count();
        let (stands, is_kept) = (of(&on_page), of(&kept));
        assert!(
            stands <= 1 || fate.doubled.iter().any(|d| d == words),
            "{words:?} stands {stands} times: {on_page:?}{done}"
        );
        let is_fetched = fate.fetched.iter().any(|f| f == words);
        assert!(
            stands + is_kept <= 1 || is_fetched,
            "{words:?} stands on a page and is kept: {on_page:?}, {texts:?}{done}"
        );
        // the last cut is kept in silence while Tine runs
        let is_silent = tine
            .env
            .files("/home")
            .iter()
            .filter(|f| f.contains("/kept/"))
            .any(|f| tine.env.text(f).unwrap().contains(words.lines().next().unwrap()));
        assert!(
            stands + is_kept > 0 || is_silent || fate.replaced.iter().any(|r| r == words),
            "{words:?} is nowhere: {on_page:?}, {texts:?}{done}"
        );
    }
}
