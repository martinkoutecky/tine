"""The window manager holds a click back while the keys after it go on to the page. So it comes late, over what these keys opened."""
import contextlib, os, signal

import pytest
import app as driver
from tinekit import *
from test_frame import begin

pytestmark = [pytest.mark.skipif(driver.ON_WAYLAND, reason="there one program hands out keys and clicks, in their order"), pytest.mark.needs("window")]

FOCUS = "const a = document.activeElement; return [a.tagName, a.value ?? '']"


@contextlib.contextmanager
def click_held_back(app, x, y):
    """it is made before all that is typed inside, and comes behind that"""
    wm = app.screen.wm.pid
    os.kill(wm, signal.SIGSTOP)
    try:
        app.screen.click(x, y)
        yield
    finally:
        os.kill(wm, signal.SIGCONT)


def has(w, value):
    w.app.wait(lambda: w.js(f"(() => {{ {FOCUS} }})()") == ["INPUT", value], f"the field has the keys and {value!r}")


def at_field(app, w, keys, field):
    """where it will stand"""
    app.screen.press(keys)
    app.wait(lambda: w.js(f"!!document.querySelector({field!r})"), "it is open")
    where = w._drawn_at(field, at=(0.02, 0.5))  # before the first letter
    app.screen.press("Escape")
    app.wait(lambda: not w.js(f"!!document.querySelector({field!r})"), "it is closed")
    return where


@pytest.mark.parametrize("keys, field", [("ctrl+k", ".picker input"), ("ctrl+shift+p", ".picker input"), ("ctrl+f", ".find-bar input")])
@pytest.mark.parametrize("on", ["the field", "the text"])
def test_a_field_opened_by_a_key(apps, keys, field, on):
    app = begin(apps, "- one\n- two\n- three\n")
    w = app.main
    in_text(w, "one"), still(app)
    where = at_field(app, w, keys, field) if on == "the field" else w.locate(".split .cm-line:nth-of-type(3)")
    for _ in range(3):
        with click_held_back(app, *where):
            app.screen.press(keys)
            app.screen.type("h")
            has(w, "h")
        app.type("arb")
        still(app)
        has(w, "harb")
        w.press("ctrl+a", "Delete", "Escape")
        app.wait(lambda: not w.js(f"!!document.querySelector({field!r})"), "it is closed")
    assert outline(app.read(JOURNAL)) == ["one", "two", "three"], "no letter went into the text"


@pytest.mark.parametrize("on", ["the field", "the shadow beside"])
def test_the_new_name_of_a_page(apps, on):
    app = begin(apps, "- one [[Ferry]]\n", **{"pages/Ferry.md": "- bus\n- tram\n"})
    w = app.main
    w.click(".mark.PageLink")
    app.wait(lambda: any("tram" in r for r in rows(w)), "the page")

    def ask():
        w.press("ctrl+shift+p")
        w.type("Rename")
        app.wait(lambda: "Rename" in w.js("document.querySelector('.picker [role=option]')?.innerText ?? ''"), "the command")

    ask()
    where = at_field(app, w, "Return", "[role=dialog] input")
    if on != "the field":
        where = w.on_screen(300, 120)
    ask()
    with click_held_back(app, *where):
        app.screen.press("Return")
        has(w, "Ferry")
        app.screen.type("N")
        has(w, "N")
    app.type("ew")
    still(app)
    has(w, "New")
    w.js("document.activeElement.setSelectionRange(3, 3)")
    app.screen.click(*w.on_screen(300, 120))  # nor does one in peace take the keys away
    app.type("er")
    has(w, "Newer")


def test_the_click_after_a_late_one(apps):
    """one that is not late does what it always did, in the same place"""
    app = begin(apps, "- one\n- two\n- three\n")
    w = app.main
    in_text(w, "one"), still(app)
    where = at_field(app, w, "ctrl+k", ".picker input")
    with click_held_back(app, *where):
        app.screen.press("ctrl+k")
        app.screen.type("h")
        has(w, "h")
    still(app)
    w.click(".picker input")
    app.type("arb"), still(app)
    has(w, "harb")
    w.press("Home")
    app.type("x"), still(app)
    has(w, "xharb")
    app.screen.click(*w.locate(".side.left", at=(0.5, 0.9)))
    app.wait(lambda: not w.js("!!document.querySelector('.picker')"), "a click beside the box closes it")
