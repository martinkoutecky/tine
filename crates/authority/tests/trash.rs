//! What was deleted comes back out of the trash (chapter 12): as it was, beside what has its place by now, and once.
use authority::{CreatePage, DeletePage, Message, News, OfCore, UndoWhich, What};
use page::print_of_page;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);

fn does(tine: &mut Tine, row: &mut Row, what: What) -> Vec<String> {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish)
}

fn deletes(tine: &mut Tine, row: &mut Row, name: &str) {
    let page = page(tine, name);
    assert_eq!(
        does(tine, row, What::DeletePage(DeletePage { page: page.id, print: print_of_page(&page), called: None })),
        ["done"]
    );
    passes(tine, SECOND * 2);
}

/// The names there of what came from this path, and the pages they were.
fn trash_of(tine: &mut Tine, row: &Row, path: &str) -> Vec<(String, Option<String>)> {
    let before = tine.heard.len();
    tine.takes(Message::Trash { sender: row.me });
    let listed = |t: &Tine| {
        t.heard[before..].iter().find_map(|(_, news)| match news {
            News::Trash(Ok(all)) => Some(all.clone()),
            _ => None,
        })
    };
    tine.until(|t| listed(t).is_some());
    let all = listed(tine).unwrap();
    all.into_iter().filter(|f| f.path.as_deref() == Some(path)).map(|f| (f.name, f.page)).collect()
}

fn puts_back(tine: &mut Tine, row: &Row, name: &str) -> Result<String, String> {
    tine.takes(Message::FromTrash { sender: row.me, name: name.into() });
    let back = |t: &Tine| {
        t.heard.iter().find_map(|(_, news)| match news {
            News::FromTrash { name: n, back, .. } if n == name => Some(back.clone()),
            _ => None,
        })
    };
    tine.until(|t| back(t).is_some());
    let back = back(tine).unwrap();
    passes(tine, SECOND * 5);
    back
}

#[test]
fn a_page_comes_back_once_and_undo_does_not_double_it() {
    lives(|tine| {
        let mut row = Row::of(tine);
        deletes(tine, &mut row, "a");
        let there = trash_of(tine, &row, "pages/a.md");
        assert_eq!(there.iter().map(|f| f.1.as_deref()).collect::<Vec<_>>(), [Some("a")]);
        assert_eq!(puts_back(tine, &row, &there[0].0).as_deref(), Ok("pages/a.md"));
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        assert_eq!(trash_of(tine, &row, "pages/a.md"), []);
        assert!(puts_back(tine, &row, "nothing.md").is_err());
        does(tine, &mut row, What::OfCore(OfCore::Undo(UndoWhich::default())));
        passes(tine, SECOND * 5);
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        closes(tine);
        assert_eq!(tine.env.text("/graph/pages/a.md").as_deref(), Some("- one\n- two\n"));
    });
}

/// However old its text is: one looks for what one has just deleted. What others put there follows.
#[test]
fn what_was_deleted_last_stands_first() {
    lives(|tine| {
        let mut row = Row::of(tine);
        tine.env.put("/graph/logseq/.recycle/pages_others.md", "- by Logseq\n");
        for name in ["old", "young"] {
            tine.env.put(&format!("/graph/pages/{name}.md"), "- there\n");
            passes(tine, SECOND * 30);
        }
        for name in ["young", "old"] {
            deletes(tine, &mut row, name);
        }
        tine.takes(Message::Trash { sender: row.me });
        let listed = |t: &Tine| {
            t.heard
                .iter()
                .find_map(|(_, news)| if let News::Trash(all) = news { Some(all.clone().unwrap()) } else { None })
        };
        tine.until(|t| listed(t).is_some());
        let pages: Vec<_> = listed(tine).unwrap().into_iter().filter_map(|f| f.page).collect();
        assert_eq!(pages, ["old", "young", "others"]);
        closes(tine);
    });
}

/// The same name was deleted twice, and by now there is a third page of that name.
#[test]
fn each_version_comes_back_beside_what_is_there() {
    lives(|tine| {
        let mut row = Row::of(tine);
        deletes(tine, &mut row, "a");
        tine.env.put("/graph/pages/a.md", "- anew\n");
        passes(tine, SECOND * 5);
        deletes(tine, &mut row, "a");
        tine.env.put("/graph/pages/a.md", "- third\n");
        passes(tine, SECOND * 10);
        let there = trash_of(tine, &row, "pages/a.md");
        assert_eq!(there.len(), 2);
        let mut back: Vec<String> = there.iter().map(|f| puts_back(tine, &row, &f.0).unwrap()).collect();
        back.sort();
        assert_eq!(back, ["pages/a_2.md", "pages/a_3.md"]);
        let mut texts = vec![text(tine, "a_2"), text(tine, "a_3")];
        texts.sort();
        assert_eq!((texts, text(tine, "a")), (vec!["- anew\n".into(), "- one\n- two\n".into()], "- third\n".into()));
        closes(tine);
    });
}

/// From a folder in a folder, and with a sign in its name that the name in the trash uses itself.
#[test]
fn a_page_comes_back_to_the_folder_it_was_in() {
    lives(|tine| {
        let mut row = Row::of(tine);
        for (path, name) in [("pages/sub/c.md", "c"), ("pages/100%.md", "100%"), ("pages/my_sub/x_y.md", "x_y")] {
            tine.env.put(&format!("/graph/{path}"), "- there\n");
            passes(tine, SECOND * 5);
            deletes(tine, &mut row, name);
            assert_eq!(tine.env.text(&format!("/graph/{path}")), None);
            let there = trash_of(tine, &row, path);
            assert_eq!(there.iter().map(|f| f.1.as_deref()).collect::<Vec<_>>(), [Some(name)], "{path}");
            assert_eq!(puts_back(tine, &row, &there[0].0).as_deref(), Ok(path));
            assert_eq!(tine.env.text(&format!("/graph/{path}")).as_deref(), Some("- there\n"));
        }
        closes(tine);
    });
}

/// A file with nothing in it is written as any other, also after a page of that name was deleted, and Undo takes it away.
#[test]
fn a_page_is_begun_with_an_empty_file() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let file = |t: &Tine, name: &str| t.env.text(&format!("/graph/pages/{name}.md"));
        let create =
            |tine: &Tine, name: &str| What::CreatePage(CreatePage { page: page(tine, name).id, was_free: true });
        tine.takes(Message::PageOf { sender: row.me, name: "New/Deeper".into() });
        let what = create(tine, "New/Deeper");
        assert_eq!(does(tine, &mut row, what), ["done"]);
        tine.until(|t| file(t, "New___Deeper").as_deref() == Some(""));
        assert_eq!(does(tine, &mut row, What::OfCore(OfCore::Undo(UndoWhich::default()))), ["done"]);
        tine.until(|t| file(t, "New___Deeper").is_none());

        deletes(tine, &mut row, "a");
        assert_eq!(file(tine, "a"), None);
        let what = create(tine, "a");
        assert_eq!(does(tine, &mut row, what), ["done"]);
        // the line end that its file had before may stay
        tine.until(|t| file(t, "a").is_some_and(|text| text.trim().is_empty()));
        let what = create(tine, "b");
        assert!(does(tine, &mut row, what)[0].starts_with("NameIsTaken"));
        closes(tine);
        assert_eq!((file(tine, "a").is_some(), file(tine, "b").as_deref()), (true, Some("- three\n")));
    });
}

/// The notes of a page go to one that is not there yet, and that is undone: its file is gone again. If another program has
/// written there meanwhile, its text and the file stay.
#[test]
fn a_page_begun_by_what_was_moved_there_goes_with_the_undo() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let file = |t: &Tine, name: &str| t.env.text(&format!("/graph/pages/{name}.md"));
        let was = file(tine, "a");
        for (name, is_written_on) in [("New", false), ("Newer", true)] {
            tine.takes(Message::PageOf { sender: row.me, name: name.into() });
            let what = What::MoveNotes(acts::MoveNotes { page: page(tine, "a").id, to: page(tine, name).id });
            assert_eq!(does(tine, &mut row, what), ["done"]);
            tine.until(|t| file(t, name).is_some_and(|text| !text.is_empty()) && file(t, "a") != was);
            if is_written_on {
                let text = file(tine, name).unwrap() + "- mine\n";
                tine.env.put(&format!("/graph/pages/{name}.md"), &text);
                tine.until(|t| crate::world::life::text(t, name).contains("mine"));
            }
            assert_eq!(does(tine, &mut row, undo()), ["done"]);
            let left = is_written_on.then_some("- mine\n");
            tine.until(|t| file(t, "a") == was && file(t, name).as_deref() == left);
        }
        closes(tine);
        assert_eq!((file(tine, "New"), file(tine, "Newer").as_deref()), (None, Some("- mine\n")));
    });
}
