"""What the menus hold that are of neither a page, a tab nor a block: of a column and a row of a table, a condition, a favourite, a graph, the right side bar, what is
selected in a field (chapters 07 to 10 and 13; design/22, O2 and O3). All their lines, in their order, with what can't be chosen and why."""
import pytest

from test_capture import open_capture
from test_cells import CELL, begin as table
from test_favourites import ARRANGED, CONFIG, FEW, KEPT, MINE
from test_frame import begin
from test_graphs import make_graph, open_switcher, start_no_args
from test_queries import picture
from tinekit import *

pytestmark = pytest.mark.needs("window")

LINES = """[...document.querySelectorAll('.layer.menu .entries > *')].map(e => e.tagName === 'HR' ? '-' : (e.ariaChecked === 'true' ? '*' : '') +
    e.querySelector('span').textContent + (e.ariaDisabled === 'true' ? ' | ' + e.title : ''))"""
FIXED = " | Tine gives this column; only a property's is renamed or deleted."
NO_PLACE = " | A query's table has no place for a new row. Write it where it belongs, and it is found."
OPEN = ["Open", "Open in new tab", "Open in other split", "Open in sidebar"]


def lines(app, w, opens, name):
    """what stands in the menu that this opens; it is closed again"""
    opens()
    app.wait(lambda: w.js(LINES), "the menu")
    there = w.js(LINES)
    picture(app, f"menu-{name}")
    w.press("Escape")
    app.wait(lambda: not w.js(LINES), "closed")
    return there


def test_of_a_column_and_a_row(apps):
    work = "- my work\n  tine.view:: table\n  tine.formula.twice:: cost * 2\n\t- one\n\t  cost:: 3\n- after\n"
    app, w = table(apps, work)
    head = lambda name: lambda: w.click(".answer-table th", text=name, button=3)
    new = ["New column", "New computed column"]
    assert lines(app, w, head("cost"), "column") == ["Rename the column", *new, "-", "Delete the column"]
    assert lines(app, w, head("Text"), "column-fixed") == ["Rename the column" + FIXED, *new, "-", "Delete the column" + FIXED]
    assert lines(app, w, head("twice"), "column-formula") == ["Change the formula…", *new, "-", "Delete the column"]
    assert lines(app, w, lambda: w.click(".answer-table th:last-of-type .picture"), "column-button") == ["Change the formula…", *new, "-", "Delete the column"]
    assert lines(app, w, lambda: w.click(CELL.format(1, 1), button=3), "row") == ["New row", "Delete the row"]
    w.click(".answer-table th", text="twice", button=3)
    w.click("[role=menuitem]", text="Delete the column")
    app.wait(lambda: app.read(JOURNAL) == work.replace("  tine.formula.twice:: cost * 2\n", ""), "the formula is gone")


def test_of_a_row_of_a_query(apps):
    app = boot(apps, apps.graph({JOURNAL: "- {{query (task TODO)}}\n  tine.view:: table\n- TODO one\n"}))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") > 0, "the table")
    assert lines(app, w, lambda: w.click(CELL.format(1, 1), button=3), "row-of-a-query") == ["New row" + NO_PLACE, "Delete the row"]


def test_of_a_condition(apps):
    app = boot(apps, apps.graph({JOURNAL: "- {{query (and (task TODO) (or (task DONE) (task LATER)) (priority A))}}\n- TODO one\n"}))
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.query .build')"), "the query")
    w.click(".query .build")
    app.wait(lambda: w.js("document.querySelectorAll('.builder .condition').length") == 6, "its conditions")
    of = lambda n: lambda: w.click(".builder .clause button[draggable]", nth=n)
    single = ["Switch off", "Group", "Exclude"]
    assert lines(app, w, of(0), "condition-all") == ["Switch off", "Add task condition", "Delete"]
    assert lines(app, w, of(1), "condition") == [*single, "Down", "Move into group 2", "Delete"]
    assert lines(app, w, of(2), "condition-group") == ["Switch off", "Ungroup", "Add task condition", "Up", "Down", "Delete"]
    assert lines(app, w, of(3), "condition-within") == [*single, "Down", "Move into group 1", "Delete"]
    of(1)()
    w.click("[role=menuitem]", text="Move into group 2")
    app.wait(lambda: app.read(JOURNAL).count("(task TODO)") == 1 and app.read(JOURNAL).index("(or") < app.read(JOURNAL).index("TODO"), "it is in the group")
    of(1)()
    w.click("[role=menuitem]", text="Switch off")
    w.click(".layer button", text="Do it")  # Logseq has no such condition: it is asked
    app.wait(lambda: w.js("document.querySelectorAll('.layer').length") == 0 and app.read(JOURNAL).startswith("- {{tine"), "it is switched off")
    assert lines(app, w, of(1), "condition-off")[0] == "Switch on"


def test_of_the_favourites(apps):
    app = begin(apps, "- one\n", **{CONFIG: MINE}, **FEW)
    w = app.main
    whole = lambda: w.js("document.querySelector('.over-part .picture').click()")
    assert lines(app, w, whole, "favourites") == ["New group", "Arrange them on a page"]


def test_of_favourites_that_a_page_arranges(apps):
    ident = "6a1f3c2e-1111-4222-8333-444455558888"
    kept = KEPT + f"- (({ident}))\n"
    app = begin(apps, f"- two of them\n  id:: {ident}\n", **{CONFIG: ARRANGED, "pages/Kept.md": kept}, **FEW)
    w = app.main
    whole = ["New group", "Open their page", "-", "Give Logseq the list…"]
    app.wait(lambda: "two of them" in w.text(".favourites"), "the block among them")
    assert lines(app, w, lambda: w.js("document.querySelector('.over-part .picture').click()"), "favourites-arranged") == whole
    assert lines(app, w, lambda: w.click(".favourites .favourites-head", button=3), "favourites-group") == ["Remove the group, keep what is in it", "-", *whole]
    block = lambda: w.click(".favourites .place", text="two of them", button=3)
    assert lines(app, w, block, "favourites-block") == [*OPEN, "Remove from favorites"]
    block()
    w.click("[role=menuitem]", text="Open in sidebar")
    app.wait(lambda: "two of them" in (w.text(".side.right") or ""), "it stands at the right")
    of_all = lambda: w.click(".side.right > header .picture", nth=0)
    assert lines(app, w, of_all, "right") == ["Collapse all", "Close all"]
    of_all()
    w.click("[role=menuitem]", text="Collapse all")
    assert lines(app, w, of_all, "right-folded") == ["Expand all", "Close all"]
    of_all()
    w.click("[role=menuitem]", text="Close all")
    app.wait(lambda: not w.js("!!document.querySelector('.parked')"), "all closed")


def test_of_a_graph(apps, tmp_path):
    beta = make_graph(tmp_path, "Beta", {JOURNAL: "- beta day\n"})
    gone = make_graph(tmp_path, "Gone", {JOURNAL: "- gone day\n"})
    home = apps.home()
    for graph in (beta, gone):
        assert boot(apps, graph, home=home).close() == 0
    gone.rename(tmp_path / "Elsewhere")
    app = boot(apps, make_graph(tmp_path, "Alpha", {JOURNAL: "- alpha day\n"}), home=home)
    w = app.main

    def of(name):
        def opens():
            open_switcher(app, w)
            app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length") == 3, "all three")
            w.click(f".picker button[aria-label='Actions for {name}']")
        return opens

    assert lines(app, w, of("Alpha"), "graph-here") == ["Show folder", "Copy path"]
    assert lines(app, w, of("Beta"), "graph") == ["Switch to this graph", "Open in a new window", "Show folder", "Copy path", "-", "Remove from list"]
    assert lines(app, w, of("Gone"), "graph-gone") == ["Locate folder…", "Try again", "Copy path", "-", "Remove from list"]


def test_of_a_graph_where_none_is_open(apps, tmp_path):
    home = apps.home()
    gone = make_graph(tmp_path, "Gone", {JOURNAL: "- gone day\n"})
    for graph in (make_graph(tmp_path, "Beta", {JOURNAL: "- beta day\n"}), gone):
        assert boot(apps, graph, home=home).close() == 0
    gone.rename(tmp_path / "Elsewhere")  # the one that was open last: so one is to choose
    app = start_no_args(apps, home=home)
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.graph-line').length") == 2, "both are listed")
    assert lines(app, w, lambda: w.click(".graph-line", text="Beta", button=3), "choosing") == ["Switch to this graph", "Show folder", "Copy path", "-", "Remove from list"]
    w.click(".graph-line", text="Beta", button=3)
    w.click("[role=menuitem]", text="Copy path")
    app.wait(lambda: "Beta" in w.text("[role=status]"), "it is said")
    w.click(".graph-line", text="Beta", button=3)
    w.click("[role=menuitem]", text="Remove from list")
    app.wait(lambda: w.js("document.querySelectorAll('.graph-line').length") == 1, "it is gone from the list")


def test_of_what_is_selected_in_a_field(apps):
    app = begin(apps, "- one\n")
    w = app.main
    w.press("ctrl+k")
    app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "the search")
    w.type("apple")
    field = lambda: w.click(".picker input", button=3, at=(0.9, 0.5))
    assert lines(app, w, field, "field") == ["Paste"]
    w.press("ctrl+a")
    app.wait(lambda: w.focus()["selected"] == "apple", "it is selected")
    assert lines(app, w, lambda: w.js("document.querySelector('.picker input').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 500, clientY: 200 }))"), "field-selected") == ["Cut", "Copy", "Paste"]


def test_of_what_is_selected_in_the_box_for_captures(apps):
    app = begin(apps, "- one\n")
    box = open_capture(app)
    box.js("""(() => {
        const at = [...document.querySelectorAll('.capture *')].find(e => !e.children.length && e.textContent.trim() && !e.closest('.cm-editor'));
        getSelection().selectAllChildren(at);
        at.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 60 }));
    })()""")
    app.wait(lambda: box.js(LINES), "the menu")
    assert box.js(LINES) == ["Copy"]
