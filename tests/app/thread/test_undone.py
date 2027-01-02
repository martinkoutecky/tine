"""What one sees of an Undo (chapter 02): blocks are selected again where they were and nowhere else; what is out of sight is said."""
import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
GARDEN = {JOURNAL: "- go to [[Garden]]\n- and [[Kitchen]]\n", "pages/Garden.md": "- hoe\n- beans\n- peas\n", "pages/Kitchen.md": "- pot\n- TODO pan\n"}
SPLITS = (".split:first-of-type", ".split:last-of-type", ".parked")


def lines(window, where, kind=""):
    return window.js(f"Array.from(document.querySelectorAll('{where} .cm-line{kind}'), l => l.innerText.trim())")


def chosen(window):
    return [lines(window, where, ".selected") for where in SPLITS]


def in_three_places(apps):
    app = start(apps, GARDEN)
    w = app.main
    w.click(".mark.PageLink", text="Garden", mods=("shift",))
    w.click(".mark.PageLink", text="Garden", mods=("ctrl", "shift"))
    w.click(".mark.PageLink", text="Garden")
    app.wait(lambda: all(lines(w, where)[:3] == ["hoe", "beans", "peas"] for where in SPLITS), "the page in three places")
    return app, w


@pytest.mark.parametrize("way", ["Delete", "ctrl+x", "alt+shift+Down"])
def test_blocks_are_selected_again_only_where_they_were(apps, way):
    app, w = in_three_places(apps)
    w.click(SPLITS[0] + " .cm-line", text="hoe")
    app.press("Escape")
    expect(app, lambda: chosen(w), [["hoe"], [], []], "the block is chosen")
    app.press(way)
    app.wait(lambda: lines(w, SPLITS[1])[0] == "beans", "it is done")
    app.press("ctrl+z")
    app.wait(lambda: lines(w, SPLITS[1])[0] == "hoe", "and undone")
    app.settle()
    assert chosen(w) == [["hoe"], [], []]
    app.press("F6", "Delete")
    app.settle()
    has(app, ["hoe", "beans", "peas"], "pages/Garden.md")


def test_from_an_embed_they_are_selected_in_the_embed(apps):
    app = start(apps, {JOURNAL: "- before\n- {{embed [[Garden]]}}\n- after\n", "pages/Garden.md": GARDEN["pages/Garden.md"]})
    w = app.main
    app.wait(lambda: "beans" in rows(w), "the embed")
    w.click(".cm-line", text="beans")
    app.press("Escape")
    expect(app, lambda: lines(w, "", ".selected"), ["beans"], "chosen in the embed")
    app.press("ctrl+x")
    has(app, ["hoe", "peas"], "pages/Garden.md")
    app.press("ctrl+z")
    has(app, ["hoe", "beans", "peas"], "pages/Garden.md")
    expect(app, lambda: lines(w, "", ".selected"), ["beans"], "and again")


def test_what_is_undone_on_a_page_out_of_sight_is_said(apps):
    app = start(apps, GARDEN)
    w = app.main
    w.click(".mark.PageLink", text="Kitchen")
    shows(app, w, ["pot", "TODO pan"])
    end_of(w, "pot")
    app.type(" lid")
    has(app, ["pot lid", "TODO pan"], "pages/Kitchen.md")
    app.press("ctrl+k")
    app.type("Garden")
    app.press("Return")
    shows(app, w, ["hoe", "beans", "peas"])
    said = lambda: any("Kitchen" in n and "out of sight" in n for n in notices(w))
    assert not said()
    app.press("ctrl+z")
    app.wait(said, "it says where")
    has(app, ["pot", "TODO pan"], "pages/Kitchen.md")
    shows(app, w, ["hoe", "beans", "peas"])
    w.click("button", text="OK")
    app.wait(lambda: not said(), "it was read")
    app.press("ctrl+shift+z")
    app.wait(said, "Redo says it too")
    has(app, ["pot lid", "TODO pan"], "pages/Kitchen.md")


def test_what_is_undone_further_up_the_page_comes_to_the_eye(apps):
    app = start(apps, "".join(f"- line {i:03}\n" for i in range(200)))
    w = app.main
    end_of(w, "line 002")
    app.type(" new")
    app.wait(lambda: "- line 002 new\n" in app.read(JOURNAL), "it is written")
    w.wheel(40, ".split .column")
    seen = "(() => { const l = Array.from(document.querySelectorAll('.cm-line')).find(l => l.innerText.startsWith('line 002')); if (!l) return false; const r = l.getBoundingClientRect(), b = l.closest('.cm-scroller').getBoundingClientRect(); return r.top >= b.top && r.bottom <= b.bottom; })()"
    app.wait(lambda: not w.js(seen), "it is out of sight")
    app.press("ctrl+z")
    app.wait(lambda: w.js(seen), "one sees what was undone")
    app.wait(lambda: "- line 002\n" in app.read(JOURNAL), "and it is")


@pytest.mark.parametrize("late", [0, 300])
@pytest.mark.parametrize("way", ["cut", "chosen", "deleted"])
@pytest.mark.parametrize("more", ["", "- and [[Garden]] too\n"], ids=["last", "one of two"])
def test_an_entry_of_the_references_comes_back_with_the_cursor(apps, way, more, late):
    """what Undo brings back is in sight as soon as the list shows it: nothing says otherwise, and the next letters go there"""
    app = start(apps, {JOURNAL: "- go to [[Garden]]\n", "pages/Garden.md": "- hoe\n", "pages/Soil.md": "- dry\n- in [[Garden]] one\n\t- below\n- wet\n" + more}, answer_ms=late)
    w = app.main
    w.click(".mark.PageLink", text="Garden")
    app.wait(lambda: "in Garden one" in rows(w), "the references")
    end_of(w, " one")
    if way != "cut":
        app.press("Escape")
    app.press("Delete" if way == "deleted" else "ctrl+x")
    app.wait(lambda: "in Garden one" not in rows(w), "it is gone")
    has(app, ["dry", "wet"] + (["and [[Garden]] too"] if more else []), "pages/Soil.md")
    said = lambda: [n for n in notices(w) if "out of sight" in n]
    assert not said(), "he saw it go"
    there = lambda: any(r in rows(w) for r in ("in Garden one", "in [[Garden]] one"))  # its signs show when the cursor is in it
    app.press("ctrl+z")
    app.wait(there, "it is back")
    app.press("ctrl+shift+z")
    app.wait(lambda: not there(), "Redo takes it away")
    app.press("ctrl+z")
    if way == "cut":
        app.type(" x")  # at once
    else:
        app.wait(lambda: any("one" in l for l in lines(w, "", ".selected")), "it is chosen again")
        app.press("Return")
        app.type(" x")
    has(app, ["dry", "in [[Garden]] one x", "  below", "wet"] + (["and [[Garden]] too"] if more else []), "pages/Soil.md")
    app.settle()
    assert not said(), "and come back"
