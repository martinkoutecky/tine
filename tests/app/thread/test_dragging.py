"""Blocks dragged by the bullet (chapter 02): a line shows where they will come, and there they come."""
import contextlib
import json
import time

import pytest
from test_journal import path, top_of
from test_zoom import bullet
from tinekit import *

A = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001"
STEP = 1.875  # a level, in letters


def place(window, words, ems=-0.75, high=0.5, nth=0):
    """on the screen: beside the beginning of these words (their bullet is about 0.8 em before them), at that part of the line's height"""
    x, y, size = window.app.wait(lambda: window.js(f"""(() => {{
      const l = [...document.querySelectorAll('.cm-line')].filter(l => l.innerText.includes({json.dumps(words)}))[{nth}];
      if (!l) return null;
      const all = document.createTreeWalker(l, NodeFilter.SHOW_TEXT);
      for (let n; (n = all.nextNode());) {{
        const at = n.data.indexOf({json.dumps(words)});
        if (at < 0) continue;
        const r = document.createRange(); r.setStart(n, at); r.setEnd(n, at + 1);
        const box = r.getBoundingClientRect();
        return [box.left, box.top + box.height * {high}, parseFloat(getComputedStyle(l).fontSize)];
      }}
      return null; }})()"""), f"{words} is seen")
    left, top, wide, high = window.screen.geometry(window.xid)
    inner_width, inner_height = window.js("[innerWidth, innerHeight]")
    scale = wide / inner_width
    return left + (x + ems * size) * scale, top + high - (inner_height - y) * scale


def line(window):
    """where it says the blocks will come: how deep, and how it looks; None: nowhere"""
    return window.js("""(() => { const l = document.querySelector('.drop-line');
      if (!l || l.hidden) return null;
      const row = document.querySelector('.cm-line.row'), size = parseFloat(getComputedStyle(row).fontSize);
      return [Math.round((l.getBoundingClientRect().left - row.getBoundingClientRect().left) / size / 1.875 - 0.2), l.classList.contains('reference')]; })()""")


@contextlib.contextmanager
def held(window, words, nth=0):
    """the bullet of these words is held; go(…) brings it somewhere"""
    window.app._sync_keys()
    window.activate()
    at = [place(window, words, nth=nth)]
    screen = window.screen
    screen.move(*at[0])
    down = window._count("down")
    screen.button(True)
    window._given("down", down + 1)

    def go(*to):
        for i in range(1, 9):
            screen.move(*(a + (b - a) * i / 8 for a, b in zip(at[0], to)))
        at[0] = to

    try:
        yield go
    finally:
        screen.button(False)


def drags(window, words, over, high, levels=0, keys=(), nth=0, held_nth=0, shows=...):
    """to the upper or lower part of another row, the bullet so many levels to the right of the one there"""
    with held(window, words, held_nth) as go:
        go(*place(window, over, ems=-0.75 + levels * STEP, high=high, nth=nth))
        window.app.wait(lambda: window.js("document.documentElement.classList.contains('dragging')"), "it is dragged")
        for k in keys:
            window.screen.hold(k, True)
        try:
            if shows is not ...:
                window.app.wait(lambda: line(window) == shows, f"the line shows {shows}")
                word = window.js("document.querySelector('.drop-word:not([hidden])')?.innerText ?? null")
                assert word == ("Reference" if shows[1] else None)
        except TimeoutError:
            raise AssertionError(f"the line shows {line(window)} and not {shows}") from None
        finally:
            if keys:
                window.screen.button(False)
            for k in keys:
                window.screen.hold(k, False)


def is_now(app, text, name=JOURNAL):
    expect(app, lambda: app.read(name), text, name)


UPPER, LOWER = 0.1, 0.9


def test_before_after_under_and_back(apps):
    before = "- a\n\t- a1\n- b\n\t- b1\n- c\n"
    app = start(apps, before)
    w = app.main
    for words, over, high, levels, shown, after in [
        ("c", "b", UPPER, 0, 0, "- a\n\t- a1\n- c\n- b\n\t- b1\n"),
        ("c", "b", UPPER, 1, 1, "- a\n\t- a1\n\t- c\n- b\n\t- b1\n"),
        ("c", "a1", LOWER, 1, 2, "- a\n\t- a1\n\t\t- c\n- b\n\t- b1\n"),
        ("c", "b", LOWER, 0, 1, "- a\n\t- a1\n- b\n\t- c\n\t- b1\n"),
        ("c", "a", UPPER, 3, 0, "- c\n- a\n\t- a1\n- b\n\t- b1\n"),
        ("a", "c", LOWER, 0, 0, "- b\n\t- b1\n- c\n- a\n\t- a1\n"),
        ("b", "c", LOWER, 1, 1, "- a\n\t- a1\n- c\n\t- b\n\t\t- b1\n"),
        ("b1", "b1", LOWER, -1, 0, "- a\n\t- a1\n- b\n- b1\n- c\n"),
    ]:
        drags(w, words, over, high, levels, shows=[shown, False])
        is_now(app, after)
        app.press("ctrl+z")
        is_now(app, before)


def test_nothing_happens(apps):
    before = "- a\n\t- a1\n- b\n"
    app = start(apps, before)
    w = app.main
    end_of(w, "b")
    drags(w, "a", "a1", LOWER, 1)  # under itself there is nothing: it stays
    with held(w, "a") as go:
        go(*place(w, "b", high=LOWER))
        app.wait(lambda: line(w) is not None, "the line is there")
        app.screen.press("Escape")
        app.wait(lambda: line(w) is None, "Escape gives up")
        go(*place(w, "b", high=UPPER))
    app.type("!")
    is_now(app, before.replace("- b", "- b!"))
    assert still(app) == before.replace("- b", "- b!")


def test_with_a_key_a_reference_comes(apps):
    app = start(apps, "- a\n\t- a1\n- b\n")
    w = app.main
    drags(w, "a", "b", LOWER, 1, keys=["Control_L"], shows=[1, True])
    app.wait(lambda: "((" in app.read(JOURNAL), "the reference")
    text = app.read(JOURNAL)
    given = text.split("id:: ")[1].split("\n")[0]
    assert text == f"- a\n  id:: {given}\n\t- a1\n- b\n\t- (({given}))\n"
    app.press("ctrl+z")
    is_now(app, "- a\n\t- a1\n- b\n")


def test_all_that_are_selected_to_another_day_and_an_empty_one(apps):
    app = start(apps, {JOURNAL: "- a\n- b\n\t- b1\n- c\n", YESTERDAY: "- old\n"})
    w = app.main
    app.wait(lambda: "old" in rows(w), "yesterday is shown")
    end_of(w, "a")
    app.press("Escape", "shift+Down")
    drags(w, "b", "old", UPPER, shows=[0, False])
    is_now(app, "- a\n- b\n\t- b1\n- old\n", YESTERDAY)
    is_now(app, "- c\n")
    drags(w, "c", "b1", LOWER)
    is_now(app, "- a\n- b\n\t- b1\n\t- c\n- old\n", YESTERDAY)
    app.wait(lambda: app.read(JOURNAL).strip("-\n ") == "", "today is empty")
    app.press("ctrl+z", "ctrl+z")
    is_now(app, "- a\n- b\n\t- b1\n- c\n"), is_now(app, "- old\n", YESTERDAY)


def test_s068_into_its_own_embed(apps):
    before = f"- A\n\t- {{{{embed (({A}))}}}}\n- B\n  id:: {A}\n\t- b1\n"
    app = start(apps, before)
    w = app.main
    app.wait(lambda: rows(w).count("b1") == 2, "b1 is shown twice")
    in_embed, itself = (0, 1)
    drags(w, "B", "b1", LOWER, 1, nth=in_embed, held_nth=itself)
    assert still(app) == before, "no block becomes its own child"
    drags(w, "A", "b1", LOWER, 1, nth=in_embed)
    after = f"- B\n  id:: {A}\n\t- b1\n\t\t- A\n\t\t\t- {{{{embed (({A}))}}}}\n"
    is_now(app, after)
    app.wait(lambda: any("shown around this already" in r for r in rows(w)), "the embed that leads into itself stops and says so")
    app.press("ctrl+z")
    is_now(app, before)


def test_the_page_scrolls_at_its_edge(apps):
    app = start(apps, "- first\n" + "".join(f"- line {i}.\n" for i in range(120)) + "- last\n")
    w = app.main
    with held(w, "first") as go:
        x, y = place(w, "first")
        left, top, wide, high = w.screen.geometry(w.xid)
        go(x, top + high - 12)
        app.wait(lambda: "last" in rows(w) and place(w, "last")[1] < top + high - 80, "the end comes", 30)
        go(*place(w, "last", high=LOWER))
        app.wait(lambda: line(w) == [0, False], "the line is there")
    app.wait(lambda: app.read(JOURNAL).endswith("- last\n- first\n"), "it stands behind the last")


@pytest.mark.parametrize("head", ["title:: Day\n\n", "- title:: Day\n"])
def test_properties_of_the_page_stay_first(apps, head):
    """what is let go over them comes under them, where the line is"""
    app = start(apps, head + "- a\n- b\n")
    w = app.main
    with held(w, "b") as go:
        for part, levels in [(UPPER, 0), (UPPER, 1), (LOWER, 0), (LOWER, 1)]:
            go(*place(w, "Day", ems=-0.75 + levels * STEP, high=part))
            app.wait(lambda: line(w) == [0, False], "the line is there")
            y, under = w.js("""(() => { const of = (w) => [...document.querySelectorAll('.cm-line.row')].find((l) => l.innerText.trim() === w).getBoundingClientRect().top;
              return [document.querySelector('.drop-line').getBoundingClientRect().top, of('a')]; })()""")
            assert abs(y - under) < 8, f"under the properties, not at them: {y}, and a begins at {under}"
    is_now(app, head + "- b\n- a\n")


def test_from_the_side_bar_into_the_split_and_back(apps):
    ferry = "pages/Ferry.md"
    app = start(apps, {JOURNAL: "- one [[Ferry]]\n- two\n", ferry: "- times\n\t- monday\n- bus\n"})
    w = app.main
    in_text(w, "one", at=(0.1, 0.5))
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: "monday" in w.js("document.querySelector('.parked')?.innerText ?? ''"), "the side bar has it")
    drags(w, "times", "two", LOWER, 1, shows=[1, False])
    is_now(app, "- one [[Ferry]]\n- two\n\t- times\n\t\t- monday\n")
    is_now(app, "- bus\n", ferry)
    drags(w, "two", "bus", UPPER)
    is_now(app, "- two\n\t- times\n\t\t- monday\n- bus\n", ferry)
    is_now(app, "- one [[Ferry]]\n")


def test_nowhere_in_a_column_zoomed_on_what_is_under_it(apps):
    before = "- a\n\t- a1\n\t\t- a2\n- b\n"
    app = start(apps, before)
    w = app.main
    bullet(w, "a1", mods=("shift",))
    app.wait(lambda: "a2" in w.js("document.querySelector('.parked')?.innerText ?? ''"), "a1 alone, in the side bar")
    said = notices(w)
    parked = w.js("[...document.querySelectorAll('.cm-line')].filter(l => l.innerText.includes('a2')).findIndex(l => l.closest('.parked'))")
    with held(w, "a") as go:
        go(*place(w, "b", high=LOWER))
        app.wait(lambda: line(w) is not None, "the line is there")
        go(*place(w, "a2", high=LOWER, nth=parked))
        app.wait(lambda: line(w) is None, "under itself: nowhere")
        assert "not-allowed" in w.js("getComputedStyle(document.elementFromPoint(300, 300)).cursor")
    assert still(app) == before
    assert notices(w) == said


@pytest.mark.parametrize("what", ["zoomed", "a reference"])
def test_nowhere_above_what_stands_over_all_in_its_section(apps, what):
    """above it nothing can come; under it, it can"""
    ferry = "pages/Ferry.md"
    app = start(apps, {JOURNAL: "- a\n\t- a1\n\t\t- a2\n- b\n", ferry: "- times\n"} if what == "zoomed"
                else {JOURNAL: "- b\n- [[Ferry]]\n", ferry: "- times\n", "pages/Port.md": "- a1 [[Ferry]]\n\t- a2\n"})
    w = app.main
    if what == "zoomed":
        bullet(w, "a1", mods=("shift",))
    else:
        w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: "a2" in w.js("document.querySelector('.parked')?.innerText ?? ''"), "it is in the side bar")
    before = app.read(JOURNAL)
    nth = w.js("[...document.querySelectorAll('.cm-line')].filter(l => l.innerText.includes('a1')).findIndex(l => l.closest('.parked'))")
    with held(w, "b") as go:
        for levels in (0, 1):
            go(*place(w, "a1", ems=-0.75 + levels * STEP, high=LOWER, nth=nth))
            app.wait(lambda: line(w) is not None, "under it")
            go(*place(w, "a1", ems=-0.75 + levels * STEP, high=UPPER, nth=nth))
            app.wait(lambda: line(w) is None, "above it: nowhere")
    assert still(app) == before


def test_a_drop_comes_after_the_keys_that_wait(apps):
    """the next Undo takes back the drop, not the letters before it"""
    app = start(apps, "- one\n- two\n- last\n", answer_ms=1500)
    w = app.main
    end_of(w, "one")
    app.type("ab")
    has(app, ["oneab", "two", "last"], limit=SLOWLY)
    time.sleep(2)
    app.press("ctrl+z")
    app.type("q")
    drags(w, "last", "two", 0.1)
    app.wait(lambda: rows(w)[:3] == ["oneq", "last", "two"], "it has come there, behind the letters", SLOWLY)
    time.sleep(2)
    app.press("ctrl+z")
    app.wait(lambda: rows(w)[:3] == ["oneq", "two", "last"], "only that is taken back", SLOWLY)
    has(app, ["oneq", "two", "last"], limit=SLOWLY)


def test_the_line_follows_when_rows_come_under_a_mouse_that_stands(apps):
    app = start(apps, "- a\n\t- a1\n- b\n- c\n")
    w = app.main
    with held(w, "c") as go:
        go(*place(w, "b", high=UPPER))
        app.wait(lambda: line(w) == [0, False], "the line is before b")
        write(app.graph, JOURNAL, "- new\n- a\n\t- a1\n- b\n- c\n")
        app.wait(lambda: "new" in rows(w), "another program's row comes")
        app.wait(lambda: line(w) == [1, False], "the mouse is at a1 now, and so is the line")
    is_now(app, "- new\n- a\n\t- c\n\t- a1\n- b\n")


@pytest.mark.parametrize("after, end", [
    ("- new\n- a\n\t- a1\n- b\n- c\n", "- new\n- a\n\t- a1\n- c\n- b\n"),
    ("- b\n- c\n", None),
], ids=["it has moved", "it is gone"])
def test_what_was_shown_last_counts(apps, after, end):
    """rows come, and the button is let go before the window has drawn a line anew"""
    app = start(apps, "- a\n\t- a1\n- b\n- c\n")
    w = app.main
    with held(w, "c") as go:
        go(*place(w, "b", high=UPPER))
        app.wait(lambda: line(w) == [0, False], "the line is before b")
        w.js("window.addEventListener('mousemove', e => { window.hand = { x: e.clientX, y: e.clientY }; }, true); 0")
        go(*place(w, "b", high=UPPER, ems=-0.7))
        app.wait(lambda: w.js("!!window.hand") and line(w) == [0, False], "it is there still")
        w.js("window.later = []; window.frame = requestAnimationFrame; window.requestAnimationFrame = f => later.push(f); 0")
        app.wait(lambda: w.js("later.length") > 0, "the last frame that was asked for before has been drawn")
        write(app.graph, JOURNAL, after)
        app.wait(lambda: rows(w)[0] == after.split("\n")[0][2:], "another program's text comes")
        # as WebKit does by itself when other rows come to lie under the mouse
        w.js("""(() => { const { x, y } = window.hand; document.elementFromPoint(x, y).dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: x, clientY: y, buttons: 1 })); return 0; })()""")
    app.wait(lambda: not w.js("document.documentElement.classList.contains('dragging')"), "it is let go")
    w.js("window.requestAnimationFrame = frame; later.forEach(f => frame(f)); 0")
    if end:
        is_now(app, end)
    else:
        app.wait(lambda: any("changed since" in n for n in notices(w)), "he is told")
        assert still(app) == after


def on_screen(w, text):
    at = top_of(w, text)
    return at is not None and 100 < at < w.js("innerHeight") - 100


def brought(w, text):
    """down with the wheel until this row is well on the screen"""
    for _ in range(80):
        if on_screen(w, text):
            return
        w.wheel(3, ".split .column")
        w.settle()
    raise AssertionError(f"{text} did not come")


def lands_in_its_place(app, w, block, over, name, before, after):
    """`block` goes before `over`, two rows above it, and nothing moves under the hand"""
    w.settle()
    at = top_of(w, over)
    drags(w, block, over, UPPER, shows=[0, False])
    is_now(app, after, name)
    w.settle()
    now, lies = top_of(w, over), top_of(w, block)
    assert now is not None and lies is not None, "one sees where it has come"
    # a row has come above it or it stands as before: one row at most
    assert abs(now - at) < 60 and lies < now, (at, now, lies)
    app.press("ctrl+z")
    is_now(app, before, name)
    w.settle()
    time.sleep(0.4)  # what brings a row to its place goes on for some frames
    now = top_of(w, over)
    assert now is not None and abs(now - at) < 3, f"Undo: it stood at {at}, now at {now}"


def test_the_view_stays_where_the_hand_is(apps):
    """the cursor stands in today, far above"""
    days = {path(-n): "".join(f"- {n} row {i}.\n" for i in range(9)) for n in range(1, 12)}
    app = start(apps, days | {JOURNAL: "- of today\n"})
    w = app.main
    app.press("ctrl+Home")
    app.wait(lambda: (top_of(w, "of today") or -1) > 0, "the cursor is in today")
    brought(w, "8 row 5.")
    before = days[path(-8)]
    lands_in_its_place(app, w, "8 row 5.", "8 row 3.", path(-8), before, before.replace("- 8 row 5.\n", "").replace("- 8 row 3.\n", "- 8 row 5.\n- 8 row 3.\n"))


def test_undo_of_a_drop_on_another_day_stays_there(apps):
    """the cursor is far above, and the two days are seen at once"""
    days = {path(-n): "".join(f"- {n} row {i}.\n" for i in range(5)) for n in range(1, 12)}
    app = start(apps, days | {JOURNAL: "- of today\n"})
    w = app.main
    app.press("ctrl+Home")
    app.wait(lambda: (top_of(w, "of today") or -1) > 0, "the cursor is in today")
    brought(w, "8 row 2.")
    w.settle()
    at = top_of(w, "7 row 3.")
    assert at is not None
    drags(w, "8 row 0.", "7 row 3.", UPPER)
    is_now(app, days[path(-7)].replace("- 7 row 3.\n", "- 8 row 0.\n- 7 row 3.\n"), path(-7))
    w.settle()
    app.press("ctrl+z")
    is_now(app, days[path(-7)], path(-7))
    is_now(app, days[path(-8)], path(-8))
    w.settle()
    time.sleep(0.4)
    now = top_of(w, "7 row 3.")
    assert now is not None and abs(now - at) < 3, f"it stood at {at}, now at {now}"


def test_the_view_stays_on_a_long_page(apps):
    before = "".join(f"- row {i}.\n" for i in range(90))
    app = start(apps, before)
    w = app.main
    app.press("ctrl+Home")
    app.wait(lambda: (top_of(w, "row 0.") or -1) > 0, "the cursor is at the top")
    brought(w, "row 66.")
    lands_in_its_place(app, w, "row 66.", "row 64.", JOURNAL, before, before.replace("- row 66.\n", "").replace("- row 64.\n", "- row 66.\n- row 64.\n"))


def test_what_is_dragged_is_deleted_by_another_program(apps):
    app = start(apps, "- a\n- b\n- c\n")
    w = app.main
    with held(w, "c") as go:
        go(*place(w, "a", high=LOWER))
        app.wait(lambda: line(w) == [0, False], "the line is behind a")
        write(app.graph, JOURNAL, "- a\n- b\n")
        app.wait(lambda: "c" not in rows(w), "it is gone")
    app.wait(lambda: any("changed since" in n for n in notices(w)), "he is told")
    assert still(app) == "- a\n- b\n"


def test_with_a_second_window(apps):
    """let go over the other window nothing happens; and what the other one has moved meanwhile goes to where it is let go here"""
    app = start(apps, "- a\n- b\n- c\n- d\n")
    w, before = app.main, app.read(JOURNAL)
    other = second_window(app)
    app.screen.place(w.xid, 0, 0, 620, 700)
    app.screen.place(other.xid, 640, 0, 620, 700)
    app.wait(lambda: w.js("innerWidth") == 620 and other.js("innerWidth") == 620, "side by side")
    with held(w, "a") as go:
        go(*place(w, "c", high=LOWER))
        app.wait(lambda: line(w) is not None, "the line is there")
        go(*place(other, "c", high=LOWER))
        app.wait(lambda: line(w) is None, "not out of the window")
    assert still(app) == before
    with held(w, "d") as go:
        go(*place(w, "b", high=UPPER))
        app.wait(lambda: line(w) == [0, False], "before b")
        write(app.graph, JOURNAL, "- d\n- a\n- b\n- c\n")
        app.wait(lambda: rows(w)[0] == "d" and rows(other)[0] == "d", "both show it")
        go(*place(w, "c", high=LOWER))
        app.wait(lambda: line(w) == [0, False], "behind c")
    is_now(app, "- a\n- b\n- c\n- d\n")
