"""Links that show only the end of a nested name, for who wants it (chapter 04, "Following links")"""
import os, pathlib

from test_frame import begin, tabs
from test_habits import set_to
from tinekit import *

SETTING = "Links show only the end of a long name"
TEXT = """- see [[Work/Plans/Spring]] soon
- ask #Work/Plans/Autumn and [[Home/Plans/Autumn]]
- my [own words]([[Work/Plans/Spring]]) and [[Ferry]]
- | a | b |
  | [[Work/Plans/Spring]] | x |
- last
"""
PAGES = {f"pages/{name}.md": "- x\n" for name in ("Work___Plans___Spring", "Work___Plans___Autumn", "Home___Plans___Autumn")}
WHOLE = ["see Work/Plans/Spring soon", "ask #Work/Plans/Autumn and Home/Plans/Autumn", "my own words and Ferry"]
SHORT = ["see Spring soon", "ask #Work/Plans/Autumn and Home/Plans/Autumn", "my own words and Ferry"]


def snap(app, name):
    if folder := os.environ.get("PICTURES"):
        app.settle()
        app.picture(pathlib.Path(folder, f"short-{name}.png"))


def cell(w):
    return w.js("document.querySelector('.row.table td')?.innerText")


def test_off_at_first_then_the_end_and_the_file_stays(apps):
    app = begin(apps, TEXT, **PAGES)
    w = app.main
    app.wait(lambda: rows(w)[:3] == WHOLE, "whole names, as nobody wished for less")
    still(app)
    assert rows(w)[:3] == WHOLE and w.js("document.querySelector('[data-name]') === null")
    set_to(app, SETTING)
    app.wait(lambda: rows(w)[:3] == SHORT, "the end, as far as it is unmistakable")
    app.wait(lambda: cell(w) == "Spring", "in a table too")
    assert w.js("document.querySelector('.mark.PageLink [title]').title") == "Work/Plans/Spring", "the whole on hovering"
    snap(app, "on")
    end_of(w, "last")
    app.press("Up", "Up", "Up", "Up", "Up")
    app.wait(lambda: any("[[Work/Plans/Spring]]" in r for r in rows(w)), "whole where one writes")
    end_of(w, "last")
    app.wait(lambda: rows(w)[0] == SHORT[0], "and short again")
    assert app.read(JOURNAL) == TEXT
    set_to(app, SETTING)
    app.wait(lambda: rows(w)[:3] == WHOLE and cell(w) == "Work/Plans/Spring", "whole at once")
    assert app.read(JOURNAL) == TEXT


def test_another_setting_leaves_them_short(apps):
    app = begin(apps, TEXT, **PAGES)
    w = app.main
    set_to(app, SETTING)
    app.wait(lambda: rows(w)[:3] == SHORT and cell(w) == "Spring", "short")
    w.js("window.long = 0; new MutationObserver(() => { if (document.querySelector('.cm-content').innerText.includes('see Work/Plans/Spring')) window.long++ }).observe(document.body, { subtree: true, childList: true, characterData: true })")
    set_to(app, "Light or dark", "Dark")
    set_to(app, "A space after a picked link")
    w.settle()
    assert rows(w)[:3] == SHORT and cell(w) == "Spring"
    assert w.js("window.long") == 0, "not whole for a moment either"


def test_a_page_that_ends_so_too_makes_it_longer(apps):
    app = begin(apps, "- see [[Work/Plans]]\n- last\n", **{"pages/Work___Plans.md": "- x\n"})
    w = app.main
    set_to(app, SETTING)
    app.wait(lambda: rows(w)[0] == "see Plans", "short")
    end_of(w, "last")
    app.type(" [[Home/Plans]] ")
    app.press("Up", "Down")
    app.wait(lambda: rows(w)[0] == "see Work/Plans" or "[[Work/Plans]]" in rows(w)[0], "told from the new one")
    app.press("Escape", "Escape")
    app.wait(lambda: rows(w) == ["see Work/Plans", "last Home/Plans"], "both")


def test_a_click_on_it_leads_there_and_it_outlasts_a_start(apps):
    graph, home = apps.graph({JOURNAL: "- see [[Work/Plans]]\n- #Work/Plans\n- tags:: Work/Plans\n- so {{plan}}\n- last\n", "pages/Work___Plans.md": "- there\n",
        "pages/Org.org": "* in org [[Work/Plans]]\n* mine [[Work/Plans][Work/Plans]]\n", "logseq/config.edn": '{:file/name-format :triple-lowbar :macros {"plan" "by [[Work/Plans]]"}}\n'}), apps.home()
    app = boot(apps, graph, home)
    set_to(app, SETTING)
    app.wait(lambda: "see Plans" in rows(app.main) and "#Plans" in rows(app.main) and "tags: Plans" in rows(app.main) and "so by Plans" in rows(app.main), "each kind of link")
    app.settle()
    assert app.close() == 0
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: "see Plans" in rows(w), "short after a new start")
    assert w.js("[...document.querySelectorAll('[data-name][title]')].every((e) => e.closest('.mark.PageLink, .mark.Tag'))"), "each looks like a link"
    w.click("[data-name]", text="Plans")
    app.wait(lambda: "there" in rows(w), "the page")
    assert tabs(w) == ["*Work/Plans"], "a tab has the whole name"
    app.wait(lambda: {"see Plans", "in org Plans", "mine Work/Plans"} <= set(rows(w)), "in the references under it too, and Org's own words stay")
