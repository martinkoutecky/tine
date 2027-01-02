"""Templates (chapter 05, row 36): a block becomes one, a copy of it is inserted by its name, on another page and with its blanks filled."""
import pytest

from test_journal import title
from test_menu import menu, offers
from test_menus import choose
from test_queries import picture
from tinekit import *

pytestmark = pytest.mark.needs("window")

PAGE = "pages/Forms.md"
FORMS = "- ## Meeting\n  template:: Meeting\n  with::\n\t- TODO write to <% current page %> <% nonsense %>\n\t- later\n\t  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n\t  collapsed:: true\n\t\t- unseen\n- Mail\n  template:: Mail\n"
LINES = "[...document.querySelectorAll('.picker [role=option]')].map(e => e.textContent)"
OPEN = "!!document.querySelector('.picker')"
DIALOG = "document.querySelector('.dialog h2')?.textContent"


def lists(app, wanted):
    expect(app, lambda: app.main.js(LINES), wanted, "the list")


def insert(app, typed=""):
    app.type("/templ")
    offers(app, ["*Template", "Make a template…"])
    app.press("Return")
    app.wait(lambda: app.main.js(OPEN), "the list opens")
    if typed:
        app.type(typed)


def test_a_copy_by_its_name_stands_alone(apps):
    app = start(apps, {JOURNAL: "- one\n- \n- two\n", PAGE: FORMS})
    before = app.read(PAGE)
    end_of(app.main, "one", ["Down"])
    insert(app)
    lists(app, ["Mail", "Meeting"])
    picture(app, "templates")
    app.type("mee")
    lists(app, ["Meeting"])
    app.press("Return")
    app.type(" today")
    copy = lambda more="": f"- one\n- ## Meeting\n  with:: \n\t- TODO write to [[{title(0)}]] <% nonsense %>\n\t- later{more}\n\t  collapsed:: true\n\t\t- unseen\n- two\n"
    app.wait(lambda: app.read(JOURNAL) == copy(" today"), "the copy, and the cursor at its end")
    assert "unseen" not in rows(app.main) and "Meeting" in "".join(rows(app.main)), "it looks so at once"
    assert app.read(PAGE) == before
    app.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == copy(), "the word")
    app.press("ctrl+z")
    app.wait(lambda: "Meeting" not in app.read(JOURNAL), "one Undo takes all of it")
    assert app.read(JOURNAL) == "- one\n- /templ\n- two\n", "and what was typed for it is there again"


def test_an_empty_property_is_filled_like_any_other(apps):
    app = start(apps, {JOURNAL: "- one\n- \n", PAGE: "- a\n  template:: Card\n  mood::\n- b\n  mood:: happy\n"})
    end_of(app.main, "one", ["Down"])
    insert(app, "card")
    lists(app, ["Card"])
    app.press("Return")
    app.type("ha")
    offers(app, ["happy"])
    app.press("Down")
    offers(app, ["*happy"])
    app.press("Return")
    app.wait(lambda: app.read(JOURNAL) == "- one\n- a\n  mood:: happy\n", "it is filled")


def test_another_program_takes_it_away_while_the_list_is_open(apps):
    app = start(apps, {JOURNAL: "- one\n", PAGE: FORMS})
    end_of(app.main, "one")
    app.press("Return")
    insert(app, "m")
    lists(app, ["Mail", "Meeting"])
    write(app.graph, PAGE, "- ## Meeting\n  template:: Meeting\n\t- changed there\n")
    lists(app, ["Meeting"])
    app.press("Return")
    has(app, ["one", "## Meeting", "  changed there"])
    write(app.graph, PAGE, "- nothing\n")
    app.press("Return")
    insert(app)
    lists(app, [])
    app.wait(lambda: "no such template" in app.main.js("document.querySelector('.picker').textContent"), "that is said")
    app.press("Escape")
    app.type("on")
    has(app, ["one", "## Meeting", "  changed there", "  /templon"])


def test_a_block_becomes_a_template(apps):
    app = start(apps, {JOURNAL: "- plan\n\t- tea\n- next\n", PAGE: "- Mail\n  template:: Mail\n"})
    w = app.main

    def opens():
        choose(app, w, ".split .cm-content", "Make a template…", text="plan", at=(-0.4, 0.5))
        app.wait(lambda: w.js(DIALOG) == "A template to insert again", "the window")

    opens()
    app.type("mail")
    app.press("Return")
    app.wait(lambda: "There is a template named mail already" in (w.js("document.querySelector('.dialog [role=alert]')?.textContent") or ""), "the name is taken")
    assert "Forms" in w.js("document.querySelector('.dialog [role=alert]').textContent"), "and where"
    picture(app, "a-taken-name")
    assert app.read(JOURNAL) == "- plan\n\t- tea\n- next\n"
    app.press("ctrl+a")
    app.type("Tea")
    app.wait(lambda: not w.js("!!document.querySelector('.dialog [role=alert]')"), "and another one is tried in the same window")
    picture(app, "a-template")
    w.click(".dialog [role=radio]", text="Only what stands under it")
    app.press("Return")
    made = "- plan\n  template:: Tea\n  template-including-parent:: false\n\t- tea\n- next\n"
    app.wait(lambda: app.read(JOURNAL) == made, "it is one")
    end_of(w, "next")
    app.press("Return")
    insert(app, "tea")
    lists(app, ["Tea"])
    app.press("Return")
    app.wait(lambda: app.read(JOURNAL) == made + "- tea\n", "its children")
    opens()
    picture(app, "a-template-again")
    w.click(".dialog button", text="It is no template any more")
    app.wait(lambda: app.read(JOURNAL) == "- plan\n\t- tea\n- next\n- tea\n", "it is none")


def test_the_next_letter_is_a_value_on_an_org_page(apps):
    """behind `:END:` it would break the drawer; and a name in capitals is a name"""
    app = start(apps, {JOURNAL: "- see [[Org]]\n", "pages/Org.org": "* one\n", "pages/F.md": "- a\n  TEMPLATE:: Card\n  owner:: Ann\n  mood::\n"})
    app.main.click(".mark.PageLink", text="Org")
    app.wait(lambda: "one" in rows(app.main), "the page")
    end_of(app.main, "one")
    app.press("Return")
    insert(app, "card")
    lists(app, ["Card"])
    app.press("Return")
    app.type("happy")
    wanted = "* one\n* a\n:PROPERTIES:\n:owner: Ann\n:mood: happy\n:END:\n"
    app.wait(lambda: app.read("pages/Org.org") == wanted, "the drawer is whole")


def test_placeholders_are_offered_from_the_sign_on(apps):
    app = start(apps, {JOURNAL: "- one\n- \n"})
    end_of(app.main, "one", ["Down"])
    app.type("<")
    app.wait(lambda: "Quote" in (menu(app.main) or []), "the boxes")
    app.type("%")
    offers(app, ["Today", "Tomorrow", "Yesterday", "The time", "The page it is used on"])


def test_an_empty_page_becomes_what_the_template_says(apps):
    """its properties are the page's, but it keeps its name, and is told so"""
    form = "- title:: Person\n  template:: Person\n  type:: [[People]]\n\t- born\n"
    app = start(apps, {JOURNAL: "- see [[Ada]]\n", "pages/Ada.md": "", "pages/F.md": form})
    app.main.click(".mark.PageLink", text="Ada")
    app.wait(lambda: app.main.js("document.querySelector('.split .title')?.dataset.title") == "Ada", "the page")
    app.main.click(".split .cm-content")
    insert(app, "person")
    lists(app, ["Person"])
    app.press("Return")
    app.wait(lambda: app.read("pages/Ada.md") == "type:: [[People]]\n\n- born\n", "the page is a person")
    app.wait(lambda: any("This page keeps its name" in n and "title:: Person" in n for n in notices(app.main)), "it is told")
    picture(app, "an-empty-page")
    assert app.main.js("document.querySelector('.split .title')?.dataset.title") == "Ada"
    app.press("Return")
    app.type("lives")
    app.wait(lambda: app.read("pages/Ada.md") == "type:: [[People]]\n\n- born\n- lives\n", "one writes on")
    app.press("ctrl+z", "ctrl+z")
    app.press("ctrl+z")
    app.wait(lambda: "People" not in (app.read("pages/Ada.md") or ""), "one Undo takes it back")


def test_the_other_template_of_that_name(apps):
    app = start(apps, {JOURNAL: "- plan\n", PAGE: "- Mail\n  template:: Mail\n"})
    w = app.main
    choose(app, w, ".split .cm-content", "Make a template…", text="plan", at=(-0.4, 0.5))
    app.wait(lambda: w.js(DIALOG) == "A template to insert again", "the window")
    app.type("mail")
    app.press("Return")
    app.wait(lambda: w.js("!!document.querySelector('.dialog [role=alert] button')"), "the way there")
    w.click(".dialog [role=alert] button")
    app.wait(lambda: not w.js(DIALOG) and "Mail" in "".join(rows(w)), "it is shown")
    assert app.read(JOURNAL) == "- plan\n"


def test_escape_cancels_enter_while_the_templates_are_still_coming(apps, tmp_path):
    gate = tmp_path / "answer"
    app = start(apps, {JOURNAL: "- one\n- \n", PAGE: FORMS}, TINE_TEST_HELD_ASKED=f"Values {{ of:{gate}")
    end_of(app.main, "one", ["Down"])
    insert(app)
    try:
        app.wait(lambda: "trial: asked" in app.log(), "waiting for templates")
        app.press("Return", "Escape")
        app.wait(lambda: not app.main.js(OPEN), "closed")
    finally:
        gate.touch()
    still(app)
    assert "Mail" not in app.read(JOURNAL)
