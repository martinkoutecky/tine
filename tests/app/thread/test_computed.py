"""Chapter 09. The query owns the expressions, its results stay untouched."""
from test_answer_looks import work, cells, WORK, picture
from test_cells import select, column, says, begin
from tinekit import *
import pathlib

import pytest

pytestmark = pytest.mark.needs("window")


def test_computed_paste_refused(apps):
    app = work(apps, "tine.view:: table", "tine.formula.twice:: cost * 2", "tine.filter:: cost > 0")
    w = app.main
    expect(app, lambda: cells(w)[1][-1], "20", "a computed cell")
    assert "Filter off" in w.js("document.body.innerText")
    picture(app, "computed")
    select(app, w, 1, column(w, "twice"))
    w.paste("999")
    app.wait(lambda: "only shown" in w.text(".notices"), "a refusal")
    assert cells(w)[1][-1] == "20"
    assert app.read("pages/Shed.md") == WORK["pages/Shed.md"]

BOX = ".small .computed"
SOURCE = BOX + " textarea"


def box(app, w):
    w.click(".query .picture")
    w.click(".menu button", text="Formulas and filter")
    app.wait(lambda: w.js(f"document.activeElement.matches('{SOURCE}')"), "writing the expression")


def pick(w, label, name):
    w.settle()  # this is no press that would come behind the keys
    w.js(f"""(() => {{
      const s = document.querySelector('{BOX} select[aria-label="{label}"]');
      s.selectedIndex = [...s.options].findIndex(o => o.text === '{name}');
      s.dispatchEvent(new Event('change', {{bubbles:true}}));
    }})()""")


def test_picker_preserves_typed_suffix(apps):
    app = work(apps, "tine.view:: table")
    w = app.main
    box(app, w)
    pick(w, "Edit", "New computed column")
    w.click(BOX + " input")
    w.type("double")
    w.click(SOURCE)
    w.type(" * 2")
    w.press("Home")
    w.settle()  # the choice comes by a script, which waits for no key
    pick(w, "Field", "cost")
    expect(app, lambda: w.js(f"document.querySelector('{SOURCE}').value"), "cost * 2", "the untouched suffix")
    picture(app, "expression")
    w.click(BOX + " .yes")
    app.wait(lambda: "tine.formula.double:: cost * 2" in app.read(JOURNAL), "only the source")
    expect(app, lambda: cells(w)[1][-1], "20", "the result")
    w.press("ctrl+z")
    app.wait(lambda: "formula.double" not in app.read(JOURNAL), "Undo")


def test_escape_leaves_the_line_and_a_crash_offers_the_text(apps):
    """S059."""
    app = work(apps, "tine.view:: table", "tine.filter:: true")
    before = app.read(JOURNAL)
    w = app.main
    for escape in (True, False):
        box(app, w)
        w.press("ctrl+a")
        w.type("half a fil")
        expect(app, lambda: w.js(f"document.querySelector('{SOURCE}')?.value"), "half a fil", "the draft")
        kept = lambda: any("half a fil" in p.read_text(errors="ignore") for p in pathlib.Path(app.home.folder).rglob("*") if p.suffix != ".part" and p.is_file() and p.stat().st_size < 1_000_000)
        if escape:
            w.press("Escape")
            app.wait(lambda: not w.js(f"!!document.querySelector('{SOURCE}')"), "closed")
            app.wait(lambda: not kept(), "given up, so it isn't offered either")
    app.wait(kept, "it is kept")
    app.kill()
    again = boot(apps, app.graph, home=app.home)
    again.wait(lambda: "half a fil" in again.main.text(".notices"), "it is offered")
    assert again.read(JOURNAL) == before


@pytest.mark.needs("shared windows")
def test_blur_broken_filter_keeps_concurrent_title_after_restart(apps):
    app = work(apps, "tine.view:: table")
    a, b = app.main, second_window(app)
    box(app, a)
    a.type("cost >")
    expect(app, lambda: a.js(f"document.querySelector('{SOURCE}')?.value"), "cost >", "the draft")
    b.click(".query-name")
    app.wait(lambda: b.js("document.activeElement.tagName") == "INPUT", "writing the title")
    b.type("Renamed")
    b.press("Return")
    app.wait(lambda: "Renamed" in app.read(JOURNAL), "another window's title")
    a.click("body", at=(0.88, 0.87))  # beside the box, which covers "after"
    app.wait(lambda: "tine.filter:: cost >" in app.read(JOURNAL), "broken filter kept")
    app.close()
    again = boot(apps, app.graph, home=app.home)
    again.wait(lambda: "Filter off" in again.main.text("body"), "the warning")
    assert "Renamed" in again.main.text("body")
    assert len(cells(again.main)) == 4


@pytest.mark.needs("shared windows")
def test_overtaken_text_is_offered(apps):
    app = work(apps, "tine.view:: table")
    a, b = app.main, second_window(app)
    box(app, a)
    a.type("cost == 10")
    expect(app, lambda: a.js(f"document.querySelector('{SOURCE}')?.value"), "cost == 10", "the draft")
    box(app, b)
    b.type("true")
    b.click(BOX + " .yes")
    app.wait(lambda: "tine.filter:: true" in app.read(JOURNAL), "the other window")
    a.click(BOX + " .yes")
    app.wait(lambda: "cost == 10" in a.text(".notices"), "my text to copy")
    assert "tine.filter:: true" in app.read(JOURNAL)


def test_picker_builds_if_without_syntax(apps):
    app = work(apps, "tine.view:: table")
    w = app.main
    box(app, w)
    w.click(BOX + " button", text="If")
    pick(w, "Field", "cost")
    pick(w, "Comparison", "is")
    w.type("10")
    w.click(BOX + " button", text="Then")
    pick(w, "Value", "true")
    w.click(BOX + " button", text="Else")
    pick(w, "Value", "false")
    w.click(BOX + " button", text="End if")
    w.click(BOX + " .yes")
    app.wait(lambda: "tine.filter:: if(cost == 10, true, false)" in app.read(JOURNAL), "picked condition")
    expect(app, lambda: len(cells(w)), 2, "one result")


def test_hidden_column_refuses_a_name_and_keeps_source(apps):
    app = work(apps, "tine.view:: table", "tine.columns:: title")
    w = app.main
    box(app, w)
    pick(w, "Edit", "New computed column")
    w.click(BOX + " input")
    w.type("cost")
    w.click(SOURCE)
    w.type("12 + 15")
    w.click(BOX + " .yes")
    app.wait(lambda: "12 + 15" in w.text(".notices"), "a copy of the refused text")
    assert "tine.formula" not in app.read(JOURNAL)


def test_edit_existing_formula_by_clicking_beside(apps):
    app = work(apps, "tine.view:: table", "tine.formula.twice:: cost * 2")
    w = app.main
    box(app, w)
    pick(w, "Edit", "twice")
    w.press("End")
    w.type(" + 1")
    w.click("body", at=(0.88, 0.87))
    app.wait(lambda: "tine.formula.twice:: cost * 2 + 1" in app.read(JOURNAL), "the edit")
    expect(app, lambda: cells(w)[1][-1], "21", "the new result")
    assert app.read("pages/Shed.md") == WORK["pages/Shed.md"]


HOURS = "- hours\n  tine.view:: table\n\t- talk\n\t  hours:: 3\n\t  rate:: 40\n\t- travel\n\t  hours:: 0\n\t  rate:: 40\n\t- rest\n- after\n"


def of_column(app, w, name, entry):
    w.click(f".answer-table thead th:nth-child({column(w, name)})", button=3)
    w.click(".menu button", text=entry)


def test_a_column_from_the_heading_by_keys_alone_and_away_again(apps):
    app, w = begin(apps, HOURS)
    of_column(app, w, "rate", "New computed column")
    app.wait(lambda: w.js(f"document.activeElement.matches('{BOX} input')"), "its name is asked for")
    w.type("Total Pay")
    w.press("Return")
    w.type("hours * rate")
    w.press("Return")
    made = ("table\n", "table\n  tine.formula.total-pay:: hours * rate\n")
    says(app, made, of=HOURS)
    expect(app, lambda: [row[-1] for row in cells(w)[1:]], ["120", "0", "⚠ A value for “*” is missing or of the wrong kind."], "worked out")
    of_column(app, w, "total-pay", "Change the formula")
    w.press("End")
    w.type(" / hours")
    w.press("Return")
    says(app, (made[0], made[1].replace("rate\n", "rate / hours\n")), of=HOURS)
    app.wait(lambda: "Division by zero" in cells(w)[2][-1], "the cell says why")
    of_column(app, w, "total-pay", "Delete the column")
    says(app, of=HOURS)
    w.press("ctrl+z", "ctrl+z")
    says(app, made, of=HOURS)


def test_a_filter_says_what_it_leaves_out_and_opens_from_there(apps):
    app, w = begin(apps, HOURS.replace("table\n", "table\n  tine.filter:: hours > 1\n"))
    app.wait(lambda: "Filtered: 1 of 3" in w.text(".query.of-table"), "two are left out")
    w.click(".query.of-table button", text="Filtered")
    app.wait(lambda: w.js(f"document.activeElement.matches('{SOURCE}')"), "the filter")
    assert w.value(SOURCE) == "hours > 1"
    w.press("ctrl+a", "Delete", "Return")
    says(app, of=HOURS)
    expect(app, lambda: len(cells(w)), 4, "all rows")


def test_a_new_row_stays_though_the_filter_does_not_fit_it_yet(apps):
    app, w = begin(apps, HOURS.replace("table\n", "table\n  tine.filter:: hours > 1\n"))
    app.wait(lambda: len(cells(w)) == 2, "one row")
    w.click("button", text="New row")
    w.type("call")
    w.press("Tab")
    w.type("5")
    w.press("Return")
    says(app, ("table\n", "table\n  tine.filter:: hours > 1\n"), ("rest\n", "rest\n\t- call\n\t  hours:: 5\n"), of=HOURS)
    expect(app, lambda: [row[0] for row in cells(w)[1:]], ["talk", "call", ""], "both, and Return goes on with the next")
