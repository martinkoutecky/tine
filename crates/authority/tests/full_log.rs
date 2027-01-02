//! The drive with Tine's own things is full, that of the graph is not (D10, T15; S048): what is typed still gets into its
//! file, and he is told.
use authority::{Message, News, Told};
use sim_world::{Clock, Env};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const A: &str = "/graph/pages/a.md";
const B: &str = "/graph/pages/b.md";

/// The log's drive has room, or none.
fn has_room(tine: &Tine, has: bool) {
    let space = if has { None } else { Some(0) };
    ["/", "/home"].iter().for_each(|path| tine.env.set(path, |s| s.space = space));
}
fn long() -> String {
    format!("- {}\n- end\n", "long ".repeat(2000)) // more than a line of the log holds; at first the log knows nothing of it
}
fn lives_long(another: fn(&Env), life: impl Fn(&mut Tine) + Clone + 'static) {
    let (long, small) = (long(), "- three\n");
    lives_with(&[("pages/a.md", &long), ("pages/b.md", small)], another, life);
}
/// Whether the file ends so within these seconds.
fn ends(tine: &mut Tine, path: &'static str, end: &'static str, within: u32) {
    let until = tine.env.elapsed() + within * SECOND;
    tine.until(|t| t.env.text(path).unwrap().ends_with(end) || t.env.elapsed() > until);
    let text = tine.env.text(path).unwrap();
    assert!(text.ends_with(end), "{path} ends {:?}", &text[text.len().saturating_sub(40)..]);
}
fn write(tine: &mut Tine, row: &mut Row, page: &str, text: &str) {
    let what = types(tine, page, text);
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
}
/// How often he was told that the log takes nothing.
fn told(tine: &Tine) -> usize {
    let is_it = |n: &News| matches!(n, News::Accepted(a) if a.told.iter().any(|t| matches!(t, Told::NoLog { .. })));
    tine.heard.iter().filter(|(_, news)| is_it(news)).count()
}

#[test]
fn a_long_page_is_saved_without_the_log() {
    lives_long(
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            tine.takes(Message::Listen { sender: row.me, pages: vec![page(tine, "a").id, page(tine, "b").id] });
            has_room(tine, false);
            write(tine, &mut row, "a", " 2");
            write(tine, &mut row, "b", " 2");
            ends(tine, B, "- three 2\n", 10);
            ends(tine, A, "- end 2\n", 10);
            assert_eq!(told(tine), 1);
            for n in ["3", "4", "5"] {
                write(tine, &mut row, "a", n);
                write(tine, &mut row, "b", n);
                passes(tine, 10 * SECOND);
            }
            ends(tine, A, "- end 2345\n", 1);
            ends(tine, B, "- three 2345\n", 1);
            assert_eq!(told(tine), 1);
            has_room(tine, true);
            write(tine, &mut row, "a", "6");
            ends(tine, A, "- end 23456\n", 10);
            assert_eq!(told(tine), 1);
            passes(tine, 40 * SECOND); // then the log is asked again, and takes it: the trouble is over
            write(tine, &mut row, "a", "7");
            ends(tine, A, "- end 234567\n", 10);
            has_room(tine, false);
            write(tine, &mut row, "a", "8");
            ends(tine, A, "- end 2345678\n", 10);
            assert_eq!(told(tine), 2);
            has_room(tine, true);
            closes(tine);
        },
    );
}

/// What another program wrote there meanwhile is joined, not written over.
#[test]
fn also_where_another_program_writes() {
    lives_long(
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            has_room(tine, false);
            for n in ["2", "3"] {
                tine.env.edit_for_good(A, |text| format!("- new{n}\n{text}"));
                write(tine, &mut row, "a", n);
                passes(tine, 10 * SECOND);
            }
            ends(tine, A, "- end23\n", 10);
            let begins = tine.env.text(A).unwrap().starts_with("- new3\n- new2\n- long");
            assert!(begins, "{:?}", &tine.env.text(A).unwrap()[..60]);
            has_room(tine, true);
            closes(tine);
        },
    );
}

/// The log did not take what another program wrote, but it takes the next act, a block moved there: that is no older than what
/// the other one wrote, and the block, which its old page has given away, comes into the file.
#[test]
fn a_block_moved_to_where_another_program_wrote() {
    lives_long(
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            has_room(tine, false);
            tine.env.edit_for_good(A, |text| format!("- {}\n{text}", "other ".repeat(2000)));
            tine.until(|t| told(t) == 1);
            passes(tine, SECOND);
            has_room(tine, true);
            let (a, b) = (page(tine, "a").id, page(tine, "b"));
            let blocks = vec![b.blocks().next().unwrap().id];
            let to = rules::Place { page: a, under: None, after: None };
            let wish = row.wishes(tine, acts::What::Move(acts::Move { page: b.id, blocks, to }));
            row.until_done(tine, wish);
            let until = tine.env.elapsed() + 60 * SECOND;
            tine.until(|t| t.env.text(A).unwrap().starts_with("- three\n- other") || t.env.elapsed() > until);
            assert!(tine.env.text(A).unwrap().starts_with("- three\n- other"));
            closes(tine);
        },
    );
}

/// What was cut stands nowhere else until the log has it: so the page keeps it in its file as long as the log has no room.
#[test]
fn a_long_cut_stays_in_the_file_until_it_is_kept() {
    lives_long(
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let a = page(tine, "a");
            let long = a.blocks().next().unwrap();
            let seen = acts::Seen { block: long.id, print: page::print_of(long, page::Kind::Markdown) };
            has_room(tine, false);
            row.wishes(tine, acts::What::Cut(acts::Cut { page: a.id, blocks: vec![seen], unseen: false }));
            write(tine, &mut row, "b", " 2");
            ends(tine, B, "- three 2\n", 10);
            passes(tine, 60 * SECOND);
            assert!(tine.env.text(A).unwrap().starts_with("- long"));
            assert_eq!(told(tine), 1);
            has_room(tine, true);
            tine.until(|t| t.env.text(A).unwrap() == "- end\n");
            closes(tine);
        },
    );
}

/// Letters for a page that nobody can write on any more, and the log has no room for them: they stand in no file, and all
/// pages are saved. Before the end that is known all the same, and it doesn't end as if everything were safe.
#[test]
fn what_stands_nowhere_is_known_before_the_end() {
    for comes_back in [true, false] {
        let life = move |tine: &mut Tine| {
            let mut row = Row::of(tine);
            let typed = types(tine, "a", &" mine".repeat(1000));
            tine.env.edit_for_good(A, |_| "<<<<<<< here\n- one\n=======\n- two\n>>>>>>> there\n".to_owned());
            passes(tine, 10 * SECOND);
            has_room(tine, false);
            row.wishes(tine, typed);
            passes(tine, 20 * SECOND);
            let end = tine.authority.at_the_end();
            assert!(end.pages.is_empty() && !end.is_saved() && !end.is_logged && end.cannot_log);
            assert!(end.to_keep[0].text.starts_with(b" mine mine") && !end.why_not.is_empty());
            if comes_back {
                has_room(tine, true);
                tine.until(|t| t.authority.at_the_end().is_saved());
                assert_eq!(tine.authority.standing().kept_texts, 2, "what the file has lost, and the letters");
                return closes(tine);
            }
            tine.takes(Message::Close { patience: 2 * SECOND });
            tine.until(|t| t.closed.is_some());
            let Some(authority::Closed::StillUnsaved(left)) = &tine.closed else { panic!("{:?}", tine.closed) };
            assert!(
                left.to_keep[0].text.starts_with(b" mine mine") && !left.is_logged,
                "whoever asks nobody can say it"
            );
        };
        lives_long(|_| {}, life);
    }
}

/// The log can't take a rename, and just then another program writes a file of the new name: that one is a page as any other,
/// and what is typed there comes into its file.
#[test]
fn a_file_of_the_new_name_comes_while_a_rename_is_refused() {
    const NEW: &str = "/graph/pages/new.md";
    const STEP: Duration = Duration::from_millis(10);
    for (before, after) in (0..9).map(|n| (n, 0)).chain((1..9).map(|n| (0, n))) {
        lives_long(
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                let a = page(tine, "a").id;
                has_room(tine, false);
                let puts = |tine: &mut Tine| tine.env.put(NEW, "- his\n");
                if after == 0 {
                    puts(tine);
                    passes(tine, before * STEP);
                }
                let what = acts::RenamePage {
                    page: a,
                    name: "new".into(),
                    is_sure: true,
                    into: vec![],
                    takes_alias: false,
                    had: None,
                };
                let wish = row.wishes(tine, acts::What::RenamePage(what));
                if after > 0 {
                    passes(tine, after * STEP);
                    puts(tine);
                }
                row.until_done(tine, wish);
                assert_eq!(row.answers(tine, wish), ["CannotLog"]);
                has_room(tine, true);
                passes(tine, 30 * SECOND);
                write(tine, &mut row, "new", "!");
                ends(tine, NEW, "- his!\n", 10);
                closes(tine);
            },
        );
    }
}
