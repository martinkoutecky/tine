"""What stands under a block, as a grid (chapter 09): its blocks are rows, those under them cells, each with all under it."""
import pytest

from test_queries import picture
from test_where import command
from tinekit import *

pytestmark = pytest.mark.needs("window")
GRID, TABLE, OUTLINE = (f"Show children as {one}" for one in ("grid", "table", "outline"))
UNDER = "\t-\n\t\t- bread\n\t\t- milk\n\t\t- tea\n\t-\n\t\t- rye\n\t\t- oats\n\t-\n\t\t- salt\n\t\t- oil\n\t\t- wine\n"
VIEW = "  tine.view:: grid\n"
PLAN = f"- plan\n{VIEW}{UNDER}- after\n"
SHOWN = [["bread", "milk", "tea"], ["rye", "oats"], ["salt", "oil", "wine"]]
#: the words of a cell, without the elements that only the editor or only the picture has
CELLS = """[...document.querySelectorAll('.grid-row')].map(row => [...row.querySelectorAll(':scope > .grid-cell')].map(cell =>
    [...cell.querySelectorAll('.cm-line')].map(line => line.innerText.replace(/[\\u200b\\n]/g, '').trim()).join('/')))"""
#: where he writes: the words of the cell, and whether it is chosen as a whole
HERE = """(() => { const cell = document.activeElement.closest('.grid-cell');
    return cell && [[...cell.querySelectorAll('.cm-line')].map(l => l.innerText.replace(/[\\u200b\\n]/g, '').trim()).join('/'), cell.matches('.chosen')]; })()"""
#: cells that have an editor
AWAKE = "document.querySelectorAll('.grid-cell .cm-content[contenteditable=true]').length"


def is_grid(app, w, wanted=SHOWN):
    expect(app, lambda: w.js(CELLS), wanted, "the grid")


def is_in(app, w, words, chosen=False):
    expect(app, lambda: w.js(HERE), [words, chosen], "the cell where he is")


def says(app, text):
    expect(app, lambda: app.read(JOURNAL), text, "the file")


def begin(apps, text=PLAN, shown=SHOWN, **more):
    app = boot(apps, apps.graph({JOURNAL: text, **more}))
    is_grid(app, app.main, shown)
    return app, app.main


def into(w, words, **how):
    w.click(".grid-cell", text=words, **how)


def test_as_a_grid_and_back(apps):
    app = start(apps, {JOURNAL: f"- plan\n{UNDER}- after\n"})
    w = app.main
    end_of(w, "plan")
    command(app, w, "as a grid", GRID)
    is_grid(app, w)
    says(app, PLAN)
    picture(app, "grid")
    assert own_rows(w)[-1] == "after"
    command(app, w, "as outline", OUTLINE)
    is_grid(app, w, [])
    says(app, f"- plan\n{UNDER}- after\n")
    w.press("ctrl+z")
    is_grid(app, w)
    command(app, w, "as a table", TABLE)
    is_grid(app, w, [])
    w.press("ctrl+z")
    is_grid(app, w)


def test_a_block_with_a_query_shows_it_again_afterwards(apps):
    asks = "{{query (task TODO)}}"
    app = start(apps, {JOURNAL: f"- {asks}\n\t-\n\t\t- TODO bread\n- after\n"})
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.query')"), "the answer")
    end_of(w, "after", ["ctrl+Home"])
    command(app, w, "as a grid", GRID)
    app.wait(lambda: w.js("document.querySelectorAll('.grid-row').length") == 1, "the grid")
    says(app, f"- {asks}\n{VIEW}\t-\n\t\t- TODO bread\n- after\n")
    command(app, w, "as outline", OUTLINE)
    is_grid(app, w, [])
    app.wait(lambda: w.js("!!document.querySelector('.query')"), "the answer again")
    says(app, f"- {asks}\n\t-\n\t\t- TODO bread\n- after\n")


def test_who_presses_a_cell_writes_there(apps):
    app, w = begin(apps)
    assert w.js(AWAKE) == 0, "nobody is there"
    into(w, "milk", at=(0.9, 0.5))
    w.press("End")
    w.type(" and honey")
    is_in(app, w, "milk and honey")
    says(app, PLAN.replace("milk", "milk and honey"))
    w.press("Return")
    w.type("sweet")
    w.press("Tab")
    is_in(app, w, "milk and honey/sweet")
    says(app, PLAN.replace("milk", "milk and honey\n\t\t\t- sweet"))
    into(w, "rye")
    is_in(app, w, "rye")
    app.wait(lambda: w.js(AWAKE) <= 1, "only one has an editor")
    is_grid(app, w, [["bread", "milk and honey/sweet", "tea"], *SHOWN[1:]])


def test_what_is_pressed_in_a_picture_answers(apps):
    """the very press that leads in is for what stands there: a link, the box of a task"""
    text = f"- plan\n{VIEW}\t-\n\t\t- see [[Ferry]]\n\t\t- TODO call\n- after\n"
    app, w = begin(apps, text, [["see Ferry", "TODO call"]], **{"pages/Ferry.md": "- at noon\n"})
    w.click(".grid-cell .tick")
    app.wait(lambda: "DONE call" in app.read(JOURNAL), "the task is done")
    w.click(".cm-line", text="after")
    app.wait(lambda: w.js(AWAKE) == 0, "all are at rest")
    w.click(".grid-cell [data-to]", text="Ferry")
    app.wait(lambda: any("at noon" in row for row in own_rows(w)), "the page of the link")


def test_from_cell_to_cell_by_keys(apps):
    app, w = begin(apps)
    end_of(w, "plan", ["Down"])
    is_in(app, w, "bread")
    w.type("x")
    w.press("Tab")
    is_in(app, w, "milk")
    w.type("y")
    w.press("Tab", "Tab")
    is_in(app, w, "rye")
    w.press("shift+Tab")
    is_in(app, w, "tea")
    w.press("Down")
    is_in(app, w, "oats")
    w.press("Down")
    is_in(app, w, "oil")
    w.press("Home", "Left")
    is_in(app, w, "salt")
    w.type("z")
    w.press("End", "Right", "Right", "Right", "Right", "Right")
    is_in(app, w, "wine")
    w.press("Down")
    w.type("!")
    says(app, PLAN.replace("bread", "xbread").replace("milk", "milky").replace("salt", "saltz").replace("- after", "- !after"))
    w.press("Up")
    is_in(app, w, "wine")
    into(w, "xbread")
    w.press("Up")
    w.type("?")
    app.wait(lambda: app.read(JOURNAL).startswith("- plan?"), "over the edge to the block itself")


def test_keys_pressed_at_once_all_arrive(apps):
    app, w = begin(apps)
    into(w, "bread")
    w.press("End")
    w.type("1\t2\t3\t4")
    says(app, PLAN.replace("bread", "bread1").replace("milk", "milk2").replace("tea", "tea3").replace("rye", "rye4"))


def test_escape_one_level_at_a_time(apps):
    app, w = begin(apps)
    into(w, "oats")
    w.press("Escape")
    is_in(app, w, "oats", True)
    picture(app, "chosen")
    w.press("Left")
    is_in(app, w, "rye", True)
    w.press("Down", "Right")
    is_in(app, w, "oil", True)
    w.press("Return")
    w.type("s")
    is_in(app, w, "oils")
    w.press("Escape")
    w.type("new")
    is_in(app, w, "new")
    says(app, PLAN.replace("oil", "new"))
    w.press("Escape", "Escape")
    w.type("!")
    says(app, PLAN.replace("oil", "new").replace("plan", "plan!"))


def test_a_row_has_words_of_its_own(apps):
    text = f"- plan\n{VIEW}\t- Monday\n\t\t- bread\n\t- Tuesday\n\t\t- rye\n\t\t\t- dark\n- after\n"
    app, w = begin(apps, text, [["Monday", "bread"], ["Tuesday", "rye/dark"]])
    picture(app, "worded")
    into(w, "Tuesday")
    w.press("End", "Delete")
    w.type("s")
    w.press("Right")
    is_in(app, w, "rye/dark")
    says(app, text.replace("Tuesday", "Tuesdays"))


def test_another_program_changes_a_cell(apps):
    app, w = begin(apps)
    write(app.graph, JOURNAL, PLAN.replace("oats", "barley").replace("\t\t- salt\n", "\t\t- pepper\n\t\t- salt\n"))
    is_grid(app, w, [SHOWN[0], ["rye", "barley"], ["pepper", "salt", "oil", "wine"]])


def test_folded_it_shows_nothing(apps):
    app, w = begin(apps)
    end_of(w, "plan", ["ctrl+Up"])
    is_grid(app, w, [])
    w.press("ctrl+Down")
    is_grid(app, w)


def test_a_picture_looks_as_its_editor(apps):
    """nothing moves when one goes in"""
    cells = ["plain words that are long enough to be broken into several lines in a narrow cell", "**bold** and *italic* and `code`",
             "a link [[Ferry]] and #tag", "TODO a task", "with children\n\t\t\t- child **one**\n\t\t\t- child two"]
    app = boot(apps, apps.graph({JOURNAL: f"- plan\n{VIEW}\t-\n" + "".join(f"\t\t- {one}\n" for one in cells) + "- after\n"}))
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.grid-cell .cm-line').length") >= 7, "the grid")
    boxes = """[...document.querySelectorAll('.grid-cell')].map(cell => [cell, ...cell.querySelectorAll('.cm-line')].map(e => {
        const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round); }))"""
    rests = w.js(boxes)
    w.click(".grid-cell", nth=1)
    app.wait(lambda: w.js(AWAKE) >= 1, "an editor")
    now = w.js(boxes)
    assert now[0] == rests[0] and now[2:] == rests[2:], "the others stand still"
    assert now[1][0] == rests[1][0], "the cell is as large as it was"


def test_a_command_from_the_list_leaves_him_in_his_cell(apps):
    app, w = begin(apps)
    into(w, "oats")
    command(app, w, "change the task", "Change the task's state")
    app.wait(lambda: "LATER oats" in app.read(JOURNAL), "a task")
    w.press("End")
    w.type("!")
    says(app, PLAN.replace("oats", "LATER oats!"))


def test_without_any_cell_the_rest_of_the_page_is_there(apps):
    app, w = begin(apps, f"- plan\n{VIEW}- after\n- more\n", [])
    expect(app, lambda: own_rows(w), ["plan", "after", "more"], "the rows")
    picture(app, "empty")


def test_a_word_composed_in_a_cell(apps):
    """by a real input method, behind the words of a cell, and in the text after it"""
    from test_composition import LANGS, accept, compose, engine, keyboard

    for lang in LANGS:
        app, word, text = keyboard(apps, {JOURNAL: PLAN}), LANGS[lang]["word"], PLAN
        w = app.main
        is_grid(app, w)
        for where, was in ((".grid-cell", "oats"), (".cm-line", "after")):
            w.click(where, text=was)
            w.press("End")
            compose(app, lang, w)
            accept(app, lang)
            engine(app, "xkb:us::eng")
            text = text.replace(was, was + word)
            expect(app, lambda: app.read(JOURNAL).replace(f"{word} ", word), text, "the file")
