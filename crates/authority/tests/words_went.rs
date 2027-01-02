//! Another program writes back a page it had read long ago, and words typed since are gone: a sign says so, once (chapter 12).
//! And the history is emptied at the user's word. Over the real store in the simulated world.
use authority::{
    Compared, Message, News, OfCore, OldText, OldTextSeen, PageId, RenamePage, Restore, Sender, WentFrom, What,
};
use sim_world::*;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const LONG: Duration = Duration::from_secs(11 * 60);
/// With settings, as every graph of Logseq has them: they are read before the pages are listed.
const FILES: &[(&str, &str)] =
    &[("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- three\n"), ("logseq/config.edn", "{:meta/version 1}\n")];
const A: &str = "/graph/pages/a.md";
const OLD: &str = "- one\n- two\n";

/// The pages that have the sign, as some window was told last.
fn went(tine: &Tine) -> Vec<String> {
    lost(tine).into_iter().map(|went| went.page).collect()
}
fn lost(tine: &Tine) -> Vec<WentFrom> {
    let said = |(_, n): &(_, News)| if let News::WordsWent(all) = n { Some(all.clone()) } else { None };
    tine.heard.iter().rev().find_map(said).unwrap_or_default()
}
/// The answer to it that comes last in so much time.
fn answer<T>(tine: &mut Tine, asks: Message, is_it: impl Fn(&News) -> Option<T>) -> T {
    let before = tine.heard.len();
    tine.takes(asks);
    passes(tine, 5 * SECOND);
    tine.heard[before..].iter().rev().find_map(|(_, news)| is_it(news)).expect("an answer")
}
fn old_texts(tine: &mut Tine, sender: Sender, page: PageId) -> Vec<OldTextSeen> {
    let is_it = |news: &News| if let News::OldTexts { texts, .. } = news { Some(texts.clone()) } else { None };
    answer(tine, Message::OldTexts { sender, page }, is_it)
}
fn writes(tine: &mut Tine, row: &mut Row, name: &str, words: &str) {
    let what = types(tine, name, words);
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    passes(tine, 5 * SECOND);
}
fn another_writes(tine: &mut Tine, text: &str) {
    tine.env.put(A, text);
    passes(tine, 30 * SECOND);
}
fn life(run: impl Fn(&mut Tine, &mut Row) + Clone + 'static) {
    lives_with(
        FILES,
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            tine.until(|t| !t.authority.snapshot().reading);
            run(tine, &mut row);
            closes(tine);
        },
    );
}

#[test]
fn a_copy_from_long_ago() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        passes(tine, LONG);
        another_writes(tine, OLD);
        assert_eq!(tine.env.text(A).as_deref(), Some(OLD));
        assert_eq!(went(tine), ["a"]);
        another_writes(tine, "- one\n- two\n- his\n");
        assert_eq!(went(tine), ["a"], "told once");
    });
}

/// The drive of the log is full, so the note of what went finds no place. It is offered now and then, and not without a pause:
/// that would keep a processor busy until there is room.
#[test]
fn the_log_has_no_room_for_the_note() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        passes(tine, LONG);
        ["/", "/home"].iter().for_each(|path| tine.env.set(path, |drive| drive.space = Some(0)));
        another_writes(tine, OLD);
        assert_eq!(went(tine), ["a"]);
        for n in 0..30 {
            writes(tine, row, "b", &format!(" {n}")); // until no new log can be made
        }
        passes(tine, 60 * SECOND);
        ["/", "/home"].iter().for_each(|path| tine.env.set(path, |drive| drive.space = None));
        passes(tine, 60 * SECOND);
        assert_eq!(went(tine), ["a"]);
    });
}

#[test]
fn a_copy_from_just_now_takes_nothing_away() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        another_writes(tine, OLD);
        assert_eq!(text(tine, "a"), "- one\n- two more\n");
        assert!(went(tine).is_empty());
    });
}

/// Nothing was ever typed on this page: what stood there at the start is said by no log until somebody writes over it.
#[test]
fn what_stood_there_first() {
    long_ago(|env, mut tine| {
        const C: &str = "/graph/pages/c.md";
        closes(&mut tine);
        env.put(C, "- four\n");
        let (mut tine, _) = next(env, tine);
        env.put(C, "- five\n");
        passes(&mut tine, 30 * SECOND);
        closes(&mut tine);
        let (mut tine, _) = next(env, tine);
        let row = Row::of(&mut tine);
        let page_c = page(&tine, "c").id;
        let all = old_texts(&mut tine, row.me, page_c);
        let of_history = all.iter().filter(|text| matches!(text.from, OldText::Version(_)));
        assert_eq!(of_history.count(), 2, "{all:?}");
        closes(&mut tine);
    });
}

/// The first word is gone from the page, the second was put back: how old each is decides that, and the sign does not ask.
#[test]
fn some_came_back_and_some_did_not() {
    life(|tine, row| {
        writes(tine, row, "a", " first");
        passes(tine, LONG);
        writes(tine, row, "a", " second");
        another_writes(tine, OLD);
        let now = text(tine, "a");
        assert_eq!(went(tine).is_empty(), now.contains("first"), "{now:?}");
        assert!(now.contains("second"), "{now:?}");
    });
}

#[test]
fn whoever_had_read_them_may_take_them_away() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        another_writes(tine, "- one\n- two more\n- his\n");
        passes(tine, LONG);
        another_writes(tine, "- one\n- two\n- his\n");
        assert_eq!(tine.env.text(A).as_deref(), Some("- one\n- two\n- his\n"));
        assert!(went(tine).is_empty(), "he has shown that he knew them");
    });
}

#[test]
fn what_he_took_away_was_not_ours() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        passes(tine, LONG);
        another_writes(tine, "- else\n- two more\n");
        assert_eq!(tine.env.text(A).as_deref(), Some("- else\n- two more\n"));
        assert!(went(tine).is_empty());
    });
}

#[test]
fn while_tine_was_closed() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        FILES.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.limits.steps = 40_000;
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| !t.authority.snapshot().reading);
            let mut row = Row::of(&mut tine);
            writes(&mut tine, &mut row, "a", " more");
            closes(&mut tine);
            drop(tine);
            env.sleep(LONG);
            env.put(A, OLD);
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| !t.authority.snapshot().reading);
            assert!(went(&tine).is_empty(), "nobody is there to hear it");
            let _row = Row::of(&mut tine);
            passes(&mut tine, 2 * SECOND);
            assert_eq!((text(&tine, "a").as_str(), went(&tine)), (OLD, vec!["a".to_owned()]));
            closes(&mut tine);
            // the next run tells it again
            for (text, stays) in [(OLD, true), ("- one\n- two\n- and more\n", false)] {
                drop(tine);
                env.sleep(LONG);
                env.put(A, text);
                tine = Tine::open(env).unwrap();
                tine.until(|t| !t.authority.snapshot().reading);
                let _row = Row::of(&mut tine);
                passes(&mut tine, 2 * SECOND);
                assert_eq!(went(&tine), if stays { vec!["a"] } else { vec![] });
                closes(&mut tine);
            }
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Tine is started again and again, until nothing but the history knows what was typed on the page.
fn long_ago(run: impl Fn(&Env, Tine) + Clone + 'static) {
    let run = move |sim: &mut Sim| {
        let (env, run) = (sim.env(), run.clone());
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        FILES.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.limits.steps = 2_000_000;
        sim.program("tine", move |env| {
            let mut tine = starts(env);
            let mut row = Row::of(&mut tine);
            writes(&mut tine, &mut row, "a", " more");
            writes(&mut tine, &mut row, "a", " and more");
            for _ in 0..2 {
                closes(&mut tine);
                drop(tine);
                tine = starts(env);
                let mut row = Row::of(&mut tine);
                writes(&mut tine, &mut row, "b", " else");
                passes(&mut tine, LONG);
                passes(&mut tine, LONG);
            }
            run(env, tine);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}
fn starts(env: &Env) -> Tine {
    env.sleep(SECOND); // the one before lets go
    let mut tine = Tine::open(env).unwrap();
    tine.until(|t| !t.authority.snapshot().reading);
    tine
}
/// The next start after one that has closed, and the words he is told of. Then the logs of before are given up.
fn next(env: &Env, tine: Tine) -> (Tine, Vec<String>) {
    drop(tine);
    let mut tine = starts(env);
    let _row = Row::of(&mut tine);
    passes(&mut tine, 60 * SECOND);
    let told = lost(&tine).into_iter().flat_map(|went| went.words.into_keys()).collect();
    passes(&mut tine, LONG);
    passes(&mut tine, LONG);
    (tine, told)
}
fn is_silent(env: &Env, mut tine: Tine) {
    for _ in 0..3 {
        let told;
        closes(&mut tine);
        (tine, told) = next(env, tine);
        assert_eq!(told, [""; 0], "he knows it");
    }
    closes(&mut tine);
}

/// A laptop that was off for two weeks: its old page comes when the log knows nothing of what was typed since.
#[test]
fn an_older_version_comes_after_a_restart() {
    long_ago(|env, mut tine| {
        let mut row = Row::of(&mut tine);
        another_writes(&mut tine, "- one\n- two\n- his\n");
        assert_eq!(text(&tine, "a"), "- one\n- two\n- his\n");
        assert!(went(&tine).is_empty(), "nobody can say whether he knew them");
        let what = types(&tine, "a", " more and more");
        let wish = row.wishes(&mut tine, what);
        row.until_done(&mut tine, wish);
        passes(&mut tine, LONG);
        another_writes(&mut tine, OLD);
        assert_eq!(text(&tine, "a"), OLD);
        let words = |tine: &Tine| lost(tine)[0].words.clone().into_iter().collect::<Vec<_>>();
        assert_eq!(words(&tine), [("and".to_owned(), 1), ("more".to_owned(), 2)]);
        let page_a = page(&tine, "a").id;
        tine.takes(Message::LookedBack(page_a));
        is_silent(env, tine);
    });
}

/// The same, with nothing typed since the start: the history alone can say it.
#[test]
fn an_older_version_comes_and_only_the_history_knows() {
    long_ago(|env, mut tine| {
        let _row = Row::of(&mut tine);
        another_writes(&mut tine, OLD);
        let words: Vec<_> = lost(&tine).into_iter().flat_map(|went| went.words.into_keys()).collect();
        assert_eq!(words, ["and", "more"]);
        let page_a = page(&tine, "a").id;
        tine.takes(Message::LookedBack(page_a));
        is_silent(env, tine);
    });
}

#[test]
fn an_older_version_came_while_tine_was_closed() {
    long_ago(|env, mut tine| {
        closes(&mut tine);
        env.put(A, OLD);
        let (mut tine, told) = next(env, tine);
        assert_eq!(told, ["and", "more"]);
        let page_a = page(&tine, "a").id;
        tine.takes(Message::LookedBack(page_a));
        is_silent(env, tine);
    });
}

/// Nobody was there to hear it, or the program was closed before the history could say anything: the next start says it.
#[test]
fn a_start_that_nobody_sees() {
    for stays in [Some(60 * SECOND), Some(Duration::from_millis(1)), None] {
        long_ago(move |env, mut tine| {
            closes(&mut tine);
            env.put(A, OLD);
            drop(tine);
            env.sleep(SECOND);
            let mut tine = Tine::open(env).unwrap();
            if let Some(stays) = stays {
                tine.until(|t| !t.authority.snapshot().reading);
                passes(&mut tine, stays);
            }
            closes(&mut tine);
            let (mut tine, told) = next(env, tine);
            assert_eq!(told, ["and", "more"], "after {stays:?}");
            closes(&mut tine);
            let (mut tine, told) = next(env, tine);
            assert_eq!(told, ["and", "more"], "he has not looked at them");
            let page_a = page(&tine, "a").id;
            tine.takes(Message::LookedBack(page_a));
            is_silent(env, tine);
        });
    }
}

/// The sign of the run before is there at once, and so is the button beside it.
#[test]
fn it_is_all_right_while_pages_are_read() {
    long_ago(|env, mut tine| {
        closes(&mut tine);
        env.put(A, OLD);
        let (mut tine, told) = next(env, tine);
        assert_eq!(told, ["and", "more"]);
        closes(&mut tine);
        drop(tine);
        env.sleep(SECOND);
        let mut tine = Tine::open(env).unwrap();
        let _row = Row::of(&mut tine);
        tine.until(|t| t.authority.snapshot().pages.iter().any(|p| p.name == "a"));
        assert!(tine.authority.snapshot().reading);
        assert_eq!(went(&tine), ["a"]);
        let page_a = page(&tine, "a").id;
        tine.takes(Message::LookedBack(page_a));
        passes(&mut tine, 60 * SECOND);
        assert!(went(&tine).is_empty());
        is_silent(env, tine);
    });
}

/// What he takes back himself, he knows.
#[test]
fn what_tine_takes_back_gives_no_sign() {
    long_ago(|env, mut tine| {
        let row = &mut Row::of(&mut tine);
        let page_a = page(&tine, "a").id;
        let all = old_texts(&mut tine, row.me, page_a);
        let from = all.last().unwrap().from.clone();
        let wish = row.wishes(&mut tine, What::OfCore(OfCore::Restore(Restore::Page { page: page_a, from })));
        row.until_done(&mut tine, wish);
        passes(&mut tine, LONG);
        assert_eq!(tine.env.text(A).as_deref(), Some(OLD));
        assert!(went(&tine).is_empty());
        is_silent(env, tine);
    });
}

/// `git stash` and `git stash pop`, or another branch and back: a sign that stayed would soon be looked at no more.
#[test]
fn the_sign_goes_when_the_words_are_back() {
    life(|tine, row| {
        writes(tine, row, "a", " call the roofer");
        let newer = tine.env.text(A).unwrap();
        passes(tine, LONG);
        for _ in 0..2 {
            another_writes(tine, OLD);
            assert_eq!(went(tine), ["a"]);
            another_writes(tine, "- one\n- two\n- the roofer\n");
            assert_eq!(went(tine), ["a"], "not all of them");
            another_writes(tine, &newer);
            assert!(went(tine).is_empty());
            passes(tine, LONG);
        }
        another_writes(tine, OLD);
        writes(tine, row, "a", " the");
        assert_eq!(went(tine), ["a"]);
        writes(tine, row, "a", " roofer to call");
        assert!(went(tine).is_empty(), "typed again, in another order: {:?}", lost(tine));
    });
}

/// Which version has them the page's words say, not the time: the words of the first loss were gone when the second came.
#[test]
fn the_versions_that_had_the_words() {
    life(|tine, row| {
        writes(tine, row, "a", " first");
        passes(tine, LONG);
        another_writes(tine, OLD);
        writes(tine, row, "a", " second and third");
        passes(tine, LONG);
        another_writes(tine, OLD);
        writes(tine, row, "a", " else");
        let page_a = page(tine, "a").id;
        let all = old_texts(tine, row.me, page_a);
        let versions = all.iter().filter(|text| matches!(text.from, OldText::Version(_)));
        let had: Vec<_> = versions.map(|text| (text.had, text.changed)).collect();
        let one = Some((1, 1));
        assert_eq!(had, [(0, one), (0, one), (3, one), (0, one), (1, one), (0, None)]);
        assert_eq!(went(tine), ["a"]);
        tine.takes(Message::LookedBack(page_a));
        passes(tine, SECOND);
        assert!(went(tine).is_empty());
        assert!(old_texts(tine, row.me, page_a).iter().all(|text| text.had == 0));
    });
}

#[test]
fn an_open_text_stands_beside_the_page_as_it_is() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        let page_a = page(tine, "a").id;
        let from = old_texts(tine, row.me, page_a)[0].from.clone();
        let is_it = |news: &News| if let News::OldText { beside, .. } = news { Some(beside.clone()) } else { None };
        let first = answer(tine, Message::OldText { sender: row.me, page: page_a, from }, is_it).unwrap();
        assert!(matches!(first[..], [Compared::Same(_)]), "it is today's");
        let before = tine.heard.len();
        let since = |tine: &Tine| tine.heard[before..].iter().filter_map(|(_, news)| is_it(news)).collect::<Vec<_>>();
        another_writes(tine, "- one\n- two more\n- his\n");
        let told = since(tine);
        let [Ok(now)] = &told[..] else { panic!("once: {told:?}") };
        assert!(
            matches!(&now[..], [Compared::Same(_), Compared::Other { then, now }] if then.is_empty() && now.len() == 1)
        );
        writes(tine, row, "b", " else");
        assert_eq!(since(tine).len(), 1, "another page");
        tine.takes(Message::LooksNoMore { sender: row.me });
        writes(tine, row, "a", " now");
        assert_eq!(since(tine).len(), 1);
    });
}

/// What was typed a moment before is saved first: else what stood there would come into the history behind the emptying.
#[test]
fn a_password_goes() {
    life(|tine, row| {
        writes(tine, row, "b", " else");
        writes(tine, row, "a", " gone");
        passes(tine, LONG);
        another_writes(tine, OLD);
        assert_eq!(went(tine), ["a"]);
        writes(tine, row, "a", " password");
        let wish = row.wishes(tine, undo());
        row.until_done(tine, wish);
        assert!(tine.env.text(A).unwrap().contains("password"), "taken off the page, and not yet out of the file");
        let page_a = page(tine, "a").id;
        let before = tine.heard.len();
        tine.takes(Message::Empty { sender: row.me, page: Some(page_a) });
        let answered = |t: &Tine| {
            t.heard[before..]
                .iter()
                .find_map(|(_, n)| if let News::Emptied { failed, .. } = n { Some(failed.clone()) } else { None })
        };
        tine.until(|t| answered(t).is_some());
        assert_eq!(answered(tine), Some(None));
        passes(tine, 10 * SECOND);
        let mut texts = |name: &str| {
            let id = page(tine, name).id;
            let before = tine.heard.len();
            tine.takes(Message::OldTexts { sender: row.me, page: id });
            let listed = |t: &Tine| {
                t.heard[before..]
                    .iter()
                    .find_map(|(_, n)| if let News::OldTexts { texts, .. } = n { Some(texts.clone()) } else { None })
            };
            tine.until(|t| listed(t).is_some());
            listed(tine).unwrap().into_iter().filter(|t| matches!(t.from, OldText::Version(_))).count()
        };
        assert_eq!(texts("b"), 2, "those of the other page stay");
        assert!(texts("a") <= 1);
        assert!(went(tine).is_empty(), "nothing has the words any more");
        let drawer = tine
            .env
            .files("/home")
            .into_iter()
            .filter(|f| f.contains("/log/") || f.contains("/history/") || f.contains("/kept/"));
        for file in drawer {
            let text = String::from_utf8_lossy(&tine.env.bytes(&file).unwrap()).into_owned();
            assert!(!text.contains("password"), "{file}: {text}");
        }
    });
}

/// The kept text is of the page that had the name then, not of the one that has it now: it may be the only copy.
#[test]
fn a_kept_text_goes_along_with_its_page() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        tine.env.remove(std::path::Path::new(A)).unwrap();
        passes(tine, 30 * SECOND);
        tine.takes(Message::KeptTexts { sender: row.me });
        let kept = |tine: &mut Tine| {
            passes(tine, 5 * SECOND);
            let said = |(_, n): &(_, News)| if let News::Kept(all) = n { Some(all.clone()) } else { None };
            let last = tine.heard.iter().rev().find_map(said).unwrap();
            last.into_iter().map(|k| (k.name, k.text)).collect::<Vec<_>>()
        };
        let mine = |name: &str| vec![(name.to_owned(), "- one\n- two more\n".to_owned())];
        assert_eq!(kept(tine), mine("a"));
        let id = page(tine, "a").id;
        let wish = row.wishes(
            tine,
            What::RenamePage(RenamePage {
                page: id,
                name: "c".into(),
                is_sure: true,
                into: vec![],
                takes_alias: false,
                had: None,
            }),
        );
        row.until_done(tine, wish);
        assert_eq!(kept(tine), mine("c"));
        another_writes(tine, "- new\n");
        assert_ne!(page(tine, "a").id, id);
        for (name, left) in [("a", mine("c")), ("c", vec![])] {
            let page = Some(page(tine, name).id);
            tine.takes(Message::Empty { sender: row.me, page });
            assert_eq!(kept(tine), left);
        }
    });
}

/// Else what is owed would bring back into the history what was to go.
#[test]
fn nothing_is_emptied_while_a_page_cannot_be_saved() {
    life(|tine, row| {
        writes(tine, row, "a", " more");
        tine.env.set_allowed("/graph/pages", true, false).unwrap();
        let what = types(tine, "a", " now");
        row.wishes(tine, what);
        passes(tine, 15 * SECOND);
        let empties = |tine: &mut Tine, page: Option<PageId>| {
            let before = tine.heard.len();
            tine.takes(Message::Empty { sender: row.me, page });
            let answered = |t: &Tine| {
                t.heard[before..]
                    .iter()
                    .find_map(|(_, n)| if let News::Emptied { failed, .. } = n { Some(failed.is_some()) } else { None })
            };
            tine.until(|t| answered(t).is_some());
            answered(tine) == Some(true)
        };
        let (a, b) = (page(tine, "a").id, page(tine, "b").id);
        assert!(empties(tine, Some(a)) && empties(tine, None), "refused, with the reason");
        assert!(!empties(tine, Some(b)), "that page owes nothing");
        tine.env.set_allowed("/graph/pages", true, true).unwrap();
        tine.until(|t| t.env.text(A).unwrap().contains("now"));
        passes(tine, 5 * SECOND);
        assert!(!empties(tine, None));
    });
}

/// Whether the log still has what was typed, or the history alone, or one at this start and the other at the next.
#[test]
fn sent_away_it_does_not_come_again_at_the_next_start() {
    let times = [SECOND, 5 * 60 * SECOND, LONG];
    let all = times.iter().flat_map(|a| times.iter().flat_map(move |b| times.map(|c| (*a, *b, c))));
    for (open, closed, waits) in all {
        let run = move |sim: &mut Sim| {
            let env = sim.env();
            env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
            FILES.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
            sim.limits.steps = 2_000_000;
            sim.program("tine", move |env| {
                let mut tine = starts(env);
                let mut row = Row::of(&mut tine);
                writes(&mut tine, &mut row, "a", " more");
                passes(&mut tine, open);
                closes(&mut tine);
                drop(tine);
                env.sleep(closed);
                env.put(A, OLD);
                let mut tine = starts(env);
                let _row = Row::of(&mut tine);
                passes(&mut tine, 60 * SECOND);
                let is_put_back = open + closed < 10 * 60 * SECOND && text(&tine, "a") != OLD;
                assert_eq!(went(&tine).is_empty(), is_put_back, "{open:?} open, {closed:?} closed");
                let page_a = page(&tine, "a").id;
                tine.takes(Message::LookedBack(page_a));
                passes(&mut tine, waits);
                for _ in 0..3 {
                    closes(&mut tine);
                    drop(tine);
                    tine = starts(env);
                    let _row = Row::of(&mut tine);
                    passes(&mut tine, 60 * SECOND);
                    assert!(went(&tine).is_empty(), "{open:?} open, {closed:?} closed, {waits:?} until the next start");
                }
                closes(&mut tine);
            });
            sim.run()
        };
        if let Some(failure) = every(&run, 0, 1).failure {
            panic!("{failure}");
        }
    }
}
