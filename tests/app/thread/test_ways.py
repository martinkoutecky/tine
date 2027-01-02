"""One way into a command, and what it is for (design/22, O2 and O4): by a key, a menu, a button, the list of commands and `/`; in a tab
and no other; and those that ask first say how it ended."""
import pytest

from test_frame import tabs
from test_menu import offers
from test_menus import behind
from tinekit import *

pytestmark = pytest.mark.needs("window")
FILES = {JOURNAL: "- one [[Ferry]]\n- call bank\n", "pages/Ferry.md": "- ferry times\n", "pages/Tea.md": "- green\n"}
LISTEN = """(() => { window.ran = []; document.addEventListener('command', ({ detail: { name, answer } }) => {
    const one = { name, answer: typeof answer === 'boolean' ? answer : 'later' }; window.ran.push(one); if (one.answer === 'later') answer.then(a => one.answer = a); }); return true })()"""


def begin(apps):
    app = start(apps, FILES)
    app.main.js(LISTEN)
    return app, app.main


def ran(w):
    """the commands since it was asked last, and how each ended"""
    all = w.js("window.ran.map(r => [r.name, r.answer])")
    w.js("(window.ran = [], true)")
    return all


def ended(app, w, wanted):
    expect(app, lambda: w.js("window.ran.map(r => [r.name, r.answer])"), wanted, "how it ended")
    ran(w)


def closed(app, w):
    app.wait(lambda: w.js("document.querySelectorAll('.layer').length") == 0, "nothing lies over the window")


def test_every_way_is_one(apps):
    app, w = begin(apps)
    cycle = [["editor/cycle-todo", True]]
    end_of(w, "call bank")
    w.press("ctrl+Return")
    has(app, ["one [[Ferry]]", "LATER call bank"])
    ended(app, w, cycle)
    w.press("ctrl+shift+p")
    w.type("change the task")
    w.press("Return")
    has(app, ["one [[Ferry]]", "NOW call bank"])
    ended(app, w, [["command-palette/toggle", True], *cycle])
    end_of(w, "call bank")
    w.type(" /change the")
    offers(app, ["*Change the task's state"])
    w.press("Return")
    has(app, ["one [[Ferry]]", "DONE call bank"])
    ended(app, w, cycle)
    w.press("Escape")
    in_text(w, "call bank", button=3)
    w.click("[role=menuitem]", text="Task…")
    w.click("[role=menuitem]", text="Change the task's state")
    has(app, ["one [[Ferry]]", "call bank"])
    ended(app, w, cycle)
    w.press("ctrl+t")
    app.wait(lambda: len(tabs(w)) == 2, "a tab by its key")
    w.click("button[aria-label='New tab']")
    app.wait(lambda: len(tabs(w)) == 3, "and by its button")
    ended(app, w, [["tab/new", True]] * 2)


def test_a_menu_is_for_its_tab_and_no_other(apps):
    app, w = begin(apps)
    behind(app, w, "Ferry", "Tea")
    w.click(".tab:nth-child(2)", button=3)
    w.click("[role=menuitem]", text="Open in new tab")
    expect(app, lambda: sorted(tabs(w)), sorted(["*Journals", "Ferry", "Ferry", "Tea"]), "two of one page")
    at = [i for i, t in enumerate(tabs(w)) if t == "Ferry"]
    pinned = "[...document.querySelectorAll('.tab.pinned [role=tab]')].map(t => t.textContent)"
    w.click(f".tab:nth-child({at[1] + 1})", button=3)
    w.js(f"(document.querySelectorAll('.tab .close')[{at[0]}].click(), true)")  # not with the mouse: that would close the menu
    app.wait(lambda: len(tabs(w)) == 3, "the first of them is closed under the menu")
    w.click("[role^=menuitem]", text="Pin tab")
    expect(app, lambda: (w.js(pinned), tabs(w)), (["Ferry"], ["Ferry", "*Journals", "Tea"]), "the second is pinned")
    ran(w)
    w.click(".tab:last-child", button=3)
    w.js("(document.querySelector('.tab:last-child .close').click(), true)")
    app.wait(lambda: tabs(w) == ["Ferry", "*Journals"], "it is gone under its own menu")
    ran(w)
    w.click("[role^=menuitem]", text="Pin tab")
    ended(app, w, [["tab/pin", False]])
    app.wait(lambda: any("nothing here" in line for line in notices(w)), "it is said")
    assert (w.js(pinned), tabs(w)) == (["Ferry"], ["Ferry", "*Journals"])


def test_what_asks_first_says_how_it_ended(apps):
    app, w = begin(apps)
    w.press("ctrl+k")
    w.type("Ferry")
    w.press("Return")
    app.wait(lambda: own_rows(w) == ["ferry times"], "the page")
    end_of(w, "ferry times")
    ran(w)

    def command(letters):
        w.press("ctrl+shift+p")
        w.type(letters)
        w.press("Return")

    def beside():
        w.click(".split .head", at=(0.6, 0.5))

    def dialog(ask, name, yes):
        for way in ("Escape", "Cancel"):
            ask()
            app.wait(lambda: w.js("!!document.querySelector('.layer.dialog')"), "it asks")
            expect(app, lambda: w.js("window.ran.at(-1)"), {"name": name, "answer": "later"}, "nobody knows yet")
            w.press("Escape") if way == "Escape" else w.click(".layer.dialog button", text="Cancel")
            expect(app, lambda: w.js("window.ran.at(-1)"), {"name": name, "answer": False}, way)
            closed(app, w)
        ask()
        app.wait(lambda: w.js("!!document.querySelector('.layer.dialog')"), "it asks")
        yes()
        expect(app, lambda: w.js("window.ran.at(-1)"), {"name": name, "answer": True}, "yes")
        closed(app, w)

    def small(ask, name, yes, kind):
        for way in (lambda: w.press("Escape"), beside):
            ask()
            app.wait(lambda: w.js(f"!!document.querySelector('.layer.{kind}')"), "it is open")
            way()
            expect(app, lambda: w.js("window.ran.at(-1)"), {"name": name, "answer": False}, "nothing was chosen")
            closed(app, w)
            end_of(w, "ferry times")
        ask()
        app.wait(lambda: w.js(f"!!document.querySelector('.layer.{kind}')"), "it is open")
        yes()
        expect(app, lambda: w.js("window.ran.at(-1)"), {"name": name, "answer": True}, "chosen")
        closed(app, w)

    small(lambda: w.press("ctrl+shift+d"), "editor/schedule", lambda: w.press("Return"), "small")
    app.wait(lambda: "SCHEDULED" in app.read("pages/Ferry.md"), "a date")
    small(lambda: command("choose a priority"), "editor/priority", lambda: w.click("[role^=menuitem]", text="B"), "menu")
    app.wait(lambda: "[#B]" in app.read("pages/Ferry.md"), "a priority")
    dialog(lambda: command("rename page"), "page/rename", lambda: (w.press("ctrl+a"), w.type("Boat"), w.press("Return")))
    app.wait(lambda: (app.graph / "pages/Boat.md").exists(), "renamed")
    w.click(".tab.front", button=3)
    w.click("[role^=menuitem]", text="Pin tab")
    app.wait(lambda: w.js("!!document.querySelector('.tab.pinned')"), "pinned")
    w.press("ctrl+t")
    w.press("ctrl+1")
    app.wait(lambda: tabs(w)[0] == "*Boat", "in front")
    dialog(lambda: w.press("ctrl+w"), "tab/close", lambda: w.press("Return"))
    app.wait(lambda: tabs(w) == ["*Journals"], "closed")
    w.press("ctrl+k")
    w.type("Boat")
    w.press("Return")
    app.wait(lambda: tabs(w) == ["*Boat"], "the page again")
    app.wait(lambda: "ferry times" in " ".join(own_rows(w)), "drawn")
    # these letters begin its name; "Delete all words of the block" only without the small word
    dialog(lambda: command("delete page"), "page/delete", lambda: w.click(".layer.dialog button", text="Delete the page"))
    app.wait(lambda: not (app.graph / "pages/Boat.md").exists(), "deleted")


def test_the_first_of_two_keys_says_that_it_waits(apps):
    app = start(apps, "- one\n")
    w = app.main
    app.press("Escape", "Escape", "g")
    waits = lambda: any("G waits for a second key" in n for n in notices(w))
    app.wait(waits, "it says so")
    app.press("j")
    app.wait(lambda: not waits(), "and no more")
    app.press("g", "j")
    time.sleep(1)
    assert not waits(), "who knows the second key sees nothing"
