"""A page's own face (chapter 04): its title written in place, its icon, what stands round it, its file."""
import pytest
from test_queries import picture
from tinekit import *
import time

pytestmark = pytest.mark.needs("window")

FILES = {
    JOURNAL: "- see [[Shed]] and #Shed and [[Kit]]\n- {{namespace Shed}}\n- [[Nowhere]]\n",
    "pages/Shed.md": "alias:: Hut, Barn\nicon:: 🛖\n\n- walls\n",
    "pages/Barn.md": "- a page of its own\n",
    "pages/Shed___Tools.md": "alias:: Kit\ntine.icon:: ../assets/saw.svg\n\n- hammer\n",
    "pages/Shed___Tools___Saw.md": "- sharp\n",
    "pages/Oak.md": "tags:: Hut\n\n- wood\n",
    "assets/saw.svg": '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9" fill="red"/></svg>',
}


def begin(apps, page=None, **more):
    app = start(apps, FILES, **more)
    if page:
        go(app, page)
    return app


def go(app, page):
    w = app.main
    w.press("ctrl+k")
    w.type(page)
    app.wait(lambda: w.js("document.querySelector('[role=option][aria-selected=true]')?.innerText ?? ''").startswith(page), f"{page} is found")
    w.press("Return")
    app.wait(lambda: title(w) == page, f"{page} is shown")


def title(w):
    return w.js("document.querySelector('.title')?.dataset.title ?? null")


def said(w, selector):
    return w.js(f"[...document.querySelectorAll({selector!r})].map(e => e.innerText.trim().replace(/\\s+/g, ' '))")


def before(w, selector):
    """what is drawn before the first of these"""
    return w.js(f"(() => {{ const e = document.querySelector({selector!r}); if (!e) return null; const s = getComputedStyle(e, '::before'); return s.content.replace(/\\x22 \\x22/g, '') + (s.backgroundImage.includes('saw') ? ' saw' : '') }})()")


def test_a_link_stands_in_its_brackets(apps):
    """also one that leads to no page yet: as wide before the name as behind it"""
    app = begin(apps)
    app.main.press("Escape")
    app.wait(lambda: app.main.js("""(() => {
      const e = document.querySelector('.mark.PageLink[data-to=Nowhere]:not(.written)'); if (!e) return null;
      const [left, right] = [...e.querySelectorAll('.bracket')].map(b => b.getBoundingClientRect().width);
      return left > 5 && Math.abs(left - right) < 1; })()"""), "[[ and ]]")


def test_a_heading_that_ends_with_a_link(apps):
    """the link is one and stands in the heading, and so are its brackets"""
    app = start(apps, "- end\n- ## Today [[Oak]]\n- ### [[Oak]] and [[Elm]]\n")
    w = app.main
    w.click(".cm-line", text="end")
    links = "[...document.querySelectorAll('.cm-line .mark.PageLink')].map(e => [e.innerText, !!e.closest('.Heading')])"
    expect(app, lambda: w.js(links), [["Oak", True], ["Oak", True], ["Elm", True]], "the links")


def test_what_stands_round_a_page(apps):
    app = begin(apps, "Shed")
    w = app.main
    expect(app, lambda: said(w, ".around p"), ["Also called: Hut", "Pages that share a name with it: Barn"], "its names apart from the pages of its group")
    expect(app, lambda: said(w, ".list-head .list-name"), ["2 pages under Shed", "1 page tagged with Shed"], "what lies under it")
    assert said(w, ".around-list .page") == ["Tools", "Saw", "Oak"]
    if folder := os.environ.get("PICTURES"):
        time.sleep(3)
        app.picture(pathlib.Path(folder, "face.png"))
    w.click(".around-list .page", text="Saw")
    app.wait(lambda: title(w) == "Shed/Tools/Saw", "it leads there")
    expect(app, lambda: said(w, ".around nav .page"), ["Shed", "Tools"], "the way up")
    w.click(".around nav .page", text="Tools")
    app.wait(lambda: title(w) == "Shed/Tools", "and up")
    w.settle()
    assert w.js("document.querySelector('.column .cm-scroller').scrollTop") == 0, "a page opens at its top"


def test_the_icon_stands_with_whatever_names_the_page(apps):
    app = begin(apps)
    w = app.main
    for selector, drawn in [(".mark.PageLink[data-to=Shed]", '"🛖\u2009"'), (".mark.Tag[data-to=Shed]", '"🛖\u2009"'), (".names-under > .page", '"🛖"')]:
        expect(app, lambda: before(w, selector), drawn, selector)
    expect(app, lambda: before(w, ".mark.PageLink[data-to=Kit]"), '"" saw', "a picture, and by another name")
    assert before(w, ".mark.PageLink[data-to=Nowhere]") == "none"
    w.click(".mark.PageLink", text="Shed")
    app.wait(lambda: title(w) == "Shed", "the page")
    expect(app, lambda: before(w, ".title"), '"🛖"', "at its title")
    expect(app, lambda: before(w, ".side.left [data-page=Shed]"), '"🛖"', "in the list at the left")
    w.click(".title", button=3)
    w.click("[role=menu]", text="Set page icon…")
    app.wait(lambda: "Icon of Shed" in "".join(said(w, "[role=dialog]")), "it asks")
    w.click(".icons button", text="🌳")
    app.wait(lambda: app.read("pages/Shed.md") == "alias:: Hut, Barn\nicon:: 🌳\n\n- walls\n", "in the line that Logseq reads")
    expect(app, lambda: before(w, ".title"), '"🌳"', "at once")
    w.press("ctrl+shift+p")
    w.type("set page icon")
    w.press("Return")
    app.wait(lambda: said(w, "[role=dialog]"), "it asks again")
    w.press("ctrl+a", "Delete")
    w.click("[role=dialog] button", text="Take the icon away")
    app.wait(lambda: app.read("pages/Shed.md") == "alias:: Hut, Barn\n\n- walls\n", "Logseq's is gone too")
    expect(app, lambda: before(w, ".title"), "none", "no icon")
    w.press("ctrl+z")
    app.wait(lambda: "icon:: 🌳" in app.read("pages/Shed.md"), "one step")


def test_a_title_is_written_where_it_stands(apps):
    app = begin(apps, "Oak")
    w = app.main
    line = "document.querySelector('.written-title input')?.value ?? null"
    w.click(".title")
    app.wait(lambda: w.js(line) == "Oak", "the name to be written over")
    if folder := os.environ.get("PICTURES"):
        time.sleep(3)
        app.picture(pathlib.Path(folder, "title.png"))
    w.type("Elm")
    w.press("Escape")
    app.wait(lambda: w.js(line) is None and title(w) == "Oak", "Escape leaves it")
    w.click(".title")
    app.wait(lambda: w.js(line) == "Oak", "again")
    w.type("Elm")
    w.press("Return")
    app.wait(lambda: title(w) == "Elm" and "pages/Elm.md" in app.files(), "renamed, without a question")
    end_of(w, "wood")
    app.type("en")
    app.wait(lambda: "- wooden" in app.read("pages/Elm.md"), "one goes on writing")
    w.click(".title")
    app.wait(lambda: w.js(line) == "Elm", "once more")
    w.type("Barn")
    w.press("Return")
    app.wait(lambda: "Merge the two?" in "".join(said(w, "[role=dialog]")), "the name is another page's: it asks")
    w.press("Escape")
    app.wait(lambda: not said(w, "[role=dialog]"), "no")
    still(app)
    assert title(w) == "Elm" and "pages/Elm.md" in app.files()


def test_a_title_property_is_the_name_once_it_is_left(apps):
    """S085"""
    app = start(apps, {JOURNAL: "- [[Draft]]\n", "pages/Draft.md": "- title:: Draft\n- text\n", "pages/Re.md": "- x\n"})
    w = app.main
    w.click(".mark.PageLink")
    app.wait(lambda: title(w) == "Draft", "the page")
    end_of(w, "title")
    w.press(*["BackSpace"] * 5)
    app.type("Re")
    time.sleep(2)
    app.type("port")
    w.settle()
    assert "[[Draft]]" in app.read(JOURNAL) and "pages/Draft.md" in app.files(), "a half-typed name changes nothing"
    end_of(w, "text")
    app.wait(lambda: "[[Report]]" in app.read(JOURNAL) and "pages/Report.md" in app.files(), "the link and the file follow")


def test_other_names_typed_into_the_first_row_are_the_pages(apps):
    app = start(apps, {JOURNAL: "- see [[Books]] and [[book]]\n", "pages/Books.md": ""})
    w = app.main
    w.click(".mark.PageLink", text="Books")
    app.wait(lambda: title(w) == "Books", "the page")
    w.click(".split .cm-content")
    app.type("alias:: book")
    app.press("Return", "Return")
    app.type("one")
    app.wait(lambda: app.read("pages/Books.md") == "alias:: book\n\n- one\n", "they stand at its head")
    assert not w.js("[...document.querySelectorAll('.split .cm-line')].some((l) => l.innerText.includes('alias') && l.querySelector('.bullet'))")
    picture(app, "typed-into-the-first-row")


def test_a_title_that_another_page_has_and_then_a_free_one(apps):
    app = start(apps, {JOURNAL: "- [[Fir]]\n", "pages/Fir.md": "- title:: Fir\n- text\n", "pages/Pine.md": "- theirs\n"})
    w = app.main
    w.click(".mark.PageLink")
    app.wait(lambda: title(w) == "Fir", "the page")
    end_of(w, "title")
    w.press(*["BackSpace"] * 3)
    app.type("Pine")
    end_of(w, "text")
    TAKEN = "Another page is called “Pine” already"
    app.wait(lambda: TAKEN in "".join(said(w, ".notices")), "that is said")
    app.wait(lambda: "title:: Pine" in app.read("pages/Fir.md"), "it stands in the file")
    assert "[[Fir]]" in app.read(JOURNAL)
    app.type("s")
    end_of(w, "texts")
    assert TAKEN in "".join(said(w, ".notices")), "it stays until that is settled"
    w.click(".notices button", text="Put the old title back")
    app.wait(lambda: "title:: Fir" in app.read("pages/Fir.md") and title(w) == "Fir", "as before")
    app.wait(lambda: TAKEN not in "".join(said(w, ".notices")), "settled")
    end_of(w, "title")
    w.press(*["BackSpace"] * 3)
    app.type("Pine")
    end_of(w, "texts")
    app.wait(lambda: TAKEN in "".join(said(w, ".notices")), "it is said again")
    end_of(w, "title")
    w.press(*["BackSpace"] * 4)
    app.type("Larch")
    end_of(w, "texts")
    app.wait(lambda: "[[Larch]]" in app.read(JOURNAL) and "pages/Larch.md" in app.files(), "the link and the file follow the old name")
    app.wait(lambda: "pages/Fir.md" not in app.files(), "the old file goes")
    assert app.read("pages/Pine.md") == "- theirs\n" and app.read("pages/Larch.md") == "title:: Larch\n\n- texts\n"
    app.wait(lambda: TAKEN not in "".join(said(w, ".notices")), "settled")


def test_a_title_that_another_page_has_and_the_two_are_merged(apps):
    app = start(apps, {JOURNAL: "- [[Fir]]\n", "pages/Fir.md": "- title:: Fir\n- text\n", "pages/Pine.md": "- theirs\n"})
    w = app.main
    w.click(".mark.PageLink")
    app.wait(lambda: title(w) == "Fir", "the page")
    end_of(w, "title")
    w.press(*["BackSpace"] * 3)
    app.type("Pine")
    end_of(w, "text")
    app.wait(lambda: "called “Pine” already" in "".join(said(w, ".notices")), "that is said")
    w.click(".notices button", text="Merge")
    app.wait(lambda: "There is a page Pine" in "".join(said(w, "[role=dialog]")), "it asks")
    w.press("Return")
    app.wait(lambda: "[[Pine]]" in app.read(JOURNAL) and "pages/Fir.md" not in app.files(), "the links with the old name lead there")
    app.wait(lambda: app.read("pages/Pine.md") == "- theirs\n- text\n", "one page")
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Pine.md") == "- theirs\n" and "pages/Fir.md" in app.files(), "one Undo takes all of it back")
    app.wait(lambda: app.read("pages/Fir.md") == "title:: Pine\n\n- text\n" and app.read(JOURNAL) == "- [[Fir]]\n", "but for the title that was typed: changed, it stands at the head")


def test_a_title_that_was_an_alias_tells_whose_links_turn(apps):
    app = start(apps, {JOURNAL: "- [[Fir]] [[Hut]]\n", "pages/Fir.md": "- title:: Fir\n- text\n", "pages/Shed.md": "alias:: Hut\n\n- walls\n"})
    w = app.main
    w.click(".mark.PageLink", text="Fir")
    app.wait(lambda: title(w) == "Fir", "the page")
    end_of(w, "title")
    w.press(*["BackSpace"] * 3)
    app.type("Hut")
    end_of(w, "text")
    app.wait(lambda: "1 link to “Hut” opened “Shed” until now" in "".join(said(w, ".notices")), "that is said")
    app.wait(lambda: app.read(JOURNAL) == "- [[Hut]] [[Hut]]\n", "the page's own link follows")
    app.type("s")
    w.click(".notices button", text="Undo")
    app.wait(lambda: app.read(JOURNAL) == "- [[Fir]] [[Hut]]\n", "taken back with one press")
    app.wait(lambda: app.read("pages/Fir.md") == "- title:: Fir\n- texts\n", "the title too, and nothing else")
    app.wait(lambda: "opened “Shed”" not in "".join(said(w, ".notices")), "and no more said")


def test_a_title_line_that_goes_is_a_rename_too(apps):
    app = start(apps, {JOURNAL: "- [[Elm]]\n", "pages/fir.md": "- title:: Elm\n- text\n"})
    w = app.main
    w.click(".mark.PageLink")
    app.wait(lambda: title(w) == "Elm", "the page")
    end_of(w, "title")
    w.press(*["BackSpace"] * len("title:: Elm"))
    end_of(w, "text")
    app.wait(lambda: app.read(JOURNAL) == "- [[fir]]\n" and title(w) == "fir", "it is called by its file, and the link follows")
    w.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == "- [[Elm]]\n" and "title:: Elm" in app.read("pages/fir.md"), "one Undo for both")


def test_a_day_keeps_its_title(apps):
    app = begin(apps)
    w = app.main
    w.click(".title")
    app.type("X")
    app.wait(lambda: "Xsee" in app.read(JOURNAL), "the cursor goes into the row under it")


def test_a_tree_in_a_text(apps):
    app = begin(apps)
    w = app.main
    expect(app, lambda: said(w, ".names-under .page"), ["Shed", "Tools", "Saw"], "the pages under the name")
    if folder := os.environ.get("PICTURES"):
        time.sleep(3)
        app.picture(pathlib.Path(folder, "tree.png"))
    write(app.graph, "pages/Shed___Tools___Axe.md", "- heavy\n")
    expect(app, lambda: said(w, ".names-under .page"), ["Shed", "Tools", "Axe", "Saw"], "it follows")
    w.click(".names-under .page", text="Axe")
    app.wait(lambda: title(w) == "Shed/Tools/Axe", "a press goes there")
    assert "{{namespace Shed}}" in app.read(JOURNAL)


def test_its_file(apps, tmp_path):
    took = tmp_path / "took"
    (tmp_path / "xdg-open").write_text(f'#!/bin/sh\ncp "$1" {tmp_path}/then 2>/dev/null\nprintf "%s\\n" "$@" >> {took}\n')
    (tmp_path / "xdg-open").chmod(0o755)
    app = begin(apps, "Shed", PATH=f"{tmp_path}:{os.environ['PATH']}")
    w = app.main

    def chosen(words):
        w.click(".title", button=3)
        w.click("[role=menu]", text=words)

    end_of(w, "walls")
    app.type(" and a roof")
    chosen("Open with default app")
    app.wait(lambda: took.exists() and took.read_text() == f"{app.graph}/pages/Shed.md\n", "the program for such files is asked")
    then = tmp_path / "then"  # copied after `took` is written
    app.wait(lambda: then.exists() and "walls and a roof" in then.read_text(), "it holds what was typed last")
    chosen("Show in folder")
    app.wait(lambda: took.read_text().splitlines()[1:] == [f"{app.graph}/pages"], "without a program that can mark it, its folder")
    chosen("Copy embed")
    app.wait(lambda: app.clipboard() == "{{embed [[Shed]]}}", "to be put elsewhere")
    chosen("Copy link")
    app.wait(lambda: app.clipboard() == "[[Shed]]", "the link")
    w.press("ctrl+k")
    w.type("Nowhere")
    app.wait(lambda: said(w, "[role=option]"), "it is linked to")
    w.press("Return")
    app.wait(lambda: title(w) == "Nowhere", "a page without a file")
    chosen("Show in folder")
    app.wait(lambda: "has no file yet" in said(w, ".notices")[0], "that is said")


def test_a_title_says_one_thing_and_the_file_another(apps):
    """S084"""
    LANTERN = "title:: Lantern\n\n- light\n"
    app = start(apps, {JOURNAL: "- [[Lantern]]\n- [[proj-x]]\n", "pages/proj-x.md": LANTERN})
    w = app.main
    w.click(".mark.PageLink", text="proj-x")
    app.wait(lambda: title(w) == "proj-x", "another name, of a page with no file")
    app.wait(lambda: "its file belongs to Lantern" in w.js("document.querySelector('.column').innerText"), "one can't write here, and is told why")
    w.click(".title")
    app.type("mine")
    w.settle()
    assert title(w) == "proj-x" and w.js("!document.querySelector('.written-title')"), "nor give it another name"
    assert app.read("pages/proj-x.md") == LANTERN
    w.press("alt+Left")
    w.click(".mark.PageLink", text="Lantern")
    app.wait(lambda: title(w) == "Lantern", "its name is its title")


def test_an_alias_then_a_file_of_its_own(apps):
    """S089"""
    app = start(apps, {JOURNAL: "- [[ML]]\n", "pages/Machine Learning.md": "alias:: ML\n\n- nets\n"})
    w = app.main
    w.click(".mark.PageLink")
    app.wait(lambda: title(w) == "Machine Learning", "by its other name")
    end_of(w, "nets")
    app.type(" one")
    write(app.graph, "pages/ML.md", "- its own\n")
    app.type(" two")
    expect(app, lambda: said(w, ".around p"), ["Pages that share a name with it: ML"], "it has a file of its own now")
    app.type(" three")
    app.wait(lambda: "- nets one two three\n" in app.read("pages/Machine Learning.md"), "the words stay where they were typed")
    w.click(".around p .page", text="ML")
    app.wait(lambda: title(w) == "ML", "the name opens its file")
    (app.graph / "pages/ML.md").unlink()
    w.press("alt+Left", "alt+Left")
    app.wait(lambda: title(w) != "ML" and w.js("!!document.querySelector('.mark.PageLink')"), "the day")
    time.sleep(8)  # until the deletion is believed
    w.click(".mark.PageLink", text="ML")
    app.wait(lambda: title(w) == "Machine Learning", "and the declaring page after")
