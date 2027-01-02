"""How long a task has taken: behind its first line, the single spans, a wrong time put right (chapter 06, row 42)."""
import shutil
import time

import pytest

from test_composition import LANGS, accept, compose, engine, graph_words, keyboard
from test_dates import command
from test_slash import first
from tinekit import *

pytestmark = pytest.mark.needs("window")

DONE = """- top
- DONE paint the fence
  :LOGBOOK:
  CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 23:35:05] =>  09:05:00
  CLOCK: [2026-07-06 Mon 09:00:00]--[2026-07-06 Mon 09:10:00] =>  00:10:00
  :END:
- two
"""
WORDS = "[...document.querySelectorAll('.worked')].map(e => e.textContent)"
VALUES = "[...document.querySelectorAll('.spans input')].map(i => i.value)"
HEIGHTS = "[...document.querySelectorAll('.cm-line')].map(l => l.getBoundingClientRect().height)"


def said(app, w, words):
    expect(app, lambda: w.js(WORDS), words, "the time spent")


def test_a_wrong_time_is_put_right_and_undo(apps):
    app = start(apps, DONE)
    w = app.main
    said(app, w, ["9 h 15 min"])
    heights = w.js(HEIGHTS)
    assert max(heights) - min(heights) < 2, "no row is higher for it; the box of a task takes one point"
    end_of(w, "top")
    w.click(".worked")
    expect(app, lambda: w.js(VALUES), ["2026-07-07 14:30:05", "2026-07-07 23:35:05", "2026-07-06 09:00:00", "2026-07-06 09:10:00"], "each span")
    w.press("Tab")
    w.press("ctrl+a")
    w.type("2026-07-07 14:00")
    expect(app, lambda: w.js("document.querySelectorAll('.spans [aria-invalid=true]').length"), 1, "no end before the start")
    w.press("ctrl+a")
    w.type("2026-07-07 15:00:05")
    w.press("Return")
    app.wait(lambda: "CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:00:05] =>  00:30:00\n" in app.read(JOURNAL), "the duration follows")
    app.wait(lambda: "40 min" in w.js("document.querySelector('.spans h2').textContent"), "all together")
    w.press("Escape")
    said(app, w, ["40 min"])
    w.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == DONE, "one Undo")
    said(app, w, ["9 h 15 min"])


def test_by_command_and_none_for_a_block_without_hours(apps):
    app = start(apps, DONE)
    w = app.main
    end_of(w, "paint the fence")
    command(app, w, "Show the time spent on the task")
    app.wait(lambda: len(w.js(VALUES)) == 4, "the spans")
    w.press("Escape")
    app.wait(lambda: not w.js(VALUES), "closed")
    w.type("!")
    app.wait(lambda: "- DONE paint the fence!\n" in app.read(JOURNAL), "the cursor is where it was")


@pytest.mark.skipif(shutil.which("ibus") is None, reason="needs ibus; `bin/beside` runs it where that is")
@pytest.mark.parametrize("lang", list(LANGS)[:1])
def test_a_word_composed_beside_the_time_that_runs(apps, lang):
    """over a change of minute; and the keys at the end of the line"""
    now = time.localtime(time.time() - 45)
    app = keyboard(apps, {JOURNAL: f"- above\n- DOING trip to\n  :LOGBOOK:\n  CLOCK: [{time.strftime('%Y-%m-%d %a %H:%M:%S', now)}]\n  :END:\n- below\n"})
    w = app.main
    said(app, w, ["0 min"])
    end_of(w, "trip to")
    app.press("space")
    compose(app, lang, w)
    app.wait(lambda: w.js(WORDS) == ["1 min"], "it counts on while a word is composed", 40)
    assert LANGS[lang]["seen"] in "".join(rows(w)), "the word is still being composed"
    accept(app, lang)
    line = f"DOING trip to {LANGS[lang]['word']}"
    app.wait(lambda: line in graph_words(app), "the word is whole")
    engine(app, "xkb:us::eng")
    app.press("Home", "End")
    app.type("a")
    app.press("Left", "Right")
    app.type("b")
    app.press("BackSpace")
    app.type("c")
    app.wait(lambda: line + "ac" in graph_words(app), "beside it the keys do what they always do")
    app.press("Right")
    app.type("x")
    app.wait(lambda: "xbelow" in graph_words(app), "one step to the next row")


def test_what_was_typed_for_it_does_not_stay(apps):
    app = start(apps, DONE)
    end_of(app.main, "paint the fence")
    app.type(" /time spent")
    app.main.settle()  # the list is another with each letter, and Enter takes only what was seen
    first(app, ["*Show the time spent on the task"])
    app.press("Return")
    app.wait(lambda: len(app.main.js(VALUES)) == 4, "the spans")
    app.press("Escape")
    app.wait(lambda: app.read(JOURNAL).replace("fence \n", "fence\n") == DONE, "the text is as before, but for the blank he typed")


def test_a_span_left_open_does_not_count_until_it_has_an_end(apps):
    app = start(apps, """- top
- DONE paint the fence
  :LOGBOOK:
  CLOCK: [2026-07-07 Tue 14:30:05]
  CLOCK: [2026-07-06 Mon 09:00:00]--[2026-07-06 Mon 09:10:00] =>  00:10:00
  :END:
""")
    w = app.main
    said(app, w, ["10 min"])
    end_of(w, "top")
    w.click(".worked")
    expect(app, lambda: w.js(VALUES), ["2026-07-07 14:30:05", "", "2026-07-06 09:00:00", "2026-07-06 09:10:00"], "one has no end")
    w.press("Tab")
    w.type("2026-07-07 15:00:05")
    w.press("Return")
    app.wait(lambda: "CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:00:05] =>  00:30:00\n" in app.read(JOURNAL), "it has one now")
    said(app, w, ["40 min"])
