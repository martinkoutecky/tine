use super::small::*;
use acts::*;

fn files(names: &[(&str, &str)]) -> Vec<Attached> {
    names.iter().map(|(file, name)| Attached { number: 0, name: (*name).into(), file: Some((*file).into()) }).collect()
}

/// Chapter 03, "What stands in the files".
#[test]
fn how_a_file_is_linked() {
    let cases = [
        ("pages/a.md", "assets/x.png", "x.png", "- see ![](../assets/x.png)|\n"),
        ("pages/a.md", "assets/x_2.PNG", "x.PNG", "- see ![](../assets/x_2.PNG)|\n"),
        ("pages/in/a.md", "assets/x.mp4", "x.mp4", "- see ![](../../assets/x.mp4)|\n"),
        ("a.md", "assets/x.mp3", "x.mp3", "- see ![](assets/x.mp3)|\n"),
        ("pages/a.md", "assets/x.pdf", "x.pdf", "- see ![x.pdf](../assets/x.pdf)|\n"),
        ("pages/a.md", "assets/x_2.zip", "x.zip", "- see [x.zip](../assets/x_2.zip)|\n"),
        ("pages/a.md", "assets/5% b(1.zip", "5% [b](1.zip", "- see [5% (b)(1.zip](../assets/5%25%20b%281.zip)|\n"),
        ("pages/a.org", "assets/x.png", "x.png", "* see [[../assets/x.png]]|\n"),
        ("pages/a.org", "assets/x_2.zip", "x.zip", "* see [[../assets/x_2.zip][x.zip]]|\n"),
    ];
    for (path, file, name, after) in cases {
        let mut g = Graph::at(path, if path.ends_with("org") { "* see \n" } else { "- see \n" });
        let at = PasteAt::Spot(g.spot("see |"));
        g.does(What::Attach(Attach { at, instead_of: None, files: files(&[(file, name)]) }));
        assert_eq!(g.with_cursor(), after, "{file} in {path}");
    }
}

#[test]
fn several_and_in_place_of_words() {
    let two = files(&[("assets/a.png", "a.png"), ("assets/b.zip", "b.zip")]);
    let mut g = Graph::of("- one two\n- three\n");
    let at = PasteAt::Spot(g.spot("one |two"));
    let instead_of = Some(g.letters("one [two]"));
    g.does(What::Attach(Attach { at, instead_of, files: two.clone() }));
    assert_eq!(g.text(), "- one ![](../assets/a.png)\n  [b.zip](../assets/b.zip)\n- three\n");
    let blocks = vec![g.id("three")];
    g.does(What::Attach(Attach { at: PasteAt::Blocks { page: PAGE, blocks }, instead_of: None, files: two }));
    assert_eq!(
        g.text(),
        "- one ![](../assets/a.png)\n  [b.zip](../assets/b.zip)\n- three\n- ![](../assets/a.png)\n  [b.zip](../assets/b.zip)\n"
    );
}

#[test]
fn never_glued_to_a_word() {
    for (row, at, goes, after) in [
        ("see", "see|", None, "- see ![](../assets/a.png)|\n"),
        ("see this", "see this|", Some("see[ this]"), "- see ![](../assets/a.png)|\n"),
        ("this", "this|", Some("[this]"), "- ![](../assets/a.png)|\n"),
        ("žába", "žá|ba", None, "- žá ![](../assets/a.png)|ba\n"),
        ("see", "|see", None, "- ![](../assets/a.png)|see\n"),
    ] {
        let mut g = Graph::of(&format!("- {row}\n"));
        let (at, instead_of) = (PasteAt::Spot(g.spot(at)), goes.map(|goes| g.letters(goes)));
        g.does(What::Attach(Attach { at, instead_of, files: files(&[("assets/a.png", "a.png")]) }));
        assert_eq!(g.with_cursor(), after, "{row}");
    }
}

/// While one is on its way only the authority knows more; and if none came, nothing happens, also to words in its place.
#[test]
fn on_their_way_or_never_come() {
    let mut g = Graph::of("- one two\n");
    let mut all = files(&[("assets/a.png", "a.png"), ("assets/b.png", "b.png")]);
    all[1].file = None;
    for (files, after) in [(all, None), (vec![], Some(rules::Edit::default()))] {
        let at = PasteAt::Spot(g.spot("one |two"));
        let instead_of = Some(g.letters("one [two]"));
        let wish = g.wish(What::Attach(Attach { at, instead_of, files }));
        match (g.outcome(&wish), after) {
            (Outcome::NotHere, None) => {}
            (Outcome::Edited(done), Some(edit)) => assert_eq!(done.edit, edit),
            (other, _) => panic!("{other:?}"),
        }
    }
}

/// What has gone stays away, however it went, and he is told where the file is; what was moved or joined takes the link along.
#[test]
fn where_the_row_has_gone() {
    let gone = |g: &Graph, wish: &Wish| {
        let files = vec!["assets/a.png".to_owned()];
        assert_eq!(g.outcome(wish), Outcome::Refused(Reason::PlaceIsGone { files }), "{}", g.text());
    };
    for at_blocks in [false, true] {
        for way in 0..3 {
            let mut g = Graph::of("- one\n- two\n");
            let at = match at_blocks {
                false => PasteAt::Spot(g.spot("one|")),
                true => PasteAt::Blocks { page: PAGE, blocks: vec![g.id("one")] },
            };
            let wish =
                g.wish(What::Attach(Attach { at, instead_of: None, files: files(&[("assets/a.png", "a.png")]) }));
            let blocks = g.seen(&["one"]);
            let print = page::print_of_page(g.pages.get(PAGE).unwrap());
            g.does(match way {
                0 => What::Delete(Delete { page: PAGE, blocks, unseen: false }),
                1 => What::Cut(Cut { page: PAGE, blocks, unseen: false }),
                _ => What::DeletePage(DeletePage { page: PAGE, print, called: None }),
            });
            gone(&g, &wish);
        }
    }
    // joined to the block above, a letter takes the link along; the front of a row has none, and is gone with it
    for (spot, after) in [("two|", Some("- onetwo ![](../assets/a.png)\n")), ("|two", None)] {
        let mut g = Graph::of("- one\n- two\n");
        let at = PasteAt::Spot(g.spot(spot));
        let wish = g.wish(What::Attach(Attach { at, instead_of: None, files: files(&[("assets/a.png", "a.png")]) }));
        let (upper, lower) = (Some(g.id("one")), g.id("two"));
        g.does(What::Join(Join { page: PAGE, upper, lower }));
        let Some(after) = after else { return gone(&g, &wish) };
        g.takes(&wish);
        assert_eq!(g.text(), after);
    }
}
