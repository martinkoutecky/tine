"""The link in a selected block, followed by key; of several one is chosen (chapter 02, Moving about; design/17)."""
import os, pathlib

import pytest

from test_frame import column, tabs
from tinekit import *

pytestmark = pytest.mark.needs("window")

ID = "6a1f3c2e-1111-4222-8333-444455558888"
PAGES = {"pages/Ferry.md": "- ferry times\n- bus\n", "pages/Tea.md": f"- green\n- black leaves\n  id:: {ID}\n"}
BLOCK = ["ferry times", "bus"]
MANY = f"see [[Ferry]], [the other](Tea), (({ID})), #Tea, [[Ferry]] and <me@example.org>"
JOURNEY = f"- one [[Ferry]]\n- {MANY}\n- none\n\t- below [[Tea]]\n"


def begin(apps, text=JOURNEY, **files):
    return start(apps, {JOURNAL: text, **PAGES, **files})


def choice(window):
    """the lines of the menu, the one with the focus with a star; None: there is none"""
    return window.js("""(() => { const m = document.querySelector('[role=menu]'); if (!m) return null;
      return [...m.querySelectorAll('[role=menuitem]')].map(o => (o === document.activeElement ? '*' : '') + o.textContent); })()""")


def offers(app, wanted):
    expect(app, lambda: choice(app.main), wanted, "the menu")


def command(app, w, line):
    """from the list of all commands"""
    w.press("ctrl+shift+p")
    w.type(line)
    app.wait(lambda: line in (w.js("document.querySelector('[aria-selected=true][role=option]')?.innerText") or ""), line)
    w.press("Return")


TAB = "Open the link at the cursor or in the selected block, in a background tab"
SPLIT = "Open the link at the cursor or in the selected block, in the other split"


def unchanged(app, text=JOURNEY):
    still(app)
    assert app.read(JOURNAL) == text
    assert {name: app.read(name) for name in PAGES} == PAGES


def test_the_only_link_of_a_selected_block(apps):
    app = begin(apps)
    w = app.main
    end_of(w, "one", ["Escape"])
    command(app, w, TAB)
    expect(app, lambda: tabs(w), ["*Journals", "Ferry"], "a tab behind")
    w.press("ctrl+shift+o")
    expect(app, lambda: column(w, ".parked"), BLOCK, "at hand")
    w.press("ctrl+o")
    expect(app, lambda: column(w, ".split"), BLOCK, "here")
    unchanged(app)


def test_one_of_several_is_chosen_and_escape_backs_out(apps):
    app = begin(apps)
    w = app.main
    end_of(w, "one", ["Escape", "Down", "ctrl+o"])  # from block to block, as one reads
    lines = ["Ferry", "the other → Tea", "black leaves", "me@example.org"]
    offers(app, ["*Ferry", *lines[1:]])  # each target once
    if folder := os.environ.get("PICTURES"):
        app.settle()
        app.picture(pathlib.Path(folder, "links.png"))
    w.press("Down", "Escape")
    offers(app, None)
    assert tabs(w) == ["*Journals"]
    w.press("ctrl+o")  # the block is selected still
    offers(app, ["*Ferry", *lines[1:]])
    w.press("Escape", "Up")  # and the arrows go on from it
    command(app, w, TAB)
    expect(app, lambda: tabs(w), ["*Journals", "Ferry"], "the block above has only one")
    w.press("Down", "ctrl+o", "Down", "Return")
    shows(app, w, ["green", "black leaves"])
    w.press("alt+Left")
    app.wait(lambda: "none" in rows(w), "back")
    end_of(w, "one", ["Escape", "Down", "ctrl+shift+o", "Down", "Down", "Return"])
    expect(app, lambda: column(w, ".parked"), ["green", "black leaves"], "the block, on its page at hand")
    unchanged(app)


def test_a_block_without_a_link_says_so(apps):
    app = begin(apps)
    w = app.main
    end_of(w, "none", ["Escape", "ctrl+o"])  # what stands under it has one
    app.wait(lambda: "There is no link in what is selected." in "\n".join(notices(w)), "it says so")
    w.press("shift+Up", "ctrl+o")
    offers(app, ["*Ferry", "the other → Tea", "black leaves", "me@example.org"])  # of all that are selected
    w.press("Escape")
    unchanged(app)
    assert tabs(w) == ["*Journals"]


def test_in_an_embed_it_is_the_link_one_sees(apps):
    text = f"- before\n- {{{{embed (({ID}))}}}}\n- after\n"
    app = begin(apps, text, **{"pages/Tea.md": f"- to [[Ferry]]\n  id:: {ID}\n"})
    w = app.main
    app.wait(lambda: "to Ferry" in rows(w), "the embed is shown")
    end_of(w, "before", ["Down", "Escape", "ctrl+o"])
    shows(app, w, BLOCK)
    still(app)
    assert app.read(JOURNAL) == text


def test_from_the_list_of_commands(apps):
    app = begin(apps)
    w = app.main
    end_of(w, "one", ["Escape", "Down"])
    command(app, w, TAB)
    offers(app, ["*Ferry", "the other → Tea", "black leaves", "me@example.org"])
    w.press("t", "Return")  # by its first letter
    expect(app, lambda: tabs(w), ["*Journals", "Tea"], "a tab behind")
    unchanged(app)


def test_in_the_side_bar_it_is_the_link_selected_there(apps):
    """a block is selected in the main column too, and its link is not the one meant"""
    ferry = "- ferry times\n- bus [[Tea]]\n"
    app = begin(apps, "- one [[Ferry]]\n- two [[Oslo]]\n", **{"pages/Oslo.md": "- town\n", "pages/Ferry.md": ferry})
    w = app.main
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    expect(app, lambda: column(w, ".parked"), ["ferry times", "bus Tea"], "the side bar has it")
    end_of(w, "two", ["Escape"])
    w.click(".parked .cm-line", text="bus")
    w.press("End", "Escape", "ctrl+o")
    expect(app, lambda: tabs(w), ["*Tea"], "opened in the split")
    assert column(w, ".parked") == ["ferry times", "bus Tea"]


def test_with_shift_on_a_page_one_has_just_come_to(apps):
    """nothing has the cursor there yet, and nothing is selected that Shift could stretch"""
    app = begin(apps, **{"pages/Ferry.md": "- ferry times\n- bus [[Tea]]\n"})
    w = app.main
    w.click(".mark.PageLink", text="Ferry")
    shows(app, w, ["ferry times", "bus Tea"])
    w.click(".mark.PageLink", text="Tea", mods=("shift",))
    app.wait(lambda: w.js("!!document.querySelector('.parked')"), "the page is in the side bar")


def test_in_a_split_and_to_the_other_one(apps):
    app = begin(apps, **{"pages/Ferry.md": "- ferry times\n- bus [[Tea]]\n"})
    w = app.main
    end_of(w, "one", ["Escape"])
    command(app, w, SPLIT)
    expect(app, lambda: column(w, ".split:nth-of-type(2)"), ["ferry times", "bus Tea"], "beside")
    w.click(".split:nth-of-type(2) .cm-line", text="bus")
    w.press("End", "Escape", "ctrl+o")
    expect(app, lambda: column(w, ".split:nth-of-type(2)")[:1], ["green"], "in the split one is in")
    assert column(w, ".split:nth-of-type(1)")[:1] == ["one Ferry"]


def test_in_a_reference_and_in_the_side_bar_under_a_page(apps):
    """the block selected under Linked references"""
    app = begin(apps, "- one [[Ferry]]\n", **{"pages/Note.md": "- see [[Ferry]] and [[Tea]]\n"})
    w = app.main
    w.click(".mark.PageLink", text="Ferry")
    app.wait(lambda: "see Ferry and Tea" in rows(w), "the references")
    end_of(w, "see", ["Escape", "ctrl+o"])
    offers(app, ["*Ferry", "Tea"])
    w.press("Down", "Return")
    shows(app, w, ["green", "black leaves"])
