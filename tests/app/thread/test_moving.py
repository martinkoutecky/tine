"""Blocks moved up and down by key: every press counts, once, and the cursor goes along (chapter 02)."""
import struct, zlib

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
LATE = pytest.mark.parametrize("delay", ["0", "300"])
UP, DOWN = "alt+shift+Up", "alt+shift+Down"


@LATE
def test_every_press_right_after_typing(apps, delay):
    app = start(apps, "- one\n- two\n- three\n- four\n- five\n", answer_ms=delay)
    in_text(app, "one", at=(1, 0.5))
    app.press("End", "Left")
    app.type("ab")
    app.press(DOWN, DOWN, DOWN)
    app.type("c")
    app.press(UP)
    app.type("d")
    wanted = ["two", "three", "onabcde", "four", "five"]
    shows(app, app.main, wanted)
    has(app, wanted)
    still(app)
    assert rows(app.main) == wanted == outline(app.read(JOURNAL))
    app.press("ctrl+z")  # one press, one step: d; then the move up
    app.press("ctrl+z")
    has(app, ["two", "three", "four", "onabce", "five"])


@LATE
def test_a_new_block_moves_with_what_is_under_the_other(apps, delay):
    app = start(apps, "- one\n- two\n\t- child\n- three\n", answer_ms=delay)
    end_of(app.main, "one")
    app.press("Return")
    app.type("new")
    app.press(DOWN, DOWN, UP)
    app.type("er")
    has(app, ["one", "two", "  child", "newer", "three"])


@LATE
@pytest.mark.needs("journal days")
def test_from_day_to_day_and_back(apps, delay):
    """quickly: the keys behind the one that crosses wait for the core's answer (W6)"""
    app = start(apps, {JOURNAL: "- a\n- goat\n- z\n", YESTERDAY: "- p\n- q\n- r\n"}, answer_ms=delay)
    app.wait(lambda: "r" in rows(app.main), "yesterday is shown")
    in_text(app, "goat", at=(1, 0.5))
    app.press("End", "Left")
    app.press(DOWN, DOWN, DOWN, DOWN)
    app.type("XY")
    wanted = ["a", "z", "p", "q", "goaXYt", "r"]
    has(app, wanted[2:], YESTERDAY), has(app, wanted[:2])
    assert [r for r in rows(app.main) if r in wanted] == wanted and sum("oa" in r for r in rows(app.main)) == 1, rows(app.main)
    app.press(UP, UP, UP, UP)
    app.type("Z")
    has(app, ["a", "goaXYZt", "z"]), has(app, ["p", "q", "r"], YESTERDAY)
    assert sum("oa" in r for r in rows(app.main)) == 1, rows(app.main)


@LATE
@pytest.mark.needs("journal days")
def test_chosen_blocks_from_day_to_day(apps, delay):
    app = start(apps, {JOURNAL: "- a\n- goat\n- z\n", YESTERDAY: "- p\n- q\n- r\n"}, answer_ms=delay)
    app.wait(lambda: "r" in rows(app.main), "yesterday is shown")
    in_text(app, "goat")
    app.press("Escape", DOWN, DOWN, DOWN)
    has(app, ["p", "goat", "q", "r"], YESTERDAY), has(app, ["a", "z"])
    app.press(UP, UP)
    has(app, ["a", "z", "goat"]), has(app, ["p", "q", "r"], YESTERDAY)


@LATE
def test_letters_right_behind_undo(apps, delay):
    """they wait for the core as well, and come to stand on what it has answered"""
    app = start(apps, "- one\n- two\n- three\n", answer_ms=delay)
    end_of(app.main, "one")
    app.type("ab")
    app.press("ctrl+z")
    app.type("xy")
    app.press(DOWN)
    has(app, ["two", "onexy", "three"])
    shows(app, app.main, ["two", "onexy", "three"])


@LATE
def test_all_chosen_blocks_are_chosen_again_after_undo(apps, delay):
    """what is done next is done to all of them (C14)"""
    app = start(apps, "- first\n- one\n- two\n- three\n- last\n", answer_ms=delay)
    in_text(app, "one")
    app.press("Escape", "shift+Down", "shift+Down", "BackSpace")
    shows(app, app.main, ["first", "last"])
    app.press("ctrl+z")
    shows(app, app.main, ["first", "one", "two", "three", "last"])
    app.press("Tab")
    has(app, ["first", "  one", "  two", "  three", "last"])


@LATE
def test_letters_behind_the_undo_of_a_move(apps, delay):
    """the cursor is part of the act: Undo puts it back into the block, and no letter is lost (C14; fault 3 of the trial)"""
    app = start(apps, "- one\n- two\n- three\n", answer_ms=delay)
    in_text(app, "one", at=(1, 0.5))
    app.press("End", "Left")
    app.press(DOWN)
    app.press("ctrl+z")
    app.type("xy")
    has(app, ["onxye", "two", "three"])
    shows(app, app.main, ["onxye", "two", "three"])


CURSOR = """(() => { const s = getSelection(), r = document.createRange(); r.setStart(s.focusNode, s.focusOffset);
  const { x, y, height } = r.getBoundingClientRect(); if (height) return [x, y, height, innerHeight];
  const line = s.focusNode, box = line.getBoundingClientRect(), { paddingLeft, paddingTop, lineHeight } = getComputedStyle(line); // without letters
  return [box.left + parseFloat(paddingLeft), box.top + parseFloat(paddingTop) + parseFloat(lineHeight) / 2 - 8, 16, innerHeight]; })()"""


def cursor_is_painted(app, window=None):
    """is there an upright stroke on the screen where the page says the cursor is? (it blinks)"""
    window = window or app.main
    x, y, height, inner = window.js(CURSOR)
    left, top, _, outer = app.screen.geometry(window.xid)
    path = app.graph.parent / "cursor.png"
    app.picture(path)
    png = path.read_bytes()
    width = struct.unpack(">I", png[16:20])[0]
    at, data = 8, b""
    while at < len(png):
        size, kind = struct.unpack(">I4s", png[at:at + 8])
        data += png[at + 8:at + 8 + size] if kind == b"IDAT" else b""
        at += 12 + size
    lines, step = zlib.decompress(data), 1 + 3 * width  # as x11.py writes it: no filter, three bytes a pixel
    column = lambda c: [lines[row * step + 1 + 3 * c] for row in range(round(top + outer - inner + y) + 2, round(top + outer - inner + y + height) - 2)]
    return any(max(column(round(left + x) + d)) < 100 for d in (-1, 0, 1))


@pytest.mark.needs("journal days")
def test_the_cursor_is_painted_where_it_is(apps):
    app = start(apps, {JOURNAL: "- top\n- goat\n- z\n", YESTERDAY: "- p\n"})
    in_text(app, "goat", at=(1, 0.5))
    app.press("End", "Left", "Left")
    app.wait(lambda: cursor_is_painted(app), "it is painted at first")
    for key, today in [("Tab", ["top", "  goat", "z"]), ("shift+Tab", ["top", "goat", "z"]), (UP, ["goat", "top", "z"]),
                       (DOWN, ["top", "goat", "z"]), (DOWN, ["top", "z", "goat"]), (DOWN, ["top", "z"]), (UP, ["top", "z", "goat"])]:
        app.press(key)
        has(app, today)
        app.wait(lambda: cursor_is_painted(app), f"after {key} it is painted in its row", 3)
    app.type("!")
    has(app, ["top", "z", "go!at"])


def test_the_cursor_on_a_page_without_blocks_is_painted_beside_the_bullet(apps):
    app = start(apps, "- one\n")
    app.press("ctrl+k")
    app.type("New one")
    app.press("Return")
    app.wait(lambda: app.main.js("document.querySelector('.row.Empty') !== null"), "the new page")
    app.settle()
    app.wait(lambda: cursor_is_painted(app), "behind the bullet", 3)
