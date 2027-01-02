//! The words of one block alone, as a cell of a table shows them (09), beside the outline that has the block too.
mod small;
use small::*;

const TASK: &str = "- TODO [#A] paint\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ivo\n\t- under it\n- after\n";

/// As `Core::text` has it.
fn as_shown(file: &str) -> String {
    file.replace("\n  ", "/").replace("- ", "")
}
fn cell(core: &Core) -> (Screen, u32) {
    let mut me = Screen::of(core, ME, &[PAGE]);
    let block = me.rows[&1][0].block;
    let section = me.writes_words_of(PAGE, block);
    (me, section)
}

#[test]
fn the_words_and_nothing_else() {
    let mut core = Core::of(&[TASK]);
    let (mut me, section) = cell(&core);
    assert_eq!(me.shows_in(section), "- paint|\n");
    me.writes("er");
    assert_eq!(me.shows_in(section), "- painter|\n");
    assert!(me.shows().starts_with("- TODO [#A] painter/SCHEDULED"), "{}", me.shows());
    me.writes("\nand all");
    me.sends(&mut core);
    assert_eq!(core.text(PAGE), as_shown(&TASK.replace("paint", "painter\n  and all")));
}

#[test]
fn without_words_the_first_letter_goes_behind_the_signs() {
    for (before, after) in [
        ("TODO [#A] paint\n  owner:: Ivo", "TODO [#A] new\n  owner:: Ivo"),
        ("TODO paint", "TODO new"),
        ("TODO [#A]\n  owner:: Ivo", "TODO [#A] new\n  owner:: Ivo"),
        ("TODO ", "TODO new"),
        ("paint\n  owner:: Ivo", "new\n  owner:: Ivo"),
        ("owner:: Ivo", "new\n  owner:: Ivo"),
        ("paint", "new"),
    ] {
        // not the first: that would be the page's own if it said nothing but properties
        let mut core = Core::of(&[&format!("- first\n- {before}\n")]);
        let mut me = Screen::of(&core, ME, &[PAGE]);
        let section = me.writes_words_of(PAGE, me.rows[&1][1].block);
        let at = me.caret.unwrap();
        me.types(near::Caret { at: 0, ..at }, at.at, "");
        assert_eq!(me.shows_in(section), "- |\n", "{before}");
        for letter in ["n", "e", "w"] {
            me.writes(letter);
        }
        assert_eq!(me.shows_in(section), "- new|\n", "{before}");
        me.sends(&mut core);
        assert_eq!(core.text(PAGE), as_shown(&format!("- first\n- {after}\n")));
    }
}

#[test]
fn what_is_pasted_makes_no_blocks() {
    let mut core = Core::of(&[TASK]);
    let (mut me, section) = cell(&core);
    let at = me.caret.unwrap();
    me.pastes(at, at.at, "\n- one\n- two", None);
    me.sends(&mut core);
    assert_eq!(me.rows[&section].len(), 1);
    assert_eq!(me.rows[&1].len(), 3, "{}", me.shows());
}

#[test]
fn another_changes_it_meanwhile() {
    let mut core = Core::of(&[TASK]);
    let (mut me, section) = cell(&core);
    let mut other = Screen::of(&core, YOU, &[PAGE]);
    let first = other.rows[&1][0].clone();
    let at = |at| near::Caret { section: 1, block: first.block, at };
    other.types(at(0), 5, "DONE ");
    let owner = first.text.find("Ivo").unwrap();
    other.types(at(owner), owner + 3, "Eva");
    for news in other.sends(&mut core) {
        me.hear(news);
    }
    assert_eq!(me.shows_in(section), "- paint|\n");
    me.writes("!");
    me.sends(&mut core);
    assert_eq!(
        core.text(PAGE),
        as_shown(&TASK.replace("TODO", "DONE").replace("Ivo", "Eva").replace("paint", "paint!"))
    );
}

/// Letter by letter over a title, what reads as a property or as a state on the way stays there while one writes.
#[test]
fn a_line_that_reads_as_something_else_stays_as_typed() {
    for line in ["author:: x", "key:: value", "TODO it", "[#A] it", "a\nkey:: v"] {
        let mut core = Core::of(&["- paint\n  owner:: Ivo\n- after\n"]);
        let (mut me, section) = cell(&core);
        let at = me.caret.unwrap();
        me.types(near::Caret { at: 0, ..at }, at.at, "");
        for letter in line.chars() {
            me.writes(&letter.to_string());
            me.sends(&mut core);
        }
        assert_eq!(me.shows_in(section), format!("- {}|\n", line.replace('\n', "/")));
        assert_eq!(core.text(PAGE), as_shown(&format!("- {}\n  owner:: Ivo\n- after\n", line.replace('\n', "\n  "))));
    }
}
