//! One page goes into another (chapter 04, "Merging"), over the real store in the simulated world.
use authority::{DeletePage, Message, RenamePage, Spot, Told, Type, What};
use sim_world::{Env, Limits, Settings, Sim, every};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const FILES: &[(&str, &str)] = &[
    ("pages/a.md", "alias:: other\nstatus:: open\n\n- first\n\t- under\n"),
    ("pages/b.md", "status:: done\n\n- two\n"),
    ("pages/c.md", "- see [[a]] and #other\n"),
    ("logseq/config.edn", "{:favorites [\"a\" \"c\"]}\n"),
];
const WHOLE: &str = "status:: done\nalias:: other\n\n- two\n- status:: open\n- first\n\t- under\n";

fn merge(tine: &Tine) -> What {
    let (page, into) = (page(tine, "a").id, vec![page(tine, "b").id]);
    What::RenamePage(RenamePage { page, name: "b".into(), is_sure: false, into, takes_alias: false, had: None })
}
fn does(tine: &mut Tine, row: &mut Row, what: What) -> Vec<String> {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish)
}
/// Typed in the empty row of this page.
fn mine(page: rules::PageId, row: &mut Row) -> What {
    let spot = Spot { page, block: row.stamps.block(), behind: None };
    What::Type(Type { spot, text: "mine".into(), instead_of: None })
}
fn there(env: &Env, page: &str) -> Option<String> {
    env.text(&format!("/graph/pages/{page}.md"))
}

#[test]
fn there_and_back() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let what = merge(tine);
            assert_eq!(does(tine, &mut row, what), ["done"]);
            tine.until(|t| there(&t.env, "a").is_none() && there(&t.env, "b").as_deref() == Some(WHOLE));
            tine.until(|t| there(&t.env, "c").as_deref() == Some("- see [[b]] and #other\n"));
            let config = |t: &Tine| t.env.text("/graph/logseq/config.edn").unwrap();
            tine.until(|t| config(t).contains("[\"b\" \"c\"]"));
            let is_told = |(_, news): &(_, authority::News)| matches!(news, authority::News::Accepted(a) if matches!(a.told[..], [Told::StandsApart { .. }]));
            assert!(tine.heard.iter().any(is_told));
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            for (path, text) in FILES {
                tine.until(|t| t.env.text(&format!("/graph/{path}")).as_deref() == Some(text));
            }
            closes(tine);
        },
    );
}

/// A page goes into one that has no file, takes its name, and is deleted; then somebody writes on the other one. Its file is
/// begun anew, and the deletion is over all the same.
#[test]
fn written_on_after_it_was_deleted() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let [a, b] = ["a", "b"].map(|name| page(tine, name));
            let deletes = |page: &rules::Page| {
                What::DeletePage(DeletePage { page: page.id, print: page::print_of_page(page), called: None })
            };
            assert_eq!(does(tine, &mut row, deletes(&a)), ["done"]);
            tine.until(|t| there(&t.env, "a").is_none());
            let into = vec![a.id];
            let what = RenamePage { page: b.id, name: "a".into(), is_sure: true, into, takes_alias: false, had: None };
            assert_eq!(does(tine, &mut row, What::RenamePage(what)), ["done"]);
            tine.until(|t| there(&t.env, "a").is_some());
            let b = tine.authority.snapshot().pages.get(b.id).unwrap().clone();
            assert_eq!(does(tine, &mut row, deletes(&b)), ["done"]);
            let spot = Spot { page: a.id, block: row.stamps.block(), behind: None };
            let typed = What::Type(Type { spot, text: "mine".into(), instead_of: None });
            assert_eq!(does(tine, &mut row, typed), ["done"]);
            tine.until(|t| there(&t.env, "a").as_deref() == Some("- mine\n"));
            closes(tine);
        },
    );
}

/// `b` has gone into `a`, and `a` is called `b` since: so the page that was `b` has the name `a` now, and no file.
fn change_names(tine: &mut Tine, row: &mut Row) -> [rules::PageId; 2] {
    let pages = tine.authority.snapshot().pages.clone();
    let of_file = |file| pages.iter().find(|p| p.file.as_deref() == Some(file)).unwrap().id;
    let [a, b] = ["pages/a.md", "pages/b.md"].map(of_file);
    for (page, name, into) in [(b, "a", vec![a]), (a, "b", vec![])] {
        let what = RenamePage { page, name: name.into(), is_sure: true, into, takes_alias: false, had: None };
        assert_eq!(does(tine, row, What::RenamePage(what)), ["done"]);
    }
    tine.until(|t| there(&t.env, "a").is_none());
    [a, b]
}

/// Who still writes on a page that has only its name writes in the file of that name, also if a second file has it: then
/// the page is called by its name with its file, and the word stood in no file at all.
#[test]
fn written_on_where_two_files_have_the_name() {
    lives_with(
        &[("pages/a.md", "- one\n"), ("pages/b.md", "- two\n"), ("pages/0/a.md", "- three\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let [_, b] = change_names(tine, &mut row);
            tine.env.put("/graph/pages/a.md", "- his\n");
            passes(tine, 10 * SECOND);
            let typed = mine(b, &mut row);
            assert_eq!(does(tine, &mut row, typed), ["done"]);
            passes(tine, 10 * SECOND);
            assert_eq!(there(&tine.env, "a").as_deref(), Some("- his\n- mine\n"));
            closes(tine);
        },
    );
}

/// The file that the page would get has come meanwhile, and is another page's, as its title says: nothing is taken that
/// could stand in no file.
#[test]
fn written_on_where_the_file_has_another_title() {
    lives_with(
        &[("pages/a.md", "- one\n"), ("pages/b.md", "- two\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let [_, b] = change_names(tine, &mut row);
            tine.env.put("/graph/pages/a.md", "title:: Lantern\n\n- his\n");
            passes(tine, 10 * SECOND);
            let typed = mine(b, &mut row);
            assert_eq!(does(tine, &mut row, typed), [format!("ReadOnly({b:?}, FileOf(\"Lantern\"))")]);
            tine.takes(Message::KeptTexts { sender: row.me });
            let is_kept = |news: &authority::News| matches!(news, authority::News::Kept(all) if all.iter().any(|kept| kept.text == "mine"));
            tine.until(|t| t.heard.iter().any(|(_, news)| is_kept(news)));
            closes(tine);
        },
    );
}

/// The old file begun anew, by who still writes on the page that has only its name: the blocks that went along are not on
/// both pages, whatever another program writes in their place.
#[test]
fn a_block_that_went_along_stands_once() {
    lives_with(
        &[("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- three\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let [a, b] = change_names(tine, &mut row);
            let typed = mine(b, &mut row);
            assert_eq!(does(tine, &mut row, typed), ["done"]);
            tine.env.put("/graph/pages/a.md", "- his\n");
            passes(tine, 20 * SECOND);
            assert_eq!(there(&tine.env, "a").as_deref(), Some("- mine\n- his\n"));
            assert_eq!(there(&tine.env, "b").as_deref(), Some("- one\n- two\n- three\n"));
            let pages = tine.authority.snapshot().pages.clone();
            let of = |page| pages.get(page).unwrap().blocks().map(|b| b.id).collect::<Vec<_>>();
            assert!(of(a).iter().all(|block| !of(b).contains(block)), "{:?} {:?}", pages.get(a), pages.get(b));
            closes(tine);
        },
    );
}

/// S047, S099: somebody still writes where the page was, in a window and by another program.
#[test]
fn what_is_written_where_it_was() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let was = page(tine, "a").id;
            let what = merge(tine);
            assert_eq!(does(tine, &mut row, what), ["done"]);
            let spot = Spot { page: was, block: row.stamps.block(), behind: None };
            let typed = What::Type(Type { spot, text: "mine".into(), instead_of: None });
            assert_eq!(does(tine, &mut row, typed), ["done"]);
            passes(tine, 15 * SECOND);
            tine.env.put("/graph/pages/a.md", "- his\n");
            passes(tine, 15 * SECOND);
            let files = tine.env.files("/graph/pages");
            let all: String = files.iter().filter_map(|f| tine.env.text(f)).collect();
            for text in ["first", "two", "under", "open", "mine", "his"] {
                assert_eq!(all.matches(text).count(), 1, "{text}: {all}");
            }
            assert_eq!(there(&tine.env, "a").as_deref(), Some("- his\n"));
            closes(tine);
        },
    );
}

/// S046: killed wherever it may be, and once more; it is finished at the next start, and nothing stands twice.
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
                let what = merge(&tine);
                does(&mut tine, &mut row, what);
                tine.takes(Message::LastNumber { sender: row.me, request: 1, number: row.number });
            }
            closes(&mut tine);
        });
        let calm = Limits {
            faults: 0,
            clock_jumps: 0,
            laggards: false,
            in_turn: true,
            steps: 40_000,
            kills: 2,
            power_losses: 1,
        };
        sim.limits = calm;
        sim.run()?;
        let are = ["a", "b", "c"].map(|page| there(&env, page));
        let before = [0, 1, 2].map(|i| Some(FILES[i].1.to_owned()));
        let after = [None, Some(WHOLE.to_owned()), Some("- see [[b]] and #other\n".to_owned())];
        if are == before || are == after { Ok(()) } else { Err(format!("by half: {are:?}")) }
    };
    let searched = every(&run, 1, 3000);
    println!("{} runs, {}", searched.runs, if searched.complete { "all there are" } else { "not all" });
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}

/// Another program adds to either file at every moment of the merge: what it wrote stands somewhere, as all the rest does.
#[test]
fn he_writes_while_it_goes_on() {
    for path in ["/graph/pages/a.md", "/graph/pages/b.md"] {
        for late in [0, 1, 3, 10, 30, 60, 100, 200, 300, 500, 700, 1000, 1500, 2000, 3000, 5000, 7000] {
            lives_with(
                FILES,
                |_| {},
                move |tine| {
                    let mut row = Row::of(tine);
                    let what = merge(tine);
                    row.wishes(tine, what);
                    passes(tine, Duration::from_millis(late));
                    match tine.env.text(path) {
                        Some(_) => tine.env.edit_for_good(path, |text| format!("{text}- his\n")),
                        None => tine.env.put(path, "- his\n"),
                    }
                    passes(tine, 90 * SECOND);
                    let files = tine.env.files("/graph/pages");
                    let all: Vec<_> = files.iter().filter_map(|f| Some((f, tine.env.text(f)?))).collect();
                    for text in ["first", "two", "under", "open", "his"] {
                        let count: usize = all.iter().map(|(_, all)| all.matches(text).count()).sum();
                        assert_eq!(count, 1, "{path}, {late} ms late, {text}: {all:?}");
                    }
                    closes(tine);
                },
            );
        }
    }
}

/// A page takes the alias of another, and that is undone: the name is the other's alias again, and who wants it is asked
/// again. Under the name there was once a page without a file, which Undo leaves behind.
#[test]
fn a_name_taken_from_an_alias_and_given_back() {
    lives_with(
        FILES,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let page = page(tine, "b").id;
            let takes = |takes_alias| {
                What::RenamePage(RenamePage {
                    page,
                    name: "other".into(),
                    is_sure: false,
                    into: vec![],
                    takes_alias,
                    had: None,
                })
            };
            let asked = does(tine, &mut row, takes(false));
            assert!(asked[0].contains("NameIsAlias"), "{asked:?}");
            assert_eq!(does(tine, &mut row, takes(true)), ["done"]);
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            assert_eq!(does(tine, &mut row, takes(false)), asked);
            closes(tine);
        },
    );
}

/// The file that went comes back as an old or half copy, and the act that took it away is undone: what stands in his is what he
/// had read, and what is missing there he has not taken away. So all of the page is there again, and what he has added.
#[test]
fn undone_after_a_part_of_the_file_has_come_back() {
    const PAGE: &str = "alias:: other\nstatus:: open\n\n- ## Plan\n\t- under\n- twice\n- twice\n- last\n  goes on\n";
    let with = |his: &str| format!("{PAGE}{his}");
    for (comes, wanted) in [
        ("- ## Plan\n", with("")),
        ("- twice\n", with("")),
        ("alias:: other\n", with("")),
        ("alias:: other\n\n- his\n", with("- his\n")),
        ("- last\n  goes on\n- his\n", with("- his\n")),
        ("alias:: other\nstatus:: open\n\n- ## Plan\n- twice\n", with("")),
        ("alias:: other\nstatus:: shut\n\n- last\n", "alias:: other\nstatus:: open\nstatus:: shut\n\n- ## Plan\n\t- under\n- twice\n- twice\n- last\n  goes on\n- last\n".into()),
        (PAGE, with("")),
    ] {
        for is_merged in [true, false] {
            let wanted = wanted.clone();
            lives_with(
                &[("pages/a.md", PAGE), ("pages/b.md", "- two\n")],
                |_| {},
                move |tine| {
                    let mut row = Row::of(tine);
                    let a = page(tine, "a");
                    let deletes = DeletePage { page: a.id, print: page::print_of_page(&a), called: None };
                    let what = if is_merged { merge(tine) } else { What::DeletePage(deletes) };
                    assert_eq!(does(tine, &mut row, what), ["done"]);
                    tine.until(|t| there(&t.env, "a").is_none());
                    passes(tine, 20 * SECOND);
                    tine.env.put("/graph/pages/a.md", comes);
                    passes(tine, 20 * SECOND);
                    assert_eq!(does(tine, &mut row, undo()), ["done"]);
                    passes(tine, 20 * SECOND);
                    assert_eq!(there(&tine.env, "a").as_ref(), Some(&wanted), "{comes:?}, merged: {is_merged}");
                    closes(tine);
                },
            );
        }
    }
}

/// Which of the lines that say the same is his: the one under the same parent. And a line that he has changed among the
/// properties of the page stands among them.
#[test]
fn a_half_file_that_came_back_is_joined_in_its_place() {
    const WEEK: &str = "- Monday\n\t- run\n- Tuesday\n\t- run\n\t\t- far\n- Friday\n";
    let org = |lines: &str| format!(":PROPERTIES:\n:icon: x\n{lines}:END:\n* one\n* two\n");
    let front = |lines: &str| format!("---\nicon: x\n{lines}---\n\n- one\n- two\n");
    for (file, was, comes, wanted) in [
        ("a.md", WEEK.into(), "- Tuesday\n\t- run\n".into(), WEEK.into()),
        (
            "a.md",
            WEEK.into(),
            "- Tuesday\n\t- run\n\t\t- far\n\t\t- his\n".into(),
            WEEK.replace("- far\n", "- far\n\t\t- his\n"),
        ),
        ("a.md", WEEK.into(), "- Sunday\n\t- run\n".into(), format!("{WEEK}- Sunday\n\t- run\n")),
        (
            "a.org",
            org(":status: open\n"),
            org(":status: shut\n"),
            org(":status: open\n:status: shut\n").replace("END:\n", "END:\n\n"),
        ),
        ("a.md", front("status: open\n"), front("status: shut\n"), front("status: open\nstatus: shut\n")),
    ] as [(&str, String, String, String); 5]
    {
        let files = [(format!("pages/{file}"), was)];
        lives_with(
            &files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect::<Vec<_>>(),
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                let path = format!("/graph/pages/{file}");
                let a = page(tine, "a");
                let what = What::DeletePage(DeletePage { page: a.id, print: page::print_of_page(&a), called: None });
                assert_eq!(does(tine, &mut row, what), ["done"]);
                tine.until(|t| t.env.text(&path).is_none());
                passes(tine, 20 * SECOND);
                tine.env.put(&path, &comes);
                passes(tine, 20 * SECOND);
                assert_eq!(does(tine, &mut row, undo()), ["done"]);
                passes(tine, 20 * SECOND);
                let now = tine.env.text(&path).unwrap_or_default();
                assert_eq!(now, wanted, "where this came back: {comes:?}");
                closes(tine);
            },
        );
    }
}

/// The file that went comes back, as another device writes it, and then the merge is undone: each says what it said, and what
/// he has added stands there too, once (look 4, part 32).
#[test]
fn undone_after_the_file_has_come_back() {
    const B: &str = "status:: done\n\n- two\n";
    let was = FILES[0].1;
    let changed = "alias:: other\nstatus:: shut\n\n- first\n\t- under\n- his\n";
    // that he changed the line, and not an older copy came, nobody can tell: both stand
    let both = "alias:: other\nstatus:: open\nstatus:: shut\n\n- first\n\t- under\n- his\n";
    for (comes, wanted) in
        [(was, was), (changed, both), ("- his\n", "alias:: other\nstatus:: open\n\n- first\n\t- under\n- his\n")]
    {
        lives_with(
            FILES,
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                let what = merge(tine);
                assert_eq!(does(tine, &mut row, what), ["done"]);
                tine.until(|t| there(&t.env, "a").is_none());
                passes(tine, 20 * SECOND);
                tine.env.put("/graph/pages/a.md", comes);
                passes(tine, 20 * SECOND);
                assert_eq!(
                    (there(&tine.env, "a").as_deref(), there(&tine.env, "b").as_deref()),
                    (Some(comes), Some(WHOLE)),
                    "nothing is merged unasked"
                );
                println!("{:?}", does(tine, &mut row, undo()));
                passes(tine, 20 * SECOND);
                assert_eq!(
                    (there(&tine.env, "a").as_deref(), there(&tine.env, "b").as_deref()),
                    (Some(wanted), Some(B))
                );
                assert_eq!(tine.authority.snapshot().directory.whose_alias("other"), Some(page(tine, "a").id));
                closes(tine);
            },
        );
    }
}
