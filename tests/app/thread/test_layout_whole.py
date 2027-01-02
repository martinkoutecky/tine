"""A change of the arrangement happens wholly or not at all, and a fault in drawing one column costs that column a new drawing and
nothing else (design/16, W17). Random splits, by seed: SEEDS=0:20 STEPS=60 tests/app/thread/run tests/app/thread/test_layout_whole.py -k random"""
import os, random, time

import pytest

from test_splits import LONG, boxes, here, opens
from tinekit import *

pytestmark = pytest.mark.needs("window")

PAGE = "pages/Long.md"
FIRST, _, LAST = os.environ.get("SEEDS", "0:3").partition(":")
STEPS = int(os.environ.get("STEPS", 30))

# what the browser answers for this column is an error: as often as said, as a fault of ours or of CodeMirror would be
BREAKS = """(() => { const s = document.querySelectorAll('.split')[%d], asks = Element.prototype.getBoundingClientRect;
  window.broke = 0; window.left = %d;
  Element.prototype.getBoundingClientRect = function () {
    if (window.left <= 0 || !this.matches('.cm-scroller') || !s.contains(this)) return asks.call(this);
    window.left--; window.broke++; throw new Error('a fault for the trial'); }; })()"""


def count(w):
    return w.js("document.querySelectorAll('.split').length")


def begins(apps, **env):
    app = start(apps, {JOURNAL: "- one\n- two\n", PAGE: LONG}, **env)
    w = app.main
    opens(app, w, "Long")
    expect(app, lambda: boxes(w)[0][0], "Long", "the long page")
    return app, w


def shown_in(w, split):
    return w.js(f"[...document.querySelectorAll('.split')[{split}].querySelectorAll('.cm-line')].map((l) => l.innerText).join('\\n')")


def far_down(w, split):
    """by the program, not by his wheel, which would end what is on its way"""
    w.js(f"void (document.querySelectorAll('.split')[{split}].querySelector('.cm-scroller').scrollTop = 1500)")
    w.settle()


@pytest.mark.parametrize("often", [1, 10000], ids=["once", "always"])
def test_a_hidden_split_that_cannot_be_drawn_stops_no_change(apps, often):
    app, w = begins(apps)
    w.press("ctrl+backslash")
    expect(app, lambda: len(boxes(w)), 2, "two")
    far_down(w, 0)
    w.click(".split:last-of-type .tab", button=3)
    w.click("[role=menu]", text="Let split fill the window")
    expect(app, lambda: len(boxes(w)), 1, "one fills the window")
    w.click(".split:last-of-type .cm-content", text="line 000", at=(1, 0.5))
    w.press("End")
    w.type("x")
    w.js("window.__expectDraw = true")
    w.js(BREAKS % (0, often))
    w.press("ctrl+shift+backslash")
    expect(app, lambda: [b[1:] for b in boxes(w)], [[0, 0, 50, 100], [50, 0, 50, 50], [50, 50, 50, 50]], "all three are seen")
    assert w.js("window.broke") > 0, "the fault has come"
    w.type("y")
    app.wait(lambda: "line 000 xy" in app.read(PAGE), "the text is saved")
    w.press("F6")
    expect(app, lambda: here(w), 0, "and round")
    w.js("void (window.left = 0)")
    told = [n for n in notices(w) if "has drawn it again" in n]
    if often == 1:
        assert told and not w.js("!!document.querySelector('.drawing-failed')"), "he is told, and sees it repaired"
    else:
        assert not told, "nothing untrue is said"
        w.click(".split .drawing-failed button", text="Draw again")
        app.wait(lambda: not w.js("!!document.querySelector('.drawing-failed')"), "it is drawn when he asks for it")
    w.press("F6", "F6")
    w.type("z")
    app.wait(lambda: "line 000 xyz" in app.read(PAGE), "one goes on writing")
    w.js("void (document.querySelectorAll('.split')[0].querySelector('.cm-scroller').scrollTop = 0)")
    app.wait(lambda: "line 000 xyz" in shown_in(w, 0), "that column shows what the others show")
    w.press("ctrl+w")
    expect(app, lambda: len(boxes(w)), 2, "the next change is seen too")


def test_a_letter_reaches_the_columns_behind_the_one_that_fails(apps):
    app, w = begins(apps)
    w.press("ctrl+backslash", "ctrl+backslash")
    expect(app, lambda: len(boxes(w)), 3, "three")
    far_down(w, 1)
    w.press("F6")
    expect(app, lambda: here(w), 0, "in the first")
    in_text(w, "line 000", at=(1, 0.5))
    w.press("End")
    w.js("window.__expectDraw = true")
    w.js(BREAKS % (1, 10000))
    w.type("abc")
    app.wait(lambda: "line 000 abc" in app.read(PAGE), "saved")
    assert w.js("window.broke") > 0, "the fault has come"
    app.wait(lambda: "line 000 abc" in shown_in(w, 2), "the third shows it")
    w.js("void (window.left = 0)")
    w.type("d")
    w.click(".split .drawing-failed button", text="Draw again")
    app.wait(lambda: not w.js("!!document.querySelector('.drawing-failed')"), "it is drawn when he asks for it")
    w.js("void (document.querySelectorAll('.split')[1].querySelector('.cm-scroller').scrollTop = 0)")
    app.wait(lambda: "line 000 abcd" in shown_in(w, 1), "and the second, once it can")


@pytest.mark.many()
@pytest.mark.parametrize("seed", range(int(FIRST), int(LAST or int(FIRST) + 1)))
def test_random_splits(apps, seed):
    """Many splits of one long page, one of them very narrow, each somewhere else in it; letters, and one that fills the window."""
    chance = random.Random(seed)
    app, w = begins(apps)
    w.press("ctrl+backslash")
    expect(app, lambda: len(boxes(w)), 2, "two")
    w.js("""(window.faults = [], window.addEventListener('error', (e) => e.message.startsWith('ResizeObserver') || window.faults.push(String(e.error?.stack ?? e.message).slice(0, 1500))))""")
    a = w.locate("main > .border:not(.flat)", at=(0.5, 0.25))
    app.screen.drag(a, (w.js("document.querySelector('main').getBoundingClientRect().left") + 80, a[1]))
    w.click(".split:last-of-type .cm-content", text="line 001", at=(1, 0.5))
    w.press("End")
    filled, typed, log = False, 0, []
    for _ in range(STEPS):
        step = chance.choice(["split", "down", "fill", "fill", "type", "type", "type", "go", "go", "wheel", "wheel", "close", "far"])
        n = count(w)
        if step in ("split", "down") and n >= 6 or step == "close" and n < 3:
            continue
        log.append(step)
        if step in ("split", "down"):
            w.press("ctrl+backslash" if step == "split" else "ctrl+shift+backslash")
            filled = False
            expect(app, lambda: count(w), n + 1, f"one more {log}")
        elif step == "close":
            w.press("ctrl+w")
            expect(app, lambda: count(w), n - 1, f"one less {log}")
            filled = filled and n - 1 > 1
        elif step == "fill":
            if filled:
                w.click(".split.here [title^='Let split fill']")
            else:
                w.js("""(() => { const s = document.querySelector('.split.here'), { left, top } = s.getBoundingClientRect();  // its tab may be too narrow to be hit
                  s.querySelector('.tab.front').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: left + 5, clientY: top + 5 })); })()""")
                w.click("[role=menu]", text="Let split fill the window")
            filled = not filled
        elif step == "type":
            w.settle()
            if w.js("!!document.querySelector('.split.here .cm-editor.focus-cursor')?.contains(document.activeElement)"):  # else a letter is a command
                w.type("q")
                typed += 1
        elif step == "go":
            w.press("F6")
        elif step == "wheel" and w.js("document.querySelector('.split.here .column').clientWidth") > 200:
            w.wheel(chance.choice([-5, 5, 15, 30]), ".split.here .column")
        else:
            far_down(w, chance.randrange(n))
        expect(app, lambda: (len(boxes(w)), w.js("window.faults")), (1 if filled else count(w), []), f"what one sees is what there is {log}")
    w.settle()
    expect(app, lambda: app.read(PAGE).count("q"), typed, f"every letter is saved {log}")
