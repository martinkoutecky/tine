"""Whole columns and rows of a table (chapter 09): new ones, another name, and off with them; nothing of his goes astray."""
import pytest

from test_cells import CELL, JOURNAL, TEXT, WORK, begin, column, says, select, shows
from test_queries import picture
from tinekit import *

pytestmark = pytest.mark.needs("window")


def of_column(w, name, entry):
    w.click(".answer-table th", text=name, button=3)
    w.click("[role^=menuitem]", text=entry)


def rename(app, w, old, new):
    of_column(w, old, "Rename the column")
    app.wait(lambda: "have it." in w.text(".dialog") or "No row" in w.text(".dialog"), "how many they are")
    said = w.text(".dialog")
    w.press("ctrl+a")
    w.type(new)
    w.press("Return")
    return said


def heads(w):
    return w.js("[...document.querySelectorAll('.answer-table thead th')].map((th) => th.textContent)")


def test_a_column_is_renamed_by_its_head(apps):
    work = WORK.replace("table\n", "table\n  tine.sort:: owner\n")
    app, w = begin(apps, work)
    said = rename(app, w, "owner", "Lead Person")
    assert "3 blocks on 1 page have it." in said
    says(app, ("sort:: owner", "sort:: lead-person"), ("  owner:: Ivo", "  lead-person:: Ivo"), ("  owner:: Ada", "  lead-person:: Ada"), ("  owner:: Eva", "  lead-person:: Eva"), of=work)
    expect(app, lambda: heads(w)[-1], "lead-person", "the head")
    picture(app, "column-renamed")
    select(app, w, 1, column(w, "lead-person"))
    w.press("ctrl+z")
    says(app, of=work)
    expect(app, lambda: heads(w)[-1], "owner", "the head of before")


def test_who_comes_to_the_table_by_keys_has_a_cell(apps):
    """Also as its dialog closes: a frame that lies over the heads, and no key does anything, is none."""
    app, w = begin(apps)
    w.js("document.querySelector('.cells > input').focus()")
    framed = "(() => { const of = (e) => { const { left, top, width } = e.getBoundingClientRect(); return [left, top, width].map(Math.round); }; return JSON.stringify(of(document.activeElement)) === JSON.stringify(of(document.querySelector('.answer-table tr[data-row=\"%d\"]').children[0])); })()"
    app.wait(lambda: w.js(framed % 0), "the first cell")
    w.press("Down")
    app.wait(lambda: w.js(framed % 1), "the one below")


def test_a_name_that_is_there_already_is_refused_where_one_types_it(apps):
    work = WORK.replace("  owner:: Ada", "  owner:: Ada\n\t  lead:: Jan")
    app, w = begin(apps, work)
    rename(app, w, "owner", "lead")
    app.wait(lambda: "1 row has" in w.text(".dialog"), "that it is used")
    picture(app, "column-used")
    w.press("ctrl+a")
    w.type("a::b")
    w.press("Return")
    app.wait(lambda: "No property can be called so" in w.text(".dialog"), "that it can be no name")
    w.press("ctrl+a")
    w.type("id")
    w.press("Return")
    app.wait(lambda: "meaning of its own" in w.text(".dialog"), "that it is a name of programs")
    w.press("Escape")
    says(app, of=work)
    select(app, w, 2, column(w, "owner"))
    w.type("half")
    of_column(w, "owner", "Rename the column")
    app.wait(lambda: "have it" in w.text(".dialog"), "the dialog over what is being written")
    picture(app, "column-half")
    assert w.js("(() => { const field = document.querySelector('.cells > input'); return [field.value, getComputedStyle(field).opacity] })()") == ["half", "1"]


@pytest.mark.needs("shared windows")
def test_what_is_being_written_goes_along_with_its_column(apps):
    """S077: in an open cell of another window, and in the outline beside"""
    app, a = begin(apps)
    b = second_window(app)
    app.wait(lambda: "owner" in heads(b), "the table in the other one")
    owner = column(b, "owner")
    select(app, b, 2, owner)
    b.type("wri")
    rename(app, a, "owner", "lead")
    expect(app, lambda: heads(b)[-1], "lead", "the head in the other one")
    b.type("tten")
    b.press("Return")
    says(app, ("owner:: Ivo", "lead:: Ivo"), ("owner:: Ada", "lead:: written"), ("owner:: Eva", "lead:: Eva"))
    assert "was not written" not in b.text("body")


def test_a_query_finds_its_rows_by_the_new_name(apps):
    query = "- {{query (property :owner Ivo)}}\n  tine.view:: table\n- after\n"
    app = boot(apps, apps.graph({JOURNAL: query, "pages/A.md": "- one\n  owner:: Ivo\n", "pages/B.md": "- two\n  owner:: Ivo\n- three\n  owner:: Ada\n"}))
    w = app.main
    count = lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length")
    expect(app, count, 2, "the rows")
    assert "2 blocks on 2 pages have it." in rename(app, w, "owner", "lead")
    says(app, (":owner", ":lead"), of=query)
    expect(app, lambda: (app.read("pages/A.md"), app.read("pages/B.md")), ("- one\n  lead:: Ivo\n", "- two\n  lead:: Ivo\n- three\n  owner:: Ada\n"), "the rows' files")
    expect(app, count, 2, "the rows are found again")
    w.click(CELL.format(1, 1), button=3)
    app.wait(lambda: "New row" in w.text("[role=menu]"), "the menu of a row")
    assert w.js("document.querySelector('[role=menu] [role^=menuitem]').getAttribute('aria-disabled')") == "true"
    w.press("Return")  # by keys, as it has the focus first
    app.wait(lambda: "has no place for a new row" in w.text("[role=menu]"), "why not")
    picture(app, "row-menu")


def test_a_column_goes_as_a_whole_and_comes_back(apps):
    app, w = begin(apps)
    of_column(w, "owner", "Delete the column")
    app.wait(lambda: "3 blocks on 1 page have it." in w.text(".dialog"), "how many they are")
    picture(app, "column-delete")
    w.click(".dialog button", text="Delete")
    says(app, ("\n\t  owner:: Ivo", ""), ("\n\t  owner:: Ada", ""), ("\n\t  owner:: Eva", ""))
    app.wait(lambda: "owner" not in heads(w), "the column is gone")
    select(app, w, 1, TEXT)
    w.press("ctrl+z")
    says(app)
    app.wait(lambda: "owner" in heads(w), "the column is back")


def test_a_closed_dialog_leaves_the_table_where_it_is(apps):
    """the cursor stands below it, out of sight"""
    rows = "".join(f"\t- block {n}\n\t  owner:: o{n}\n" for n in range(45))
    app, w = begin(apps, f"- my work\n  tine.view:: table\n{rows}- after\n")
    top = lambda: w.js("document.querySelector('.answer-table').getBoundingClientRect().top")
    w.settle()
    before = top()
    of_column(w, "owner", "Rename the column")
    w.press("Escape")
    w.settle()
    assert top() == before
    rename(app, w, "owner", "lead")
    app.wait(lambda: "lead" in heads(w), "the new name")
    w.settle()
    assert top() == before
    w.press("ctrl+z")
    app.wait(lambda: "owner" in heads(w), "the old name")


def test_what_stands_within_another_result_keeps_its_value(apps):
    shed = "- TODO one\n  owner:: Ivo\n\t- TODO two\n\t  owner:: Ada\n"
    app = boot(apps, apps.graph({JOURNAL: "- {{query (task TODO)}}\n  tine.view:: table\n", "pages/Shed.md": shed}))
    w = app.main
    of_column(w, "owner", "Delete the column")
    app.wait(lambda: "1 block on 1 page have it. 1 block inside another result keeps it." in w.text(".dialog"), "how many they are")
    w.click(".dialog button", text="Delete")
    expect(app, lambda: app.read("pages/Shed.md"), shed.replace("  owner:: Ivo\n", ""), "the file")


def test_a_new_column(apps):
    app, w = begin(apps)
    w.click(".answer-table button", text="New column")
    w.type("place")
    w.press("Return")
    app.wait(lambda: "place" in heads(w), "the column")
    says(app, ("table\n", "table\n  tine.fields:: title=title; state=state; priority=priority; scheduled=scheduled; owner; place\n"))
    select(app, w, 2, column(w, "place"))
    w.type("Shed")
    w.press("Tab")
    expect(app, lambda: "owner:: Ada\n\t  place:: Shed\n" in app.read(JOURNAL), True, "the value")


@pytest.mark.parametrize("answer_ms", [0, 400])
def test_rows_by_typing_on_behind_the_last(apps, answer_ms):
    """without a pause, also if the answer is late; only what was written makes a row"""
    app = boot(apps, apps.graph({JOURNAL: WORK}), **({"answer_ms": answer_ms} if answer_ms else {}))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") == 3, "the table", 20)
    owner = column(w, "owner")
    select(app, w, 3, owner)
    for name in ("One", "Two", "Three"):
        w.type(name)
        w.press("Return")
    says(app, ("Eva\n", "One\n\t-\n\t  owner:: Two\n\t-\n\t  owner:: Three\n"))
    picture(app, "row-new")
    assert "was not written" not in w.text("body")
    w.press("ctrl+z")
    says(app, ("Eva\n", "One\n\t-\n\t  owner:: Two\n"))


def test_a_new_row_by_the_button_with_its_words_and_values(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    w.click(".answer-table button", text="New row")
    w.type("sew")
    w.press("Tab", *["Right"] * (owner - 2))
    w.type("Jan")
    w.press("Tab")
    w.type("knit")
    w.press("Return")
    says(app, ("Eva\n", "Eva\n\t- sew\n\t  owner:: Jan\n\t- knit\n"))
    w.press("ctrl+z")
    says(app, ("Eva\n", "Eva\n\t- sew\n\t  owner:: Jan\n"))


def test_who_only_looks_leaves_no_empty_row(apps):
    app, w = begin(apps)
    w.click(".answer-table button", text="New row")
    picture(app, "row-empty")
    end_of(w, "after")
    w.type("!")
    says(app, ("- after", "- after!"))
    expect(app, lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length"), 3, "the rows")


def test_a_row_of_another_program_gets_no_letter_of_his(apps):
    app, w = begin(apps)
    w.click(".answer-table button", text="New row")
    w.type("mine")
    write(app.graph, JOURNAL, app.read(JOURNAL).replace("- after", "\t- theirs\n- after"))
    w.type(" too")
    w.press("Return")
    app.wait(lambda: "mine too" in app.read(JOURNAL) and "\t- theirs\n" in app.read(JOURNAL), "both")


def test_the_first_row_of_an_empty_table(apps):
    app = boot(apps, apps.graph({JOURNAL: "- work\n  tine.view:: table\n- after\n"}))
    w = app.main
    w.click(".answer-table button", text="New row")
    w.type("first")
    w.press("Return")
    w.type("second")
    expect(app, lambda: app.read(JOURNAL), "- work\n  tine.view:: table\n\t- first\n\t- second\n- after\n", "the file")


def test_a_row_goes_with_all_under_it(apps):
    work = WORK.replace("owner:: Ada", "owner:: Ada\n\t\t- deeper")
    app, w = begin(apps, work)
    w.click(CELL.format(2, TEXT), button=3)
    w.click("[role^=menuitem]", text="Delete the row")
    says(app, ("\t- mend\n\t  owner:: Ada\n\t\t- deeper\n", ""), of=work)
    select(app, w, 1, TEXT)
    w.press("ctrl+z")
    says(app, of=work)
