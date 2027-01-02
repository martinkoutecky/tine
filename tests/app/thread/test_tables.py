"""What stands under a block, as a table (chapter 09): asked for and back again, its rows none of the outline."""
import pytest

from test_answer_looks import cells
from test_cells import begin
from test_menu import offers
from test_menus import LINES
from test_queries import picture
from test_where import command
from tinekit import *

pytestmark = pytest.mark.needs("window")
TABLE = "Show children as table"
OUTLINE = "Show children as outline"
UNDER = "\t- TODO [#A] paint\n\t  owner:: Ivo\n\t\t- deeper\n\t- mend #wood\n\t  owner:: [[Ada]]\n\t  cost:: 3\n"
WORK = f"- my work\n{UNDER}- after\n"
SHOWN = [["Text", "State", "Priority", "Tags", "cost", "owner"], ["paint", "TODO", "A", "", "", "Ivo"], ["mend #wood", "", "", "wood", "3", "Ada"]]


def says(app, lines="", under=UNDER, words="my work"):
    expect(app, lambda: app.read(JOURNAL), f"- {words}\n{lines}{under}- after\n", "the file")


def is_table(app, w, wanted=SHOWN):
    expect(app, lambda: cells(w), wanted, "the table")


def is_outline(app, w):
    expect(app, lambda: cells(w), [], "no table")
    app.wait(lambda: any("deeper" in row for row in own_rows(w)), "the outline")


def test_as_a_table_and_back_by_every_way(apps):
    app = start(apps, {JOURNAL: WORK})
    w = app.main
    end_of(w, "my work")
    command(app, w, "as a table", TABLE)
    is_table(app, w)
    says(app, "  tine.view:: table\n")
    picture(app, "under")
    assert not any("deeper" in row for row in own_rows(w)), "the rows are none of the outline"
    w.type("!")
    says(app, "  tine.view:: table\n", words="my work!")
    is_table(app, w)
    w.press("ctrl+z", "ctrl+z")
    is_outline(app, w)
    says(app)
    w.press("ctrl+shift+z")
    is_table(app, w)
    command(app, w, "as outline", OUTLINE)
    is_outline(app, w)
    says(app)
    w.click(".split .cm-content", text="my work", at=(-0.2, 0.5), button=3)
    app.wait(lambda: w.js(LINES), "the menu")
    w.press("End")
    for _ in range(8):
        if TABLE in w.js("document.activeElement.innerText"):
            break
        w.press("Up")
    w.press("Return")
    is_table(app, w)
    w.click(".query .picture")
    app.wait(lambda: w.js("document.querySelector('.menu') !== null"), "the menu")
    picture(app, "menu")
    w.click(".menu button", text="As an outline")
    is_outline(app, w)
    says(app)
    end_of(w, "my work")
    w.type(" /as table")
    offers(app, [f"*{TABLE}"])
    w.press("Return")
    is_table(app, w)


def test_folded_it_shows_nothing_and_an_empty_block_can_be_one(apps):
    app, w = begin(apps, f"- my work\n  tine.view:: table\n{UNDER}- after\n")
    is_table(app, w)
    end_of(w, "my work")
    w.press("ctrl+Up")
    expect(app, lambda: cells(w), [], "folded")
    says(app, "  tine.view:: table\n  collapsed:: true\n")
    w.press("ctrl+Down")
    is_table(app, w)
    end_of(w, "after")
    command(app, w, "as a table", TABLE)
    app.wait(lambda: w.js("document.querySelectorAll('.query.of-table').length") == 2, "it says that it has no rows")
    picture(app, "empty")


def test_a_row_changed_elsewhere_is_followed(apps):
    app, w = begin(apps, f"- my work\n  tine.view:: table\n{UNDER}- after\n")
    is_table(app, w)
    write(app.graph, JOURNAL, f"- my work\n  tine.view:: table\n{UNDER.replace('Ivo', 'Eva')}\t- third\n- after\n")
    is_table(app, w, [SHOWN[0], [*SHOWN[1][:5], "Eva"], SHOWN[2], ["third", "", "", "", "", ""]])
