"""Selecting blocks, and what one does with the selection by its menu (chapter 02): a block is always chosen with all under it."""
import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
PAGE = "- apple\n\t- branch\n\t\t- cherry\n\t- date\n- elder\n- fig\n\t- grape\n- hazel\n"
ALL = ["apple", "branch", "cherry", "date", "elder", "fig", "grape", "hazel"]


def chosen(window):
    return window.js("Array.from(document.querySelectorAll('.cm-line.selected'), l => l.innerText.trim())")


def chooses(app, wanted, what):
    expect(app, lambda: chosen(app.main), wanted, what)


def is_saved(app, wanted):
    expect(app, lambda: outline(app.read(JOURNAL)), wanted, "the file")


def test_select_all_step_by_step(apps):
    app = start(apps, PAGE)
    in_text(app.main, "cherry", at=(1, 0.5))
    app.press("ctrl+a")
    expect(app, lambda: app.main.js("getSelection().toString()"), "cherry", "first the text")
    assert chosen(app.main) == []
    for wanted in (["cherry"], ["branch", "cherry"], ["apple", "branch", "cherry", "date"], ALL, ALL):
        app.press("ctrl+a")
        chooses(app, wanted, "one step more")
    app.press("Escape")
    chooses(app, [], "nothing is chosen")
    app.press("ctrl+a")
    chooses(app, ["cherry"], "with nothing being written the block where one was, not the loose text of the window")


def test_a_range_grows_and_shrinks_by_whole_blocks(apps):
    app = start(apps, PAGE)
    in_text(app.main, "elder")
    app.press("Escape")
    chooses(app, ["elder"], "the block")
    steps = [["date", "elder"], ["cherry", "date", "elder"], ["branch", "cherry", "date", "elder"], ALL[:5]]
    for wanted in steps:
        app.press("shift+Up")
        chooses(app, wanted, "one more above")
    app.press("shift+Up")
    for wanted in (["elder"], ["elder", "fig", "grape"], ALL[4:]):
        app.press("shift+Down")
        chooses(app, wanted, "back, and one more below")
    for wanted in (["elder", "fig", "grape"], ["elder"]):
        app.press("shift+Up")
        chooses(app, wanted, "one less")


def test_the_mouse_with_shift_and_by_dragging(apps):
    app = start(apps, PAGE)
    in_text(app.main, "elder")
    in_text(app.main, "fig", mods=["shift"])
    chooses(app, ["elder", "fig", "grape"], "from the cursor to the click")
    in_text(app.main, "date", mods=["shift"])
    chooses(app, ["date", "elder"], "from where it was begun to the next click")
    app.press("Delete")
    shows(app, app.main, ["apple", "branch", "cherry", "fig", "grape", "hazel"])
    chooses(app, ["fig", "grape"], "the next block")
    app.press("ctrl+z")
    chooses(app, ["date", "elder"], "Undo chooses them again")
    app.press("Escape")
    in_text(app.main, "hazel", at=(1, 0.5), mods=["shift"])
    app.type("s")
    is_saved(app, ["apple", "  branch", "    cherry", "  date", "elder", "fig", "  grape", "hazels"])
    app.main.drag({"selector": ".cm-content", "text": "elder"}, {"selector": ".cm-content", "text": "grape"})
    chooses(app, ["elder", "fig", "grape"], "dragged over")


def test_the_menu_is_for_all_that_are_chosen(apps):
    app = start(apps, PAGE)
    app.main.click(".cm-line.row", text="grape", at=(0.5, 0.5))
    in_text(app.main, "elder")
    app.press("Escape", "shift+Down")
    in_text(app.main, "grape", button=3)
    chooses(app, ["elder", "fig", "grape"], "the click for the menu leaves them chosen")
    app.main.press("End", "Return")  # the last: Delete the block
    is_saved(app, ["apple", "  branch", "    cherry", "  date", "hazel"])
    app.press("ctrl+z")
    is_saved(app, outline(PAGE))
    chooses(app, ["elder", "fig", "grape"], "one Undo for all")
    app.press("Menu")
    app.main.click("[role=menuitem]", text="Move or sort…")
    app.main.click("[role=menuitem]", text="Indent")
    is_saved(app, ["apple", "  branch", "    cherry", "  date", "  elder", "  fig", "    grape", "hazel"])


def test_the_menu_is_for_the_block_it_was_opened_on(apps):  # S157
    app = start(apps, "- one\n- two\n- call bank\n- four\n")

    def delete_while(comes):
        in_text(app.main, "call bank", at=(-0.2, 0.5), button=3)  # its bullet
        app.wait(lambda: app.main.js("document.querySelectorAll('[role=menu]').length") == 1, "the menu")
        write(app.graph, JOURNAL, comes)
        shows(app, app.main, [r.strip() for r in outline(comes)])
        app.main.press("End", "Return")  # the last: Delete the block

    delete_while("- one\n- new\n- newer\n- two\n- call bank\n- four\n")
    is_saved(app, ["one", "new", "newer", "two", "four"])
    app.press("ctrl+z")
    is_saved(app, ["one", "new", "newer", "two", "call bank", "four"])
    delete_while("- one\n- two\n- call bank\n\t- the number\n- four\n")
    app.wait(lambda: "not removed" in str(notices(app.main)), "something was written there that he had not seen")
    is_saved(app, ["one", "two", "call bank", "  the number", "four"])


def test_a_selection_while_the_page_changes_under_it(apps):  # S025
    app = start(apps, "- a\n- bee\n- cat\n- dog\n")
    in_text(app.main, "bee")
    app.press("Escape", "shift+Down")
    chooses(app, ["bee", "cat"], "two")
    write(app.graph, JOURNAL, "- a\n- bee\n- between\n- cat\n- dogs and more\n")
    shows(app, app.main, ["a", "bee", "between", "cat", "dogs and more"])
    chooses(app, ["bee", "cat"], "the same blocks")
    app.press("Delete")
    is_saved(app, ["a", "between", "dogs and more"])


@pytest.mark.parametrize("delay", ["0", "300"])
def test_delete_twice_on_a_selection(apps, delay):  # S127
    app = start(apps, "- a\n- bee\n- cat\n- dog\n- end\n", answer_ms=delay)
    in_text(app.main, "bee")
    app.press("Escape", "shift+Down", "Delete", "Delete")
    is_saved(app, ["a", "end"])
    chooses(app, ["end"], "the next one, which the second press would have shown")
    app.press("ctrl+z")
    is_saved(app, ["a", "dog", "end"])
    app.press("ctrl+z")
    is_saved(app, ["a", "bee", "cat", "dog", "end"])


LINKS = """- top
- [short](https://example.org/a/very/long/address/of/a/page) then alpha beta gamma
- [other words]([[A rather long name of a page]]) then delta epsilon zeta
- plain **bold** and *leaning* then eta theta iota
"""
WORDS = [("alpha", "beta"), ("delta", "epsilon"), ("eta", "theta")]


@pytest.mark.parametrize("first, second", WORDS)
def test_the_mouse_selects_the_words_it_goes_over(apps, first, second):
    """the signs of a link show where one writes, and move the words behind it: not from under the mouse that is pressed"""
    app = start(apps, LINKS)
    w, s = app.main, app.screen
    chosen = lambda: w.js("getSelection().toString()")
    leave = lambda: (end_of(w, "top"), app.settle())
    leave()
    w.click(".cm-content", text=f" {first}", at=(0.6, 0.5), count=2)
    app.settle()
    assert chosen() == first, "a double click"
    leave()
    w.drag({"selector": ".cm-content", "text": f"{first} {second}", "at": (0, 0.5)}, {"selector": ".cm-content", "text": f"{first} {second}", "at": (1, 0.5)})
    app.settle()
    assert chosen() == f"{first} {second}", "a drag"
    leave()
    at = w.locate(".cm-content", text=f" {first}", at=(0.6, 0.5))
    s.click(*at)
    app.settle()
    to = w.locate(".cm-content", text=second)  # where it is now, as the signs show
    s.button(True), s.move(*to), s.button(False)
    app.settle()
    assert chosen() == f"{first} {second}", "the second press goes on by words"
    leave()
    w.click(".cm-content", text=f" {first}", at=(0.6, 0.5))
    app.type("X")
    app.settle()
    app.wait(lambda: "X" in app.read(JOURNAL), "written")
    assert re.sub("X", "", next(r for r in app.read(JOURNAL).split() if "X" in r)) == first, "one click still puts the cursor there"


def test_a_drag_that_begins_on_a_state_or_a_box_changes_no_task(apps):
    """what a click writes is not written when one only begins there to choose"""
    text = "- TODO apple\n- things\n  * [ ] box\n- branch\n"
    app = start(apps, text)
    w = app.main
    for begin in ({"selector": ".mark.State", "text": "TODO"}, {"selector": ".check"}):
        w.drag(begin, {"selector": ".cm-content", "text": "branch"})
        app.wait(lambda: chosen(w)[-1:] == ["branch"], f"the blocks from {begin} on are chosen")
        app.settle()
        assert app.read(JOURNAL) == text
        app.press("Escape")
    w.click(".mark.State", text="TODO")
    app.wait(lambda: "DOING apple" in app.read(JOURNAL), "a click still changes it")
    w.click(".check")
    app.wait(lambda: "[x] box" in app.read(JOURNAL), "and ticks the box")
