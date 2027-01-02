"""Writing in the cells of a table (chapter 09): what one types, where it goes, and what else it leaves alone."""
import time

import pytest

from test_links import command
from test_queries import picture
from tinekit import *

pytestmark = pytest.mark.needs("window")
PAINT = "TODO [#A] paint\n\t  SCHEDULED: <2026-03-02 Mon>\n\t  owner:: Ivo"
WORK = f"- my work\n  tine.view:: table\n\t- {PAINT}\n\t- mend\n\t  owner:: Ada\n\t- buy\n\t  owner:: Eva\n- after\n"
CELL = ".answer-table tbody tr:nth-child({}) td:nth-child({})"
TEXT, STATE, PRIORITY = 1, 2, 3


def begin(apps, work=WORK):
    app = boot(apps, apps.graph({JOURNAL: work}))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") > 0, "the table")
    return app, w


def column(w, name):
    return 1 + w.js("[...document.querySelectorAll('.answer-table thead th')].map((th) => th.textContent)").index(name)


def select(app, w, row, col):
    w.click(CELL.format(row, col), at=(0.9, 0.5))
    app.wait(lambda: w.js("document.activeElement.closest('.cells') !== null"), "the focus in the cell")


def says(app, *pairs, of=WORK):
    for old, new in pairs:
        assert old in of
        of = of.replace(old, new)
    expect(app, lambda: app.read(JOURNAL), of, "the file")


def shows(app, w, row, col, wanted):
    expect(app, lambda: w.js(f"document.querySelector('{CELL.format(row, col)}').textContent"), wanted, f"cell {row} {col}")


def test_values_by_typing_enter_and_tab_without_a_pause(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    picture(app, "cell-selected")
    w.type("Oto")
    picture(app, "cell-open")
    w.press("Return")
    w.type("Ota")
    w.press("Return")
    w.type("Jan")
    w.press("Return")
    says(app, ("Ivo", "Oto"), ("Ada", "Ota"), ("Eva", "Jan"))
    shows(app, w, 3, owner, "Jan")
    w.press("ctrl+z")
    says(app, ("Ivo", "Oto"), ("Ada", "Ota"))
    w.press("ctrl+z", "ctrl+z")
    says(app)
    w.press("ctrl+shift+z")
    says(app, ("Ivo", "Oto"))


def test_enter_goes_on_with_what_stands_there_and_escape_takes_it_back(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.press("Return")
    w.type("x")
    w.press("Tab")
    says(app, ("Ivo", "Ivox"))
    select(app, w, 2, owner)
    w.type("nobody")
    w.press("Escape")
    shows(app, w, 2, owner, "Ada")
    w.press("Down")
    w.press("Delete")
    says(app, ("Ivo", "Ivox"), ("\n\t  owner:: Eva", ""))


def test_typed_over_a_title_all_beside_it_stays(apps):
    """S155, S119."""
    app, w = begin(apps)
    select(app, w, 1, TEXT)
    w.type("varnish")
    picture(app, "cell-words")
    w.press("Return")
    w.type("glue")
    w.press("Return", "Return")
    w.type(" milk")
    w.press("Escape")
    says(app, ("paint", "varnish"), ("mend", "glue"), ("buy", "buy milk"))
    shows(app, w, 3, TEXT, "buy milk")


def test_a_title_written_letter_by_letter_with_its_lines(apps):
    app, w = begin(apps)
    select(app, w, 1, TEXT)
    w.press("Return")
    w.press("Home", "BackSpace", "End", "Delete")
    w.type("er")
    w.press("shift+Return")
    w.type("and **all**")
    picture(app, "cell-lines")
    says(app, ("paint", "painter\n\t  and **all**"))
    w.press("ctrl+a", "ctrl+a", "Delete")
    says(app, ("paint", ""))
    w.type("new")
    says(app, ("paint", "new"))


def test_state_typed_as_one_word(apps):
    app, w = begin(apps)
    select(app, w, 2, STATE)
    w.type("DONE")
    w.press("Return")
    says(app, ("mend", "DONE mend"))
    w.press("ctrl+z")
    says(app)
    w.type("WAIT")
    w.press("Return")
    says(app, ("mend", "WAIT mend"))


def test_a_letter_on_a_date_is_for_its_calendar(apps):
    app, w = begin(apps)
    select(app, w, 1, column(w, "Scheduled"))
    w.type("t")  # today
    w.press("Return")
    app.wait(lambda: f"SCHEDULED: <{w.js('new Date().toLocaleDateString(`sv`)')}" in app.read(JOURNAL), "the day of today")


def test_a_letter_that_fits_no_state_changes_none(apps):
    app, w = begin(apps)
    select(app, w, 2, STATE)
    w.type("x")
    w.press("Return")
    select(app, w, 1, STATE)
    w.type("WAIT")
    w.press("Return")
    says(app, ("TODO [#A] paint", "WAIT [#A] paint"))


def test_state_and_priority_are_chosen(apps):
    app, w = begin(apps)
    select(app, w, 2, STATE)
    w.press("Return")
    app.wait(lambda: w.js("document.querySelector('.menu') !== null"), "the states")
    picture(app, "cell-state")
    w.click(".menu button", text="WAITING")
    says(app, ("mend", "WAITING mend"))
    w.press("Right", "Return")
    app.wait(lambda: w.js("document.querySelector('.menu') !== null"), "the priorities")
    w.click(".menu button", text="B")
    says(app, ("mend", "WAITING [#B] mend"))
    w.press("Delete")
    says(app, ("mend", "WAITING mend"))


def test_several_are_cleared_copied_and_pasted(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.press("shift+Down", "shift+Down")
    picture(app, "cells-selected")
    w.press("ctrl+c")
    expect(app, lambda: app.clipboard(), "Ivo\nAda\nEva", "the clipboard")
    w.press("Delete")
    none = [(f"\n\t  owner:: {name}", "") for name in ("Ivo", "Ada", "Eva")]
    says(app, *none)
    w.press("ctrl+z")
    says(app)
    select(app, w, 1, owner)
    w.paste("Jan\nPetr")
    says(app, ("Ivo", "Jan"), ("Ada", "Petr"))
    w.press("ctrl+z")
    says(app)


def test_what_was_changed_meanwhile_is_not_written_over(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("mine")
    write(app.graph, JOURNAL, WORK.replace("Ivo", "theirs"))
    app.wait(lambda: "theirs" in app.read(JOURNAL), "their change")
    w.settle()
    w.press("Return")
    app.wait(lambda: "was not written" in w.text(".notices"), "that it was not written")
    picture(app, "cell-refused")
    says(app, ("Ivo", "theirs"))
    w.press("Up")
    w.press("Return", "Return")
    says(app, ("Ivo", "mine"))
    app.wait(lambda: "was not written" not in w.text("body"), "the notice is gone")


def test_a_click_elsewhere_and_closing_the_window_write_it(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("one")
    end_of(w, "after")
    w.type("!")
    says(app, ("Ivo", "one"), ("- after", "- after!"))
    select(app, w, 2, owner)
    w.type("two")
    app.close()
    says(app, ("Ivo", "one"), ("- after", "- after!"), ("Ada", "two"))


def test_the_row_leaves_the_answer_while_one_writes(apps):
    """it stands till he has left the table, and the value is written, in a query's table on another page"""
    app = boot(apps, apps.graph({JOURNAL: "- {{query (property :owner Ivo)}}\n  tine.view:: table\n- after\n", "pages/Shed.md": "- one\n  owner:: Ivo\n- two\n  owner:: Ivo\n"}))
    w = app.main
    count = lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length")
    expect(app, count, 2, "both")
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("Ada")
    write(app.graph, "pages/Shed.md", "- one\n  owner:: Ivo\n- two\n  owner:: Ivo\n- three\n  owner:: Ivo\n")
    expect(app, count, 3, "another row has come")
    w.press("Tab")
    expect(app, lambda: app.read("pages/Shed.md"), "- one\n  owner:: Ada\n- two\n  owner:: Ivo\n- three\n  owner:: Ivo\n", "the file")
    assert count() == 3, "it stays while he is in the table"
    w.click(".cm-line", text="after")
    expect(app, count, 2, "it is no answer any more")
    select(app, w, 1, 1)
    w.type("words of a page that no column shows")
    w.press("Tab")
    expect(app, lambda: app.read("pages/Shed.md").count("- words of a page that no column shows\n  owner:: Ivo"), 1, "the words")


def test_a_title_stands_beside_its_own_block(apps):
    """the block's page is open in the other split; one of its words is typed in the cell, one on the page"""
    app, w = begin(apps, "- TODO work\n  tine.view:: table\n\t- a\n- [[Shed]]\n- {{query (task WAITING)}}\n  tine.view:: table\n- WAITING mend\n  owner:: Ivo\n")
    rows_of = "[...document.querySelectorAll('.answer-table tbody tr td:first-child')].findIndex((td) => td.textContent.includes('mend'))"
    app.wait(lambda: w.js(rows_of) >= 0, "the row")
    w.click(".answer-table td", text="mend")
    w.type("nail")
    app.wait(lambda: any("WAITING nail" in row for row in own_rows(w)), "the block itself says it too")
    w.click(".cm-line:not(.cells .cm-line)", text="nail", at=(1, 0.5))
    w.press("End")
    w.type("s")
    expect(app, lambda: app.read(JOURNAL).count("- WAITING nails\n  owner:: Ivo"), 1, "the file")
    app.wait(lambda: w.js("document.querySelectorAll('.cells .cm-editor').length") == 0, "the cell is shut")


def test_after_a_crash_what_was_written_is_offered(apps):
    home = apps.home()
    graph = apps.graph({JOURNAL: WORK})
    app = boot(apps, graph, home=home)
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") > 0, "the table")
    select(app, w, 1, column(w, "owner"))
    w.type("half a wo")
    app.wait(lambda: any("half a wo" in p.read_text(errors="ignore") for p in pathlib.Path(home.folder).rglob("*") if p.suffix != ".part" and p.is_file() and p.stat().st_size < 1_000_000), "it is kept")
    app.kill()
    again = boot(apps, graph, home=home)
    again.wait(lambda: "half a wo" in again.main.text(".notices"), "it is offered")
    picture(again, "cell-crash")
    assert again.read(JOURNAL) == WORK


@pytest.mark.needs("shared windows")
def test_two_windows_write_in_one_cell(apps):
    """the second one's value is refused and kept in sight; the first one's stands"""
    app, a = begin(apps)
    b = second_window(app)
    owner = column(a, "owner")
    select(app, a, 1, owner)
    a.type("one")
    select(app, b, 1, owner)
    b.type("two")
    a.press("Return")
    says(app, ("Ivo", "one"))
    shows(app, b, 1, owner, "two") if b.js("document.querySelector('.cells input') === null") else None
    b.press("Return")
    app.wait(lambda: "was not written" in b.text(".notices"), "the second is told")
    says(app, ("Ivo", "one"))
    assert "two" in b.text("body")
    select(app, a, 3, owner)
    a.press("Return")
    a.type("!")
    a.press("Return")
    says(app, ("Ivo", "one"), ("Eva", "Eva!"))


def test_a_row_in_two_groups_is_one_block(apps):
    text = "- my work\n  tine.view:: table\n  tine.group-field:: tags\n\t- paint #red #blue\n\t  owner:: Ivo\n\t- mend #red\n\t  owner:: Ada\n- after\n"
    app, w = begin(apps, text)
    count = lambda: w.js("[...document.querySelectorAll('.answer-table tbody tr')].filter((r) => r.textContent.includes('paint')).length")
    expect(app, count, 2, "it stands in both groups")
    picture(app, "cell-groups")
    w.click(".answer-table td", text="Ivo")
    w.type("Jan")
    w.press("Return")
    says(app, ("Ivo", "Jan"), of=text)
    expect(app, lambda: w.js("[...document.querySelectorAll('.answer-table td')].filter((r) => r.textContent === 'Jan').length"), 2, "both say it")


def test_a_refusal_is_seen_when_the_table_is_gone_from_sight(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("mine")
    write(app.graph, JOURNAL, WORK.replace("Ivo", "theirs"))
    w.settle()
    w.click(".side.left .place", text="All pages")
    app.wait(lambda: "was not written" in w.text(".notices"), "that it was not written")
    assert "mine" in w.text(".notices")
    assert "theirs" in app.read(JOURNAL)


QUERY = "- {{query (task TODO)}}\n  tine.view:: table\n- after\n- last\n"
TASKS = "- TODO dig\n  owner:: Ivo\n- TODO mend\n  owner:: Ada\n"


@pytest.mark.parametrize("field", ["Text", "owner"])
@pytest.mark.parametrize("goes", ["the rows", "the query"])
def test_what_is_typed_goes_nowhere_else_when_its_place_is_gone(apps, goes, field):
    """W5, W6: the table stays while he is in it, also without a row; with its block gone, his letters are offered to him, and the web
    view doesn't write them where its own selection was left"""
    app = boot(apps, apps.graph({JOURNAL: QUERY, "pages/Work.md": TASKS}))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tr[data-row]').length") == 2, "the table")
    select(app, w, 2, column(w, field))
    w.type("Oto")
    now = {JOURNAL: QUERY, "pages/Work.md": TASKS, **({"pages/Work.md": "- just words\n"} if goes == "the rows" else {JOURNAL: "- after\n- last\n"})}
    w.settle()
    for name in now:
        write(app.graph, name, now[name])
    if goes == "the rows":
        app.wait(lambda: "dig" not in w.text(".answer-table"), "the other row has gone")
    else:
        app.wait(lambda: w.js("document.querySelector('.answer-table') === null"), "the query is gone")
    w.type("ber")
    w.press("BackSpace", "Return")
    w.type("next")
    everywhere = lambda: "\n".join([w.text(".notices"), *kept(app.home), app.read("pages/Work.md"), *w.js("[...document.querySelectorAll('input')].map((e) => e.value)")])  # the last ones stand in the window's box
    app.wait(lambda: "next" in everywhere() and "be" in everywhere(), "all letters are somewhere")
    time.sleep(1)
    picture(app, f"place-gone-{goes[4:]}-{field}")
    assert app.read(JOURNAL) == now[JOURNAL], "and in no other block"
    w.click(".cm-content", text="after")
    w.press("End")
    w.type("!")
    app.wait(lambda: "after!" in app.read(JOURNAL), "he writes on where he clicks")


def test_what_one_takes_back_in_sight_is_not_told_as_out_of_sight(apps):
    """the row of a query's table stands on another page, and is seen here all the same; what is seen nowhere is told"""
    files = {JOURNAL: "- {{query (task TODO)}}\n  tine.view:: table\n- see [[Shed]]\n", "pages/Work.md": "- TODO dig\n  owner:: Ivo\n- TODO mend\n  owner:: Ada\n"}
    app = boot(apps, apps.graph(files))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tr[data-row]').length") == 2, "the table")
    select(app, w, 2, column(w, "owner"))
    w.type("Oto")
    w.press("Return")
    app.wait(lambda: "owner:: Oto" in app.read("pages/Work.md"), "it is written")
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Work.md") == files["pages/Work.md"], "it is taken back")
    time.sleep(1)
    assert "out of sight" not in w.text(".notices")
    w.press("ctrl+y")
    app.wait(lambda: "owner:: Oto" in app.read("pages/Work.md"), "it is there again")
    w.click(".mark.PageLink", text="Shed")
    app.wait(lambda: w.js("[...document.querySelectorAll('.answer-table')].every((t) => !t.getClientRects().length)"), "the other page")
    w.press("ctrl+z")
    app.wait(lambda: "out of sight" in w.text(".notices"), "that it happened where he doesn't look")


def test_a_value_refused_while_the_window_closes_is_told(apps):
    """the window waits till he has read it; then it goes"""
    app, w = begin(apps)
    select(app, w, 1, column(w, "owner"))
    w.type("mine")
    write(app.graph, JOURNAL, WORK.replace("Ivo", "theirs"))
    w.settle()
    w.close()
    app.wait(lambda: "was not written" in w.text(".notices"), "that it was not written")
    assert "mine" in w.text(".notices")
    picture(app, "cell-closing")
    time.sleep(1)  # past the moment when a closing window says what it waits for
    assert "taking in" not in w.text(".notices"), "nothing is taken in: it waits for him"
    w.click(".notices button", text="OK")
    app.wait(lambda: not app.windows(), "the window closes")
    assert "theirs" in app.read(JOURNAL)


def test_letters_for_words_that_are_not_there_yet_are_given_back(apps):
    """the row's page is still coming when he presses elsewhere"""
    shed = "- one\n  owner:: Ivo\n"
    app = boot(apps, apps.graph({JOURNAL: "- {{query (property :owner Ivo)}}\n  tine.view:: table\n- after\n", "pages/Shed.md": shed}), answer_ms=4000)
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") > 0, "the row", 30)
    select(app, w, 1, TEXT)
    w.type("precious")
    w.click(".cm-line:not(.cells .cm-line)", text="after")
    app.wait(lambda: "precious" in w.text(".notices"), "they are offered to him", 15)
    assert app.read("pages/Shed.md") == shed


def test_a_letter_of_a_value_draws_no_other_cell(apps):
    rows = "".join(f"\t- block {n}\n\t  owner:: Ivo\n\t  place:: Shed\n" for n in range(40))
    app, w = begin(apps, f"- my work\n  tine.view:: table\n{rows}- after\n")
    select(app, w, 1, column(w, "owner"))
    w.type("a")
    w.settle()
    w.js("(() => { const its = JSON.stringify; window.named = 0; JSON.stringify = (...a) => (window.named++, its(...a)); })()")
    w.type("bcdef")
    app.wait(lambda: w.js("document.activeElement.value") == "abcdef", "the letters")
    assert w.js("window.named") < 60  # each cell that is drawn makes its name at least once: 80 for each letter


def test_what_was_refused_is_there_again_if_he_gives_up_what_he_wrote_over_it(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.type("mine")
    write(app.graph, JOURNAL, WORK.replace("Ivo", "theirs"))
    w.settle()
    w.press("Return")
    app.wait(lambda: "was not written" in w.text(".notices"), "that it was not written")
    w.press("Up")
    w.type("x")
    app.wait(lambda: "was not written" not in w.text("body"), "he writes there")
    w.press("Escape")
    app.wait(lambda: "mine" in w.text(".notices"), "it is there again")
    w.press("Escape")
    shows(app, w, 1, owner, "theirs")
    says(app, ("Ivo", "theirs"))


def test_undo_of_words_stays_in_the_table(apps):
    """the rows are no outline under it, and what is typed next goes to the cell one sees"""
    app, w = begin(apps)
    select(app, w, 1, TEXT)
    w.type("varnish")
    w.press("Return")
    says(app, ("paint", "varnish"))
    w.press("ctrl+z")
    says(app)
    w.settle()
    assert own_rows(w)[:2] == ["my work", "after"] or not [r for r in own_rows(w) if r in ("paint", "mend", "buy")], own_rows(w)
    w.type("glue")
    w.press("Return")
    says(app, ("mend", "glue"))


@pytest.mark.parametrize("col", ["Text", "owner"])
def test_behind_the_last_row_nothing_is_written_over(apps, col):
    """a query has no place for a new row"""
    app = boot(apps, apps.graph({JOURNAL: "- {{query (property owner)}}\n  tine.view:: table\n", "pages/Shed.md": "- buy\n  owner:: Eva\n"}))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") == 1, "the row")
    select(app, w, 1, column(w, col))
    for name in ("One", "Two", "Three"):
        w.type(name)
        w.press("Return")
    expect(app, lambda: app.read("pages/Shed.md"), "- buy\n  owner:: Eva\n".replace("buy" if col == "Text" else "Eva", "OneTwoThree"), "the file")
    assert "was not written" not in w.text("body")


def test_names_typed_down_a_long_table(apps):
    """only fifty rows stand at first"""
    rows = "".join(f"\t- block {n}\n\t  owner:: o{n}\n" for n in range(80))
    app, w = begin(apps, f"- my work\n  tine.view:: table\n{rows}- after\n")
    owner = column(w, "owner")
    w.js(f"document.querySelector('{CELL.format(47, owner)}').scrollIntoView({{ block: 'center' }})")
    w.settle()
    select(app, w, 47, owner)
    for n in range(46, 56):
        w.type(f"N{n}")
        w.press("Return")
        w.settle()
    says(app, *[(f"owner:: o{n}\n", f"owner:: N{n}\n") for n in range(46, 56)], of=f"- my work\n  tine.view:: table\n{rows}- after\n")


def test_a_click_on_a_marked_cell_marks_it(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 1, owner)
    w.press("Down")
    time.sleep(0.7)  # no double click
    select(app, w, 2, owner)
    w.type("Jan")
    w.press("Return")
    says(app, ("Ada", "Jan"))


def test_the_last_value_taken_off_leaves_its_column(apps):
    app, w = begin(apps)
    select(app, w, 1, PRIORITY)
    w.press("Delete")
    says(app, ("[#A] ", ""))
    w.settle()
    assert column(w, "Priority") == PRIORITY
    w.press("Return")
    w.click(".menu button", text="B")
    says(app, ("[#A]", "[#B]"))


def test_cells_of_a_spreadsheet_with_quotes(apps):
    app, w = begin(apps)
    select(app, w, 1, TEXT)
    w.paste('"two\nlines"\n"with ""quotes"""\n"Hello"')
    says(app, ("paint", "two\n\t  lines"), ("mend", 'with "quotes"'), ("buy", '"Hello"'))
    w.press("shift+Down", "ctrl+c")
    expect(app, lambda: app.clipboard(), '"two\nlines"\nwith "quotes"', "the clipboard")


def test_a_line_that_reads_as_a_property_stays_together(apps):
    app, w = begin(apps)
    select(app, w, 2, TEXT)
    w.type("key:: value")
    w.press("Return")
    says(app, ("mend", "key:: value"))


@pytest.mark.parametrize("held", [True, False])
def test_undo_held_to_one_page_is_for_that_of_the_row(apps, held):
    ask = "- {{query (property :owner)}}\n  tine.view:: table\n  tine.columns:: title; owner\n"
    app = boot(apps, apps.graph({JOURNAL: ask, "pages/A.md": "- one\n  owner:: Ivo\n", "pages/B.md": "- two\n  owner:: Ada\n"}))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") == 2, "the table")
    if held:
        command(app, w, "Undo only on the page")
    select(app, w, 1, 2)
    w.type("Oto")
    w.press("Return")
    w.type("Eva")
    w.press("Return")
    app.wait(lambda: "Oto" in app.read("pages/A.md") and "Eva" in app.read("pages/B.md"), "both are written")
    select(app, w, 1, 2)
    w.press("ctrl+z")
    expect(app, lambda: (app.read("pages/A.md"), app.read("pages/B.md")), ("- one\n  owner:: Ivo\n", "- two\n  owner:: Eva\n") if held else ("- one\n  owner:: Oto\n", "- two\n  owner:: Ada\n"), "his page, or the last")
