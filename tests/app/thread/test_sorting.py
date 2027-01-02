"""The blocks under a block in the order of their names, once, when asked for (chapter 02), wherever the block is shown (chapter 04)."""
import os, pathlib

import pytest

from test_frame import column
from test_menu import offers
from test_menus import choose
from test_where import command
from tinekit import *

pytestmark = pytest.mark.needs("window")
SORT = "Sort children by name"
ID = "6a1f3c2e-1111-4222-8333-444455557777"
BOOKS = "pages/Books.md"
LIST = "\t- Ulysses\n\t\t- z\n\t\t- a\n\t- DONE emma\n\t- [[Dune]]\n\t  by:: Herbert\n\t- Part 10\n\t- Part 2\n\t- Émile\n"
SORTED = "\t- [[Dune]]\n\t  by:: Herbert\n\t- Émile\n\t- DONE emma\n\t- Part 2\n\t- Part 10\n\t- Ulysses\n\t\t- z\n\t\t- a\n"
HEAD = f"- my own [[Shelf]]\n  id:: {ID}\n"
FILES = {JOURNAL: "- see [[Books]]\n", BOOKS: f"{HEAD}{LIST}- after\n"}


def sorted_in(app, name=BOOKS, head=HEAD, end="- after\n"):
    expect(app, lambda: app.read(name), f"{head}{SORTED}{end}", "in order, each with what is under it")


def as_before(app, name=BOOKS, head=HEAD, end="- after\n"):
    expect(app, lambda: app.read(name), f"{head}{LIST}{end}", "one Undo: as it was")


def picture(app, name):
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, f"{name}.png"))


def test_on_its_page_by_every_way(apps):
    app = start(apps, {JOURNAL: f"- my list\n{LIST}- after\n"})
    w = app.main
    where = dict(name=JOURNAL, head="- my list\n")
    end_of(w, "my list")
    command(app, w, "sort children", SORT)
    sorted_in(app, **where)
    picture(app, "page")
    w.type("!")
    expect(app, lambda: app.read(JOURNAL), f"- my list!\n{SORTED}- after\n", "one goes on writing where one was")
    w.press("ctrl+z", "ctrl+z")
    as_before(app, **where)
    w.press("ctrl+shift+z")
    sorted_in(app, **where)
    w.press("ctrl+z")
    as_before(app, **where)
    choose(app, w, selector=".split .cm-content", text="my list", at=(-0.2, 0.5), further="Move or sort…", line=SORT)
    sorted_in(app, **where)
    w.press("ctrl+z")
    as_before(app, **where)
    end_of(w, "my list")
    w.type(" /sort chil")
    app.wait(lambda: w.js("document.querySelector('.cm-content').innerText").startswith("my list /sort chil"), "the list is the one for all of it")
    offers(app, [f"*{SORT}"])
    w.press("Return")
    expect(app, lambda: app.read(JOURNAL).replace("my list \n", "my list\n"), f"- my list\n{SORTED}- after\n", "by /, and what was typed for it is gone")
    before = still(app)
    command(app, w, "sort children", SORT)
    assert still(app) == before, "it is in order already"


def test_folded_and_with_the_answer_late(apps):
    app = start(apps, {JOURNAL: f"- my list\n  collapsed:: true\n{LIST}"}, answer_ms="300")
    w = app.main
    end_of(w, "my list", ["Escape"])
    command(app, w, "sort children", SORT)
    sorted_in(app, JOURNAL, "- my list\n  collapsed:: true\n", "")
    assert own_rows(w) == ["my list"], "it stays folded"
    w.press("ctrl+z")
    as_before(app, JOURNAL, "- my list\n  collapsed:: true\n", "")


@pytest.mark.parametrize("chosen", [False, True])
def test_in_an_embed(apps, chosen):
    """what is under its first row is the source's, also when the block that holds it is chosen; its own children stay"""
    day = f"- {{{{embed (({ID}))}}}}\n\t- own b\n\t- own a\n"
    app = boot(apps, apps.graph({**FILES, JOURNAL: day}))
    w = app.main
    app.wait(lambda: "emma" in " ".join(rows(w)), "the embed is there")
    end_of(w, "my own", ["Escape"] if chosen else [])
    command(app, w, "sort children", SORT)
    sorted_in(app)
    expect(app, lambda: own_rows(w)[1:3], ["Dune", "by: Herbert"], "one sees it")
    picture(app, "embed")
    w.press("ctrl+z")
    as_before(app)
    assert app.read(JOURNAL) == day


def test_in_the_side_bar(apps):
    app = start(apps, {**FILES, JOURNAL: "- see [[Books]]\n\t- y\n\t- x\n"})
    w = app.main
    end_of(w, "see")
    w.click(".mark.PageLink", text="Books", mods=("shift",))
    app.wait(lambda: "after" in column(w, ".parked"), "it is there")
    w.click(".parked .cm-line", text="my own")
    w.press("End")
    command(app, w, "sort children", SORT)
    sorted_in(app)
    picture(app, "side")
    assert app.read(JOURNAL) == "- see [[Books]]\n\t- y\n\t- x\n", "where he is not, nothing happens"
    w.press("ctrl+z")
    as_before(app)


def test_in_the_linked_references(apps):
    app = start(apps, {**FILES, JOURNAL: "- go to [[Shelf]]\n", "pages/Shelf.md": "- wood\n"})
    w = app.main
    w.click(".mark.PageLink", text="Shelf")
    app.wait(lambda: any("my own" in r for r in rows(w)), "what refers to it")
    end_of(w, "my own")
    command(app, w, "sort children", SORT)
    sorted_in(app)
    picture(app, "references")
    w.press("ctrl+z")
    as_before(app)
