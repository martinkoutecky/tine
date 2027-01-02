"""The menu at `/` (chapter 02, Completion menus): whatever inserts or does something, found by its words."""
import re

import pytest

from test_menu import begin, menu, offers
from tinekit import *

pytestmark = pytest.mark.needs("window")


def first(app, wanted):
    expect(app, lambda: (menu(app.main) or [])[: len(wanted)], wanted, "the first of the menu")


def test_a_task_in_one_step(apps):
    app = begin(apps, "- buy milk\n")
    end_of(app.main, "buy milk")
    app.type(" /")
    first(app, ["Link to a page", "Link to a block", "Task: TODO"])
    app.type("todo")
    offers(app, ["*Task: TODO", "Change the task's state"])
    app.press("Return")
    app.type("now")
    has(app, ["TODO buy milk now"])
    assert menu(app.main) is None
    app.press("ctrl+z", "ctrl+z")
    has(app, ["buy milk /todo"])
    app.press("ctrl+z")
    has(app, ["buy milk"])


def test_what_is_begun_so_goes_on_with_its_own_menu(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" /link page")
    offers(app, ["*Link to a page"])
    app.press("Return")
    app.type("coo")
    offers(app, ["coo", "*Cooking", "Coop shop"])
    app.press("Return")
    app.type("!")
    has(app, ["see [[Cooking]]!"])


def test_a_box_in_the_middle_of_a_sentence(apps):
    app = begin(apps, "- one two\n- next\n")
    end_of(app.main, "one two")
    app.press(*["Left"] * len(" two"))
    app.type(" /quo")
    offers(app, ["*Quote"])
    app.press("Return")
    app.type("said")
    has(app, ["one\n#+BEGIN_QUOTE\nsaid\n#+END_QUOTE\ntwo", "next"])
    app.press("ctrl+z", "ctrl+z")
    has(app, ["one /quo two", "next"])


def test_what_was_typed_goes_with_what_the_small_window_does(apps):
    """whoever shuts the window has lost nothing, and one Undo takes back both"""
    app = begin(apps, "- call\n")
    end_of(app.main, "call")
    app.type(" /schedu")
    calendar = "!!document.querySelector('.calendar')"
    offers(app, ["*Schedule"])
    app.press("Return")
    app.wait(lambda: app.main.js(calendar), "the calendar")
    app.press("Escape")
    app.wait(lambda: not app.main.js(calendar), "it is shut")
    has(app, ["call /schedu"])
    app.press("BackSpace")
    app.type("u")
    offers(app, ["*Schedule"])
    app.press("Return")
    app.wait(lambda: app.main.js(calendar), "the calendar again")
    app.press("Return")
    app.wait(lambda: re.fullmatch(r"- call\s*\n  SCHEDULED: <\d{4}-\d\d-\d\d [^>]*>\n", app.read(JOURNAL)), "the date is written")
    app.press("ctrl+z")
    has(app, ["call /schedu"])


def test_code_asks_for_its_language(apps):
    app = begin(apps, "- one\n- next\n")
    end_of(app.main, "next", ["Return"])
    app.type("/code")
    first(app, ["*Code block"])
    app.press("Return")
    app.type("rus")
    offers(app, ["rus", "*rust"])
    app.press("Return")
    app.type("let a;")
    has(app, ["one", "next", "```rust\nlet a;\n```"])


def test_folding_where_one_only_looks_writes_nothing(apps):
    """in the references a fold is of this window alone, also when it is asked for so"""
    garden = "- the [[Shed]] is\n\t- old\n\t\t- and wet\n"
    app = boot(apps, apps.graph({JOURNAL: "- see [[Shed]]\n", "pages/Shed.md": "- roof\n", "pages/Garden.md": garden}))
    app.wait(lambda: rows(app.main), "today is shown")
    app.main.click(".mark.PageLink", text="Shed")
    app.wait(lambda: any("the Shed is" in row for row in rows(app.main)), "the reference")
    app.main.click(text="the ")
    app.press("End")
    app.type(" /collapse all under")
    first(app, ["*Collapse all under block"])
    app.press("Return")
    app.wait(lambda: not any("and wet" in row for row in rows(app.main)), "it is folded")
    still(app)
    assert app.read("pages/Garden.md").replace("is \n", "is\n") == garden, "but for the blank he has typed"


@pytest.mark.parametrize("said", ["and/or", "/usr/bin", "1 / 2", "http://x.org/a"])
def test_where_a_slash_is_a_slash(apps, said):
    app = begin(apps, "- alpha\n")
    end_of(app.main, "alpha")
    app.type(" " + said)
    app.press("Return")
    app.type("b")
    has(app, ["alpha " + said, "b"])


def test_escape_leaves_what_was_typed(apps):
    app = begin(apps, "- alpha\n")
    end_of(app.main, "alpha")
    app.type(" /quote")
    offers(app, ["*Quote"])
    app.press("Escape")
    app.press("Return")
    app.type("b")
    has(app, ["alpha /quote", "b"])


def test_an_unfinished_fence_spoils_only_its_block(apps):
    """S142"""
    app = begin(apps, "- alpha\n- beta\n- gamma\n")
    end_of(app.main, "alpha")
    app.press("shift+Return")
    app.type("```")
    first(app, ["*Plain code"])
    app.press("Escape")
    app.click(text="gamma")
    app.wait(lambda: rows(app.main)[-2:] == ["beta", "gamma"], "they are blocks still")
    assert [r.split("\n")[0] for r in outline(app.read(JOURNAL))][-2:] == ["beta", "gamma"]


def test_enter_before_the_menu_was_seen(apps):
    """`/note` calls the box by its name, so nobody has to see the line first"""
    app = begin(apps, "- one\n- next\n")
    end_of(app.main, "one")
    app.type(" /note")
    app.press("Return")
    app.type("said")
    has(app, ["one\n#+BEGIN_NOTE\nsaid\n#+END_NOTE", "next"])


def test_a_property_in_an_org_page(apps):
    """chapter 13: in an Org page what one does in a Markdown page"""
    today = JOURNAL.replace(".md", ".org")
    app = boot(apps, apps.graph({today: "* alpha\n* beta\n", "pages/Tasks.org": "* one\n:PROPERTIES:\n:status: waiting\n:END:\n"}))
    end_of(app.main, "alpha")
    app.type(" /property")
    offers(app, ["*Property"])
    app.press("Return")
    app.type("sta")
    offers(app, ["sta", "*status"])
    app.press("Return")
    offers(app, ["waiting"])
    app.press("Down")
    app.press("Return")
    app.wait(lambda: app.read(today).replace("alpha \n", "alpha\n") == "* alpha\n:PROPERTIES:\n:status: waiting\n:END:\n* beta\n", "the drawer")
