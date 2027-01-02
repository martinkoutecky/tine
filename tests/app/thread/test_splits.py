"""Splits (chapter 10, "Side by side"): right and down, as many as one likes, their sizes, one that fills the window, a tab carried to
an edge, all of it by key from Escape on, and in a narrow window. No text is lost and no key goes elsewhere meanwhile."""
import json, pathlib, string, time
from collections import Counter

import pytest

from test_dates import command
from test_frame import tabs, at_top, stands
from tinekit import *

pytestmark = pytest.mark.needs("window")

FERRY, BUS = "pages/Ferry.md", "pages/Bus.md"
FILES = {JOURNAL: "- one [[Ferry]] [[Bus]]\n- two\n- three\n", FERRY: "- ferry times\n- late\n", BUS: "- bus\n- stop\n"}
LONG = "".join(f"- line {n:03} {'with some more words ' * (n % 4)}\n" for n in range(200))


def begin(apps, **files):
    app = start(apps, {**FILES, **files})
    in_text(app.main, "two", at=(1, 0.5))
    return app


def boxes(w):
    """what each split shows and where it stands, in hundredths of their room; only those that are seen"""
    return w.js("""(() => { const m = document.querySelector('main').getBoundingClientRect(), of = (n, all) => Math.round(100 * n / all);
      return [...document.querySelectorAll('.split')].filter((s) => s.checkVisibility({ visibilityProperty: true })).map((s) => { const b = s.getBoundingClientRect();
        return [s.querySelector('.tab.front').innerText.trim(), of(b.left - m.left, m.width), of(b.top - m.top, m.height), of(b.width, m.width), of(b.height, m.height)]; }); })()""")


def shade(w):
    """what is marked while one chooses or drags, in the same way"""
    return w.js("""(() => { const m = document.querySelector('main').getBoundingClientRect(), s = document.querySelector('.shade')?.getBoundingClientRect();
      return s ? [100 * (s.left - m.left) / m.width, 100 * (s.top - m.top) / m.height, 100 * s.width / m.width, 100 * s.height / m.height].map(Math.round) : null; })()""")


def said(w):
    return w.js("document.querySelector('.which-split p')?.innerText ?? null")


def here(w):
    """the split that has the keys, by its number, and that the mark says the same"""
    marked, focused = w.js("""(() => { const all = [...document.querySelectorAll('.split')];
      return [all.findIndex((s) => s.classList.contains('here')), all.findIndex((s) => s.contains(document.activeElement))]; })()""")
    return marked if marked == focused else (marked, focused)


def opens(app, w, page, key="ctrl+k"):
    w.press(key)
    w.type(page)
    app.wait(lambda: w.js("!!document.querySelector('.picker [aria-selected=true]')"), "the page is found")
    w.press("Return")


def test_right_and_down_and_one_goes_on_writing(apps):
    app = begin(apps)
    w = app.main
    w.type("a")
    w.press("ctrl+backslash")
    w.type("b")  # at once: the new split shows the same, with the cursor in the same place
    has(app, ["one [[Ferry]] [[Bus]]", "twoab", "three"])
    expect(app, lambda: boxes(w), [["Journals", 0, 0, 50, 100], ["Journals", 50, 0, 50, 100]], "side by side")
    assert here(w) == 1
    w.press("ctrl+shift+backslash")
    w.type("c")
    has(app, ["one [[Ferry]] [[Bus]]", "twoabc", "three"])
    expect(app, lambda: [b[1:] for b in boxes(w)], [[0, 0, 50, 100], [50, 0, 50, 50], [50, 50, 50, 50]], "the right one is divided")
    assert here(w) == 2
    opens(app, w, "Ferry")
    expect(app, lambda: [b[0] for b in boxes(w)], ["Journals", "Journals", "Ferry"], "each goes its own way")
    w.press("F6")
    expect(app, lambda: here(w), 0, "round")
    w.press("shift+F6")
    expect(app, lambda: here(w), 2, "and back")
    in_text(w, "late", at=(1, 0.5))
    w.type("r")
    w.press("ctrl+w")  # its last tab: the split goes with it, and the one above gets its room
    w.type("d")  # where he was before: behind the "a"
    expect(app, lambda: [b[1:] for b in boxes(w)], [[0, 0, 50, 100], [50, 0, 50, 100]], "two are left")
    assert here(w) == 0
    has(app, ["ferry times", "later"], FERRY)
    has(app, ["one [[Ferry]] [[Bus]]", "twoadbc", "three"])


def test_closing_one_carries_its_tabs_and_leaves_the_keys_where_they_were(apps):
    app = begin(apps)
    w = app.main
    w.click(".mark.PageLink", text="Ferry", mods=("ctrl", "shift"))
    expect(app, lambda: len(boxes(w)), 2, "beside")
    w.press("End")
    w.type("x")
    w.click(".split:last-of-type .tab", button=3)
    w.click("[role=menu]", text="Split down")
    expect(app, lambda: len(boxes(w)), 3, "three")
    opens(app, w, "Bus")
    expect(app, lambda: [b[0] for b in boxes(w)], ["Journals", "Ferry", "Bus"], "one below the other")
    in_text(w, "two", at=(1, 0.5))
    w.press("End")
    w.type("y")
    w.click(".split:nth-of-type(2) .tab .close")  # not the one in which he writes
    w.type("z")
    expect(app, lambda: [b[0] for b in boxes(w)], ["Journals", "Bus"], "it is gone")
    has(app, ["one [[Ferry]] [[Bus]]", "twoxyz", "three"])
    w.click(".split:last-of-type .tab", button=3)
    w.click("[role=menu]", text="Close split")
    expect(app, lambda: (len(boxes(w)), tabs(w)), (1, ["*Journals", "Bus"]), "its tab is here")


def test_one_fills_the_window_for_a_while(apps):
    app = begin(apps, **{"pages/Long.md": LONG})
    w = app.main
    opens(app, w, "Long")
    expect(app, lambda: boxes(w)[0][0], "Long", "a long page")
    w.wheel(12, ".split .column")
    stands(app, w)
    w.press("ctrl+backslash")
    expect(app, lambda: len(boxes(w)), 2, "two")
    opens(app, w, "Bus")
    in_text(w, "stop", at=(1, 0.5))
    stands(app, w)
    left = at_top(w)
    w.press("shift+Home")
    choose = lambda: w.js("getSelection().toString()")
    expect(app, choose, "stop", "the letters are selected")
    w.click(".split:last-of-type .tab", button=3)
    w.click("[role=menu]", text="Let split fill the window")
    expect(app, lambda: boxes(w), [["Bus", 0, 0, 100, 100]], "it has all the room")
    assert choose() == "stop", "the letters are still selected"
    w.type("wait")
    has(app, ["bus", "wait"], BUS)
    w.press("F6")
    expect(app, lambda: boxes(w), [["Long", 0, 0, 100, 100]], "the others can be reached")
    w.press("F6")
    w.click(".split.here [title^='Let split fill']")
    expect(app, lambda: [b[1:] for b in boxes(w)], [[0, 0, 50, 100], [50, 0, 50, 100]], "as before")
    w.type("s")
    has(app, ["bus", "waits"], BUS)
    stands(app, w)
    assert at_top(w)[0] == left[0], "the other one is where it was in its page"


def test_the_arrangement_comes_back_as_it_was(apps):
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+backslash")
    opens(app, w, "Ferry")
    w.press("ctrl+shift+backslash")
    opens(app, w, "Bus")
    expect(app, lambda: [b[0] for b in boxes(w)], ["Journals", "Ferry", "Bus"], "three")
    a, b = w.locate("main > .border:not(.flat)", at=(0.5, 0.25)), w.locate("main > .border.flat")
    width, height = w.js("[document.querySelector('main').clientWidth, document.querySelector('main').clientHeight]")
    app.screen.drag(a, (a[0] - 0.2 * width, a[1]))
    app.screen.drag(w.locate("main > .border.flat"), (b[0], b[1] + 0.25 * height))
    wanted = [["Journals", 0, 0, 30, 100], ["Ferry", 30, 0, 70, 75], ["Bus", 30, 75, 70, 25]]
    near = lambda: wanted if len(boxes(w)) == 3 and all(x[0] == y[0] and all(abs(p - q) <= 1 for p, q in zip(x[1:], y[1:])) for x, y in zip(boxes(w), wanted)) else boxes(w)
    expect(app, near, wanted, "each border goes where it is drawn")
    before = boxes(w)
    for filled in (False, True):
        if filled:
            w.press("Escape", "Escape", "Escape", "space")
            expect(app, lambda: boxes(w), [["Bus", 0, 0, 100, 100]], "one fills the window")
        app.settle()
        time.sleep(1.2)
        assert app.close() == 0
        app = boot(apps, graph, home)
        w = app.main
        expect(app, lambda: boxes(w), [["Bus", 0, 0, 100, 100]] if filled else before, "it is as he left it")
    w.click(".split.here [title^='Let split fill']")
    expect(app, lambda: boxes(w), before, "and so are the others")


def test_what_an_older_tine_wrote_is_read(apps):
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    w.click(".mark.PageLink", text="Ferry", mods=("ctrl", "shift"))
    expect(app, lambda: len(boxes(w)), 2, "beside")
    app.settle()
    time.sleep(1.2)
    assert app.close() == 0
    kept = next(pathlib.Path(home.folder).rglob("windows.remembered"))
    all_of_it = json.loads(kept.read_text())
    one = all_of_it["windows"][0]["arrangement"]
    del one["areas"], one["filled"]
    kept.write_text(json.dumps({**all_of_it, "windows": [{**all_of_it["windows"][0], "arrangement": {**one, "share": 0.3}}]}))
    app = boot(apps, graph, home)
    expect(app, lambda: boxes(app.main), [["Journals", 0, 0, 30, 100], ["Ferry", 30, 0, 70, 100]], "as the older one had them")


def test_what_stood_under_a_tab_that_goes_stands_under_no_other(apps):
    """The heir shows the journals too, so that tab goes; the one under it was not under the heir's."""
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home)
    app.main.click(".mark.PageLink", text="Ferry", mods=("ctrl", "shift"))
    expect(app, lambda: len(boxes(app.main)), 2, "beside")
    app.settle()
    time.sleep(1.2)
    assert app.close() == 0
    kept = next(pathlib.Path(home.folder).rglob("windows.remembered"))
    all_of_it = json.loads(kept.read_text())
    left, right = all_of_it["windows"][0]["arrangement"]["splits"]
    right["tabs"] = [left["tabs"][0], {**right["tabs"][0], "level": 1}]
    kept.write_text(json.dumps(all_of_it))
    app = boot(apps, graph, home)
    w = app.main
    expect(app, lambda: len(boxes(w)), 2, "both are there")
    w.click(".split:last-of-type .tab", button=3)
    w.click("[role=menu]", text="Close split")
    expect(app, lambda: (len(boxes(w)), len(tabs(w))), (1, 2), "one tab came")
    assert w.js("[...document.querySelectorAll('.tab')].map(t => t.style.getPropertyValue('--level')).join()") == "0,0"


def held(app, w, start, point, steps=10):
    """the tab is dragged there, and not yet let go; `point`: in parts of the element"""
    a, b = w.locate(start), w.locate(**point)
    app.screen.move(*a)
    app.screen.button(True)
    w.settle()
    for i in range(1, steps + 1):
        app.screen.move(a[0] + (b[0] - a[0]) * i / steps, a[1] + (b[1] - a[1]) * i / steps)
    w.settle()


def test_a_tab_is_dragged_to_an_edge_and_seen_before(apps):
    app = begin(apps)
    w = app.main
    w.click(".mark.PageLink", text="Ferry", button=2)
    w.click(".mark.PageLink", text="Bus", button=2)
    expect(app, lambda: len(tabs(w)), 3, "three tabs")
    w.type("!")
    held(app, w, ".tab:nth-child(2)", {"selector": ".split", "at": (0.95, 0.5)})
    expect(app, lambda: shade(w), [50, 0, 50, 100], "one sees where it will land")
    w.press("Escape")
    expect(app, lambda: shade(w), None, "given up")
    app.screen.button(False)
    w.settle()
    assert len(tabs(w)) == 3 and len(boxes(w)) == 1
    held(app, w, ".tab:nth-child(2)", {"selector": ".split", "at": (0.95, 0.5)})
    app.screen.button(False)
    expect(app, lambda: boxes(w), [["Journals", 0, 0, 50, 100], ["Ferry", 50, 0, 50, 100]], "it stands there")
    assert tabs(w) == ["*Journals", "Bus"] and here(w) == 1
    held(app, w, ".split .tab:nth-child(2)", {"selector": ".split:last-of-type", "at": (0.5, 0.95)})
    expect(app, lambda: shade(w), [50, 50, 50, 50], "below it")
    app.screen.button(False)
    expect(app, lambda: boxes(w)[1:], [["Ferry", 50, 0, 50, 50], ["Bus", 50, 50, 50, 50]], "it stands there")
    held(app, w, ".split:last-of-type .tab", {"selector": ".split", "at": (0.5, 0.5)})
    expect(app, lambda: shade(w), [0, 0, 50, 100], "into the whole one: among its tabs")
    app.screen.button(False)
    expect(app, lambda: [tabs(w), len(boxes(w))], [["Journals", "*Bus"], 2], "its split was empty, and has gone")
    has(app, ["one [[Ferry]] [[Bus]]", "two!", "three"])
    # the only tab, to an edge of its own split: both show it
    held(app, w, ".split:last-of-type .tab", {"selector": ".split:last-of-type", "at": (0.5, 0.95)})
    app.screen.button(False)
    expect(app, lambda: [b[0] for b in boxes(w)], ["Bus", "Ferry", "Ferry"], "divided")


def test_all_by_key_from_escape_on(apps):
    app = begin(apps)
    w = app.main
    w.press("Escape", "Escape", "Escape")
    expect(app, lambda: said(w), "Split 1 of 1: Journals", "past the text and the selection: the splits")
    w.press("Right")
    expect(app, lambda: (said(w), shade(w)), ("Right edge of Journals", [50, 0, 50, 100]), "an edge")
    w.type("fer")
    app.wait(lambda: w.js("document.querySelector('.picker [aria-selected=true]')?.innerText.trim()") == "Ferry", "a page's name")
    w.press("Return")
    expect(app, lambda: boxes(w), [["Journals", 0, 0, 50, 100], ["Ferry", 50, 0, 50, 100]], "it opens there")
    in_text(w, "late", at=(1, 0.5))
    w.press("Escape", "Escape", "Escape", "Down")
    expect(app, lambda: said(w), "Lower edge of Ferry", "of this split")
    w.press("Down")
    expect(app, lambda: (said(w), shade(w)), ("Along the lower edge of the window", [0, 50, 100, 50]), "and of the window")
    w.press("Up")
    expect(app, lambda: said(w), "Lower edge of Ferry", "back")
    w.press("Return")
    expect(app, lambda: boxes(w), [["Journals", 0, 0, 50, 100], ["Ferry", 50, 0, 50, 50], ["Ferry", 50, 50, 50, 50]], "with what he was looking at")
    w.type("r")
    has(app, ["ferry times", "later"], FERRY)
    w.press("Escape", "Escape", "Escape", "Up")
    expect(app, lambda: said(w), "Border of Ferry", "the border between the two")
    w.press("shift+Up", "shift+Up")
    expect(app, lambda: [b[4] for b in boxes(w)], [100, 46, 54], "it goes up")
    w.press("Up", "Left", "Left")
    expect(app, lambda: said(w), "Split 1 of 3: Journals", "over the borders to the one at the left")
    w.press("shift+Return")
    expect(app, lambda: (tabs(w), len(boxes(w)), here(w)), (["Journals", "*Ferry"], 2, 0), "the tab was carried there; its split was empty then")
    w.type("s")  # and he goes on where he wrote
    has(app, ["ferry times", "laters"], FERRY)
    w.press("Escape", "Escape", "Escape", "Right", "Right", "Delete")
    expect(app, lambda: (tabs(w), len(boxes(w))), (["Journals", "*Ferry"], 1), "that one is closed; its tab was here already")
    w.press("ctrl+z", "ctrl+z")
    has(app, ["ferry times", "late"], FERRY)


def test_choosing_gives_the_keys_back(apps):
    app = begin(apps)
    w = app.main
    w.press("ctrl+backslash")
    expect(app, lambda: len(boxes(w)), 2, "two")
    w.press("Escape", "Escape", "Escape")
    expect(app, lambda: said(w), "Split 2 of 2: Journals", "choosing")
    w.press("Escape")
    expect(app, lambda: (said(w), here(w)), (None, 1), "given up")
    w.press("Escape")
    app.wait(lambda: said(w), "again")
    w.type("tr")  # a command by two letters means what it means without the box
    app.wait(lambda: w.js("!!document.querySelector('.side.right')?.checkVisibility()"), "the right side bar")
    assert said(w) is None
    w.press("Escape")
    app.wait(lambda: said(w), "again")
    w.press("ctrl+k")
    app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "the search box")
    w.press("Escape")
    in_text(w, "two", at=(1, 0.5))
    w.press("Escape", "Escape", "Escape")
    app.wait(lambda: said(w), "again")
    in_text(w, "three", at=(1, 0.5))  # a click is a click
    w.type("?")
    has(app, ["one [[Ferry]] [[Bus]]", "two", "three?"])


def test_a_narrow_window_shows_one_and_all_come_back(apps):
    app = begin(apps, **{"pages/Long.md": LONG})
    w = app.main
    w.click(".mark.PageLink", text="Ferry", mods=("ctrl", "shift"))
    expect(app, lambda: len(boxes(w)), 2, "two")
    opens(app, w, "Long")
    w.wheel(12, ".split .column")
    stands(app, w)
    left = at_top(w)
    w.press("F6", "ctrl+shift+backslash")
    opens(app, w, "Bus")
    expect(app, lambda: [b[0] for b in boxes(w)], ["Long", "Ferry", "Bus"], "three")
    before = boxes(w)
    in_text(w, "stop", at=(1, 0.5))
    x, y, width, height = app.screen.geometry(w.xid)
    app.screen.place(w.xid, 0, 0, 500, 700)
    expect(app, lambda: boxes(w), [["Bus", 0, 0, 100, 100]], "one page, the one he writes in")
    w.type("s")
    has(app, ["bus", "stops"], BUS)
    w.press("ctrl+backslash")
    still(app)
    assert w.js("document.querySelectorAll('.split').length") == 3, "nobody would see a fourth"
    w.press("F6")
    expect(app, lambda: boxes(w), [["Long", 0, 0, 100, 100]], "the next")
    w.press("Escape")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "the list of all tabs")
    w.type("bus")
    w.press("Return")
    expect(app, lambda: boxes(w), [["Bus", 0, 0, 100, 100]], "by its name")
    app.settle()
    time.sleep(1)
    app.screen.place(w.xid, x, y, width, height)
    expect(app, lambda: boxes(w), before, "all are there again")
    stands(app, w)
    assert at_top(w)[0] == left[0], "and where he was in them"


def letters(app, before="one [[Ferry]] [[Bus]]twothree"):
    """what was typed into the day, in the order of the alphabet"""
    return "".join(sorted((Counter("".join(outline(app.read(JOURNAL)))) - Counter(before)).elements()))


@pytest.mark.parametrize("late", [0, 50, 300])
def test_letters_between_the_keys_for_splits_all_come(apps, late):
    """Each split shows the same; one never waits, whatever is still on its way."""
    app = start(apps, FILES, answer_ms=late)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    keys = ["ctrl+backslash", "F6", "ctrl+shift+backslash", "shift+F6", "F6", "F6", "Escape Escape Escape Delete", "F6", "ctrl+backslash", "F6", "ctrl+w", "F6"]
    typed = string.ascii_lowercase[:len(keys)]
    for letter, key in zip(typed, keys):
        w.type(letter)
        w.press(*key.split())
    expect(app, lambda: letters(app), typed, "every letter once")
    assert outline(app.read(JOURNAL))[::2] == ["one [[Ferry]] [[Bus]]", "three"], "all in the block with the cursor"


def test_what_waits_goes_where_the_keys_lead(apps):
    """The page is slow; the keys behind the one that opens a box or goes to another split are for that."""
    app = start(apps, FILES, answer_ms=300)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+backslash")
    w.type("a")
    w.press("ctrl+k")
    w.type("ferry")
    app.wait(lambda: w.js("document.querySelector('.picker input')?.value") == "ferry", "the words are in the box")
    w.press("Return")
    expect(app, lambda: [b[0] for b in boxes(w)], ["Journals", "Ferry"], "it opens")
    in_text(w, "late", at=(1, 0.5))
    w.press("ctrl+shift+backslash")
    w.type("r")
    w.press("F6")
    w.type("b")
    has(app, ["ferry times", "later"], FERRY)
    expect(app, lambda: letters(app), "ab", "the first split got its letter")


def test_a_click_elsewhere_while_a_split_is_on_its_way(apps):
    """What was typed for the new split is written there, and the cursor stays where he clicked."""
    app = start(apps, FILES, answer_ms=600)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+backslash")
    w.type("abc")
    w.click(".split .cm-line", text="three", at=(1, 0.5))
    w.type("xyz")
    has(app, ["one [[Ferry]] [[Bus]]", "twoabc", "threexyz"])
    assert here(w) == 0
    w.type("!")
    has(app, ["one [[Ferry]] [[Bus]]", "twoabc", "threexyz!"])
    w.press("F6")
    w.type("d")
    has(app, ["one [[Ferry]] [[Bus]]", "twoabcd", "threexyz!"])


def everywhere(app, w):
    """the letters typed that are in the day, and those offered back, each in the order of the alphabet"""
    offered = w.js("[...document.querySelectorAll('.notices q')].map((e) => e.innerText).join('')")
    return letters(app), "".join(sorted(offered.replace("\n", "")))


@pytest.mark.parametrize("escapes", [1, 2, 3])
def test_letters_behind_escape_are_there_or_offered_back(apps, escapes):
    """By Escape no block has the cursor any more: what waited behind it has no place, and he has it back."""
    app = start(apps, FILES, answer_ms=600)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    for key in ["ctrl+backslash", "a", *["Escape"] * escapes, "b", "c"]:
        app.screen.press(key)
    expect(app, lambda: everywhere(app, w), ("a", "bc"), "every letter once")
    assert "nothing was written" not in " ".join(notices(w))


@pytest.mark.parametrize("typed", ["to", "gj"])
def test_letters_that_waited_begin_no_command(apps, typed):
    """`t o` and `g j` are commands where no block has the cursor; these were meant as text."""
    app = start(apps, FILES, answer_ms=600)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    for key in ["ctrl+backslash", "a", "Escape", "Escape", *typed]:
        app.screen.press(key)
    expect(app, lambda: everywhere(app, w), ("a", "".join(sorted(typed))), "every letter once")


def test_a_split_that_closes_itself_while_he_writes_elsewhere(apps):
    """Its last keys are played when it has come; what is behind the one that closes it has no place there any more."""
    app = start(apps, FILES, answer_ms=1500)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+backslash")
    w.press("a", "ctrl+w", "b", "c")
    w.click(".split .cm-line", text="three", at=(1, 0.5))
    w.type("xy")
    has(app, ["one [[Ferry]] [[Bus]]", "twoa", "threexy"])
    expect(app, lambda: everywhere(app, w), ("axy", "bc"), "every letter once")


def test_a_box_opened_from_a_split_without_the_keys_gets_what_was_typed_for_it(apps):
    app = start(apps, FILES, answer_ms=1500)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+backslash")
    w.press("a", "ctrl+k", "f", "e", "r")
    w.click(".split .cm-line", text="three", at=(1, 0.5))
    expect(app, lambda: w.js("document.querySelector('.picker input')?.value"), "fer", "in the box")
    expect(app, lambda: letters(app), "a", "and not in the text")


def test_a_split_out_of_sight_draws_nothing_until_it_is_seen(apps):
    """Four show the same page; what one letter changes in each is counted, not timed."""
    app = begin(apps)
    w = app.main
    w.press("ctrl+backslash", "ctrl+shift+backslash", "F6", "ctrl+shift+backslash")
    expect(app, lambda: len(boxes(w)), 4, "four")
    w.js("""(() => { window.drawn = [...document.querySelectorAll('.split')].map(() => 0); window.what = [];
      const told = (i, m) => `${i}: ${m.type} ${m.attributeName ?? ''} of ${(m.target.parentElement ?? m.target).className} ${m.target.className ?? m.target.data}`;
      document.querySelectorAll('.split').forEach((s, i) => new MutationObserver((all) => { window.drawn[i] += all.length; window.what.push(...all.map((m) => told(i, m))); }).observe(s.querySelector('.column'), { childList: true, subtree: true, characterData: true, attributes: true })); })()""")

    def counted(letter, before):
        w.js("window.drawn.fill(0), window.what = []")
        w.type(letter)
        has(app, ["one [[Ferry]] [[Bus]]", before + letter, "three"])
        w.settle()
        return w.js("window.drawn")

    counted("a", "two")
    seen = counted("b", "twoa")
    opens(app, w, "fill", key="ctrl+shift+p")
    expect(app, lambda: len(boxes(w)), 1, "one fills the window")
    counted("c", "twoab")
    alone = counted("d", "twoabc")
    print("changes by one letter: all four seen", seen, "one fills the window", alone)
    now = here(w)
    assert all(seen) and [n for i, n in enumerate(alone) if i != now] == [0, 0, 0], (seen, alone, w.js("window.what"))
    opens(app, w, "fill", key="ctrl+shift+p")
    expect(app, lambda: len(boxes(w)), 4, "all are back")
    expect(app, lambda: w.js("[...document.querySelectorAll('.split .cm-content')].map((c) => c.innerText.includes('twoabcd'))"), [True] * 4, "and show what is written")


def test_what_waits_for_a_split_belongs_where_the_cursor_was_whatever_is_written_there(apps):
    """He clicks into the same block of the other split and writes on, before the new one has come."""
    app = start(apps, FILES, answer_ms=1500)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+backslash")
    w.type("abc")
    w.click(".split .cm-line", text="two", at=(1, 0.5))
    w.type("xyz")
    expect(app, lambda: letters(app), "abcxyz", "every letter once")
    assert outline(app.read(JOURNAL))[::2] == ["one [[Ferry]] [[Bus]]", "three"], "all in the block with the cursor"
    assert everywhere(app, w)[1] == ""


@pytest.mark.parametrize("filled", [False, True])
def test_after_undo_in_the_other_split_the_keys_are_there(apps, filled):
    """One sees what Undo did, and goes on where the cursor is by it."""
    app = begin(apps)
    w = app.main
    w.type("one")
    has(app, ["one [[Ferry]] [[Bus]]", "twoone", "three"])
    w.press("ctrl+backslash")
    opens(app, w, "Ferry")
    in_text(w, "late", at=(1, 0.5))
    w.type("r")
    has(app, ["ferry times", "later"], FERRY)
    if filled:
        opens(app, w, "fill", key="ctrl+shift+p")
        expect(app, lambda: [b[0] for b in boxes(w)], ["Ferry"], "it fills the window")
    w.press("ctrl+z")
    has(app, ["ferry times", "late"], FERRY)
    assert here(w) == 1
    w.press("ctrl+z")
    w.type("s")
    has(app, ["one [[Ferry]] [[Bus]]", "twos", "three"])
    assert here(w) == 0
    assert boxes(w)[0][0] == "Journals"


@pytest.mark.parametrize("button, keys, wanted", [(1, (), [["Bus"], ["Ferry"]]), (2, (), [["Journals", "Bus"], ["Ferry"]]), (1, ("ctrl", "shift"), [["Journals"], ["Bus"]])])
def test_a_link_opens_where_it_was_clicked(apps, button, keys, wanted):
    app = begin(apps)
    w = app.main
    w.press("ctrl+backslash")
    opens(app, w, "Ferry")
    in_text(w, "late", at=(1, 0.5))
    w.click(".split:first-of-type .cm-line", text="Bus", button=button, mods=keys)
    expect(app, lambda: [[t.strip("*") for t in tabs(w, i)] for i in range(2)], wanted, "in this split")


def test_the_tab_in_front_is_seen_in_three_narrow_splits(apps):
    """chapter 10: "no tab is ever out of reach"; its name and its way to close it, and a menu with what has no room"""
    app = start(apps, {JOURNAL: "- one\n"})
    w = app.main
    command(app, w, "Show or hide the right sidebar")
    app.wait(lambda: not w.js("!!document.querySelector('.side.right.shut')"), "both side bars are open")
    for _ in range(2):
        w.press("ctrl+backslash")
        app.settle()
    app.wait(lambda: w.js("document.querySelectorAll('.split').length") == 3, "three beside each other")
    seen = """[...document.querySelectorAll('.split')].map(s => { const box = s.getBoundingClientRect(), tab = s.querySelector('.tab.front').getBoundingClientRect(), row = s.querySelector('.tabs').getBoundingClientRect();
      const close = s.querySelector('.tab.front .close').getBoundingClientRect(), more = [...s.querySelectorAll('.head .picture')].filter(b => b.ariaLabel === 'More' || b.title.startsWith('More')).some(b => b.getClientRects().length);
      const at = document.elementFromPoint(close.left + close.width / 2, close.top + close.height / 2);
      return [Math.round(row.width) >= 40, !!at?.closest('.close'), s.querySelector('.head').scrollWidth <= Math.ceil(box.width), more]; })"""
    expect(app, lambda: w.js(seen), [[True] * 4] * 3, "each has its tab, the way to close it, and the menu")
