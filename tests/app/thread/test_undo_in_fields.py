"""Undo in a field is the field's own: one press too many takes nothing out of the page."""
import time

import pytest

from test_cells import WORK, CELL, begin, column, select
from test_menus import choose
from tinekit import *

pytestmark = pytest.mark.needs("window")
HAS = "document.activeElement.value"


def has(app, w, *steps):
    for key, words in steps:
        if key:
            w.press(key)
        expect(app, lambda: w.js(HAS), words, f"the field after {key}")


def unharmed(app, w, text):
    w.press("Escape")
    time.sleep(1.5)
    assert app.read(JOURNAL) == text


def test_find_opened_from_a_cell(apps):
    app, w = begin(apps)
    select(app, w, 2, 1)
    w.type(" alpha")
    expect(app, lambda: "- alpha\n" in app.read(JOURNAL) or "-  alpha\n" in app.read(JOURNAL), True, "his word is in the file")
    written = app.read(JOURNAL)
    w.press("ctrl+f")
    app.wait(lambda: w.js("document.activeElement.matches('.find-bar input')"), "the field of Find")
    w.type("qq")
    has(app, w, (None, "qq"), ("ctrl+z", ""), ("ctrl+z", ""), ("ctrl+z", ""), ("ctrl+z", ""), ("ctrl+shift+z", "qq"), ("ctrl+y", "qq"))
    unharmed(app, w, written)


def test_find_opened_from_a_row(apps):
    app = boot(apps, apps.graph({JOURNAL: "- paint\n- mend\n"}))
    w = app.main
    in_text(w, "mend")
    w.press("End")
    w.type(" alpha")
    expect(app, lambda: app.read(JOURNAL), "- paint\n- mend alpha\n", "the file")
    w.press("ctrl+f")
    app.wait(lambda: w.js("document.activeElement.matches('.find-bar input')"), "the field of Find")
    w.type("red boat")
    has(app, w, (None, "red boat"), ("ctrl+z", "red "), ("ctrl+z", ""), *[("ctrl+z", "")] * 4, ("ctrl+shift+z", "red "), ("ctrl+shift+z", "red boat"), *[("ctrl+y", "red boat")] * 4)
    w.press("BackSpace", "BackSpace")
    has(app, w, (None, "red bo"), ("ctrl+z", "red boat"))
    w.press("Home")
    w.type("x")
    has(app, w, (None, "xred boat"), ("ctrl+z", "red boat"))
    w.type("y")  # the cursor is again where it was
    has(app, w, (None, "yred boat"))
    unharmed(app, w, "- paint\n- mend alpha\n")


def test_a_value_typed_over(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("q")
    has(app, w, (None, "q"), ("ctrl+z", "Ivo"), ("ctrl+z", "Ivo"), ("ctrl+shift+z", "q"), ("ctrl+z", "Ivo"))
    w.press("Return")
    time.sleep(1.5)
    assert app.read(JOURNAL) == WORK
    w.type("rs")  # the next cell: nothing of the one before comes back
    has(app, w, (None, "rs"), ("ctrl+z", "Ada"), ("ctrl+z", "Ada"))
    unharmed(app, w, WORK)


@pytest.mark.parametrize("where", ["title", "dialog"])
def test_the_name_of_a_page(apps, where):
    app = boot(apps, apps.graph({JOURNAL: "- see [[Work]]\n", "pages/Work.md": "- one\n- two\n"}))
    w = app.main
    w.click(".split .mark.PageLink", text="Work")
    app.wait(lambda: "two" in rows(w), "the page")
    in_text(w, "two")
    if where == "title":
        w.click(".split .title")
    else:
        choose(app, w, ".split .title", "Rename page…")
    app.wait(lambda: w.js(HAS) == "Work", "a field with the name")
    w.press("ctrl+a")
    w.type("Play")
    has(app, w, (None, "Play"), ("ctrl+z", "Work"), *[("ctrl+z", "Work")] * 4, ("ctrl+y", "Play"), ("ctrl+z", "Work"))
    w.press("Escape")
    time.sleep(1.5)
    assert app.read("pages/Work.md") == "- one\n- two\n"
