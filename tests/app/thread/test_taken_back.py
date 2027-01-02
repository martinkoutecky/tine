"""Undo from a notice, and Undo held to one page (chapter 02; T9, H4). What it does to the text: `authority/tests/undoing.rs`."""
import pytest

from test_find import BAR, closed
from test_settings import look, press, show
from tinekit import *

pytestmark = pytest.mark.needs("window")

FERRY = "- times\n- bus\n"
FILES = {JOURNAL: "- go to [[Ferry]]\n- of today\n", "pages/Ferry.md": FERRY}


def command(w, words):
    w.press("ctrl+shift+p")
    w.type(words)
    w.press("Return")


def said(w, words):
    return [n for n in notices(w) if words in n]


def go(app, w, name, first):
    w.press("ctrl+k")
    app.type(name)
    app.wait(lambda: name in (w.text("[role=option][aria-selected=true]") or ""), "found")
    app.press("Return")
    app.wait(lambda: rows(w)[:1] == [first], f"the page {name}")


def picture(app, name):
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)
        app.picture(pathlib.Path(folder, name))


def test_the_notice_of_a_deleted_page_brings_it_back_and_leaves_what_was_typed_since(apps):
    app = start(apps, FILES)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["times", "bus"])
    command(w, "delete page")
    app.wait(lambda: w.js("!!document.querySelector('[role=dialog]')"), "it asks")
    w.click("[role=dialog]", text="Delete the page")
    app.wait(lambda: not (app.graph / "pages/Ferry.md").exists(), "the file is gone")
    app.wait(lambda: said(w, "Ferry was deleted."), "it is said")
    w.press("alt+Left")
    app.wait(lambda: "of today" in rows(w), "the journal")
    end_of(w, "of today")
    app.type(" and since")
    app.wait(lambda: "since" in app.read(JOURNAL), "it is written")
    assert said(w, "Ferry was deleted."), "typing leaves it"
    before = app.read(JOURNAL)
    picture(app, "deleted-page.png")
    w.click(".notices button", text="Undo")
    app.wait(lambda: (app.graph / "pages/Ferry.md").exists(), "the page is back")
    assert app.read("pages/Ferry.md") == FERRY
    app.settle()
    assert app.read(JOURNAL) == before
    assert not said(w, "was deleted")


def test_what_was_deleted_unseen_is_told_with_the_way_back(apps):
    app = start(apps, "- plan\n  collapsed:: true\n\t- paint\n\t\t- red\n- open\n\t- seen\n- end\n")
    w = app.main
    end_of(w, "open")
    app.press("Escape", "Delete")
    has(app, ["plan", "  paint", "    red", "end"])
    app.settle()
    assert not said(w, "Deleted")  # he saw what went
    end_of(w, "plan")
    app.press("Escape", "Delete")
    has(app, ["end"])
    app.wait(lambda: said(w, "Deleted, with 2 blocks under it."), "how much went unseen")
    app.press("ctrl+z")
    has(app, ["plan", "  paint", "    red", "end"])
    app.wait(lambda: not said(w, "Deleted"), "it is no longer so")
    app.press("ctrl+shift+z")
    app.wait(lambda: said(w, "Deleted, with 2 blocks under it."), "and is again")
    w.click(".notices button", text="Undo")
    has(app, ["plan", "  paint", "    red", "end"])


def test_replace_all_says_how_many_with_the_way_back(apps):
    app = start(apps, {JOURNAL: "- oak and oak\n- an oak\n- end\n"})
    w = app.main
    end_of(w, "end")
    w.press("ctrl+h")
    app.wait(lambda: w.js(f"document.querySelectorAll('{BAR} input[type=text]').length") == 2, "both fields")
    app.type("oak")
    app.wait(lambda: "of 3" in (w.text(BAR) or ""), "all are found")
    w.click(f"{BAR} input[placeholder='Replace with']")
    app.type("elm")
    w.click(f"{BAR} .line + .line button:last-child")
    has(app, ["elm and elm", "an elm", "end"])
    app.wait(lambda: said(w, "Replaced in 3 places."), "it is said")
    closed(app)
    app.type("!")
    app.wait(lambda: "!" in app.read(JOURNAL), "he writes on")
    picture(app, "replaced.png")
    w.click(".notices button", text="Undo")
    app.wait(lambda: "elm" not in app.read(JOURNAL), "all are back")
    assert app.read(JOURNAL).count("oak") == 3 and "!" in app.read(JOURNAL)


def test_undo_held_to_the_page_one_is_on(apps):
    app = start(apps, FILES)
    w = app.main
    end_of(w, "of today")
    app.type(" one")
    has(app, ["go to [[Ferry]]", "of today one"])
    go(app, w, "Ferry", "times")
    end_of(w, "bus")
    app.type(" two")
    has(app, ["times", "bus two"], "pages/Ferry.md")
    command(w, "undo only on the page")
    show(app, w, "undo only")
    app.wait(lambda: look(w).get("Undo only on the page I am on") == "true", "the setting is on")
    picture(app, "setting.png")
    w.press("Escape")
    end_of(w, "bus")
    app.press("ctrl+z")
    has(app, ["times", "bus"], "pages/Ferry.md")
    app.press("ctrl+z")
    app.wait(lambda: said(w, "There is nothing more to undo on this page."), "it goes no further here")
    app.settle()
    has(app, ["go to [[Ferry]]", "of today one"])
    app.press("ctrl+shift+z")
    has(app, ["times", "bus two"], "pages/Ferry.md")
    w.press("alt+Left")
    app.wait(lambda: "of today one" in rows(w), "the journal")
    end_of(w, "of today")
    app.press("ctrl+z")
    has(app, ["go to [[Ferry]]", "of today"])
    has(app, ["times", "bus two"], "pages/Ferry.md")
    command(w, "all pages")
    app.wait(lambda: not rows(w), "no page is on the screen")
    w.js("document.activeElement.blur()")  # the field of that list has an undo of its own
    app.press("ctrl+z")
    app.wait(lambda: said(w, "No page is open here, and Undo is set to this page only."), "it says why nothing goes")
    command(w, "redo")
    app.wait(lambda: said(w, "No page is open here, and Redo is set to this page only."), "the list of commands, too")
    w.press("alt+Left")
    app.wait(lambda: "of today" in rows(w), "the journal again")
    show(app, w, "undo only")
    press(w, "Undo only on the page I am on")
    app.wait(lambda: look(w).get("Undo only on the page I am on") == "false", "off again")
    w.press("Escape")
    end_of(w, "of today")
    app.press("ctrl+z")
    has(app, ["times", "bus"], "pages/Ferry.md")


def test_a_cut_waits_for_the_paste_that_rests_on_it(apps):
    app = start(apps, {JOURNAL: "- plan\n  collapsed:: true\n\t- paint\n- end [[Ferry]]\n", "pages/Ferry.md": "- times\n"})
    w = app.main
    end_of(w, "plan")
    app.press("Escape", "ctrl+x")
    has(app, ["end [[Ferry]]"])
    app.wait(lambda: said(w, "Cut, with 1 block under it."), "how much went unseen")
    w.click(".mark.PageLink")
    shows(app, w, ["times"])
    end_of(w, "times")
    app.press("ctrl+v")
    app.wait(lambda: "paint" in app.read("pages/Ferry.md"), "pasted")
    w.click(".notices button", text="Undo")
    app.wait(lambda: said(w, "That step reaches Ferry, where something newer was done. Undo that first."), "it waits")
    assert said(w, "Cut, with 1 block under it.") and "paint" in app.read("pages/Ferry.md")
    picture(app, "waits.png")
    end_of(w, "times")
    app.press("ctrl+z")
    app.wait(lambda: "paint" not in app.read("pages/Ferry.md"), "the paste goes")
    w.click(".notices button", text="Undo")
    app.wait(lambda: "paint" in app.read(JOURNAL), "and now the cut")
    app.wait(lambda: not said(w, "Cut, with"), "its notice, too")


def test_a_notice_goes_in_every_window_and_bears_two_presses(apps):
    app = start(apps, FILES, answer_ms=800)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["times", "bus"])
    for _ in range(2):
        command(w, "delete page")
        app.wait(lambda: w.js("!!document.querySelector('[role=dialog]')"), "it asks")
        w.click("[role=dialog]", text="Delete the page")
        app.wait(lambda: said(w, "Ferry was deleted."), "it is said")
        # both presses are there before the first is answered
        w.js("(() => { const b = [...document.querySelectorAll('.notices button')].find((b) => b.innerText === 'Undo'); b.click(); b.click(); })()")
        app.wait(lambda: not said(w, "Ferry was deleted."), "taken back, and no longer said")
        time.sleep(2)
        assert not w.text(".notices"), "the second press says nothing"
        shows(app, w, ["times", "bus"])
