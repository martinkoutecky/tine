"""What stands behind the first line of a row (how many places refer to it, the time spent, a date, how many a fold hides) stands beside
whatever draws that line: words, or a table, a formula, a query in their place (16, W9)."""
import os, pathlib, time

import pytest

from test_dates import command
from tinekit import *

pytestmark = pytest.mark.needs("window")

IDS = [f"{n}0f5e0c1-1111-4222-8333-444455556666" for n in "123456789a"]
FOLD = "  collapsed:: true\n"
# by what draws the first line: the block's text, and how many blocks lie under it
KINDS = {
    "table": ("| plan | cost |\n  |---|--:|\n  | walls | 12 |\n", "\t- b\n\t\t- c\n", "2"),
    "formula": ("$$\n  a + b\n  $$\n", "\t- d\n", "1"),
    "code": ("```js\n  let a = 1;\n  ```\n", "\t- e\n", "1"),
    "query": ("{{query (todo TODO)}}\n", "\t- own\n\t- two\n", "2"),
    "picture": ("![wall](../assets/wall.png)\n", "\t- f\n", "1"),
    "heading": ("## head\n", "\t- g\n", "1"),
    "drawing": ("[[draws/plan.excalidraw]]\n", "\t- h\n", "1"),
    "quote": ("> said\n  > more\n", "\t- i\n", "1"),
    "words": ("many words that go on and on " * 12 + "\n", "\t- j\n", "1"),
}
ID = dict(zip(KINDS, IDS))
PAGE = "- top\n" + "".join(f"- {text}  id:: {ID[kind]}\n{FOLD}{under}" for kind, (text, under, _) in KINDS.items()) + "- end\n"
REFERS = {"pages/Refs.md": "".join(f"- see (({i}))\n" for i in ID.values()) + f"- again (({ID['table']}))\n"}
# of each row what stands behind it, and whether that is in the row; beside a box at its first line, and not on it
SEEN = """(name => [...document.querySelectorAll('.cm-content ' + name)].filter(c => c.offsetWidth).map(c => {
  const row = c.closest('.row'), r = row.getBoundingClientRect(), n = c.getBoundingClientRect(), held = row.matches('.cm-line') ? null : row.firstElementChild.getBoundingClientRect();
  const isIn = n.left >= r.left && n.right <= r.right && n.top >= r.top && n.bottom <= r.bottom && (!held || n.top < r.top + 50);
  return [c.dataset.number ?? c.textContent, isIn && (!held || n.left >= held.right - 1)]; }))"""


def seen(w, name):
    return w.js(f"{SEEN}('{name}')")


def stands(app, w, name, wanted, what):
    expect(app, lambda: seen(w, name), [[n, True] for n in wanted], what)


@pytest.mark.parametrize("look", ["light", "dark"])
def test_beside_every_kind_of_box(apps, look):
    app = start(apps, {JOURNAL: PAGE, **REFERS})
    w = app.main
    stands(app, w, ".slot.referred .count", ["2"] + ["1"] * (len(KINDS) - 1), "how many refer to it")
    stands(app, w, ".hidden-count", [n for _, _, n in KINDS.values()], "how many are folded away")
    if folder := os.environ.get("PICTURES"):
        if look == "dark":
            command(app, w, "Light or dark")
        time.sleep(1)
        app.picture(pathlib.Path(folder, f"behind-{look}.png"))


def test_it_is_pressed_and_stays_while_one_writes(apps):
    app = start(apps, {JOURNAL: PAGE, **REFERS})
    w = app.main
    stands(app, w, ".slot.referred .count", ["2"] + ["1"] * (len(KINDS) - 1), "the numbers")
    w.js("(window.__first = document.querySelector('.row.table .count'), true)")
    w.click(".row.table .count")
    app.wait(lambda: len(w.js("[...document.querySelectorAll('.places .place')]")) == 2, "what refers to the table")
    assert w.js("document.querySelectorAll('.row.table').length") == 1, "the cursor has not gone into it"
    w.press("Escape")
    # a press on how many are folded is one on the row
    w.click(".row.table .hidden-count")
    app.wait(lambda: not w.js("document.querySelectorAll('.row.table').length"), "its text")
    stands(app, w, ".slot.referred .count", ["2"] + ["1"] * (len(KINDS) - 1), "behind the first line of the text")
    assert w.js("document.querySelector('.cm-line .count') === window.__first"), "it was not drawn anew"
    w.press("End", "Left", "Left")
    w.type("!")
    app.wait(lambda: "cost!" in app.read(JOURNAL) or "!" in app.read(JOURNAL).split("\n")[0], "written in the table")
    assert seen(w, ".slot.referred .count")[0] == ["2", True]
    w.press("Escape", "Escape")
    stands(app, w, ".row.table .slot.referred .count", ["2"], "and beside the table again")
    write(app.graph, "pages/Refs.md", "- nothing\n")
    stands(app, w, ".slot.referred .count", [], "none refers to them")
    write(app.graph, "pages/Refs.md", f"- (({ID['formula']}))\n")
    stands(app, w, ".row.typeset .count", ["1"], "the formula")


def test_dates_and_hours_beside_a_table_and_a_formula(apps):
    date = "  SCHEDULED: <2026-12-31 Thu>\n"
    app = start(apps, f"- top\n- | a | b |\n  |---|---|\n  | 1 | 2 |\n{date}- $$\n  a + b\n  $$\n{date}- TODO plain\n{date}- end\n")
    w = app.main
    expect(app, lambda: seen(w, ".date-chip")[:3], [["2026-12-31 Thu", True]] * 3, "each date is seen, and again under the page")
    w.click(".row.table .date-chip")
    app.wait(lambda: w.js("document.querySelectorAll('.layer, .calendar').length"), "it is changed there")
