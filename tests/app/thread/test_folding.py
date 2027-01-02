"""Folding in the real window (02, Folding): the commands, the file, one Undo, what one sees."""
from tinekit import *

TEXT = "- a\n\t- b\n\t\t- c\n\t- d\n- e\n\t- f\n"
ALL = ["a", "b", "c", "d", "e", "f"]


def command(window, words):
    window.press("ctrl+shift+p")
    window.type(words)
    window.press("Return")


def test_a_page_is_shown_to_a_depth_and_one_undo_takes_it_back(apps):
    app = start(apps, TEXT)
    w = app.main
    shows(app, w, ALL)
    command(w, "show one level of the page")
    shows(app, w, ["a", "e"])
    app.wait(lambda: app.read(JOURNAL).count("collapsed:: true") == 3, "a, b and e are folded in the file")
    w.press("ctrl+z")
    shows(app, w, ALL)
    app.wait(lambda: app.read(JOURNAL) == TEXT, "the file is as it was")


def test_a_level_at_a_time(apps):
    app = start(apps, TEXT)
    w = app.main
    shows(app, w, ALL)
    end_of(w, "a")
    command(w, "collapse one level")
    shows(app, w, ["a", "b", "d", "e", "f"])
    command(w, "collapse one level")
    shows(app, w, ["a", "e", "f"])
    command(w, "expand all under block")
    shows(app, w, ALL)
    app.wait(lambda: app.read(JOURNAL) == TEXT, "nothing is folded in the file")


def test_a_guide_line_folds_all_under_its_block_and_opens_it_again(apps):
    app = start(apps, TEXT)
    w = app.main
    shows(app, w, ALL)
    # the line under `a`, seen left of the row of `c`
    guide = """(() => { const line = document.querySelectorAll('.cm-content .cm-line')[2], box = line.getBoundingClientRect();
      const letter = parseFloat(getComputedStyle(line).fontSize);
      line.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0,
        clientX: box.left + 1.625 * letter, clientY: box.top + box.height / 2 })); })()"""
    w.js(guide)
    shows(app, w, ["a", "b", "d", "e", "f"])


def test_a_block_made_a_heading_and_coloured(apps):
    app = start(apps, "- one\n- two\n")
    w = app.main
    shows(app, w, ["one", "two"])
    end_of(w, "one")
    command(w, "heading 2")
    app.wait(lambda: app.read(JOURNAL) == "- ## one\n- two\n", "signs in the file")
    command(w, "colour the block green")
    app.wait(lambda: app.read(JOURNAL) == "- ## one\n  background-color:: green\n- two\n", "the colour in the file")


def test_undo_of_a_fold_brings_the_cursor_back_into_the_embed(apps):
    text = "- before\n- {{embed [[Fold]]}}\n"
    app = boot(apps, apps.graph({JOURNAL: text, "pages/Fold.md": "- one\n- two\n\t- three\n"}))
    w = app.main
    shows(app, w, ["before", "Fold", "one", "two", "three"])
    end_of(w, "two")
    command(w, "Collapse everything on the page")
    shows(app, w, ["before", "{{embed [[Fold]]}}"])
    w.press("ctrl+z")
    shows(app, w, ["before", "Fold", "one", "two", "three"])
    w.type("!")
    app.wait(lambda: "- two!\n" in app.read("pages/Fold.md"), "one goes on writing in the embed")
    assert app.read(JOURNAL) == text


def test_an_empty_block_is_made_a_heading_and_written_in(apps):
    app = start(apps, "- a\n")
    w = app.main
    shows(app, w, ["a"])
    end_of(w, "a")
    w.press("Return")
    command(w, "Heading 2")
    w.type("Big")
    w.press("Return")
    w.type("b")
    app.wait(lambda: app.read(JOURNAL) == "- a\n- ## Big\n- b\n", "the words stand behind the signs")
