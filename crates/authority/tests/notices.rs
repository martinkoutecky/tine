//! The Undo in a notice takes its own step though more was done since: when it may go, when it waits, and who hears that it is
//! gone (T8, T9, H4).
use acts::{Answers, Clip, News, OfCore, Paste, PasteAt, Reason, Seen, Step, Told, UndoWhich, What};
use page::{Kind, print_of};
use rules::{BlockId, Spot};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const A: &str = "/graph/pages/a.md";
const FOLDED: &str = "- one\n\t- two\n\t\t- three\n";

/// What the wish has done: the step by which a notice takes it back, and what was told of it.
fn done(tine: &mut Tine, row: &mut Row, what: What) -> (Step, Vec<Told>) {
    answer(tine, row, what).unwrap_or_else(|reason| panic!("{reason:?}"))
}
fn answer(tine: &mut Tine, row: &mut Row, what: What) -> Result<(Step, Vec<Told>), Reason> {
    let number = row.wishes(tine, what);
    row.until_done(tine, number);
    let mine = Answers::Wish { sender: row.me, number };
    let is_it = |(to, news): &(_, News)| match news {
        News::Accepted(a) if *to == row.me && a.answers == mine => Some(Ok((Step(a.revision), a.told.clone()))),
        News::Refused(r) if r.answers == mine => Some(Err(r.reason.clone())),
        _ => None,
    };
    tine.heard.iter().find_map(is_it).expect("it is answered")
}
fn takes_back(step: Step) -> What {
    What::OfCore(OfCore::Undo(UndoWhich { page: None, step: Some(step) }))
}
fn redo() -> What {
    What::OfCore(OfCore::Redo(UndoWhich::default()))
}
fn all(tine: &Tine, name: &str) -> Vec<Seen> {
    page(tine, name).blocks().map(|b| Seen { block: b.id, print: print_of(b, Kind::Markdown) }).collect()
}
fn deletes_page(tine: &Tine) -> What {
    let page = page(tine, "a");
    What::DeletePage(acts::DeletePage { page: page.id, print: page::print_of_page(&page), called: None })
}
/// Words in a block of their own, on a page that says nothing.
fn begins(tine: &Tine, row: &mut Row, text: &str) -> What {
    let spot = Spot { page: page(tine, "a").id, block: BlockId(row.stamps.one()), behind: None };
    What::Type(acts::Type { spot, text: text.into(), instead_of: None })
}
fn gone(tine: &Tine, row: &Row) -> Vec<Step> {
    let mine = tine.heard.iter().filter(|(to, _)| *to == row.me);
    mine.filter_map(|(_, n)| if let News::StepsGone(steps) = n { Some(steps.clone()) } else { None })
        .flatten()
        .collect()
}
fn waits_for(answer: &Result<(Step, Vec<Told>), Reason>) -> &str {
    match answer {
        Err(Reason::NewerStep { name, .. } | Reason::UndoneLater { name, .. }) => name,
        other => panic!("{other:?}"),
    }
}

/// Of blocks that were cut and stand elsewhere by now the paste goes first; the notice of the cut keeps its Undo.
#[test]
fn a_cut_whose_blocks_were_pasted_waits_for_the_paste() {
    for is_cut in [true, false] {
        lives_with(
            &[("pages/a.md", FOLDED), ("pages/b.md", "- other\n")],
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                let (from, blocks) = (page(tine, "a").id, all(tine, "a"));
                let ids = blocks.iter().map(|s| s.block).collect();
                let went = match is_cut {
                    true => What::Cut(acts::Cut { page: from, blocks, unseen: true }),
                    false => What::Delete(acts::Delete { page: from, blocks, unseen: true }),
                };
                let (step, _) = done(tine, &mut row, went);
                let to = page(tine, "b");
                let last = to.blocks().last().unwrap();
                let at = PasteAt::Spot(Spot { page: to.id, block: last.id, behind: last.behind(last.text().len()) });
                let clip = Some(Clip { page: from, blocks: ids, is_mine: true });
                let paste = Paste { at, text: FOLDED.into(), instead_of: None, clip, is_plain: false };
                done(tine, &mut row, What::Paste(paste));
                let pasted = "- other\n- one\n\t- two\n\t\t- three\n";
                assert_eq!(text(tine, "b"), pasted);
                assert_eq!(waits_for(&answer(tine, &mut row, takes_back(step))), "b");
                assert_eq!((text(tine, "b").as_str(), gone(tine, &row)), (pasted, vec![]));
                done(tine, &mut row, undo());
                assert_eq!(text(tine, "b"), "- other\n");
                done(tine, &mut row, takes_back(step));
                assert_eq!((text(tine, "a"), text(tine, "b")), (FOLDED.into(), "- other\n".into()));
                assert_eq!(gone(tine, &row), [step]);
                closes(tine);
            },
        );
    }
}

/// He has written on the page again: his words are no other program's, and go first.
#[test]
fn a_page_deleted_and_written_anew_waits_for_what_was_written() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let deletion = deletes_page(tine);
        let (step, _) = done(tine, &mut row, deletion);
        passes(tine, 6 * SECOND);
        let anew = begins(tine, &mut row, "brand new");
        done(tine, &mut row, anew);
        passes(tine, 6 * SECOND);
        assert_eq!(waits_for(&answer(tine, &mut row, takes_back(step))), "a");
        assert_eq!(text(tine, "a"), "- brand new\n");
        done(tine, &mut row, undo());
        done(tine, &mut row, takes_back(step));
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        closes(tine);
        assert_eq!(tine.env.text(A).as_deref(), Some("- one\n- two\n"));
    });
}

/// Another program wrote the file anew. Undo joins both, and Redo leaves what was there before the Undo: the page isn't deleted.
#[test]
fn redo_after_a_deleted_page_was_joined_with_another_s_takes_only_that_back() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let deletion = deletes_page(tine);
        done(tine, &mut row, deletion);
        passes(tine, 6 * SECOND);
        tine.env.put(A, "- theirs\n");
        passes(tine, 12 * SECOND);
        done(tine, &mut row, undo());
        let both = text(tine, "a");
        assert!(["one", "two", "theirs"].iter().all(|word| both.contains(word)), "{both}");
        for _ in 0..2 {
            let (_, told) = done(tine, &mut row, redo());
            assert_eq!((text(tine, "a").as_str(), &told[..]), ("- theirs\n", &[][..]));
            done(tine, &mut row, undo());
            assert_eq!(text(tine, "a"), both);
        }
        closes(tine);
        assert_eq!(tine.env.text(A), Some(both));
    });
}

/// Words written into the new ones, or over them, rest on the replacement; words beside them don't.
#[test]
fn a_replacement_waits_for_what_was_done_to_its_words() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let page = page(tine, "a");
        let parts = page.blocks().map(|b| rules::Letters { page: page.id, block: b.id, runs: b.letters(0..3) });
        let what = What::Replace(acts::Replace { parts: parts.collect(), text: "elm".into() });
        let (step, _) = done(tine, &mut row, what);
        let beside = types(tine, "a", " tree");
        done(tine, &mut row, beside);
        let last = self::page(tine, "a").blocks().last().unwrap().clone();
        let spot = Spot { page: page.id, block: last.id, behind: last.behind(1) };
        done(tine, &mut row, What::Type(acts::Type { spot, text: "XY".into(), instead_of: None }));
        assert_eq!(text(tine, "a"), "- elm\n- eXYlm tree\n");
        assert_eq!(waits_for(&answer(tine, &mut row, takes_back(step))), "a");
        done(tine, &mut row, undo());
        done(tine, &mut row, takes_back(step));
        assert_eq!(text(tine, "a"), "- one\n- two tree\n");
        done(tine, &mut row, undo());
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        closes(tine);
    });
}

/// Every window hears it: when another one has taken the step back, and when it is dropped, as another program wrote over it.
#[test]
fn every_window_hears_that_the_step_of_a_notice_is_gone() {
    lives(|tine| {
        let (mut row, mut other) = (Row::of(tine), Row::of(tine));
        let deletion = deletes_page(tine);
        let (first, _) = done(tine, &mut row, deletion);
        done(tine, &mut other, undo());
        assert_eq!((gone(tine, &row), gone(tine, &other)), (vec![first], vec![first]));
        assert_eq!(answer(tine, &mut row, takes_back(first)), Err(Reason::StepIsGone));

        let page = page(tine, "a");
        let parts = page.blocks().map(|b| rules::Letters { page: page.id, block: b.id, runs: b.letters(0..3) });
        let what = What::Replace(acts::Replace { parts: parts.collect(), text: "elm".into() });
        let (second, _) = done(tine, &mut row, what);
        passes(tine, 1000 * SECOND); // or both wordings would stand
        tine.env.put(A, "- eXlm\n- eXlm\n");
        passes(tine, 12 * SECOND);
        assert_eq!(text(tine, "a"), "- eXlm\n- eXlm\n");
        assert_eq!(answer(tine, &mut row, takes_back(second)), Err(Reason::ChangedByOthers));
        assert_eq!((gone(tine, &row), gone(tine, &other)), (vec![first, second], vec![first, second]));
        closes(tine);
        assert_eq!(tine.env.text(A).as_deref(), Some("- eXlm\n- eXlm\n"));
    });
}

/// Held to a page, a step that reaches another waits there for what was done since; Redo says so of what was undone since.
#[test]
fn a_step_on_two_pages_names_the_one_where_it_waits() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let on = |tine: &Tine, name| UndoWhich { page: Some(page(tine, name).id), step: None };
        let earlier = types(tine, "b", " before");
        done(tine, &mut row, earlier);
        let blocks = vec![page(tine, "a").blocks().last().unwrap().id];
        let to = rules::Place { page: page(tine, "b").id, under: None, after: None };
        done(tine, &mut row, What::Move(acts::Move { page: page(tine, "a").id, blocks, to }));
        let since = types(tine, "b", " since");
        done(tine, &mut row, since);
        let undo_on_a = What::OfCore(OfCore::Undo(on(tine, "a")));
        assert!(matches!(answer(tine, &mut row, undo_on_a), Err(Reason::NewerStep { name, .. }) if name == "b"));
        for _ in 0..3 {
            done(tine, &mut row, undo());
        }
        let redo_on_a = What::OfCore(OfCore::Redo(on(tine, "a")));
        assert!(matches!(answer(tine, &mut row, redo_on_a), Err(Reason::UndoneLater { name, .. }) if name == "b"));
        for _ in 0..3 {
            done(tine, &mut row, redo());
        }
        assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), ("- one\n", "- two\n- three before since\n"));
        closes(tine);
    });
}
