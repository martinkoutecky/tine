"""An answer that comes late to a dialog that asks before it acts, and to a list that is asked anew (chapters 05, 07, 09, 10)."""
import time

import pytest

from test_cells import JOURNAL as DAY, WORK
from test_columns import of_column
from test_graphs import has_row, make_graph, open_switcher, set_input
from test_menus import choose
from test_queries import picture
from test_rename import command
from test_take import PREVIEW
from tinekit import *

pytestmark = pytest.mark.needs("window")

DIALOG = "document.querySelector('.dialog')?.innerText ?? ''"
BUSY = "document.querySelector('.dialog .yes')?.disabled ?? null"
# what the app answers to what is asked between `hold` and `holdNoMore` stays back until `release`
HOLDS = """(() => {
  const { callbacks } = window.__TAURI_INTERNALS__, set = callbacks.set, back = [];
  window.hold = () => (callbacks.set = (id, take) => set.call(callbacks, id, (said) => back.push(() => take(said))));
  window.holdNoMore = () => { delete callbacks.set; };
  window.held = () => back.length;
  window.release = () => back.splice(0).forEach((go) => go());
})()"""


def asked(app):
    return app.log().count("trial: asked")


@pytest.mark.parametrize("how", ["cancel", "escape", "type"])
def test_a_template_is_not_made_under_a_name_that_was_taken_back(apps, tmp_path, how):
    gate = tmp_path / "gate"
    app = start(apps, {JOURNAL: "- plan\n"}, TINE_TEST_HELD_ASKED=f"TemplateNamed:{gate}")
    w = app.main
    choose(app, w, ".split .cm-content", "Make a template…", text="plan", at=(-0.4, 0.5))
    app.wait(lambda: w.js("!!document.querySelector('.dialog input')"), "the window")
    w.type("Early")
    w.press("Return", "Return")
    app.wait(lambda: asked(app) == 1, "the name is looked for")
    assert w.js(BUSY) is True
    if how == "type":
        w.press("ctrl+a")  # letters alone would be for the text behind the window (test_closing.py)
        w.type("Early bird")
        assert w.js(BUSY) is False, "the name that stands there now can be given at once"
        w.press("Return")
    else:
        w.click(".dialog button", text="Cancel") if how == "cancel" else w.press("Escape")
        app.wait(lambda: not w.js(DIALOG), "the window is closed")
    gate.touch()
    if how == "type":
        app.wait(lambda: "template:: Early bird\n" in app.read(JOURNAL), "the later name")
        assert app.read(JOURNAL).count("template::") == 1
    else:
        w.settle()
        still(app)
        assert app.read(JOURNAL) == "- plan\n"


@pytest.mark.parametrize("how", ["escape", "type"])
def test_a_column_keeps_its_name_when_the_new_one_is_taken_back(apps, tmp_path, how):
    gate = tmp_path / "gate"
    app = boot(apps, apps.graph({DAY: WORK}), TINE_TEST_HELD_ASKED=f'"early":{gate}')
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") > 0, "the table")
    of_column(w, "owner", "Rename the column")
    app.wait(lambda: "have it." in w.js(DIALOG), "how many they are")
    w.press("ctrl+a")
    w.type("early")
    w.press("Return", "Return")
    app.wait(lambda: asked(app) == 1, "the name is looked for")
    if how == "type":
        w.press("ctrl+a")
        w.type("lead")
        w.press("Return")
    else:
        w.press("Escape")
        app.wait(lambda: not w.js(DIALOG), "the window is closed")
    gate.touch()
    if how == "type":
        expect(app, lambda: app.read(DAY), WORK.replace("owner::", "lead::"), "the later name")
        app.wait(lambda: not w.js(DIALOG), "the window is closed")
    else:
        w.settle()
        still(app)
        assert app.read(DAY) == WORK


def test_another_window_takes_the_name_while_it_is_looked_for(apps, tmp_path):
    """the answer that comes knows nothing of it; the core does, says so, and writes nothing into the page of the other"""
    from test_kept_search import FILES, files, keep

    gate = tmp_path / "gate"
    app = boot(apps, apps.graph(FILES), TINE_TEST_HELD_ASKED=f"Meanwhile:{gate}")
    w = app.main
    other = second_window(app)
    other.press("ctrl+k")
    other.type("Garden")
    app.wait(lambda: "Garden" in other.js("document.querySelector('.picker [role=option]')?.innerText ?? ''"), "the page is found")
    other.press("Return")
    app.wait(lambda: "a pine" in rows(other), "the page")
    command(other, "Rename page")
    app.wait(lambda: "Rename Garden" in other.js(DIALOG), "what it asks")
    other.press("ctrl+a")
    other.type("Meanwhile")
    keep(app, "oak")
    w.click(".kept-search header button", text="Save as a page…")
    w.type("Meanwhile")
    w.press("Return")
    app.wait(lambda: asked(app) >= 1, "the name is looked for")
    other.press("Return")
    app.wait(lambda: app.read("pages/Meanwhile.md"), "the other window has it")
    gate.touch()
    app.wait(lambda: "There is a page Meanwhile already" in w.js(DIALOG) or notices(w), "he is told")
    picture(app, "name-taken-meanwhile")
    still(app, "pages/Meanwhile.md")
    assert files(app)["pages/Meanwhile.md"] == FILES["pages/Garden.md"]


def folder_form(app, w, entry):
    open_switcher(app, w)
    w.click(".picker [role=option]", text=entry)
    app.wait(lambda: w.js("!!document.querySelector('.graph-form [name=folder]')"), "the window")
    w.js(HOLDS)


def presses_held(app, w):
    w.js("(hold(), document.querySelector('.dialog .yes').click(), holdNoMore())")
    app.wait(lambda: w.js("held()") > 0, "the answer is there and held back")


def test_why_a_graph_cannot_be_opened_is_said_though_he_typed_on(apps, tmp_path):
    app = boot(apps, apps.graph({JOURNAL: "- here\n"}))
    w = app.main
    folder_form(app, w, "Open folder")
    set_input(w, ".graph-form [name=folder]", str(tmp_path / "nowhere"))
    presses_held(app, w)
    set_input(w, ".graph-form [name=folder]", str(tmp_path / "nowhere else"))
    assert w.js(BUSY) is True, "it is still being opened"
    w.js("release()")
    app.wait(lambda: w.js("document.querySelector('.graph-form [role=alert]').innerText.trim()"), "why not")
    picture(app, "graph-refused")
    assert w.js(BUSY) is False


def test_a_graph_opened_beside_closes_the_window_though_he_typed_on(apps, tmp_path):
    beta = make_graph(tmp_path, "Beta", {JOURNAL: "- beta day\n"})
    app = boot(apps, apps.graph({JOURNAL: "- here\n"}))
    w = app.main
    folder_form(app, w, "Open folder")
    set_input(w, ".graph-form [name=folder]", str(beta))
    w.click(".graph-form [type=checkbox]")
    presses_held(app, w)
    set_input(w, ".graph-form [name=folder]", str(beta) + "x")
    w.js("release()")
    app.wait(lambda: not w.js(DIALOG), "the window is closed")
    app.wait(lambda: any(has_row(one, "beta day") for one in app.windows() if one.page), "it is open beside")


def test_a_folder_chosen_counts_though_he_typed_a_name_meanwhile(apps):
    app = boot(apps, apps.graph({JOURNAL: "- here\n"}))
    w = app.main
    folder_form(app, w, "Create new graph")
    set_input(w, ".graph-form [name=folder]", "as before")
    before = len(app.windows())
    w.js("document.querySelector('.graph-form .folder button').click()")
    app.wait(lambda: len(app.windows()) > before, "the window of the system")
    set_input(w, ".graph-form [name=name]", "Typed")
    app.type("/")

    def chosen():
        if len(app.windows()) > before:
            app.press("Return")
            time.sleep(0.3)
        return len(app.windows()) == before

    app.wait(chosen, "the window of the system is closed")
    app.wait(lambda: w.js("document.querySelector('.graph-form [name=folder]').value").startswith("/"), "the folder he chose")


def test_the_look_before_stands_still_while_another_is_made(apps, tmp_path):
    gate = tmp_path / "gate"
    gate.touch()
    app = start(apps, {JOURNAL: "- first\n- Main **plan**\n"}, TINE_TEST_HELD_ASKED=f"Take:{gate}")
    w = app.main
    command(w, "Export this page")
    app.wait(lambda: "Main **plan**" in w.js(PREVIEW), "the look before")
    app.wait(lambda: "Still looking" not in w.js(DIALOG), "it is whole")
    gate.unlink()
    w.click("[role=dialog] .take-formats button", text="HTML")
    app.wait(lambda: asked(app) >= 2, "asked anew")
    assert "Still looking" not in w.js(DIALOG), "a line that comes and goes moves all below it"
    assert "Main **plan**" in w.js(PREVIEW)
    assert w.js("document.querySelector('[role=dialog] button.yes').getAttribute('aria-disabled')") == "true"
    gate.touch()
    app.wait(lambda: "<strong>plan</strong>" in w.js(PREVIEW), "the next")


def test_a_new_favourite_is_not_shown_as_missing_while_it_is_looked_for(apps, tmp_path):
    gate = tmp_path / "gate"
    gate.touch()
    one, two = ("6a3f0c1e-0001-4c2b-9d5a-7e10b2c4000" + n for n in "12")
    app = start(apps, {JOURNAL: f"- plan\n  id:: {one}\n- two of them\n  id:: {two}\n", "logseq/config.edn": f'{{:favorites ["{one}"]}}\n'}, TINE_TEST_HELD_ASKED=f"BlocksOf:{gate}")
    w = app.main
    shown = lambda: w.js("[...document.querySelectorAll('.favourites .place')].map((e) => [e.innerText.trim(), e.classList.contains('missing')])")
    expect(app, shown, [["plan", False]], "the first")
    gate.unlink()
    before = asked(app)
    in_text(w, "two of", at=(0, 0.5))
    command(w, "block favor")
    app.wait(lambda: asked(app) > before and len(shown()) == 2, "the second, whose words are looked for")
    assert [missing for _, missing in shown()] == [False, False]
    gate.touch()
    expect(app, shown, [["plan", False], ["two of them", False]], "both by their words")


def test_a_list_that_fails_says_so_and_can_be_tried_again(apps):
    app = start(apps, {JOURNAL: "- plan\n", "pages/A.md": "- x\n"}, TINE_TEST_FAULT_ASKED="Take", TINE_TEST_HELD_ASKED="Take:/")
    w = app.main
    command(w, "Export this page")
    app.wait(lambda: w.js("!!document.querySelector('.dialog .problem button')"), "that it failed")
    for times in (2, 3):
        w.click(".dialog .problem button", text="Try again")
        app.wait(lambda: asked(app) == times, "asked once more, by one request")
        app.wait(lambda: w.js("!!document.querySelector('.dialog .problem button')"), "it failed again")
    w.press("Escape")
    app.wait(lambda: not w.js(DIALOG), "the keys still reach it")
