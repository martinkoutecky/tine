"""A website from the window (chapter 15, row 89): the pages are seen before, only those go, and where it lies is remembered."""
import pytest

from test_graphs import keep, set_input
from test_rename import command
from tinekit import *

pytestmark = pytest.mark.needs("window")

OPEN = "public:: true\n\n- shown words with [[Closed]]\n"
DIALOG = "document.querySelector('[role=dialog]')?.innerText ?? ''"


def site_of(folder):
    return {str(p.relative_to(folder)): p.read_text(errors="replace") for p in folder.rglob("*") if p.is_file()}


def opens(app, w, wanted):
    command(w, "Publish as a website")
    app.wait(lambda: wanted in w.js(DIALOG), f"the dialog with {wanted!r}")


def publishes(app, w):
    app.wait(lambda: w.js("!document.querySelector('[role=dialog] button.yes').disabled"), "it can be published")
    w.click("[role=dialog] button.yes")


def test_only_what_was_seen_is_published_and_the_place_is_remembered(apps):
    home = apps.home()
    graph = apps.graph({JOURNAL: "- today\n", "pages/Open.md": OPEN, "pages/Closed.md": "public: false\n\n- kanarek\n", "pages/Mine.md": "public:: false\n\n- kanarek\n"})
    app = boot(apps, graph, home=home)
    w, out = app.main, home.folder / "out"
    out.mkdir()
    opens(app, w, "1 page will be published")
    assert "Open" in w.js(DIALOG) and "Closed" not in w.js(DIALOG)
    keep(app, "publish-before")
    assert not list(out.iterdir()), "nothing is written by looking"
    set_input(w, "[role=dialog] [name=above]", str(out))
    set_input(w, "[role=dialog] [name=name]", "mine")
    publishes(app, w)
    app.wait(lambda: "1 page published" in w.js(DIALOG), "it is done")
    keep(app, "publish-done")
    site = site_of(out / "mine")
    assert "shown words" in site["pages/Open.html"]
    assert not [name for name, text in site.items() if "kanarek" in text + name]
    w.click("[role=dialog] button.yes")

    # another graph state: all that isn't private, and the place is still there
    opens(app, w, "1 page will be published")
    assert w.js("document.querySelector('[role=dialog] [name=above]').value") == str(out)
    w.js("document.querySelectorAll('[role=dialog] [type=radio]')[1].click()")
    app.wait(lambda: "Left out, as they are marked private: Mine" in w.js(DIALOG), "what is left out is said")
    listed = lambda which: w.js(f"document.querySelector('.to-publish.{which}').innerText").split("\n")
    assert listed("doubtful") == ["Closed"] and "Closed" in listed("new") and "Open" not in listed("new")
    keep(app, "publish-all")


def test_without_a_public_page_it_says_what_to_do(apps):
    app = boot(apps, apps.graph({JOURNAL: "- today\n"}))
    w = app.main
    opens(app, w, "public:: true” into the first line")
    assert w.js("document.querySelector('[role=dialog] button.yes').disabled")


def test_a_folder_with_other_things_stays_as_it_is(apps):
    home = apps.home()
    app = boot(apps, apps.graph({JOURNAL: "- today\n", "pages/Open.md": OPEN}), home=home)
    w, mine = app.main, home.folder / "mine"
    mine.mkdir()
    (mine / "thesis.txt").write_text("years")
    opens(app, w, "1 page will be published")
    set_input(w, "[role=dialog] [name=above]", str(home.folder))
    set_input(w, "[role=dialog] [name=name]", "mine")
    publishes(app, w)
    app.wait(lambda: "thesis.txt" in w.js(DIALOG), "it says what is in the way")
    assert site_of(mine) == {"thesis.txt": "years"}


def test_what_a_query_finds_is_published_in_the_graph(apps):
    graph = apps.graph({JOURNAL: "- {{query (task TODO)}}\n", "pages/Open.md": "- TODO dig\n", "pages/Closed.md": "- kanarek\n", "pages/Mine.md": "public:: false\n\n- TODO kanarek\n"})
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.query')"), "the query is there")
    w.click(".split .query:not(.half)", button=3)
    w.click("[role=menuitem]", text="Publish as a website")
    app.wait(lambda: "1 page will be published" in w.js(DIALOG) and "marked private: Mine" in w.js(DIALOG), "what it finds is seen")
    keep(app, "publish-query")
    w.click("[role=dialog] [name=shows-query]")
    set_input(w, "[role=dialog] [name=name]", "tasks")
    publishes(app, w)
    app.wait(lambda: "1 page published" in w.js(DIALOG), "it is done")
    site = site_of(graph / "published-queries" / "tasks")
    assert "dig" in site["pages/Open.html"] and "(task TODO)" in site["index.html"]
    assert not [name for name, text in site.items() if "kanarek" in text + name]
