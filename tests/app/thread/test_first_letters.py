"""A window has the keyboard before its page is there: what is typed from then on is written where the cursor will be (06)."""
import pytest
from tinekit import *

LETTERS = "abcdefghijklmnoprqstuvwxyz"


def begins(apps, graph, home=None):
    """typed into the blank window, all at once"""
    app = boot(apps, graph, home=home, ready=False)
    app.wait(lambda: app.screen.active() in app.screen.windows(app.pid), "a window has the keyboard")
    app.screen.type(LETTERS)
    return app.ready()


def test_into_the_bullet_of_today(apps):
    app = begins(apps, apps.graph({}))
    has(app, [LETTERS])
    app.type("!")
    has(app, [LETTERS + "!"])


def test_where_the_cursor_was(apps):
    app = start(apps, {JOURNAL: "- [[Ferry]]\n", "pages/Ferry.md": "- one\n- two\n"})
    app.click(".mark.PageLink", text="Ferry")
    app.wait(lambda: "two" in rows(app.main), "the page")
    end_of(app.main, "one")
    app.settle()
    assert app.close() == 0
    again = begins(apps, app.graph, app.home)
    has(again, ["one" + LETTERS, "two"], "pages/Ferry.md")


def test_where_no_cursor_is_he_is_told(apps):
    app = start(apps, {JOURNAL: "- [[Ferry]]\n", "pages/Ferry.md": "- one\n- two\n"})
    app.click(".mark.PageLink", text="Ferry")
    app.wait(lambda: "two" in rows(app.main), "the page")
    app.settle()
    assert app.close() == 0
    again = begins(apps, app.graph, app.home)
    again.wait(lambda: "No block has the cursor" in again.main.text(), "he is told")
    assert outline(again.read("pages/Ferry.md")) == ["one", "two"]


@pytest.mark.parametrize("is_there", [False, True])
def test_a_command_in_a_new_window_before_any_click(apps, is_there):
    app = start(apps, {JOURNAL: "- one\n"})
    other = app.new_window(lambda: app.main.press("ctrl+n"))
    if is_there:
        app.wait(lambda: rows(other) == ["one"], "its page")
        other.settle()
    app.press("ctrl+k")
    app.wait(lambda: other.value(".picker input") == "", "the box to search in, there")
    assert app.main.value(".picker input") is None


def test_a_page_that_comes_takes_the_keys_from_a_list_for_a_moment(apps):
    """it is drawn and busy meanwhile, and his letter comes before the list has them again"""
    app = start(apps, {JOURNAL: "- one\n"})
    end_of(app.main, "one")
    app.press("ctrl+k")
    app.wait(lambda: app.main.value(".picker input") == "", "the box to search in")
    app.type("a")
    app.main.js("""void setTimeout(() => {
        document.querySelector(".cm-content").focus();
        for (const begun = performance.now(); performance.now() - begun < 500; );
    }, 200)""")
    time.sleep(0.4)
    app.type("bc")
    app.wait(lambda: app.main.value(".picker input") == "abc", "every letter is in the list")
    has(app, ["one"])
