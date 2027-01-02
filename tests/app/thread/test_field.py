"""Where one writes belongs to the window (17, H13): what is typed in a field goes into no block, whatever becomes of the field."""
import os
import signal
import time

import pytest

from test_cells import picture
from test_windows import web_processes
from tinekit import *

pytestmark = pytest.mark.needs("window")
WORK = "- one\n- two\n"
TABLE = "- my work\n  tine.view:: table\n\t- mend\n\t  owner:: Ada\n- after\n"


def by_name(w, page):
    w.press("ctrl+k")
    w.type(page)
    time.sleep(0.6)
    w.press("Return")


def title(app, w):
    w.click(".title .words", nth=w.js("[...document.querySelectorAll('.title .words')].findIndex((e) => e.dataset.words === 'Work')"), at=(0.2, 0.5))


def cell(app, w):
    w.click(".answer-table tbody tr:nth-child(1) td", text="Ada", at=(0.9, 0.5))


def find(app, w):
    w.press("ctrl+f")


@pytest.mark.parametrize("text, before, opens", [(WORK, "two", title), (TABLE, "after", cell), (WORK, "two", find)], ids=["title", "cell", "find"])
def test_the_page_dies_while_one_writes_in_a_field(apps, text, before, opens):
    """the app holds the keys for the page that comes next: they belong to the field, not to the last cursor in the notes"""
    app = boot(apps, apps.graph({JOURNAL: "- today\n" if opens is title else text, "pages/Work.md": text if opens is title else WORK}))
    w, name = app.main, "pages/Work.md" if opens is title else JOURNAL
    if opens is title:
        by_name(w, "Work")
    app.wait(lambda: any(before in row for row in rows(w)), "the page")
    end_of(w, before)
    opens(app, w)
    app.wait(lambda: w.js("document.activeElement.matches('input')"), "the field has the keys")
    dead = web_processes(app)
    typed = "abcdefghijklmnopqrstuvwxyz"
    for n, letter in enumerate(typed * 2):
        if n == 5:
            for p in dead:
                os.kill(p, signal.SIGKILL)
        app.type(letter)
        time.sleep(0.03)
    app.wait(lambda: web_processes(app) and not set(dead) & set(web_processes(app)), "another process", 20)
    w.page.again()
    app.wait(lambda: rows(w), "the page again")
    still(app, name)
    assert app.read(name) == text, "no letter in a block that he had left"
    everywhere = "\n".join([w.text(), *w.js("[...document.querySelectorAll('input')].map((e) => e.value)")])
    assert typed[-3:] in everywhere, "he has them"


def seen(w):
    """all that stands in a field now"""
    return w.js("[...document.querySelectorAll('input, textarea')].map((e) => e.value)")


BOX = ".writing input"


def in_cell(apps, **files):
    app = boot(apps, apps.graph({JOURNAL: TABLE, **files}))
    w = app.main
    app.wait(lambda: any("after" in row for row in rows(w)) and w.js("!!document.querySelector('.answer-table tbody td')"), "the table")
    end_of(w, "after")
    cell(app, w)
    return app, w


def test_he_writes_on_when_the_table_goes(apps):
    """another program takes the table away under him, in the middle of a word"""
    app, w = in_cell(apps)
    w.press("Return", "End")
    w.type("lov")
    w.settle()
    write(app.graph, JOURNAL, "- after\n")
    app.wait(lambda: w.js("!document.querySelector('.answer-table')"), "the table is gone")
    w.type("elace")
    app.wait(lambda: w.js(f"document.querySelector('{BOX}')?.value") == "Adalovelace", "he sees his words")
    assert not w.js("document.querySelector('.writing').matches('.unseen')")
    picture(app, "field-box")
    saved(app)
    assert app.read(JOURNAL) == "- after\n", "and they are in no block"
    w.press("Escape")
    app.wait(lambda: not w.js("!!document.querySelector('.writing')"), "the box is gone")
    app.wait(lambda: "Adalovelace" in w.text(".notices"), "he can copy them")
    w.type(" here")
    expect(app, lambda: app.read(JOURNAL), "- after here\n", "and he writes where he was")


ELSEWHERE = {JOURNAL: "- {{query (task TODO)}}\n  tine.view:: table\n- after\n", "pages/Work.md": "- TODO dig\n  owner:: Ivo\n- two\n"}


def test_the_words_of_a_cell_go_on_into_their_block(apps):
    """they have an editor of their own, which goes on in the box as it is"""
    app = boot(apps, apps.graph(ELSEWHERE))
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.answer-table tr[data-row]')"), "the table")
    end_of(w, "after")
    w.click(".answer-table tr[data-row] td:nth-child(1)", at=(0.9, 0.5))
    w.press("Return")
    w.type(" deep")
    w.press("Left", "Left")
    w.settle()
    write(app.graph, JOURNAL, "- after\n")
    app.wait(lambda: w.js("!document.querySelector('.answer-table')"), "the table is gone")
    w.type("xyz")
    app.wait(lambda: w.js("document.querySelector('.writing .cm-content')?.textContent") == "dig dexyzep", "he sees them")
    picture(app, "field-box-words")
    expect(app, lambda: app.read("pages/Work.md"), ELSEWHERE["pages/Work.md"].replace("dig", "dig dexyzep"), "each letter goes into its block")
    w.press("Return")
    w.type("no")
    w.press("Escape")
    w.type(" here")
    expect(app, lambda: app.read(JOURNAL), "- after here\n", "he writes where he was")
    still(app, "pages/Work.md")
    assert app.read("pages/Work.md") == ELSEWHERE["pages/Work.md"].replace("dig", "dig dexyzep")


def test_a_title_goes_on_when_its_page_is_redrawn(apps):
    app = boot(apps, apps.graph({JOURNAL: "- today\n", "pages/Work.md": WORK}))
    w = app.main
    by_name(w, "Work")
    app.wait(lambda: any("two" in row for row in rows(w)), "the page")
    title(app, w)
    app.wait(lambda: w.js("document.activeElement.matches('input')"), "the field has the keys")
    w.type("Gar")
    w.settle()
    write(app.graph, "pages/Work.md", "- another\n")
    app.wait(lambda: any("another" in row for row in rows(w)), "the other text")
    w.type("den")
    w.press("Return")
    app.wait(lambda: "pages/Garden.md" in pages(app.graph) or "Garden" in str(pages(app.graph)), "it has its new name")
    still(app, "pages/Garden.md")
    assert app.read("pages/Garden.md") == "- another\n"


@pytest.mark.parametrize("dead", ["é", "ř"])
def test_an_accent_goes_on_in_the_box(apps, dead):
    """the table goes between the accent and its letter, as WebKit gives a new field nothing then"""
    from test_czech import ACUTE, ROW, SHIFT
    app, w = in_cell(apps)
    w.press("Return", "End")
    w.type("x")
    app.screen.layout("cz", "")
    w.settle()  # not behind the accent: its key would end it
    app.screen.key(ACUTE, *([] if dead == "é" else [SHIFT]))
    time.sleep(0.2)
    write(app.graph, JOURNAL, "- after\n")
    app.wait(lambda: w.js("!document.querySelector('.answer-table')"), "the table is gone")
    for key in ("e" if dead == "é" else "r", "a"):
        app.screen.key(ROW[key])
        time.sleep(0.05)
    app.wait(lambda: w.js(f"document.querySelector('{BOX}')?.value") in (f"Adax{dead}a", f"Adax{'e' if dead == 'é' else 'r'}a"), "no letter is lost")
    saved(app)
    assert app.read(JOURNAL) == "- after\n"
    print(seen(w))


def test_what_he_types_before_a_question_stands_is_not_for_the_page(apps):
    """deleting asks the core before it can ask him: the letters behind Enter wait for the box (W6)"""
    text = "- one\n- two\n"
    app = boot(apps, apps.graph({JOURNAL: text}))
    w = app.main
    app.wait(lambda: any("two" in row for row in rows(w)), "the page")
    end_of(w, "two")
    w.press("ctrl+shift+p")
    w.type("Delete the page")
    w.press("Return")
    w.type("abc")
    app.wait(lambda: "Delete" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks")
    still(app)
    assert app.read(JOURNAL) == text
    w.press("Escape")
    w.type("d")
    expect(app, lambda: app.read(JOURNAL), "- one\n- twod\n", "and goes on where he was")


def test_keys_at_once_in_a_row_that_is_still_coming(apps):
    app, w = in_cell(apps)
    w.press("Escape")
    w.click(".answer-table button", text="New row")
    w.type("plant")
    w.press("Tab")
    w.type("Jan")
    w.press("BackSpace")
    w.type("k")
    w.press("Return")
    app.wait(lambda: "owner:: Jak" in app.read(JOURNAL), "the value as he typed it")
    assert "- plant" in app.read(JOURNAL)


def test_letters_before_a_question_go_into_no_text(apps):
    """a button has the keys there, and the web view writes where its own selection was left"""
    text = "- one\n- two\n"
    app = boot(apps, apps.graph({JOURNAL: text}))
    w = app.main
    app.wait(lambda: any("two" in row for row in rows(w)), "the page")
    end_of(w, "two")
    w.press("ctrl+shift+p")
    w.type("Delete the page")
    w.press("Return")
    app.wait(lambda: "Delete" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks")
    w.settle()
    for letter in "abc":
        w.type(letter)
        time.sleep(0.2)
    w.press("BackSpace")
    saved(app)
    assert app.read(JOURNAL) == text


def test_the_window_waits_with_words_that_have_no_place(apps):
    app, w = in_cell(apps)
    w.press("Return", "End")
    w.settle()
    write(app.graph, JOURNAL, "- after\n")
    app.wait(lambda: w.js("!document.querySelector('.answer-table')"), "the table is gone")
    w.press("Return")  # handed over; what comes now is for nobody
    w.type("spare")
    app.wait(lambda: "spare" in seen(w), "he sees it")
    w.close()
    app.wait(lambda: "spare" in w.text(".notices") and "is gone" in w.text(".notices"), "he is told")
    time.sleep(1)
    assert app.windows(), "and it waits for him"
    assert app.read(JOURNAL) == "- after\n"


SAYS = "document.querySelector('.writing p')?.textContent ?? ''"


@pytest.mark.parametrize("key", ["ctrl+k", "ctrl+comma"])
def test_his_field_goes_while_he_writes_in_one_that_lies_over_it(apps, key):
    app, w = in_cell(apps)
    w.press("Return", "End")
    w.type("lov")
    w.press(key)
    app.wait(lambda: w.js("!!document.activeElement.closest('.layer')"), "what lies over it has the keys")
    w.type("x")
    w.settle()
    write(app.graph, JOURNAL, "- after\n")
    app.wait(lambda: w.js("!document.querySelector('.answer-table')"), "the table is gone")
    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.layer')"), "it is closed")
    w.type("elace")
    app.wait(lambda: w.js(f"document.querySelector('{BOX}')?.value") == "Adalovelace", "he goes on in his words")
    still(app)
    assert app.read(JOURNAL) == "- after\n"


@pytest.mark.parametrize("key", ["ctrl+k", "ctrl+shift+p", "ctrl+comma"])
def test_a_title_waits_for_what_lies_over_it(apps, key):
    app = boot(apps, apps.graph({JOURNAL: "- today\n", "pages/Work.md": WORK}))
    w = app.main
    by_name(w, "Work")
    app.wait(lambda: any("two" in row for row in rows(w)), "the page")
    title(app, w)
    app.wait(lambda: w.js("document.activeElement.matches('input')"), "the field has the keys")
    w.type("Gar")
    w.press(key)
    app.wait(lambda: w.js("!!document.activeElement.closest('.layer')"), "it lies over the page")
    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.layer')"), "it is closed")
    w.type("den")
    w.press("Return")
    app.wait(lambda: "Garden" in str(pages(app.graph)), "its whole name")
    still(app, "pages/Garden.md")
    assert app.read("pages/Garden.md") == WORK and "Gar.md" not in str(pages(app.graph))


def test_the_box_says_whether_there_is_a_place(apps):
    """the query goes, and the row lives on elsewhere; then the row goes too"""
    app = boot(apps, apps.graph(ELSEWHERE))
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.answer-table tr[data-row]')"), "the table")
    end_of(w, "after")
    w.click(".answer-table tbody tr:nth-child(1) td", text="Ivo", at=(0.9, 0.5))
    w.press("Return", "End")
    w.type("n")
    w.settle()
    write(app.graph, JOURNAL, "- after\n")
    app.wait(lambda: "puts your words there" in w.js(SAYS), "they have a place")
    w.settle()
    time.sleep(1)
    assert "puts your words there" in w.js(SAYS)
    write(app.graph, "pages/Work.md", "- two\n")
    app.wait(lambda: "that place is gone" in w.js(SAYS), "now they have none")
    w.type("a")
    w.press("Tab")
    app.wait(lambda: "Ivona" in w.text(".notices"), "he gets them back")
    w.type("uio")
    app.wait(lambda: "uio" in seen(w), "and the next letters are for no block")
    still(app)
    assert app.read(JOURNAL) == "- after\n" and app.read("pages/Work.md") == "- two\n"
