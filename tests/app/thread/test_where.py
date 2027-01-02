"""Where the user is: whatever is asked for while he writes in the right side bar is about the page there (chapters 10 and 18; H5)."""
import pytest

from test_frame import column, tabs
from tinekit import *

pytestmark = pytest.mark.needs("window")
FERRY = "pages/Ferry.md"
FILES = {
    "logseq/config.edn": "{}\n",
    JOURNAL: "- one [[Ferry]]\n- two [[Oslo]]\n",
    FERRY: "- ferry times\n\t- monday\n- bus [[Tea]]\n",
    "pages/Tea.md": "- green\n",
    "pages/Oslo.md": "- town\n",
}


def begin(apps):
    """the cursor of the split at the end of "two Oslo"; Ferry stands in the side bar, the user at the end of "ferry times" """
    app = start(apps, FILES)
    w = app.main
    in_text(w, "one", at=(0.1, 0.5))
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    expect(app, lambda: column(w, ".parked"), ["ferry times", "monday", "bus Tea"], "the side bar has it")
    end_of(w, "two")
    w.click(".parked .cm-line", text="ferry times")
    w.press("End")
    return app, w


def command(app, w, letters, line):
    """from the list of all commands"""
    w.press("ctrl+shift+p")
    w.type(letters)
    app.wait(lambda: line in (w.js("document.querySelector('[aria-selected=true][role=option]')?.innerText") or ""), line)
    w.press("Return")


def chosen(w):
    return w.js("document.querySelector('[role=radio][aria-checked=true]')?.title")


def untouched(app):
    assert app.read(JOURNAL) == FILES[JOURNAL], "the page in the split is as it was"


def test_the_bar_at_a_selection(apps):
    app, w = begin(apps)
    w.press("ctrl+shift+Left")
    w.click(".bar button[aria-label=Bold]")
    has(app, ["ferry **times**", "  monday", "bus [[Tea]]"], FERRY)
    w.click(".bar button[aria-label='Colour of the words']")
    w.click("[role=menuitem]", text="ed")
    app.wait(lambda: "color" in app.read(FERRY), "coloured")
    w.type("x")
    app.wait(lambda: "x" in app.read(FERRY), "one goes on writing there")
    untouched(app)


def test_a_link_by_its_key_opens_in_the_split(apps):
    app, w = begin(apps)
    w.click(".parked .cm-line", text="bus")
    w.press("End", "Left", "Left", "Left", "ctrl+o")
    expect(app, lambda: tabs(w), ["*Tea"], "the link in the side bar, not the one in the split")
    assert column(w, ".parked") [:2] == ["ferry times", "monday"]
    app.wait(lambda: column(w, ".split") == ["green"], "it is drawn")
    in_text(w, "green", at=(1, 0.5))
    w.press("End")
    w.type("er")
    has(app, ["greener"], "pages/Tea.md")


def test_the_list_of_commands(apps):
    app, w = begin(apps)
    command(app, w, "indent", "Indent")  # nothing to go under: it is the first
    w.press("Down", "Down")
    command(app, w, "indent", "Indent")
    has(app, ["ferry times", "  monday", "  bus [[Tea]]"], FERRY)
    w.type("!")
    app.wait(lambda: "!" in app.read(FERRY), "one goes on writing there")
    untouched(app)


def test_the_page_one_is_on(apps):
    """favourite, delete, search in this page"""
    app, w = begin(apps)
    w.press("ctrl+shift+f")
    app.wait(lambda: '"Ferry"' in app.read("logseq/config.edn"), "Ferry is a favourite")
    w.press("ctrl+shift+k")
    expect(app, lambda: chosen(w), "On Ferry", "it searches in Ferry")
    w.press("Escape")
    command(app, w, "delete page", "Delete page")
    app.wait(lambda: "Delete Ferry?" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks for Ferry")
    w.press("Escape")
    w.type("x")
    app.wait(lambda: "x" in app.read(FERRY).split("\n")[0], "one goes on writing there")


def test_zoom_and_back_to_the_split(apps):
    app, w = begin(apps)
    w.press("ctrl+period")
    expect(app, lambda: column(w, ".split"), ["ferry times", "monday"], "the block of the side bar, in the split")
    w.press("alt+Left")
    app.wait(lambda: column(w, ".split")[:1] == ["one Ferry"], "back")
    end_of(w, "two")
    w.press("ctrl+o")
    expect(app, lambda: tabs(w), ["*Oslo"], "the user is in the split again")


def test_a_closed_side_bar_is_nowhere(apps):
    app, w = begin(apps)
    command(app, w, "show or hide the right", "Show or hide the right sidebar")
    app.wait(lambda: not w.js("document.querySelector('.side.right').offsetParent !== null"), "it is hidden")
    w.type("x")
    app.wait(lambda: "x" in app.read(JOURNAL), "the keys go to the split")
    assert app.read(FERRY) == FILES[FERRY]


def test_in_an_embed_the_page_is_the_one_around_it(apps):
    app = start(apps, {JOURNAL: "- one\n- {{embed [[Tea]]}}\n", "journals/2020_01_01.md": "- long ago\n", "pages/Tea.md": "- green\n"})
    w = app.main
    end_of(w, "green")
    w.press("ctrl+shift+k")
    app.wait(lambda: (chosen(w) or "On Tea") not in ("On Tea", "Everything"), "the day, not the page the embed comes from")


def test_commands_from_a_field(apps):
    """the box that filters the list of all pages: its letters are its own, Ctrl+K is the window's"""
    app, w = begin(apps)
    w.click(".side.left", text="All pages")
    w.click(".all-pages input")
    w.type("oslo")
    w.press("ctrl+a", "ctrl+k")
    app.wait(lambda: w.js("!!document.querySelector('[role=radiogroup]')"), "the search")
    untouched(app)


@pytest.mark.parametrize("button", ["close", "heading"])
def test_the_keys_go_on_when_the_page_goes(apps, button):
    app, w = begin(apps)
    w.click(".parked header button:last-child" if button == "close" else ".parked-name")
    w.type("x")
    app.wait(lambda: "x" in app.read(JOURNAL), "the keys go to the split")
    assert app.read(FERRY) == FILES[FERRY]


def test_the_cursor_waits_in_the_split_where_it_was(apps):
    """also when it was clicked away from, and in the middle of a line"""
    app, w = begin(apps)
    in_text(w, "one", at=(0.05, 0.5))
    w.press("Home", "Right")
    w.click(".parked .cm-line", text="monday")
    w.press("End")
    w.type("!")
    app.wait(lambda: "monday!" in app.read(FERRY), "written in the side bar")
    w.click(".parked header button:last-child")
    w.type("x")
    app.wait(lambda: "- oxne" in app.read(JOURNAL), "the split goes on where the cursor was")


def test_a_command_is_told_where_he_is(apps, cli):
    """`page current` (chapter 16): page and block, also of two blocks with the same words, and of a page in the side bar"""
    ids = ["6a3f0c1e-0041-4c2b-9d5a-7e10b2c4004" + n for n in "12"]
    same = "- first\n" + "".join(f"- same\n  id:: {i}\n" for i in ids)
    app = start(apps, {**FILES, "pages/Tea.md": same, JOURNAL: "- one [[Ferry]]\n- see [[Tea]]\n"})
    w, tine = app.main, cli(app.graph, app)

    def told(page, block):
        def is_so():
            lines = tine("page", "current")[1].splitlines()  # nothing until the window has first said where he is
            return lines[:1] == [page] and [l.removeprefix("tine://block/") for l in lines[2:]] == ([block] if block else [])
        app.wait(is_so, f"told: {page}, {block}")

    w.click(".mark.PageLink", text="Tea")
    end_of(w, "first")
    told("Tea", None)
    for i in ids:
        w.press("Down")
        told("Tea", i)
    w.press("alt+Left")
    in_text(w, "one", at=(0.1, 0.5))
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    w.click(".parked .cm-line", text="ferry times")
    told("Ferry", None)
