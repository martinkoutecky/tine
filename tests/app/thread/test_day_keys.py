"""An ordinary day by the keys as one presses them: where each of them goes."""
import time

import pytest

from test_carrying import path
from test_cells import WORK, begin, column, says, select
from test_columns import rename
from test_queries import picture
from tinekit import *

pytestmark = pytest.mark.needs("window")


TOP = "document.querySelector('.column .cm-scroller').scrollTop"


@pytest.mark.parametrize("first", [["t"], ["Return", "t"]], ids=["T", "Enter T"])
def test_t_and_enter_in_the_calendar_of_a_cell(apps, first):
    """the other day is in the month of today"""
    other = TODAY.replace(day=20 if TODAY.day < 15 else 5)
    page = f"- TODO a\n  SCHEDULED: <{other:%Y-%m-%d %a}>\n  kind:: x\n- TODO b\n  kind:: x\n"
    app = start(apps, {JOURNAL: "- table\n\t- {{query (property :kind \"x\")}}\n\t  tine.view:: table\n", "pages/Work.md": page})
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") == 2, "the table")
    row = 1 + w.js("[...document.querySelectorAll('.answer-table tbody tr')].findIndex((r) => /[0-9]/.test(r.textContent))")
    select(app, w, row, column(w, "Scheduled"))
    for key in first:
        w.press(key)
        time.sleep(0.5)
    w.press("Return")
    expect(app, lambda: app.read("pages/Work.md"), page.replace(f"{other:%Y-%m-%d %a}", f"{TODAY:%Y-%m-%d %a}"), "today")


@pytest.mark.parametrize("long", [3, 70], ids=["what goes is on the screen", "is further down today"])
def test_undo_of_what_was_fetched_leaves_today_in_sight(apps, long):
    """two days change, and he sees one of them: he is told of the other, and not led there"""
    app = start(apps, {JOURNAL: "".join(f"- of today {n}\n" for n in range(long)), path(-1): "".join(f"- of yesterday {n}\n" for n in range(70)) + "- TODO dig\n"})
    w = app.main
    w.wheel(-80, ".split .column")
    app.wait(lambda: w.js(TOP) == 0, "the top of today")
    w.js("[...document.querySelectorAll('.column .title .offer')][0].setAttribute('id', 'fetches')")
    w.click("#fetches")
    app.wait(lambda: "TODO dig" in app.read(JOURNAL), "it came")
    app.settle()
    w.press("ctrl+z")
    app.wait(lambda: "TODO dig" in app.read(path(-1)) and "dig" not in app.read(JOURNAL), "it is back")
    app.settle()
    time.sleep(0.3)
    picture(app, f"undone-{long}")
    assert w.js(TOP) < 100
    assert any("out of sight" in n for n in notices(w)), notices(w)


def test_a_split_without_room_says_why(apps):
    app = start(apps, "- one\n")
    w = app.main
    app.screen.place(w.xid, 0, 0, 640, 900)
    app.wait(lambda: w.js("innerWidth") <= 660, "it is narrow")
    end_of(w, "one")
    w.press("ctrl+backslash")
    app.wait(lambda: any("too narrow" in n for n in notices(w)), "why not")
    picture(app, "no-room")
    app.press("F6")
    assert w.js("document.querySelectorAll('.split').length") == 1


def test_after_a_column_is_renamed_he_writes_where_he_wrote(apps):
    app, w = begin(apps)
    end_of(w, "after")
    w.type(" one")
    rename(app, w, "owner", "lead")
    w.type(" two")
    wanted = (("after", "after one two"), ("owner:: Ivo", "lead:: Ivo"), ("owner:: Ada", "lead:: Ada"), ("owner:: Eva", "lead:: Eva"))
    says(app, *wanted)
    w.press("ctrl+z")
    says(app, ("after", "after one"), *wanted[1:])


def test_what_he_types_behind_the_new_name_is_no_part_of_it(apps, tmp_path):
    """before it is done the core is asked who has the name already, and that takes as long as it takes"""
    gate = tmp_path / "gate"
    app = boot(apps, apps.graph({JOURNAL: WORK}), TINE_TEST_HELD_ASKED=f'"lead":{gate}')
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") > 0, "the table")
    end_of(w, "after")
    w.type(" one")
    rename(app, w, "owner", "lead")
    w.type(" two")
    time.sleep(1)
    assert "owner:: Ivo" in app.read(JOURNAL), "it is still asked"
    gate.write_text("")
    says(app, ("after", "after one two"), ("owner:: Ivo", "lead:: Ivo"), ("owner:: Ada", "lead:: Ada"), ("owner:: Eva", "lead:: Eva"))


@pytest.mark.parametrize("way", ["Rename", "Escape", "row", "New column", "button"])
def test_what_opens_over_a_table_gives_the_keys_back(apps, way):
    app, w = begin(apps)
    end_of(w, "after")
    w.type(" one")
    if way == "row":
        w.click(".answer-table tbody tr:nth-child(2) td:nth-child(1)", button=3)
    elif way == "New column":
        w.click(".answer-table button", text="New column")
    elif way == "button":
        w.js("document.querySelectorAll('.answer-table thead th button.icon')[3]?.setAttribute('id', 'opens')")
        w.click(".answer-table thead th:last-child button:last-child")
    else:
        w.click(".answer-table th", text="owner", button=3)
    if way == "Rename":
        w.click("[role^=menuitem]", text="Rename the column")
    app.wait(lambda: w.js("document.querySelector('.layer') !== null"), "it is open")
    w.press("Escape")
    w.type(" two")
    says(app, ("after", "after one two"))


def test_a_chosen_cell_is_chosen_still(apps):
    app, w = begin(apps)
    owner = column(w, "owner")
    select(app, w, 2, owner)
    w.click(".answer-table th", text="State", button=3)
    app.wait(lambda: w.js("document.querySelector('.layer') !== null"), "the menu")
    w.press("Escape")
    w.type("Oto")
    w.press("Return")
    says(app, ("Ada", "Oto"))
