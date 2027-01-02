"""Renaming a page from the window: the question, the links, tabs that follow, the way back (chapter 04)."""
import pytest
from tinekit import *
from test_frame import begin, shows, tabs

pytestmark = pytest.mark.needs("window")

TEXT = "- one [[Ferry]]\n- #ferry two\n"
DIALOG = "[...document.querySelectorAll('[role=dialog]')].at(-1)?.innerText ?? ''"


def command(w, words):
    w.press("ctrl+shift+p")
    w.type(words)
    w.press("Return")


def rename(app, w, new, was="Ferry"):
    """the question is there, with the old name marked to be typed over"""
    app.wait(lambda: f"Rename {was}" in w.js(DIALOG), "it asks")
    w.type(new)
    if folder := os.environ.get("PICTURES"):
        time.sleep(5)  # the document has it before the screen
        app.picture(pathlib.Path(folder, "rename.png"))
    w.press("Return")


def test_links_file_tabs_and_what_is_under_it_follow_and_undo(apps):
    app = begin(apps, TEXT, **{"pages/Ferry___Times.md": "- of [[Ferry]]\n"})
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    before = app.read("pages/Ferry.md")
    w.press("ctrl+t")
    app.wait(lambda: tabs(w) == ["Ferry", "*Journals"], "a second tab, the page is not shown any more")
    w.click(".side.left", text="Ferry", button=3)
    w.click("[role=menu]", text="Rename page…")
    app.wait(lambda: "Rename Ferry" in w.js(DIALOG), "it asks")
    w.press("Escape")
    still(app)
    assert (app.graph / "pages/Ferry.md").exists(), "nothing without a yes"
    w.click(".side.left", text="Ferry", button=3)
    w.click("[role=menu]", text="Rename page…")
    rename(app, w, "Night boat")
    app.wait(lambda: not (app.graph / "pages/Ferry.md").exists(), "the old file is gone")
    assert app.read("pages/Night boat.md") == before
    app.wait(lambda: app.read("pages/Night boat___Times.md") == "- of [[Night boat]]\n", "the page under it goes along")
    app.wait(lambda: outline(app.read(JOURNAL)) == ["one [[Night boat]]", "#[[Night boat]] two"], "links and tags")
    app.wait(lambda: tabs(w) == ["Night boat", "*Journals"], "the tab at the back")
    app.wait(lambda: "Night boat" in w.js("document.querySelector('.side.left').innerText.split('Recent')[1]"), "Recent")
    assert "Ferry" not in w.js("document.querySelector('.side.left').innerText")
    w.press("ctrl+z")
    app.wait(lambda: (app.graph / "pages/Ferry.md").exists() and app.read("pages/Ferry.md") == before, "it is called as before")
    app.wait(lambda: outline(app.read(JOURNAL)) == ["one [[Ferry]]", "#ferry two"], "each link as it was written")
    app.wait(lambda: tabs(w) == ["Ferry", "*Journals"], "the tab too")


def test_other_links_that_would_lead_there_are_shown_first(apps):
    app = begin(apps, TEXT, **{"pages/Harbour.md": "- the [[Night boat]]\n"})
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    command(w, "rename page")
    rename(app, w, "Night boat")
    app.wait(lambda: "1 link uses that name, on Harbour." in w.js(DIALOG), "it says which")
    assert (app.graph / "pages/Ferry.md").exists()
    w.click(".dialog .yes", nth=1)
    app.wait(lambda: not (app.graph / "pages/Ferry.md").exists(), "now it is done")
    assert tabs(w) == ["*Night boat"]
    shows(app, w, ["ferry times", "bus"])


def test_a_page_that_has_the_name_takes_it_in_after_a_question(apps):
    app = begin(apps, TEXT, **{"pages/Harbour.md": "- the harbour\n"})
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    before = app.read("pages/Ferry.md")
    command(w, "rename page")
    rename(app, w, "harbour")
    app.wait(lambda: "There is a page Harbour already" in w.js(DIALOG), "it asks")
    w.press("Escape")
    still(app)
    assert app.read("pages/Harbour.md") == "- the harbour\n" and app.read("pages/Ferry.md") == before
    assert w.js("document.querySelector('.dialog input').value") == "harbour"
    w.press("Return")
    app.wait(lambda: "There is a page Harbour already" in w.js(DIALOG), "it asks again")
    w.click(".dialog .yes", text="Merge")
    app.wait(lambda: not (app.graph / "pages/Ferry.md").exists(), "one page")
    assert app.read("pages/Harbour.md") == "- the harbour\n" + before
    app.wait(lambda: outline(app.read(JOURNAL)) == ["one [[Harbour]]", "#Harbour two"], "links")
    assert tabs(w) == ["*Harbour"]
    shows(app, w, ["the harbour", "ferry times", "bus"])
    w.press("ctrl+z")
    app.wait(lambda: (app.graph / "pages/Ferry.md").exists() and app.read("pages/Ferry.md") == before, "two again")
    app.wait(lambda: app.read("pages/Harbour.md") == "- the harbour\n", "as it was")


@pytest.mark.parametrize("delay", ["0", "300"])
def test_what_the_two_say_otherwise_of_themselves_is_where_one_is_taken(apps, delay):
    many = "".join(f"- line {n}\n" for n in range(80))
    app = start(apps, {JOURNAL: TEXT, "pages/Harbour.md": "status:: open\n\n" + many, "pages/Ferry.md": "status:: shut\n\n- ferry times\n"}, answer_ms=delay)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["status: shut", "ferry times"])
    command(w, "rename this page")
    rename(app, w, "Harbour")
    app.wait(lambda: "There is a page Harbour already" in w.js(DIALOG), "it asks")
    w.click(".dialog .yes", text="Merge")
    app.wait(lambda: "shut" in w.js("getSelection().anchorNode?.parentElement?.closest('.cm-line')?.innerText ?? ''"), "the cursor is in the line that stands apart")
    app.wait(lambda: w.js("(e => !!e && e.top >= 0 && e.bottom <= innerHeight)(getSelection().anchorNode?.parentElement?.closest('.cm-line')?.getBoundingClientRect())"), "and one sees it")
    app.wait(lambda: "status:: open" in app.read("pages/Harbour.md") and "shut" in app.read("pages/Harbour.md"), "both are kept")


@pytest.mark.parametrize("delay", ["0", "300"])
def test_what_he_types_behind_return_goes_on_in_the_text(apps, delay):
    app = start(apps, {JOURNAL: "- one [[Ferry]]\n", "pages/Ferry.md": "- bus\n"}, answer_ms=delay)
    w = app.main
    w.click(".mark.PageLink")
    app.wait(lambda: "bus" in rows(w), "there")
    w.click(".cm-line", text="bus")
    w.press("End")
    command(w, "rename page")
    rename(app, w, "///")  # refused: it stays, with what he types
    app.wait(lambda: "It needs a name" in w.js("document.body.innerText"), "told why not")
    w.type(" Dock")
    app.wait(lambda: w.js("document.querySelector('.dialog input')?.value") == "/// Dock", "in the field")
    w.press("ctrl+a")
    w.type("Boat")
    w.press("Return")
    w.type(" goes on")
    app.wait(lambda: (app.graph / "pages/Boat.md").exists() and app.read("pages/Boat.md") == "- bus goes on\n", "behind the question, for the text")


def test_a_day_keeps_its_date_and_its_notes_go(apps):
    app = begin(apps, TEXT)
    w = app.main
    command(w, "rename page")
    app.wait(lambda: "A day keeps its date" in w.js(DIALOG), "it asks where to")
    w.type("Crossing")
    w.press("Return")
    app.wait(lambda: (app.graph / "pages/Crossing.md").exists() and app.read("pages/Crossing.md") == TEXT, "the notes")
    app.wait(lambda: outline(app.read(JOURNAL)) == ["[[Crossing]]"], "a link stays")
    w.press("ctrl+z")
    app.wait(lambda: outline(app.read(JOURNAL)) == outline(TEXT), "and back")


def test_another_name_by_a_link_to_it(apps):
    app = begin(apps, "- on the [[Boat]]\n", **{"pages/Ferry.md": "alias:: Boat\n\n- times\n"})
    w = app.main
    w.click(".row", text="on the")
    w.press("End")
    command(w, "rename what the link here leads to")
    rename(app, w, "Ship", was="Boat")
    app.wait(lambda: outline(app.read(JOURNAL)) == ["on the [[Ship]]"], "the link")
    app.wait(lambda: app.read("pages/Ferry.md") == "alias:: Ship\n\n- times\n", "the line of the page, which stays")


def test_from_the_menu_of_a_link(apps):
    query = "{{tine-query @block and page.name = 'Ferry'}}"
    app = begin(apps, "- on the [[Boat]], or [[Ferry]]\n", **{"pages/Ferry.md": "alias:: Boat\n\n- times\n", "pages/Asks.md": f"- {query}\n"})
    w = app.main
    for link, new, wanted in [("Ferry", "Barge", "on the [[Boat]], or [[Barge]]"), ("Boat", "Ship", "on the [[Ship]], or [[Barge]]")]:
        w.click(".mark.PageLink", text=link, button=3)
        app.wait(lambda: w.js("document.querySelectorAll('[role=menuitem]').length") > 0, "the menu of the link")
        w.click("[role=menuitem]", text="Rename")
        rename(app, w, new, was=link)
        app.wait(lambda: outline(app.read(JOURNAL)) == [wanted], new)
    app.wait(lambda: app.read("pages/Asks.md") == f"- {query.replace('Ferry', 'Barge')}\n", "and what a query asks for")


def test_a_name_that_is_an_alias_of_another(apps):
    app = begin(apps, TEXT, **{"pages/Harbour.md": "alias:: Port, Quay\n\n- the harbour\n"})
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    command(w, "rename page")
    rename(app, w, "Port")
    app.wait(lambda: "Port is another name of Harbour" in w.js(DIALOG), "it asks")
    w.click("[role=dialog]", text="Take the name from it")
    app.wait(lambda: (app.graph / "pages/Port.md").exists(), "it is called so")
    app.wait(lambda: app.read("pages/Harbour.md") == "alias:: Quay\n\n- the harbour\n", "and the other is not")


def test_refused_rename_keeps_the_typed_name_for_retry(apps):
    app = begin(apps, TEXT)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    command(w, "rename page")
    rename(app, w, "///")
    app.wait(lambda: "It needs a name" in w.js("document.body.innerText"), "the reason")
    assert w.js("document.querySelector('.dialog input')?.value ?? null") == "///"
    w.press("ctrl+a")
    w.type("Boat")
    w.press("Return")
    app.wait(lambda: (app.graph / "pages/Boat.md").exists() and not w.js(DIALOG), "accepted")
    w.press("ctrl+z")
    app.wait(lambda: (app.graph / "pages/Ferry.md").exists(), "one undo")
