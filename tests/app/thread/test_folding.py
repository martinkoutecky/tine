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


# what stands behind each row that is folded, with its words
COUNTS = """[...document.querySelectorAll('.hidden-count')].filter(c => c.offsetWidth).map(c => [c.closest('.cm-line').innerText.trim(), c.dataset.number, c.title])"""


def counts(app, w, wanted, what):
    expect(app, lambda: [c[:2] for c in w.js(COUNTS)], wanted, what)


def test_a_folded_block_says_how_many_are_under_it(apps):
    app = start(apps, TEXT)
    w = app.main
    shows(app, w, ALL)
    heights = w.js("[...document.querySelectorAll('.cm-line')].map(l => l.offsetHeight)")
    counts(app, w, [], "nothing is folded")
    end_of(w, "e")
    w.press("ctrl+Up")
    counts(app, w, [["e", "1"]], "one under e")
    assert w.js(COUNTS)[0][2] == "1 block is folded away under this one"
    end_of(w, "a")
    w.press("ctrl+Up")
    counts(app, w, [["a", "3"], ["e", "1"]], "all levels together")
    shows(app, w, ["a", "e"])
    assert w.js("document.querySelector('.cm-line').offsetHeight") == heights[0], "no row is higher for it"
    # a press on the number is one behind the words
    w.press("Escape", "Escape")
    w.click(".hidden-count")
    w.type("!")
    counts(app, w, [["a!", "3"], ["e", "1"]], "it stays while one writes")
    app.wait(lambda: app.read(JOURNAL).startswith("- a!\n"), "the letter stands behind the words")
    # another program writes under the fold
    app.wait(lambda: app.read(JOURNAL).count("collapsed:: true") == 2, "both are folded in the file")
    write(app.graph, JOURNAL, app.read(JOURNAL).replace("\t- d\n", "\t- d\n\t\t- new\n\t- newer\n"))
    counts(app, w, [["a!", "5"], ["e", "1"]], "two more")
    w.press("ctrl+Down")
    counts(app, w, [["e", "1"]], "none behind an open block")


def test_the_number_can_be_switched_off(apps):
    from test_settings import press, show
    app = start(apps, "- a\n  collapsed:: true\n\t- b\n\t\t- c\n- e\n")
    w = app.main
    counts(app, w, [["a", "2"]], "from the start")
    show(app, w, "how much is folded")
    press(w, "Show how much is folded")
    counts(app, w, [], "off at once")
    press(w, "Show how much is folded")
    counts(app, w, [["a", "2"]], "and on again")


def test_the_number_beside_what_has_its_own_box(apps):
    """a table, a formula of several lines, code, an embed and a query in the first line"""
    fold = "  collapsed:: true\n"
    app = boot(apps, apps.graph({JOURNAL: f"- | x | y |\n  |---|---|\n  | 1 | 2 |\n{fold}\t- b\n\t\t- c\n- $$\n  a + b\n  $$\n{fold}\t- d\n- ```js\n  let a = 1\n  ```\n{fold}\t- e\n"
                                          f"- ## head [[x]]\n{fold}\t- f\n- {{{{embed [[Fold]]}}}}\n{fold}- {{{{query (todo TODO)}}}}\n{fold}\t- own\n\t- two\n- end\n", "pages/Fold.md": "- one\n- two\n\t- three\n"}))
    w = app.main
    expect(app, lambda: w.js("[...document.querySelectorAll('.hidden-count')].filter(c => c.offsetWidth).map(c => c.dataset.number)"), ["2", "1", "1", "1", "3", "2"], "each has its number")
    assert w.js("""[...document.querySelectorAll('.hidden-count')].every(c => { const n = c.getBoundingClientRect(), r = c.closest('.row').getBoundingClientRect();
        return n.left >= r.left && n.right <= r.right && n.top >= r.top && n.bottom <= r.bottom; })"""), "within its row"
