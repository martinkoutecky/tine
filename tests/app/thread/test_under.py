"""A click beside the rows, and Ctrl+End: one writes at the end of the page that was clicked, never in another one (chapter 02)."""
import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

DAYS = {JOURNAL: "- first\n- last\n", YESTERDAY: "- of yesterday\n- more\n"}
LINKED = {JOURNAL: "- see [[Garden]]\n", "pages/Garden.md": "- beds\n- trees\n", "pages/Soil.md": "- the [[Garden]] suffers\n"}


def under(window, words, pixels):
    """clicks so far below the line with these words"""
    place = f"""(() => {{ const content = document.querySelector('.cm-content').getBoundingClientRect();
        const line = [...document.querySelectorAll('.cm-line')].find(l => l.innerText.includes({words!r})).getBoundingClientRect();
        return [300 / content.width, (line.bottom + {pixels} - content.top) / (content.height - 1)]; }})()"""
    window.click(".cm-content", at=window.js(place))


def garden(apps, **files):
    app = start(apps, LINKED | files)
    app.main.click(".mark.PageLink", text="Garden")
    app.wait(lambda: "the Garden suffers" in rows(app.main), "the page and what refers to it")
    return app


@pytest.mark.parametrize("pixels", [2, 8, 16, 24, 30])
def test_under_the_last_block_of_a_day(apps, pixels):
    app = start(apps, DAYS)
    app.wait(lambda: "of yesterday" in rows(app.main), "yesterday is there")
    under(app.main, "last", pixels)
    app.type("written")
    has(app, ["first", "last", "written"])
    assert app.read(YESTERDAY) == DAYS[YESTERDAY]
    app.press("ctrl+z")
    has(app, ["first", "last"])


def test_a_day_s_title_is_of_that_day(apps):
    app = start(apps, DAYS)
    app.wait(lambda: "of yesterday" in rows(app.main), "yesterday is there")
    app.main.click(".space + .title")
    app.type("x")
    has(app, ["xof yesterday", "more"], YESTERDAY)
    assert app.read(JOURNAL) == DAYS[JOURNAL]


@pytest.mark.parametrize("pixels", [3, 12, 150])
def test_under_the_only_block(apps, pixels):
    """also where it ends with a property"""
    app = boot(apps, apps.graph({JOURNAL: "- alone\n  colour:: red\n"}))
    app.wait(lambda: "alone" in rows(app.main), "today is there")
    under(app.main, "red", pixels)
    app.type("written")
    app.wait(lambda: app.read(JOURNAL) == "- alone\n  colour:: red\n- written\n", "a block of its own")


def test_under_an_empty_last_block(apps):
    app = start(apps, "- first\n\t-\n")
    under(app.main, "first", 100)
    app.type("written")
    has(app, ["first", "  written"])


@pytest.mark.parametrize("pixels", [3, 12, 20])
def test_between_the_last_block_and_the_references(apps, pixels):
    app = garden(apps)
    under(app.main, "trees", pixels)
    app.type("written")
    has(app, ["beds", "trees", "written"], "pages/Garden.md")
    assert app.read("pages/Soil.md") == LINKED["pages/Soil.md"]


def test_under_the_references(apps):
    app = garden(apps)
    under(app.main, "suffers", 100)
    app.type("written")
    has(app, ["beds", "trees", "written"], "pages/Garden.md")
    assert app.read("pages/Soil.md") == LINKED["pages/Soil.md"]


def test_a_click_alone_writes_nothing(apps):
    app = start(apps, DAYS)
    app.wait(lambda: "of yesterday" in rows(app.main), "yesterday is there")
    under(app.main, "last", 10)
    expect(app, lambda: app.main.js("document.querySelectorAll('.cm-line').length"), 5, "an empty row under the last one")
    app.press("BackSpace")
    expect(app, lambda: app.main.js("document.querySelectorAll('.cm-line').length"), 4, "it is gone")
    still(app)
    assert app.read(JOURNAL) == DAYS[JOURNAL]
    app.type("!")
    has(app, ["first", "last!"])


def test_ctrl_end_and_ctrl_home(apps):
    app = start(apps, DAYS)
    app.wait(lambda: "of yesterday" in rows(app.main), "yesterday is there")
    in_text(app.main, "first")
    app.press("ctrl+End")
    app.type(" one")
    has(app, ["first", "last one"])
    app.press("ctrl+Home")
    app.type("The ")
    has(app, ["The first", "last one"])
    in_text(app.main, "more")
    app.press("ctrl+Home")
    app.type("words ")
    has(app, ["words of yesterday", "more"], YESTERDAY)


def test_ctrl_end_above_references(apps):
    app = garden(apps)
    in_text(app.main, "beds")
    app.press("ctrl+End")
    app.type(" too")
    has(app, ["beds", "trees too"], "pages/Garden.md")
    assert app.read("pages/Soil.md") == LINKED["pages/Soil.md"]
