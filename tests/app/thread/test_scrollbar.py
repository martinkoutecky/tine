"""The scrollbar moves the page and nothing else: the keyboard stays where one writes (chapters 10 and 18)."""
import time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
LONG = "- first\n" + "".join(f"- line {n}\n" for n in range(150))


def first(app, wanted):
    """the first block reads so in the file"""
    expect(app, lambda: outline(app.read(JOURNAL))[0], wanted, "the first block")


def field(w):
    return w.js("document.activeElement.tagName") == "INPUT"


def begin(apps, splits):
    """a long page from its top, the cursor at the end of "first", in the first split"""
    app = start(apps, LONG)
    w = app.main
    if splits == 2:
        w.press("F6")
        app.wait(lambda: w.js("document.querySelectorAll('.split .cm-line').length") > 20, "both splits")
        app.wait(lambda: top(w, 1) > 500 or top(w, 1) == 0, "it is drawn")
        w.press("F6")
    app.wait(lambda: w.js("document.querySelectorAll('.split').length") == splits, "the splits")
    w.press("ctrl+Home")
    app.wait(lambda: top(w, 0) == 0, "the top of the page")
    end_of(w, "first")
    return app, w


def top(w, split):
    return w.js(f"document.querySelectorAll('.split .cm-scroller')[{split}].scrollTop")


def stands(w, split):
    """the first line one sees there, and where on the screen: how far it is scrolled may be counted anew, by what is above and not drawn"""
    return w.js(f"""(() => {{
      const s = document.querySelectorAll('.split .cm-scroller')[{split}], top = s.getBoundingClientRect().top;
      const line = [...s.querySelectorAll('.cm-line')].find((l) => l.getBoundingClientRect().top >= top && l.textContent.startsWith('line'));
      return [line.textContent, line.getBoundingClientRect().top];
    }})()""")


def bar(w, split, down):
    """a point of the scrollbar, `down` of its height from the top: not at the very edge, where a press does nothing or is the border's"""
    wide = w.js(f"document.querySelectorAll('.split .cm-scroller')[{split}].getBoundingClientRect().width")
    return dict(selector=f".split:nth-of-type({split + 1}) .cm-scroller", at=(1 - 6 / wide, down))


def pull(app, w, split, down):
    """drags the scrollbar of this split, the first is 0, and sees that the page follows"""
    to = 0.9 if down else 0.02
    height = w.js(f"(() => {{ const s = document.querySelectorAll('.split .cm-scroller')[{split}]; return (s.scrollTop + s.clientHeight / 2) / s.scrollHeight; }})()")
    was = top(w, split)
    w.drag(bar(w, split, height), bar(w, split, to))
    app.wait(lambda: abs(top(w, split) - was) > 500, "the page follows the scrollbar")


@pytest.mark.parametrize("splits, pulled", [(1, 0), (2, 0), (2, 1)], ids=["one", "own", "other"])
def test_the_keyboard_stays_with_the_text(apps, splits, pulled):
    """dragging the scrollbar and clicking on it, that of one's own split or of the other: letters, Undo and commands go on"""
    app, w = begin(apps, splits)
    w.type(" a")
    first(app, "first a")
    pull(app, w, pulled, down=top(w, pulled) < 500)
    stood = stands(w, 1) if splits == 2 else None
    w.type("b")
    first(app, "first ab")
    w.press("ctrl+z")
    app.wait(lambda: outline(app.read(JOURNAL))[0] in ("first", "first a"), "Ctrl+Z takes back what was written")
    if pulled == 1:
        now = stands(w, 1)
        assert now[0] == stood[0] and abs(now[1] - stood[1]) < 1, "writing here does not move the other split"
    w.click(**bar(w, pulled, 0.6))
    w.press("ctrl+k")
    app.wait(lambda: field(w), "Ctrl+K opens the search")
    w.press("Escape")
    app.wait(lambda: not field(w), "it is closed")
    w.type("c")
    app.wait(lambda: outline(app.read(JOURNAL))[0] in ("firstc", "first ac"), "the cursor is where it was")


def test_commands_work_from_a_button_in_the_page(apps):
    """the focus is on something in the column that is no text"""
    app, w = begin(apps, 1)
    w.js("(() => { const b = document.createElement('button'); b.id = 'mine'; b.onclick = () => (b.dataset.pressed = 'yes'); document.querySelector('.split .column').append(b); b.focus(); })()")
    w.press("Enter")
    app.wait(lambda: w.js("document.querySelector('#mine').dataset.pressed") == "yes", "Enter presses the button")
    w.press("ctrl+k")
    app.wait(lambda: field(w), "Ctrl+K opens the search")
    assert app.read(JOURNAL).startswith("- first\n- line 0\n"), "Enter made no block"


def test_a_small_window_closed_leaves_the_page_where_it_is(apps):
    """the cursor is far above, out of sight; and a letter typed straight after is not lost"""
    app, w = begin(apps, 1)
    w.wheel(20, ".split .column")
    app.wait(lambda: top(w, 0) > 500, "it scrolls")
    w.settle()
    time.sleep(0.5)
    was = top(w, 0)
    w.press("ctrl+k")
    app.wait(lambda: field(w), "the search")
    w.press("Escape")
    app.wait(lambda: not field(w), "it is closed")
    time.sleep(0.3)
    assert top(w, 0) == was
    w.press("ctrl+k")
    app.wait(lambda: field(w), "the search")
    w.press("Escape")
    w.type("x")
    first(app, "firstx")
