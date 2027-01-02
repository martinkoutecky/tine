//! A picture is removed with its file (03): that goes when the page is saved without it and nothing else names it, and an Undo
//! has it back.
use authority::{Letters, Message, News, OfCore, RemovePicture, UndoWhich, What};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const LINK: &str = "![](../assets/x.png)";

fn wished(tine: &mut Tine, row: &mut Row, what: What) {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    assert_eq!(row.answers(tine, wish), ["done"]);
}

/// The page `b` has the picture in its last block.
fn begins(tine: &mut Tine, row: &mut Row) {
    tine.env.put("/graph/assets/x.png", "a picture");
    let what = types(tine, "b", &format!(" {LINK}"));
    wished(tine, row, what);
    passes(tine, SECOND * 3);
}

fn removes(tine: &Tine) -> What {
    removes_from(tine, "b")
}
fn removes_from(tine: &Tine, name: &str) -> What {
    let page = page(tine, name);
    let block = page.blocks().find(|b| b.text().contains(LINK)).unwrap();
    let at = block.text().find(LINK).unwrap();
    let letters = Letters { page: page.id, block: block.id, runs: block.letters(at..at + LINK.len()) };
    What::RemovePicture(RemovePicture { letters, file: "assets/x.png".into() })
}

fn there(tine: &Tine) -> (Option<String>, bool) {
    (tine.env.text("/graph/assets/x.png"), trash(&tine.env).contains(&"a picture".to_owned()))
}

fn stays(tine: &Tine) -> Vec<String> {
    let told = tine.heard.iter().filter_map(|(_, news)| match news {
        News::FileStays { file, why } => Some(format!("{file} {why:?}")),
        _ => None,
    });
    told.collect()
}

#[test]
fn it_goes_and_comes_back_and_goes() {
    lives(|tine| {
        let mut row = Row::of(tine);
        begins(tine, &mut row);
        let what = removes(tine);
        wished(tine, &mut row, what);
        passes(tine, SECOND * 5);
        assert_eq!(there(tine), (None, true));
        for _ in 0..2 {
            wished(tine, &mut row, undo());
            passes(tine, SECOND * 5);
            assert_eq!(there(tine), (Some("a picture".into()), false));
            wished(tine, &mut row, What::OfCore(OfCore::Redo(UndoWhich::default())));
            passes(tine, SECOND * 5);
            assert_eq!(there(tine), (None, true));
        }
        assert_eq!(stays(tine), Vec::<String>::new());
        closes(tine);
    });
}

/// However fast he thinks better of it.
#[test]
fn an_undo_at_once() {
    for pause in [0, 1, 20, 200, 600, 1000, 1500] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            begins(tine, &mut row);
            let what = removes(tine);
            wished(tine, &mut row, what);
            passes(tine, Duration::from_millis(pause));
            wished(tine, &mut row, undo());
            passes(tine, SECOND * 5);
            assert_eq!(there(tine), (Some("a picture".into()), false), "after {pause} ms");
            closes(tine);
        });
    }
}

#[test]
fn it_stays_if_another_page_has_it() {
    lives(|tine| {
        let mut row = Row::of(tine);
        begins(tine, &mut row);
        let what = types(tine, "a", " ![mine](../assets/x.png)");
        wished(tine, &mut row, what); // in no file yet
        let what = removes(tine);
        wished(tine, &mut row, what);
        passes(tine, SECOND * 5);
        assert_eq!(there(tine), (Some("a picture".into()), false));
        assert_eq!(stays(tine), ["assets/x.png NamedIn(\"a\")"]);
        closes(tine);
    });
}

/// Another one has its name when the Undo wants it back: neither is lost, and he is told.
#[test]
fn another_one_has_its_place() {
    lives(|tine| {
        let mut row = Row::of(tine);
        begins(tine, &mut row);
        let what = removes(tine);
        wished(tine, &mut row, what);
        passes(tine, SECOND * 5);
        tine.env.put("/graph/assets/x.png", "a new one");
        wished(tine, &mut row, undo());
        passes(tine, SECOND * 5);
        assert_eq!(there(tine), (Some("a new one".into()), false));
        assert_eq!(tine.env.text("/graph/assets/x_2.png").as_deref(), Some("a picture"));
        assert_eq!(stays(tine), ["assets/x.png BackAs(\"assets/x_2.png\")"]);
        closes(tine);
    });
}

/// He takes it out of the trash himself; then the Undo has nothing to bring.
#[test]
fn he_has_it_back_himself() {
    lives(|tine| {
        let mut row = Row::of(tine);
        begins(tine, &mut row);
        let what = removes(tine);
        wished(tine, &mut row, what);
        passes(tine, SECOND * 5);
        let name = tine.env.files("/graph/logseq/.recycle").into_iter().find(|f| f.contains("x.png")).unwrap();
        let name = name.rsplit('/').next().unwrap().to_owned();
        tine.takes(Message::FromTrash { sender: row.me, name });
        passes(tine, SECOND * 5);
        wished(tine, &mut row, undo());
        passes(tine, SECOND * 5);
        assert_eq!((there(tine), stays(tine)), ((Some("a picture".into()), false), vec![]));
        closes(tine);
    });
}

/// Not only an Undo: whatever names it again has it back.
#[test]
fn it_comes_back_with_any_link() {
    for how in ["typed", "another program", "with %"] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            begins(tine, &mut row);
            let what = removes(tine);
            wished(tine, &mut row, what);
            passes(tine, SECOND * 5);
            assert_eq!(there(tine), (None, true));
            match how {
                "typed" => {
                    let what = types(tine, "a", &format!(" {LINK}"));
                    wished(tine, &mut row, what);
                }
                "another program" => tine.env.put("/graph/pages/a.md", &format!("- mine {LINK}\n")),
                _ => {
                    let what = types(tine, "a", " ![](../assets/%78.png)");
                    wished(tine, &mut row, what);
                }
            }
            passes(tine, SECOND * 5);
            assert_eq!(there(tine), (Some("a picture".into()), false), "{how}");
            assert_eq!(stays(tine), Vec::<String>::new());
            closes(tine);
        });
    }
}

/// While it is on its way to the trash somebody types a link to it.
#[test]
fn a_link_while_it_goes() {
    for pause in [500, 900, 1000, 1010, 1100, 1500, 2000] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            begins(tine, &mut row);
            let what = removes(tine);
            wished(tine, &mut row, what);
            passes(tine, Duration::from_millis(pause));
            let what = types(tine, "a", " ![](../assets/%78.png)");
            wished(tine, &mut row, what);
            passes(tine, SECOND * 6);
            assert_eq!(there(tine), (Some("a picture".into()), false), "after {pause} ms");
            closes(tine);
        });
    }
}

/// A new file of the same name doesn't take its place.
#[test]
fn its_name_stays_its_own() {
    lives(|tine| {
        let mut row = Row::of(tine);
        begins(tine, &mut row);
        let what = removes(tine);
        wished(tine, &mut row, what);
        passes(tine, SECOND * 5);
        let added = tine.authority.add_file("x.png", "<name>", Box::new(&b"a new one"[..]));
        passes(tine, SECOND * 3);
        assert_eq!(added.try_recv().unwrap().unwrap(), "assets/x_2.png");
        wished(tine, &mut row, undo());
        passes(tine, SECOND * 5);
        assert_eq!((there(tine), stays(tine)), ((Some("a picture".into()), false), vec![]));
        closes(tine);
    });
}

/// He ends Tine at once: the end waits until the file has gone.
#[test]
fn the_end_right_after() {
    lives(|tine| {
        let mut row = Row::of(tine);
        begins(tine, &mut row);
        let what = removes(tine);
        wished(tine, &mut row, what);
        closes(tine);
        assert_eq!(there(tine), (None, true));
    });
}

/// What went in a run before is not known any more: whoever shows a page that names it says that it is missing, and of several that
/// lie in the trash the last that went comes back.
#[test]
fn what_went_before_the_start() {
    lives(|tine| {
        let trash = |name: &str| format!("/graph/logseq/.recycle/{name}");
        let [older, last, other] =
            ["abcdef-1-1-s6__assets_x.png", "abcdef-1-3-s6__assets_x.png", "abcdef-1-4-s6__assets_y.png"].map(trash);
        tine.env.put(&older, "an older one");
        passes(tine, SECOND * 60);
        tine.env.put(&last, "a picture");
        tine.env.put(&other, "another");
        let mut row = Row::of(tine);
        let what = types(tine, "a", &format!(" {LINK}"));
        wished(tine, &mut row, what);
        for file in ["assets/x.png", "assets/none.png", "assets/x.png"] {
            tine.takes(Message::Missed { sender: row.me, file: file.into() });
        }
        passes(tine, SECOND * 5);
        assert_eq!(there(tine), (Some("a picture".into()), false));
        assert_eq!([older, other].map(|file| tine.env.text(&file).is_some()), [true, true]);
        assert_eq!(stays(tine), Vec::<String>::new());
        let what = removes_from(tine, "a");
        wished(tine, &mut row, what);
        closes(tine);
        assert_eq!(there(tine), (None, true), "and it can go again");
    });
}
