"""An embedded block stands in another page as if it were written there, and what is written in it goes to its source; what is
done by its bullet is done to the block that holds it (chapter 04; design/16, W14)."""
import os, pathlib

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

ID = "6a1f3c2e-1111-4222-8333-444455557777"
SOURCE = "pages/source.md"
EMBED = f"{{{{embed (({ID}))}}}}"
FILES = {SOURCE: f"- the plan\n  id:: {ID}\n\t- walls\n\t\t- roof\n- other\n", JOURNAL: f"- before\n- {EMBED}\n\t- of the day\n- after\n"}
SEEN = ["before", "the plan", "walls", "roof", "of the day", "after"]
DEPTHS = """Array.from(document.querySelectorAll('.cm-content .cm-line'), l => +getComputedStyle(l).getPropertyValue('--depth'))"""


def opened(apps, files=FILES, seen=SEEN, **env):
    app = boot(apps, apps.graph(files), **env)
    shows(app, app.main, seen)
    return app


def source(app, wanted):
    has(app, wanted, SOURCE)


def test_it_is_written_in_like_the_page(apps):
    app = opened(apps)
    assert app.main.js(DEPTHS)[:6] == [0, 0, 1, 2, 1, 0]
    end_of(app.main, "before")
    app.press("Down", "Down", "End")  # into the embed, like into any row
    app.type(" and doors")
    source(app, ["the plan", "  walls and doors", "    roof", "other"])
    app.press("Down", "Down", "End")  # and out
    app.type("!")
    has(app, ["before", EMBED, "  of the day!", "after"])
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "embed.png"))
    end_of(app.main, "the plan")
    app.press("Return")
    app.type("first")
    source(app, ["the plan", "  first", "  walls and doors", "    roof", "other"])
    app.press("ctrl+z", "ctrl+z")
    source(app, ["the plan", "  walls and doors", "    roof", "other"])


def test_its_bullet_is_the_pages(apps):
    app = opened(apps)
    end_of(app.main, "the plan")
    app.press("Tab")
    app.type("s")
    has(app, ["before", f"  {EMBED}", "    of the day", "after"])
    source(app, ["the plans", "  walls", "    roof", "other"])
    app.press("shift+Tab", "alt+shift+Up")
    has(app, [EMBED, "  of the day", "before", "after"])
    app.press("ctrl+Up")
    shows(app, app.main, ["the plans", "before", "after"])
    app.type("!")
    app.press("ctrl+Down")
    shows(app, app.main, ["the plans!", "walls", "roof", "of the day", "before", "after"])
    app.press("Escape", "Delete")
    has(app, ["before", "after"])
    source(app, ["the plans!", "  walls", "    roof", "other"])
    app.press("ctrl+z")
    has(app, [EMBED, "  of the day", "before", "after"])
    shows(app, app.main, ["the plans!", "walls", "roof", "of the day", "before", "after"])


def test_undo_of_its_deletion_brings_the_cursor_back_to_its_letter(apps):
    app = opened(apps)
    end_of(app.main, "the plan", ["Left", "Left"])
    for _ in range(2):  # the second time the page of the embed is at hand already, or was let go
        app.press("ctrl+shift+p")
        app.type("delete the block")
        app.press("Return")
        gone = ["before", "after"]
        shows(app, app.main, gone)
        app.press("ctrl+z")
        shows(app, app.main, SEEN)
    app.type("X")
    source(app, ["the plXan", "  walls", "    roof", "other"])


def test_who_undoes_its_deletion_goes_on_writing_in_it_at_once(apps):
    app = opened(apps)
    end_of(app.main, "the plan", ["Left", "Left"])
    app.press("ctrl+shift+p")
    app.type("delete the block")
    app.press("Return")
    shows(app, app.main, ["before", "after"])
    app.press("ctrl+z", "q", "u", "i", "c", "k")
    source(app, ["the plquickan", "  walls", "    roof", "other"])
    has(app, ["before", EMBED, "  of the day", "after"])


def test_a_child_deleted_in_it_is_gone_from_the_source(apps):
    app = opened(apps)
    app.main.click(text="walls")
    app.press("Escape", "Delete")
    source(app, ["the plan", "other"])
    app.press("ctrl+z")
    source(app, ["the plan", "  walls", "    roof", "other"])
    shows(app, app.main, SEEN)


def test_chosen_together_with_the_blocks_around(apps):
    app = opened(apps)
    app.main.click(text="before")
    app.press("Escape", "shift+Down", "shift+Down", "shift+Down")  # the embed, its row "of the day", "after"
    app.press("Delete")
    has(app, [])
    source(app, ["the plan", "  walls", "    roof", "other"])


def test_its_text_is_written_and_changed(apps):
    app = opened(apps, {SOURCE: FILES[SOURCE], JOURNAL: "- before\n- x\n"}, ["before", "x"])
    end_of(app.main, "x")
    app.press("BackSpace")
    app.type(EMBED)
    has(app, ["before", EMBED])
    app.press("Up")
    shows(app, app.main, ["before", "the plan", "walls", "roof"])
    app.press("Down", "Escape", "Return")  # the block is chosen, then written in
    app.wait(lambda: EMBED in rows(app.main), "its text")
    app.press("End")
    app.type(" see")
    app.press("Up")
    shows(app, app.main, ["before", f"{EMBED} see", "the plan", "walls", "roof"])


def test_where_it_ends(apps):
    app = opened(apps, {SOURCE: f"- the plan\n  id:: {ID}\n\t- {EMBED}\n", JOURNAL: f"- {EMBED}\n- {{{{embed ((nobody))}}}}\n- last\n"},
                 ["the plan", f"{EMBED}It is shown around this already.", "{{embed ((nobody))}}No block has this id.", "last"])
    end_of(app.main, "last")
    app.type("!")
    has(app, [EMBED, "{{embed ((nobody))}}", "last!"])


def test_a_whole_page(apps):
    whole = "{{embed [[source]]}}"
    app = opened(apps, {SOURCE: "- walls\n\t- roof\n", JOURNAL: f"- before\n- {whole}\n\t- of the day\n- {{{{embed [[not yet]]}}}}\n"},
                 ["before", "source", "walls", "roof", "of the day", "not yet"])  # its name is a link; its words show at the cursor
    assert app.main.js(DEPTHS)[:7] == [0, 0, 1, 2, 1, 0, 1]  # and the empty row of the page that has no file yet
    end_of(app.main, "roof")
    app.type("s")
    app.press("Up", "End", "Return")
    app.type("doors")
    source(app, ["walls", "  doors", "  roofs"])
    app.press("Down", "Down", "Down", "Down")
    app.type("first")
    has(app, ["first"], "pages/not yet.md", SLOWLY)
    has(app, ["before", whole, "  of the day", "{{embed [[not yet]]}}"])
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "embed-page.png"))


def test_what_others_write_in_the_source(apps):
    app = opened(apps)
    end_of(app.main, "roof")
    app.type("s")
    source(app, ["the plan", "  walls", "    roofs", "other"])
    write(app.graph, SOURCE, FILES[SOURCE].replace("walls", "four walls").replace("roof", "roofs"))
    shows(app, app.main, ["before", "the plan", "four walls", "roofs", "of the day", "after"])
    app.type("!")
    source(app, ["the plan", "  four walls", "    roofs!", "other"])


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
@pytest.mark.needs("composing")
def test_a_word_composed_in_it(apps):
    from test_composition import LANGS, accept, compose, keyboard

    app = keyboard(apps, FILES)
    shows(app, app.main, SEEN)
    end_of(app.main, "walls")
    compose(app, "ja", app.main)
    write(app.graph, SOURCE, FILES[SOURCE].replace("walls", "the walls"))
    accept(app, "ja")
    source(app, ["the plan", "  the walls" + LANGS["ja"]["word"], "    roof", "other"])
    shows(app, app.main, [s if s != "walls" else "the walls" + LANGS["ja"]["word"] for s in SEEN])


def test_its_source_is_opened_from_its_bullet(apps):
    app = opened(apps, {SOURCE: f"- the plan\n  id:: {ID}\n- other\n", JOURNAL: f"- before\n- {EMBED}\n"}, ["before", "the plan"])
    w = app.main
    w.click(".split .cm-content", text="the plan", at=(-0.2, 0.5), button=3)
    w.click("[role=menu]", text="Zoom into block")
    shows(app, w, ["the plan"])
    app.wait(lambda: "source" in (w.js("document.querySelector('.split .way')?.innerText ?? ''")), "on the page it comes from")


def test_an_embed_and_an_answer_under_the_same_words(apps):
    files = {**FILES, JOURNAL: f"- before\n- together\n  {{{{query (task TODO)}}}}\n  {EMBED}\n- after\n", "pages/tasks.md": "- TODO repair\n"}
    app = boot(apps, apps.graph(files))
    w = app.main
    app.wait(lambda: "the plan" in w.js("document.body.innerText") and "repair" in w.js("document.body.innerText"), "the embed and the answer")
    end_of(w, "before")
    w.settle()
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "together.png"))
    visible = w.js("document.querySelector('.cm-content').innerText")
    assert "{{embed" not in visible and "{{query" not in visible, visible
    assert w.js("""(() => {
        const line = text => [...document.querySelectorAll('.cm-line')].find(l => l.innerText.includes(text)).getBoundingClientRect();
        return line('repair').bottom <= line('the plan').top + 1;
    })()""")


def test_an_org_head_and_a_custom_id(apps):
    files = {JOURNAL: "- [[Draft]]\n", "pages/Draft.org": f"#+TITLE: Draft\n\n** first\n:PROPERTIES:\n:custom_id: {ID}\n:END:\n** see (({ID}))\n"}
    app = boot(apps, apps.graph(files))
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.mark.PageLink')"), "link")
    w.click(".mark.PageLink")
    app.wait(lambda: "first" in w.js("document.body.innerText"), "Org page")
    end_of(w, "first")
    w.settle()
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "org.png"))
    visible = w.js("document.querySelector('.cm-content').innerText")
    assert w.js("[...document.querySelectorAll('.cm-line')].every(l => !l.innerText.includes('TITLE') || !l.offsetHeight)"), visible
    assert "see first" in visible, visible


def test_literal_in_a_list_and_org_labels(apps):
    example = "1. Example:\n   #+BEGIN_EXAMPLE\n   {{query (task TODO)}}\n   {{embed [[Draft]]}}\n   #+END_EXAMPLE\n  2. More"
    org = "* [[https://example.org/][2020_12_29_Screenshot.png]]\n   CLOSED: [2020-08-25 Tue 11:10]\n\n   #+CAPTION: A photo\n   #+NAME: fig:photo\n* last\n"
    app = boot(apps, apps.graph({JOURNAL: f"- [[Draft]]\n- kinds\n  {example}\n- TODO read\n", "pages/Draft.org": org}))
    w = app.main
    app.wait(lambda: "kinds" in w.js("document.body.innerText"), "the list")
    end_of(w, "read")
    w.settle()
    visible = w.js("document.querySelector('.cm-content').innerText")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "list.png"))
    w.click(".mark.PageLink", text="Draft")
    app.wait(lambda: "A photo" in w.js("document.body.innerText"), "the caption")
    end_of(w, "last")
    w.settle()
    label = w.js("document.querySelector('.cm-content').innerText")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "label.png"))
    assert w.js("[...document.querySelectorAll('.cm-content .mark.PageLink')].every(l => !l.innerText.includes('CAPTION'))"), label
    assert "{{query (task TODO)}}" in visible and "{{embed [[Draft]]}}" in visible, visible
    assert "2020_12_29_Screenshot.png" in label and "CLOSED:" not in label, label
    assert "CAPTION: A photo" in label and "fig:photo" not in label, label
