"""A row one writes in stays under one's hands, though the query, its filter, its order or its group no longer fits it, until one
leaves the table (chapters 08 and 09; S071 for a table; design/24, TB3)."""
import time

import pytest

from test_cells import CELL, begin, column, select, says
from test_queries import picture
from tinekit import *

pytestmark = pytest.mark.needs("window")
JOBS = "- TODO dig\n  owner:: Ivo\n- TODO mend\n  owner:: Ada\n- TODO sow\n  owner:: Eva\n"
SHED = "pages/Shed.md"
QUERY = "- {{query (task TODO)}}\n  tine.view:: table\n"


def jobs(apps, *lines, file=JOBS, query=QUERY, **keys):
    app = boot(apps, apps.graph({JOURNAL: query + "".join(f"  {line}\n" for line in lines) + "- after\n", SHED: file}), **keys)
    app.wait(lambda: titles(app.main), "the table")
    return app, app.main


def titles(w):
    return w.js("[...document.querySelectorAll('.answer-table tbody tr[data-row] td:first-child')].map((td) => td.textContent.replace(/[☐☑]/g, '').trim())")


def lines(w):
    """The rows, and the heads of the groups."""
    return w.js("[...document.querySelectorAll('.answer-table tbody tr')].map((tr) => tr.querySelector('th') ? '= ' + tr.querySelector('th').firstChild.textContent : tr.children[0].textContent.replace(/[☐☑]/g, '').trim())")


def pick(app, w, row, col, to):
    select(app, w, row, col)
    w.press("Return")
    w.click(".menu button", text=to)


def answered(w):
    """An answer that takes a row away would have come by now."""
    w.settle()
    time.sleep(0.5)
    w.settle()


def leave(w):
    w.click(".cm-line", text="after")


def shed(app, *pairs, of=JOBS):
    for old, new in pairs:
        assert old in of
        of = of.replace(old, new)
    expect(app, lambda: app.read(SHED), of, "the file")


@pytest.mark.parametrize("key", ["Tab", "shift+Tab", "click"])
def test_a_task_done_in_a_table_of_open_ones(apps, key):
    app, w = jobs(apps)
    owner = column(w, "owner")
    pick(app, w, 1, column(w, "State"), "DONE")
    shed(app, ("TODO dig", "DONE dig"))
    answered(w)
    assert titles(w) == ["dig", "mend", "sow"], "it stands where it stood"
    picture(app, "row-stays")
    if key == "click":
        select(app, w, 1, owner)
    else:
        w.press(*[key] * (owner - column(w, "State") if key == "Tab" else column(w, "State") - 1))
    w.type("Oto")
    w.press("Return")
    done = "- DONE dig\n  owner:: Oto\n" if key != "shift+Tab" else "- DONE Oto\n  owner:: Ivo\n"
    expect(app, lambda: app.read(SHED), JOBS.replace("- TODO dig\n  owner:: Ivo\n", done), "every letter in the cell he saw")
    leave(w)
    expect(app, lambda: titles(w), ["mend", "sow"], "left, it goes")


def test_the_only_row(apps):
    """the whole table stood there only for it"""
    app, w = jobs(apps, file="- TODO dig\n  owner:: Ivo\n", query="- {{query (property :owner Ivo)}}\n  tine.view:: table\n")
    select(app, w, 1, column(w, "owner"))
    w.type("Ada")
    w.press("shift+Tab")
    app.wait(lambda: "owner:: Ada" in app.read(SHED), "the value")
    answered(w)
    w.press("Tab")
    w.type("Eva")
    w.press("Tab")
    app.wait(lambda: "owner:: Eva" in app.read(SHED), "what was typed next")


def test_values_down_a_column_that_the_filter_asks_for(apps):
    """without a pause: no row goes, so Enter comes to the one below"""
    app, w = jobs(apps, "tine.filter:: owner != \"Oto\"")
    select(app, w, 1, column(w, "owner"))
    for _ in range(3):
        w.type("Oto")
        w.press("Return")
    shed(app, ("Ivo", "Oto"), ("Ada", "Oto"), ("Eva", "Oto"))
    answered(w)
    assert titles(w) == ["dig", "mend", "sow"]
    leave(w)
    expect(app, lambda: titles(w), [], "left, they go")


def test_sorted_by_what_he_changes(apps):
    app, w = jobs(apps, "tine.sort:: owner")
    expect(app, lambda: titles(w), ["mend", "sow", "dig"], "sorted")
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("Zoe")
    w.press("Return")
    shed(app, ("Ada", "Zoe"))
    answered(w)
    assert titles(w) == ["mend", "sow", "dig"], "no row moves under his hands"
    w.type("Xin")
    w.press("Return")
    shed(app, ("Ada", "Zoe"), ("Eva", "Xin"))
    leave(w)
    expect(app, lambda: titles(w), ["dig", "sow", "mend"], "left, they are in order")


def test_in_another_group_by_what_he_changes(apps):
    app, w = jobs(apps, "tine.group-field:: prop:owner")
    before = ["= Ada", "mend", "= Eva", "sow", "= Ivo", "dig"]
    expect(app, lambda: lines(w), before, "in groups")
    select(app, w, 2, column(w, "owner"))
    w.type("Ivo")
    w.press("shift+Tab")
    shed(app, ("Ada", "Ivo"))
    answered(w)
    assert lines(w) == before, "under the heading it stood under"
    picture(app, "row-stays-in-its-group")
    w.press("Tab")
    w.type("Jan")
    w.press("Return")
    shed(app, ("Ada", "Jan"))
    leave(w)
    expect(app, lambda: lines(w), ["= Eva", "sow", "= Ivo", "dig", "= Jan", "mend"], "left")


def test_beyond_the_rows_that_are_shown(apps):
    """sorted, its place would be behind the first fifty"""
    many = "".join(f"- TODO job {n}\n  owner:: {n + 100}\n" for n in range(60))
    app, w = jobs(apps, "tine.sort:: owner", file=many)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("999")
    w.press("shift+Tab")
    app.wait(lambda: "owner:: 999" in app.read(SHED), "the value")
    answered(w)
    assert titles(w)[:2] == ["job 0", "job 1"]
    w.press("Tab")
    w.type("998")
    w.press("Return")
    app.wait(lambda: "owner:: 998" in app.read(SHED), "the next value")


def test_pages_as_rows(apps):
    app = boot(apps, apps.graph({JOURNAL: "- {{query (page-property kind tool)}}\n  tine.view:: table\n- after\n", "pages/Saw.md": "kind:: tool\nprice:: 3\n\n- a\n", "pages/Axe.md": "kind:: tool\nprice:: 5\n\n- b\n"}))
    w = app.main
    app.wait(lambda: titles(w) == ["Axe", "Saw"], "the pages")
    select(app, w, 1, column(w, "kind"))
    w.type("toy")
    w.press("Tab")
    app.wait(lambda: "kind:: toy" in app.read("pages/Axe.md"), "the value")
    answered(w)
    w.type("7")
    w.press("Tab")
    app.wait(lambda: "price:: 7" in app.read("pages/Axe.md"), "the next")
    assert titles(w) == ["Axe", "Saw"]
    leave(w)
    expect(app, lambda: titles(w), ["Saw"], "left, it goes")


def test_another_program_makes_it_fit_no_more(apps):
    """while its cell is chosen and nothing is typed in it yet"""
    app, w = jobs(apps)
    select(app, w, 2, column(w, "owner"))
    write(app.graph, SHED, JOBS.replace("TODO mend", "DONE mend").replace("TODO sow", "DONE sow"))
    expect(app, lambda: titles(w), ["dig", "mend"], "the one in his hands stays, the other goes")
    w.type("Oto")
    w.press("Tab")
    shed(app, ("TODO mend", "DONE mend"), ("TODO sow", "DONE sow"), ("Ada", "Oto"))


def test_deleted_under_his_hands(apps):
    """there is no row any more: what he types is not lost without a word, and is in no other row"""
    app, w = jobs(apps)
    owner = column(w, "owner")
    select(app, w, 2, owner)
    gone = JOBS.replace("- TODO mend\n  owner:: Ada\n", "")
    write(app.graph, SHED, gone)
    expect(app, lambda: titles(w), ["dig", "sow"], "it is gone")
    w.type("Oto")
    app.wait(lambda: "Oto" in w.text(".notices"), "he is told, and can copy it")
    answered(w)
    assert "×" not in w.text(".notices"), "once, not for every letter"
    picture(app, "row-gone")
    select(app, w, 2, owner)
    w.type("Jan")
    w.press("Return")
    shed(app, ("Eva", "Jan"), of=gone)
    assert "Oto" in w.text(".notices")


@pytest.mark.needs("shared windows")
def test_undone_and_written_in_two_windows(apps):
    app, a = jobs(apps, answer_ms="300,50")
    b = second_window(app)
    app.wait(lambda: len(titles(b)) == 3, "the other window's")
    pick(app, a, 1, column(a, "State"), "DONE")
    expect(app, lambda: titles(b), ["mend", "sow"], "nobody writes in it there")
    a.settle()
    assert titles(a) == ["dig", "mend", "sow"]
    a.press("ctrl+z")
    expect(app, lambda: titles(b), ["dig", "mend", "sow"], "undone")
    assert titles(a) == ["dig", "mend", "sow"]


def test_a_press_below_the_table_hits_what_it_was_aimed_at(apps):
    """the row goes as he leaves, but not while the button is down"""
    app, w = begin(apps, "- jobs\n  tine.view:: table\n  tine.filter:: hours > 1\n\t- talk\n\t  hours:: 3\n\t- walk\n\t  hours:: 4\n- after\n")
    select(app, w, 1, column(w, "hours"))
    w.type("0")
    w.press("Tab")
    app.wait(lambda: "hours:: 0" in app.read(JOURNAL), "the value")
    answered(w)
    w.click("button", text="New row")
    w.type("call")
    w.press("Tab")
    app.wait(lambda: "- call" in app.read(JOURNAL), "the new row")
    leave(w)
    expect(app, lambda: titles(w), ["walk"], "left, both go")


@pytest.mark.parametrize("look", [("tine.view:: search",), ("tine.group-field:: prop:owner",), ("tine.sort:: owner",), ("tine.view:: search", "tine.sort:: owner")])
def test_a_list_does_the_same_for_the_result_with_the_cursor(apps, look):
    """S071 in the other looks of an answer: excerpts, groups, sorted"""
    app = boot(apps, apps.graph({JOURNAL: "- {{query (task TODO)}}\n" + "".join(f"  {line}\n" for line in look) + "- after\n", SHED: JOBS}))
    w = app.main
    has = lambda word: any(word in row for row in rows(w))
    app.wait(lambda: has("sow"), "the results")
    end_of(w, "mend")
    w.press("Home", *["Delete"] * 4)
    w.type("DONE")
    answered(w)
    w.press("End")
    w.type(" it")
    shed(app, ("TODO mend", "DONE mend it"))
    answered(w)
    assert has("mend it"), "it stays while the cursor is in it"
    w.press("End", "shift+Return")
    w.type("owner:: Zoe")
    answered(w)
    assert has("mend it")
    leave(w)
    app.wait(lambda: not has("mend it") and has("dig"), "left, it goes")


def test_new_rows_without_a_pause_where_order_and_filter_have_no_place_for_them(apps):
    """each is one block, also if he is in its next cell before the answer knows it"""
    work = "- jobs\n  tine.view:: table\n  tine.sort:: hours desc\n  tine.filter:: hours > 1\n\t- talk\n\t  hours:: 3\n\t- walk\n\t  hours:: 4\n- after\n"
    app, w = begin(apps, work)
    w.click("button", text="New row")
    for name, hours in [("a", "9"), ("b", "0"), ("c", "5")]:
        w.type(name)
        w.press("Tab")
        w.type(hours)
        w.press("Tab")
    says(app, ("hours:: 4\n", "hours:: 4\n" + "".join(f"\t- {name}\n\t  hours:: {hours}\n" for name, hours in [("a", "9"), ("b", "0"), ("c", "5")])), of=work)
    answered(w)
    assert titles(w)[:5] == ["walk", "talk", "a", "b", "c"], "where he wrote them"
    leave(w)
    expect(app, lambda: titles(w), ["a", "c", "walk", "talk"], "left: in order, and without the one that doesn't fit")
