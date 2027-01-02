"""Two files claim one name (chapter 04): the name leads to one of them, and the other is reached as well, called with its file."""
import os
import pathlib
import time

import pytest

from tinekit import *

TITLE = "document.querySelector('.title')?.dataset.title ?? null"
FILES = {JOURNAL: "- today\n", "pages/Pine.md": "- theirs\n", "pages/Tx28.md": "title:: Tx28\n\n- body28\n"}
BESIDE = "Pine (pages\u2215Tx28.md)"
OPTIONS = "[...document.querySelectorAll('[role=option]')].map(e => e.innerText)"


def reached(app, w):
    """by the list of all pages, by name and by its text"""
    body = lambda: "body28" in w.js("document.querySelector('.cm-content')?.innerText ?? ''")
    w.click(".side .place", text="All pages")
    app.wait(lambda: BESIDE in w.js("Array.from(document.querySelectorAll('.all-pages .entry .place'), b => b.textContent)"), "it is listed")
    w.click(".all-pages .entry .place", text=BESIDE)
    app.wait(body, "opened from the list")
    assert w.js(TITLE) == BESIDE
    for typed in ("Pine", "body28"):
        w.click(".side .place", text="Journals")
        app.wait(lambda: not body(), "elsewhere")
        w.press("ctrl+k")
        w.type(typed)
        app.wait(lambda: any("Tx28.md" in line for line in w.js(OPTIONS)), f"{typed} finds it")
        w.click("[role=option]", text=BESIDE)
        app.wait(body, f"opened by {typed}")


def test_a_second_file_of_a_name_that_came_from_outside(apps):
    app = start(apps, {**FILES, "pages/Tx28.md": "title:: Pine\n\n- body28\n"})
    reached(app, app.main)


def test_a_title_typed_that_another_page_has(apps):
    app = start(apps, {**FILES, "pages/Tx28.md": "- title:: Tx28\n- body28\n"})
    w = app.main
    w.press("ctrl+k")
    w.type("Tx28")
    app.wait(lambda: any("Tx28" in line for line in w.js(OPTIONS)), "found")
    w.press("Return")
    app.wait(lambda: w.js(TITLE) == "Tx28", "open")
    w.click(".cm-line", text="title")
    w.press("End")
    for _ in "Tx28":
        w.press("BackSpace")
    w.type("Pine")
    w.press("Down")
    app.wait(lambda: app.read("pages/Tx28.md") == "title:: Pine\n\n- body28\n", "written")
    app.wait(lambda: w.js(TITLE) == BESIDE, "it is called with its file")
    w.click(".side .place", text="All pages")
    app.wait(lambda: w.js(TITLE) is None, "away")
    w.press("alt+Left")
    app.wait(lambda: w.js(TITLE) == BESIDE, "the way back leads there")
    reached(app, w)


def test_another_program_brings_a_file_of_the_same_name(apps):
    app = start(apps, {JOURNAL: "- today\n", "pages/Pine.md": "- theirs\n"})
    w = app.main
    body = "document.querySelector('.cm-content')?.innerText ?? ''"
    w.press("ctrl+k")
    w.type("Pine")
    app.wait(lambda: any("Pine" in line for line in w.js(OPTIONS)), "found")
    w.press("Return")
    app.wait(lambda: w.js(TITLE) == "Pine", "open")
    write(app.graph, "pages/Apple.md", "title:: Pine\n\n- new\n")
    app.wait(lambda: w.js(TITLE) == "Pine (pages\u2215Pine.md)", "the name leads to the first by the path; this one stays open")
    assert "theirs" in w.js(body)
    w.click(".side .place", text="Journals")
    app.wait(lambda: "today" in w.js(body), "elsewhere")
    w.press("alt+Left")
    app.wait(lambda: "theirs" in w.js(body), "the way back leads to the same file")
    (app.graph / "pages/Apple.md").unlink()
    app.wait(lambda: w.js(TITLE) == "Pine", "the name is its own again")


def test_the_long_name_is_only_shown(apps):
    app = start(apps, {**FILES, JOURNAL: "- today\n", "pages/Tx28.md": "title:: Pine\n\n- body28\n"})
    w = app.main
    same = lambda: w.js("document.querySelector('.same-name')?.innerText ?? ''")
    go = lambda name: (w.press("ctrl+k"), w.type(name), app.wait(lambda: any(line.startswith(name) for line in w.js(OPTIONS)), "found"), w.click("[role=option]", text=name))
    go("Pine")
    app.wait(lambda: BESIDE in same(), "the first says that there is another")
    w.click(".same-name .page")
    app.wait(lambda: w.js(TITLE) == BESIDE, "and leads there")
    app.wait(lambda: "Pine" in same() and "Tx28" not in same(), "which leads back")
    w.press("ctrl+shift+f")
    app.wait(lambda: "Rename one of them first" in w.js("document.querySelector('.notices')?.innerText ?? ''"), "no favorite, and why")
    w.click(".title", at=(0.1, 0.5))  # on the words; its buttons stand behind them
    app.wait(lambda: w.js("document.querySelector('.written-title input')?.value ?? null") == "Pine", "its own name to be written over")
    w.press("Escape")
    w.click(".side .place", text="Journals")
    app.wait(lambda: "today" in w.js("document.querySelector('.cm-content')?.innerText ?? ''"), "the journal")
    w.click(".cm-line", text="today")
    w.press("End")
    w.type(" [[Pine")
    app.wait(lambda: any("Pine" in line for line in w.js(OPTIONS)), "the menu")
    time.sleep(1)
    assert not any("Tx28" in line for line in w.js(OPTIONS)), "it is not offered"


def test_one_goes_into_the_other(apps):
    app = start(apps, {**FILES, JOURNAL: "- [[Pine]]\n", "pages/Tx28.md": "title:: Pine\n\n- body28\n"})
    w = app.main
    text = lambda: w.js("document.querySelector('.cm-content')?.innerText ?? ''")
    w.click(".mark.PageLink")
    app.wait(lambda: "theirs" in text(), "the first")
    w.click(".same-name .page")
    app.wait(lambda: w.js(TITLE) == BESIDE, "the second")
    w.click(".same-name button", text="Merge")
    app.wait(lambda: "Merge the two files named Pine" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "which way")
    if folder := os.environ.get("PICTURES"):
        time.sleep(3)
        app.picture(pathlib.Path(folder, "merge.png"))
    w.click("[role=dialog] button", text="Keep pages/Pine.md and")
    app.wait(lambda: app.read("pages/Pine.md") == "- theirs\n- body28\n", "one file has both")
    app.wait(lambda: "pages/Tx28.md" not in app.files(), "the other is gone")
    app.wait(lambda: w.js(TITLE) == "Pine" and "theirs" in text() and "body28" in text(), "and that is what one sees")
    assert not w.js("document.querySelector('.same-name')"), "there is one now"
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Pine.md") == "- theirs\n", "and back")
    app.wait(lambda: "pages/Tx28.md" in app.files() and app.read("pages/Tx28.md") == "title:: Pine\n\n- body28\n", "both")


def test_the_first_is_renamed_and_a_tab_on_the_second_gets_the_name(apps):
    app = start(apps, {**FILES, JOURNAL: "- [[Pine]]\n", "pages/Tx28.md": "title:: Pine\n\n- body28\n"})
    w = app.main
    text = lambda: w.js("document.querySelector('.cm-content')?.innerText ?? ''")
    w.click(".mark.PageLink")
    app.wait(lambda: "theirs" in text(), "the first")
    w.click(".same-name .page", button=2)
    app.wait(lambda: w.js("document.querySelectorAll('[role=tab]').length") == 2, "the second in a tab behind")
    write(app.graph, "pages/Larch.md", app.read("pages/Pine.md"))
    (app.graph / "pages/Pine.md").unlink()
    app.wait(lambda: "Pine" in w.js("[...document.querySelectorAll('[role=tab]')].at(-1).innerText") and "Tx28" not in w.js("[...document.querySelectorAll('[role=tab]')].at(-1).innerText"), "its tab has the name")
    w.js("[...document.querySelectorAll('[role=tab]')].at(-1).click()")
    app.wait(lambda: "body28" in text() and w.js(TITLE) == "Pine", "and shows its own page")


@pytest.mark.needs("command line")
def test_a_command_does_not_guess(apps, cli):
    graph = apps.graph({"logseq/config.edn": "{}\n", **FILES, "pages/Tx28.md": "title:: Pine\n\n- body28\n"})
    tine = cli(graph)
    for args in (["page", "show", "Pine"], ["add", "x", "--page", "pine"]):
        code, _, err = tine(*args)
        assert code == 3 and "Pine (pages/Pine.md)" in err and "Pine (pages/Tx28.md)" in err, err
    assert "theirs" in tine.ok("page", "show", "Pine (pages/Pine.md)")
    assert "body28" in tine.ok("page", "show", "pages/Tx28.md")
    tine.ok("add", "one", "--page", "pages/Pine.md")
    tine.ok("add", "two", "--page", BESIDE)
    assert (graph / "pages/Pine.md").read_text().startswith("- theirs\n- one\n")
    assert (graph / "pages/Tx28.md").read_text().startswith("title:: Pine\n\n- body28\n- two\n")
    tine.ok("page", "rename", "Pine (pages/Tx28.md)", "Larch")
    assert "theirs" in tine.ok("page", "show", "Pine"), "now it is one"
